use super::*;

// ─────────────────────────────── the quiz ───────────────────────────────
//
// A published quiz is five to ten single-choice questions (spec 168, the
// owner, 2026-11-01). There is no override: a shorter paper is a different
// product, not a cap an owner lifts. The score is an integer percent,
// `correct * 100 / total`, truncating toward zero. Four of five is 80, and
// 80 is the mark that passes. The client does not send a score.

/// Fewest questions a revision may freeze with.
pub(super) const QUIZ_AT_LEAST: usize = 5;
/// Most questions a revision may freeze with.
pub(super) const QUIZ_AT_MOST: usize = 10;
const PROMPT_MOST: usize = 2_000;
const CHOICE_LEAST: usize = 2;
const CHOICE_MOST: usize = 5;
const CHOICE_LEN: usize = 200;

const QUESTION_FIELDS: &str = "record::id(id) AS id, record::id(revision) AS revision, \
     position, prompt, choices, correct";

pub(super) const ATTEMPT_FIELDS: &str = "record::id(id) AS id, record::id(revision) AS revision, \
     record::id(employee) AS employee, started_at, finished_at, answers, score, passed";

pub(super) const FINISHED: &str = "{\"code\":\"trainings.attempt_finished\"}";

/// Integer percent, truncating toward zero. A zero paper is a fault, not a
/// score of zero: a published revision has questions.
pub(super) fn percent(correct: usize, total: usize) -> Result<i64> {
    let correct = i64::try_from(correct).map_err(|_| AppError::internal("trainings.score"))?;
    let total = i64::try_from(total).map_err(|_| AppError::internal("trainings.score"))?;
    correct
        .checked_mul(100)
        .and_then(|scaled| scaled.checked_div(total))
        .ok_or_else(|| AppError::internal("trainings.score"))
}

fn choices_of(text: &str) -> Result<Vec<String>> {
    let choices: Vec<String> = text
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(str::to_string)
        .collect();
    let sized = (CHOICE_LEAST..=CHOICE_MOST).contains(&choices.len())
        && choices
            .iter()
            .all(|choice| (1..=CHOICE_LEN).contains(&choice.chars().count()));
    if sized {
        Ok(choices)
    } else {
        Err(AppError::new("trainings.bad_choices").on_field("choices"))
    }
}

fn checked_prompt(prompt: &str) -> Result<&str> {
    let prompt = prompt.trim();
    if prompt.is_empty() || prompt.chars().count() > PROMPT_MOST {
        Err(AppError::new("trainings.question_needs_words").on_field("prompt"))
    } else {
        Ok(prompt)
    }
}

fn checked_correct(correct: i64, choices: usize) -> Result<i64> {
    let len = i64::try_from(choices)
        .map_err(|_| AppError::new("trainings.bad_correct").on_field("correct"))?;
    if (0..len).contains(&correct) {
        Ok(correct)
    } else {
        Err(AppError::new("trainings.bad_correct").on_field("correct"))
    }
}

/// The staff card of whoever is signed in. An account with none, or a card
/// that has been put away, cannot sit a quiz.
pub(super) async fn my_card(ctx: &Ctx) -> Result<String> {
    match xlarge_module_employees::published::of_user(ctx.handle(), ctx.actor()).await? {
        Some(card) if !card.archived => Ok(card.id),
        _ => Err(AppError::new("trainings.no_staff_card").on_field("course")),
    }
}

pub(super) async fn questions_of(handle: &Handle, revision: &str) -> Result<Vec<Question>> {
    let mut found = handle
        .conn()
        .query(format!(
            "SELECT {QUESTION_FIELDS} FROM question
             WHERE revision = type::record('course_revision', $id)
             ORDER BY position"
        ))
        .bind(("id", revision.to_string()))
        .await
        .map_err(AppError::from)?;
    found.take(0).map_err(AppError::from)
}

async fn one_question(handle: &Handle, id: &str) -> Result<Question> {
    let mut found = handle
        .conn()
        .query(format!(
            "SELECT {QUESTION_FIELDS} FROM type::record('question', $id)"
        ))
        .bind(("id", id.to_string()))
        .await
        .map_err(AppError::from)?;
    let rows: Vec<Question> = found.take(0).map_err(AppError::from)?;
    rows.into_iter()
        .next()
        .ok_or_else(|| AppError::not_found("trainings.no_such_question").on_field("id"))
}

async fn ensure_question_on_draft(ctx: &Ctx, question: &str, draft: &str) -> Result<()> {
    let existing = one_question(ctx.handle(), question).await?;
    if existing.revision == draft {
        return Ok(());
    }
    let other = revision(ctx.handle(), &existing.revision).await?;
    if other.published_at.is_some() {
        Err(AppError::new("trainings.revision_frozen").on_field("id"))
    } else {
        Err(AppError::not_found("trainings.no_such_question").on_field("id"))
    }
}

/// Add a question to the open draft, or replace one that is already there.
/// The eleventh is refused: a quiz stops at ten, and publishing is what
/// requires five.
pub async fn save_question(ctx: &Ctx, input: QuestionSave) -> Result<Vec<Question>> {
    if !is_admin(ctx) {
        return Err(AppError::forbidden("trainings.admin_only"));
    }
    let id = bare(&input.course, "course");
    let found = course(ctx.handle(), &id).await?;
    if found.archived {
        return Err(AppError::new("trainings.course_archived").on_field("course"));
    }
    let open = revision(ctx.handle(), &found.draft).await?;
    if open.published_at.is_some() {
        return Err(AppError::new("trainings.revision_frozen").on_field("course"));
    }
    let prompt = checked_prompt(&input.prompt)?;
    let choices = choices_of(&input.choices)?;
    let correct = checked_correct(input.correct, choices.len())?;
    match tidy(input.id) {
        None => {
            if questions_of(ctx.handle(), &open.id).await?.len() >= QUIZ_AT_MOST {
                return Err(AppError::new("trainings.quiz_size").on_field("prompt"));
            }
            create_question(ctx, &open.id, prompt, &choices, correct).await?;
        }
        Some(question) => {
            let question = bare(&question, "question");
            ensure_question_on_draft(ctx, &question, &open.id).await?;
            ctx.handle()
                .guarded(
                    "UPDATE type::record('question', $id) SET
                         prompt = $prompt, choices = $choices, correct = <int> $correct;",
                )
                .bind("id", &question)
                .bind("prompt", prompt)
                .bind("choices", &choices)
                .bind("correct", correct)
                .run()
                .await?;
        }
    }
    questions_of(ctx.handle(), &open.id).await
}

/// Take a question off the open draft and number the rest from one again.
pub async fn remove_question(ctx: &Ctx, at: QuestionAt) -> Result<Vec<Question>> {
    if !is_admin(ctx) {
        return Err(AppError::forbidden("trainings.admin_only"));
    }
    let id = bare(&at.course, "course");
    let found = course(ctx.handle(), &id).await?;
    if found.archived {
        return Err(AppError::new("trainings.course_archived").on_field("course"));
    }
    let open = revision(ctx.handle(), &found.draft).await?;
    if open.published_at.is_some() {
        return Err(AppError::new("trainings.revision_frozen").on_field("course"));
    }
    let question = bare(&at.id, "question");
    ensure_question_on_draft(ctx, &question, &open.id).await?;
    let left: Vec<serde_json::Value> = questions_of(ctx.handle(), &open.id)
        .await?
        .into_iter()
        .filter(|row| row.id != question)
        .enumerate()
        .map(|(at, row)| serde_json::json!({ "id": row.id, "position": at + 1 }))
        .collect();
    ctx.handle()
        .guarded(
            "DELETE type::record('question', $id);
             FOR $at IN $left {
                 UPDATE type::record('question', $at.id) SET position = $at.position + 1000;
             };
             FOR $at IN $left {
                 UPDATE type::record('question', $at.id) SET position = $at.position;
             };",
        )
        .bind("id", &question)
        .bind("left", left)
        .run()
        .await?;
    questions_of(ctx.handle(), &open.id).await
}

async fn create_question(
    ctx: &Ctx,
    draft: &str,
    prompt: &str,
    choices: &[String],
    correct: i64,
) -> Result<()> {
    let id = xlarge_platform::ids::new_id();
    ctx.handle()
        .guarded(
            "LET $taken = (SELECT VALUE position FROM question
                 WHERE revision = type::record('course_revision', $draft)
                 ORDER BY position DESC LIMIT 1);
             LET $position = IF array::len($taken) = 0 THEN 1 ELSE $taken[0] + 1 END;
             CREATE type::record('question', $id) SET
                 revision = type::record('course_revision', $draft),
                 position = $position, prompt = $prompt, choices = $choices,
                 correct = <int> $correct;",
        )
        .bind("id", &id)
        .bind("draft", draft)
        .bind("prompt", prompt)
        .bind("choices", choices)
        .bind("correct", correct)
        .run()
        .await?;
    Ok(())
}
