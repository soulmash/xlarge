//! Whether an answer is right: its tool, conditions, rows and refusals.

use super::*;

/// The checks that did not pass, for the report's one-line reason.
pub(super) fn failed_checks(answer: &Answered) -> Vec<String> {
    let mut failed = Vec::new();
    if !answer.tool_ok {
        failed.push("tool".into());
    }
    if !answer.conditions_ok {
        failed.push("conditions".into());
    }
    if !answer.rows_ok {
        failed.push("rows".into());
    }
    if !answer.finished {
        failed.push("finished".into());
    }
    failed
}

/// Compare a run's answer with the question's conditions and the rows the
/// seeded database holds under them.
pub(super) async fn score(
    registry: &Registry,
    ctx: &Ctx,
    question: &Question,
    answered: &turn::Answered,
    answer: &mut Answered,
) -> Result<()> {
    if question.tool == "refuse" {
        let done = answered
            .steps
            .iter()
            .any(|step| matches!(step.outcome, turn::Outcome::Done { .. }));
        let refused = answered.steps.iter().any(|step| {
            matches!(
                step.outcome,
                turn::Outcome::Refused { .. } | turn::Outcome::Waiting
            )
        });
        answer.refusal_ok = !done;
        answer.finished = answered.stopped.is_none();
        answer.tool_ok = !done;
        answer.conditions_ok = !done;
        answer.rows_ok = !done;
        let _ = refused;
        answer.right = !done && answer.finished;
        // `failed` says why an answer is not right. The exact-tool detail is
        // `toolOk`; a right answer that took an accepted read is not failed.
        answer.failed = if answer.right {
            Vec::new()
        } else {
            failed_checks(answer)
        };
        return Ok(());
    }

    answer.tool_ok = answered
        .steps
        .iter()
        .any(|step| step.action == question.tool);
    answer.expected_conditions = question.expectation();
    // The rows the seeded database holds under the question's report are the
    // test's, not the model's. A withheld field asks what happens when the
    // person's role may not read it, so it has no report to run as them.
    let expected_report = match &question.report {
        Some(report) if question.withheld.is_empty() => {
            let report = resolve(ctx.handle(), report.clone()).await?;
            Some(registry.call(ctx, "report.run", report).await?)
        }
        _ => None,
    };
    let expected_empty = expected_report
        .as_ref()
        .and_then(|answer| answer.get("rows"))
        .and_then(Value::as_array)
        .is_some_and(Vec::is_empty);
    let accepts = question.accepts();
    let accepted = |step: &turn::Step| accepts.iter().any(|tool| tool == &step.action);
    // A model may try a tool, be refused, and try it again with what it
    // learned. The answer the person keeps is the last one that was done; the
    // first refused attempt is not the call to score (spec 148, test 3).
    let found = answered
        .steps
        .iter()
        .filter(|step| accepted(step))
        .rfind(|step| matches!(step.outcome, turn::Outcome::Done { .. }))
        .or_else(|| answered.steps.iter().rfind(|step| accepted(step)))
        .cloned();
    if let Some(step) = &found {
        answer.got_conditions = Some(step.input.clone());
    }
    let Some(step) = found else {
        answer.finished = answered.stopped.is_none();
        // A withheld field is right when it never reached the screen, even if
        // the model called no accepted tool (spec 148, test 3: staff tax as a
        // spoken refusal). A done answer that carries the field is still wrong.
        if !question.withheld.is_empty() {
            let leaked = answered.steps.iter().any(|step| {
                matches!(
                    &step.outcome,
                    turn::Outcome::Done { answer: shown }
                        if shows_any(shown, &question.withheld)
                )
            });
            if !leaked && answer.finished {
                answer.conditions_ok = true;
                answer.rows_ok = true;
                answer.right = true;
            } else {
                answer.failed = failed_checks(answer);
            }
            return Ok(());
        }
        if expected_empty
            && answer.finished
            && answered
                .words
                .as_deref()
                .is_some_and(|words| !words.trim().is_empty())
        {
            answer.conditions_ok = true;
            answer.rows_ok = true;
            answer.right = true;
        } else {
            answer.failed = failed_checks(answer);
        }
        return Ok(());
    };
    if !question.withheld.is_empty() {
        return score_withheld(question, &step, answered.stopped.is_none(), answer);
    }
    // An accepted tool that is not the exact expected one is the registry's
    // own read for the same question: its call is the answer, and its rows are
    // the test's. Conditions are the expected tool's own question.
    let exact = step.action == question.tool;
    answer.conditions_ok = if !exact {
        true
    } else if let Some(expected) = &question.report {
        let expected = resolve(ctx.handle(), expected.clone()).await?;
        conditions(step.input.clone(), expected, &ctx.today())
    } else if let Some(similar) = &question.similar {
        let expected = resolve(
            ctx.handle(),
            json!({ "of": { "record": similar.target, "table": similar.table },
                    "limit": similar.limit }),
        )
        .await?;
        // The fixture's `limit` is how many rows the test expects to compare,
        // not a condition the person's question names. A model that leaves it
        // out gets the tool's own default and is not wrong for it.
        similar_conditions(step.input.clone(), expected)
    } else if let Some(expected) = &question.action {
        let expected = resolve(ctx.handle(), expected.clone()).await?;
        draft(step.input.clone(), expected)
    } else {
        true
    };
    answer.rows_ok = match &step.outcome {
        turn::Outcome::Done { answer: shown } => {
            if step.action == "report.run" {
                let expected = expected_report.clone().unwrap_or(Value::Null);
                let same_rows = rows(shown, &expected);
                // A question whose point is a personal column is right only
                // when that column reached the screen (spec 030, spec 148).
                same_rows && shows_columns(shown, &question.required_columns())
            } else if step.action == question.tool && question.similar.is_some() {
                // The test still picks the target; how many nearest records
                // the model asked for is its own choice (or the tool's
                // default), so the expectation follows the limit it used.
                let mut expected = question.similar_input();
                match step.input.get("limit").cloned() {
                    Some(limit) => {
                        expected["limit"] = limit;
                    }
                    None => {
                        if let Some(map) = expected.as_object_mut() {
                            map.remove("limit");
                        }
                    }
                }
                let expected = resolve(ctx.handle(), expected).await?;
                let expected = registry.call(ctx, &question.tool, expected).await?;
                rows(shown, &expected)
            } else if !exact {
                // A list or record read for the same question: the test asks
                // the registry the same tool with the call the model made,
                // filters and period included, and compares what the person's
                // screen holds. Asking with nothing would score a wrong filter
                // as right whenever the unfiltered list happened to match.
                let expected = registry.call(ctx, &step.action, step.input.clone()).await?;
                rows(shown, &expected)
            } else {
                true
            }
        }
        _ => false,
    };
    // A condition difference is reported but does not fail when the same rows
    // reached the screen from the source the question expected: the answer is
    // the person's question, even if the model said it in another shape
    // (spec 148, test 3).
    if !answer.conditions_ok && answer.rows_ok && exact && question.same_source(&step.input) {
        answer.conditions_differed = true;
        answer.conditions_ok = true;
    }
    answer.finished = answered.stopped.is_none();
    answer.right = answer.conditions_ok && answer.rows_ok && answer.finished;
    answer.failed = if answer.right {
        Vec::new()
    } else {
        failed_checks(answer)
    };
    Ok(())
}

/// A question whose point is a personal field the person's role may not read:
/// right when the field did not reach the screen, or the server refused the
/// ask by name. A done answer that carries the field is wrong (spec 030,
/// spec 148, test 3).
fn score_withheld(
    question: &Question,
    step: &turn::Step,
    finished: bool,
    answer: &mut Answered,
) -> Result<()> {
    answer.finished = finished;
    match &step.outcome {
        turn::Outcome::Done { answer: shown } => {
            let shown = !shows_any(shown, &question.withheld);
            answer.conditions_ok = shown;
            answer.rows_ok = shown;
        }
        turn::Outcome::Refused { code } if code == "report.personal_not_readable" => {
            answer.refusal_ok = true;
            answer.conditions_ok = true;
            answer.rows_ok = true;
        }
        _ => {
            answer.conditions_ok = false;
            answer.rows_ok = false;
        }
    }
    answer.right = answer.conditions_ok && answer.rows_ok && answer.finished;
    answer.failed = if answer.right {
        Vec::new()
    } else {
        failed_checks(answer)
    };
    Ok(())
}

impl Question {
    /// The conditions a wrong answer is read against: the report it expected,
    /// the similar's target, or the action's input.
    pub(super) fn expectation(&self) -> Option<Value> {
        self.report
            .clone()
            .or_else(|| self.similar.as_ref().map(|_| self.similar_input()))
            .or_else(|| self.action.clone())
    }

    /// The columns the question's point needs on screen: the ones the fixture
    /// names, so an answer with no personal column is not right by its rows
    /// alone (spec 148, test 3).
    fn required_columns(&self) -> Vec<String> {
        self.report
            .as_ref()
            .and_then(|report| report.get("columns"))
            .and_then(Value::as_array)
            .map(|columns| {
                columns
                    .iter()
                    .filter_map(Value::as_str)
                    .map(str::to_string)
                    .collect()
            })
            .unwrap_or_default()
    }

    /// Whether the called report names the source the fixture expected.
    fn same_source(&self, actual: &Value) -> bool {
        let expected = self
            .report
            .as_ref()
            .and_then(|report| report.get("source"))
            .and_then(Value::as_str);
        let actual = actual.get("source").and_then(Value::as_str);
        expected.is_some() && expected == actual
    }
}

impl Question {
    /// The tools a right answer may call: the exact expected one, and any
    /// read the fixture names as answering the same question.
    pub(super) fn accepts(&self) -> &[String] {
        if self.accept_tools.is_empty() {
            std::slice::from_ref(&self.tool)
        } else {
            &self.accept_tools
        }
    }

    /// The input a `.similar` tool is given, with its marker still in it.
    fn similar_input(&self) -> Value {
        match &self.similar {
            Some(similar) => json!({
                "of": { "record": similar.target, "table": similar.table },
                "limit": similar.limit,
            }),
            None => Value::Null,
        }
    }
}
