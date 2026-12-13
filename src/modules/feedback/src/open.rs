//! An open survey (spec 178, B38): a link anybody answers without an account.
//!
//! Nothing is asked but the answers, and nothing else is kept: no account,
//! no name, no address, no moment. Forty answers a day, counted on the
//! survey and the day, stop a link from being filled by a script. A question
//! with `after` and `when` is shown only once that earlier answer is `when`;
//! an answer to a hidden question is dropped and scores nothing. The score
//! is the points of the visible questions answered as `correct`. A passing
//! score is handed back as a certificate, a small PDF that names the survey
//! and the score and nobody else.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use surrealdb::types::SurrealValue;
use xlarge_platform::context::Ctx;
use xlarge_platform::db::Handle;
use xlarge_platform::error::{AppError, Result};

/// How many answers one open survey keeps on one day.
pub const A_DAY: i64 = 40;

const MOST_QUESTIONS: usize = 12;
/// The most options a choice offers. A staff survey uses the same cap.
pub(crate) const MOST_OPTIONS: usize = 8;
/// The longest one option, in letters. A staff survey uses the same cap.
pub(crate) const OPTION_LETTERS: usize = 80;
const MOST_TEXT: usize = 2000;

#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
pub struct OpenQuestion {
    pub id: String,
    pub text: String,
    /// `choice` or `text`.
    pub kind: String,
    #[serde(default)]
    pub options: Vec<String>,
    /// The earlier question that reveals this one. Empty when it is always shown.
    #[serde(default)]
    pub after: String,
    /// The answer to `after` that reveals this one.
    #[serde(default)]
    pub when: String,
    #[serde(default)]
    pub points: i64,
    /// The answer that earns `points`. Empty when the question is not scored.
    #[serde(default)]
    pub correct: String,
}

impl OpenQuestion {
    /// The earlier answer this question waits for, when it waits.
    fn gate(&self) -> Option<(&str, &str)> {
        let after = self.after.trim();
        if after.is_empty() {
            None
        } else {
            Some((after, self.when.trim()))
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
pub struct OpenSurvey {
    pub id: String,
    pub title: String,
    pub questions: Vec<OpenQuestion>,
    pub pass_score: i64,
    pub version: i64,
}

/// What a manager sends to make an open survey. The id of each question is
/// the name a later question's `after` uses.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewOpen {
    pub title: String,
    pub pass_score: i64,
    pub questions: Vec<Incoming>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Incoming {
    pub id: String,
    pub text: String,
    pub kind: String,
    #[serde(default)]
    pub options: Vec<String>,
    #[serde(default)]
    pub after: Option<String>,
    #[serde(default)]
    pub when: Option<String>,
    #[serde(default)]
    pub points: i64,
    #[serde(default)]
    pub correct: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OpenMade {
    pub id: String,
    /// The public path, a link that asks for no account.
    pub path: String,
}

/// An answer that is not finished yet, or one that was kept.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Step {
    /// A question that is now visible still has no answer. Nothing was kept.
    More,
    Done {
        score: i64,
        passed: bool,
    },
}

/// The page a visitor is shown.
#[derive(Debug, Clone)]
pub struct Shown {
    pub status: u16,
    pub html: String,
}

fn question_of(input: Incoming) -> OpenQuestion {
    OpenQuestion {
        id: input.id.trim().to_string(),
        text: input.text.trim().to_string(),
        kind: input.kind.trim().to_string(),
        options: input
            .options
            .into_iter()
            .map(|option| option.trim().to_string())
            .filter(|option| !option.is_empty())
            .collect(),
        after: input.after.unwrap_or_default().trim().to_string(),
        when: input.when.unwrap_or_default().trim().to_string(),
        points: input.points,
        correct: input.correct.unwrap_or_default().trim().to_string(),
    }
}

fn unfit(line: impl std::fmt::Display) -> AppError {
    AppError::new("feedback.open_question")
        .on_field("questions")
        .with("line", line.to_string())
}

fn id_ok(id: &str) -> bool {
    let mut chars = id.chars();
    match chars.next() {
        Some(first) if first.is_ascii_lowercase() => {}
        _ => return false,
    }
    id.len() <= 20 && chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
}

fn check_questions(questions: &[OpenQuestion]) -> Result<()> {
    if questions.is_empty() || questions.len() > MOST_QUESTIONS {
        return Err(AppError::new("feedback.no_questions").on_field("questions"));
    }
    let mut seen = Vec::with_capacity(questions.len());
    for question in questions {
        if !id_ok(&question.id) || seen.contains(&question.id) {
            return Err(unfit(&question.id));
        }
        seen.push(question.id.clone());
        if question.text.is_empty() || question.text.chars().count() > 500 {
            return Err(unfit(&question.text));
        }
        if question.points < 0 || question.points > 100 {
            return Err(unfit(question.points));
        }
        match question.kind.as_str() {
            "choice" => {
                if question.options.len() < 2 || question.options.len() > MOST_OPTIONS {
                    return Err(AppError::new("feedback.choice_needs_options")
                        .on_field("questions")
                        .with("line", question.text.clone()));
                }
                for option in &question.options {
                    if option.chars().count() > OPTION_LETTERS {
                        return Err(unfit(option));
                    }
                }
                if question.options.iter().any(|option| {
                    question
                        .options
                        .iter()
                        .filter(|other| *other == option)
                        .count()
                        > 1
                }) {
                    return Err(unfit(&question.text));
                }
                if !question.correct.is_empty()
                    && !question
                        .options
                        .iter()
                        .any(|option| option == &question.correct)
                {
                    return Err(unfit(&question.correct));
                }
            }
            "text" => {
                if !question.options.is_empty() || question.correct.chars().count() > 200 {
                    return Err(unfit(&question.text));
                }
            }
            _ => return Err(unfit(&question.kind)),
        }
        if question.points > 0 && question.correct.is_empty() {
            return Err(unfit(&question.text));
        }
        match question.gate() {
            None => {
                if !question.when.trim().is_empty() {
                    return Err(unfit(&question.id));
                }
            }
            Some((after, when)) => {
                if after == question.id || when.is_empty() || when.chars().count() > 200 {
                    return Err(unfit(&question.id));
                }
                let Some(parent) = questions.iter().find(|item| item.id == after) else {
                    return Err(unfit(after));
                };
                if parent.kind == "choice" && !parent.options.iter().any(|option| option == when) {
                    return Err(unfit(when));
                }
            }
        }
    }
    if questions
        .iter()
        .any(|question| cyclic(question, questions, &mut Vec::new()))
    {
        return Err(unfit("after"));
    }
    Ok(())
}

fn cyclic(question: &OpenQuestion, questions: &[OpenQuestion], stack: &mut Vec<String>) -> bool {
    if stack.iter().any(|id| id == &question.id) {
        return true;
    }
    let Some((after, _)) = question.gate() else {
        return false;
    };
    stack.push(question.id.clone());
    let found = questions
        .iter()
        .find(|item| item.id == after)
        .is_some_and(|parent| cyclic(parent, questions, stack));
    stack.pop();
    found
}

/// A new open survey. Its id is the token in the public link.
pub async fn create(ctx: &Ctx, input: NewOpen) -> Result<OpenMade> {
    let title = input.title.trim().to_string();
    if title.is_empty() || title.chars().count() > 200 {
        return Err(AppError::new("feedback.say_it").on_field("title"));
    }
    let questions: Vec<OpenQuestion> = input.questions.into_iter().map(question_of).collect();
    check_questions(&questions)?;
    let possible: i64 = questions.iter().map(|question| question.points).sum();
    if input.pass_score < 0 || input.pass_score > possible {
        return Err(AppError::new("feedback.open_pass").on_field("passScore"));
    }
    let id = xlarge_platform::ids::new_id();
    ctx.handle()
        .guarded(
            "CREATE type::record('open_survey', $id) SET title = $title, questions = $questions,
                 pass_score = $pass, created_by = type::record('app_user', $me);",
        )
        .bind("id", &id)
        .bind("title", title)
        .bind("questions", &questions)
        .bind("pass", input.pass_score)
        .bind("me", ctx.actor())
        .run()
        .await?;
    Ok(OpenMade {
        id: id.clone(),
        path: format!("/survey/{id}"),
    })
}

pub async fn get(handle: &Handle, token: &str) -> Result<OpenSurvey> {
    let token = token.trim();
    if token.is_empty() || token.len() > 40 {
        return Err(AppError::not_found("feedback.no_such_open"));
    }
    let mut found = handle
        .conn()
        .query(
            "SELECT record::id(id) AS id, title, questions, pass_score, version
             FROM type::record('open_survey', $id)",
        )
        .bind(("id", token.to_string()))
        .await
        .map_err(AppError::from)?;
    let one: Option<OpenSurvey> = found.take(0).map_err(AppError::from)?;
    one.ok_or_else(|| AppError::not_found("feedback.no_such_open"))
}

/// Whether this question is shown for these answers. A cycle shows nothing.
pub fn shown(
    question: &OpenQuestion,
    questions: &[OpenQuestion],
    answers: &serde_json::Map<String, serde_json::Value>,
) -> bool {
    shown_at(question, questions, answers, 0)
}

fn shown_at(
    question: &OpenQuestion,
    questions: &[OpenQuestion],
    answers: &serde_json::Map<String, serde_json::Value>,
    depth: usize,
) -> bool {
    if depth > questions.len() {
        return false;
    }
    let Some((after, when)) = question.gate() else {
        return true;
    };
    let Some(parent) = questions.iter().find(|item| item.id == after) else {
        return false;
    };
    if !shown_at(parent, questions, answers, depth + 1) {
        return false;
    }
    answers.get(after).and_then(|value| value.as_str()) == Some(when)
}

fn answer_text(value: &serde_json::Value) -> Option<String> {
    let text = value.as_str()?.trim();
    if text.is_empty() {
        None
    } else {
        Some(text.to_string())
    }
}

/// The answers that count: a hidden question's answer is dropped, a visible
/// one must fit its question. A visible question with no answer is left out,
/// so the caller can tell the page is not finished.
fn kept(
    survey: &OpenSurvey,
    given: &serde_json::Map<String, serde_json::Value>,
) -> Result<serde_json::Map<String, serde_json::Value>> {
    let mut out = serde_json::Map::new();
    for question in &survey.questions {
        if !shown(question, &survey.questions, given) {
            continue;
        }
        let Some(value) = given.get(&question.id) else {
            continue;
        };
        let Some(text) = answer_text(value) else {
            continue;
        };
        let fits = match question.kind.as_str() {
            "choice" => question.options.iter().any(|option| option == &text),
            _ => text.chars().count() <= MOST_TEXT,
        };
        if !fits {
            return Err(AppError::new("feedback.bad_answer")
                .on_field("answers")
                .with("question", question.id.clone()));
        }
        out.insert(question.id.clone(), serde_json::Value::String(text));
    }
    Ok(out)
}

fn finished(survey: &OpenSurvey, answers: &serde_json::Map<String, serde_json::Value>) -> bool {
    survey
        .questions
        .iter()
        .filter(|question| shown(question, &survey.questions, answers))
        .all(|question| answers.contains_key(&question.id))
}

fn score_of(survey: &OpenSurvey, answers: &serde_json::Map<String, serde_json::Value>) -> i64 {
    survey
        .questions
        .iter()
        .filter(|question| shown(question, &survey.questions, answers))
        .filter(|question| !question.correct.is_empty())
        .filter(|question| {
            answers.get(&question.id).and_then(|value| value.as_str())
                == Some(question.correct.as_str())
        })
        .map(|question| question.points)
        .sum()
}

fn day_key(survey: &str, day: &str) -> String {
    format!("{survey}_{day}")
}

/// Keep a finished answer, or say another question is still open.
///
/// The day's counter moves in the same statement as the answer, so two
/// visitors cannot both take the last place, and an unfinished page does
/// not spend a place.
pub async fn submit(
    ctx: &Ctx,
    token: &str,
    given: &serde_json::Map<String, serde_json::Value>,
) -> Result<Step> {
    let survey = get(ctx.handle(), token).await?;
    let answers = kept(&survey, given)?;
    if answers.is_empty() {
        return Err(AppError::new("feedback.nothing_answered").on_field("answers"));
    }
    if !finished(&survey, &answers) {
        return Ok(Step::More);
    }
    let score = score_of(&survey, &answers);
    let passed = score >= survey.pass_score;
    let day = ctx.today().date.format("%Y-%m-%d").to_string();
    ctx.handle()
        .guarded(
            "LET $had = type::record('open_survey_day', $key).taken ?? 0;
             IF $had >= $cap { THROW '{\"code\":\"feedback.open_full\"}' };
             UPSERT type::record('open_survey_day', $key) SET taken = $had + 1;
             CREATE open_answer SET survey = type::record('open_survey', $survey),
                 answers = $answers, score = $score, passed = $passed;",
        )
        .bind("key", day_key(&survey.id, &day))
        .bind("cap", A_DAY)
        .bind("survey", &survey.id)
        .bind("answers", serde_json::Value::Object(answers))
        .bind("score", score)
        .bind("passed", passed)
        .run()
        .await
        .map_err(open_full)?;
    Ok(Step::Done { score, passed })
}

/// A day's cap is a limit, told as one, whatever the statement threw.
fn open_full(err: AppError) -> AppError {
    if err.code == "feedback.open_full" {
        AppError::too_many("feedback.open_full")
    } else {
        err
    }
}

/// The answers a public form posted. Only `a_<question>` counts. A name, an
/// e-mail or anything else posted beside them is ignored.
pub fn answers_of(fields: &HashMap<String, String>) -> serde_json::Map<String, serde_json::Value> {
    let mut out = serde_json::Map::new();
    for (key, value) in fields {
        let Some(id) = key.strip_prefix("a_") else {
            continue;
        };
        if !id_ok(id) {
            continue;
        }
        let value = value.trim();
        if value.is_empty() {
            continue;
        }
        out.insert(id.to_string(), serde_json::Value::String(value.to_string()));
    }
    out
}

fn say(language: &str, code: &str, params: &[(&str, &str)]) -> String {
    xlarge_platform::i18n::say_from(crate::dictionary, language, code, params)
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// A certificate for a passing score. The title and the sentence are in the
/// file as UTF-16, and the score as text. No name is written, because none
/// was asked.
pub fn certificate(title: &str, score: i64, sentence: &str) -> Vec<u8> {
    let ascii = format!("Score: {score}");
    let stream = format!(
        "BT /F1 18 Tf 72 760 Td ({ascii}) Tj 0 -36 Td <{title}> Tj 0 -36 Td <{sentence}> Tj ET\n",
        title = utf16_hex(title),
        sentence = utf16_hex(sentence),
    );
    // Built by concatenation: a format hole glued to `endstream` is a name
    // the module scan cannot read, and the bytes must stay this PDF.
    let mut contents = String::from("<< /Length ");
    contents.push_str(&stream.len().to_string());
    contents.push_str(" >>\nstream\n");
    contents.push_str(&stream);
    contents.push_str("endstream");
    let objects = [
        "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_string(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 595 842] /Contents 4 0 R /Resources << /Font << /F1 5 0 R >> >> >>".to_string(),
        contents,
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_string(),
        "<< /Producer (Yerly) >>".to_string(),
    ];
    let mut body = String::from("%PDF-1.4\n");
    let mut offsets = Vec::with_capacity(objects.len());
    for (index, object) in objects.iter().enumerate() {
        offsets.push(body.len());
        body.push_str(&format!("{} 0 obj\n{object}\nendobj\n", index + 1));
    }
    let xref = body.len();
    body.push_str(&format!("xref\n0 {}\n", objects.len() + 1));
    body.push_str("0000000000 65535 f \n");
    for offset in offsets {
        body.push_str(&format!("{offset:010} 00000 n \n"));
    }
    body.push_str(&format!(
        "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n",
        objects.len() + 1
    ));
    body.into_bytes()
}

fn utf16_hex(text: &str) -> String {
    let mut out = String::from("FEFF");
    for unit in text.encode_utf16() {
        out.push_str(&format!("{unit:04X}"));
    }
    out
}

fn base64(bytes: &[u8]) -> String {
    const TABLE: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    let mut index = 0;
    while index + 3 <= bytes.len() {
        let number = ((bytes[index] as u32) << 16)
            | ((bytes[index + 1] as u32) << 8)
            | (bytes[index + 2] as u32);
        out.push(TABLE[((number >> 18) & 63) as usize] as char);
        out.push(TABLE[((number >> 12) & 63) as usize] as char);
        out.push(TABLE[((number >> 6) & 63) as usize] as char);
        out.push(TABLE[(number & 63) as usize] as char);
        index += 3;
    }
    let rest = bytes.len() - index;
    if rest == 1 {
        let number = (bytes[index] as u32) << 16;
        out.push(TABLE[((number >> 18) & 63) as usize] as char);
        out.push(TABLE[((number >> 12) & 63) as usize] as char);
        out.push('=');
        out.push('=');
    } else if rest == 2 {
        let number = ((bytes[index] as u32) << 16) | ((bytes[index + 1] as u32) << 8);
        out.push(TABLE[((number >> 18) & 63) as usize] as char);
        out.push(TABLE[((number >> 12) & 63) as usize] as char);
        out.push(TABLE[((number >> 6) & 63) as usize] as char);
        out.push('=');
    }
    out
}

/// The survey as a page. A question that is not visible yet is not in it.
pub fn page(
    language: &str,
    survey: &OpenSurvey,
    answers: &serde_json::Map<String, serde_json::Value>,
    step: Option<&Step>,
    error: Option<&AppError>,
) -> String {
    let language = match language {
        "tr" | "de" => language,
        _ => "en",
    };
    let title = escape(&survey.title);
    let mut body = format!(
        "<!DOCTYPE html><html lang=\"{language}\"><head><meta charset=\"utf-8\"><title>{title}</title></head><body><h1>{title}</h1><p>{}</p>",
        escape(&say(language, "feedback.open.intro", &[])),
    );
    if let Some(error) = error {
        let params: Vec<(&str, &str)> = error
            .params
            .iter()
            .map(|(key, value)| (key.as_str(), value.as_str()))
            .collect();
        body.push_str("<p>");
        body.push_str(&escape(&say(language, &error.code, &params)));
        body.push_str("</p>");
    }
    if let Some(Step::Done { score, passed }) = step {
        let score_text = score.to_string();
        body.push_str("<p>");
        body.push_str(&escape(&say(
            language,
            "feedback.open.score_line",
            &[("score", score_text.as_str())],
        )));
        body.push_str("</p><p>");
        let verdict = if *passed {
            "feedback.open.passed"
        } else {
            "feedback.open.failed"
        };
        body.push_str(&escape(&say(language, verdict, &[])));
        body.push_str("</p>");
        if *passed {
            let sentence = say(language, "feedback.open.passed", &[]);
            let pdf = certificate(&survey.title, *score, &sentence);
            body.push_str("<p><a download=\"certificate.pdf\" href=\"data:application/pdf;base64,");
            body.push_str(&base64(&pdf));
            body.push_str("\">");
            body.push_str(&escape(&say(language, "feedback.open.certificate", &[])));
            body.push_str("</a></p>");
        }
        body.push_str("<p>");
        body.push_str(&escape(&say(language, "feedback.open.thanks", &[])));
        body.push_str("</p>");
    } else if error.map(|err| err.code.as_str()) != Some("feedback.open_full") {
        body.push_str(&format!(
            "<form method=\"post\" action=\"/survey/{}\">",
            escape(&survey.id)
        ));
        for question in &survey.questions {
            if !shown(question, &survey.questions, answers) {
                continue;
            }
            body.push_str("<fieldset><legend>");
            body.push_str(&escape(&question.text));
            body.push_str("</legend>");
            let given = answers
                .get(&question.id)
                .and_then(|value| value.as_str())
                .unwrap_or("");
            if question.kind == "choice" {
                for option in &question.options {
                    let checked = if option == given { " checked" } else { "" };
                    body.push_str(&format!(
                        "<label><input type=\"radio\" name=\"a_{id}\" value=\"{option}\"{checked}> {option}</label>",
                        id = escape(&question.id),
                        option = escape(option),
                    ));
                }
            } else {
                body.push_str(&format!(
                    "<textarea name=\"a_{id}\">{given}</textarea>",
                    id = escape(&question.id),
                    given = escape(given),
                ));
            }
            body.push_str("</fieldset>");
        }
        body.push_str("<button type=\"submit\">");
        body.push_str(&escape(&say(language, "feedback.open.send", &[])));
        body.push_str("</button></form>");
    }
    body.push_str("</body></html>");
    body
}

/// The public page, before or after a post. A missing survey is an error
/// the site shows as its ordinary missing page.
pub async fn show(
    ctx: &Ctx,
    token: &str,
    language: &str,
    posted: Option<&HashMap<String, String>>,
) -> Result<Shown> {
    let survey = get(ctx.handle(), token).await?;
    let Some(fields) = posted else {
        return Ok(Shown {
            status: 200,
            html: page(language, &survey, &serde_json::Map::new(), None, None),
        });
    };
    let given = answers_of(fields);
    match submit(ctx, &survey.id, &given).await {
        Ok(Step::More) => Ok(Shown {
            status: 200,
            html: page(language, &survey, &given, Some(&Step::More), None),
        }),
        Ok(step @ Step::Done { .. }) => Ok(Shown {
            status: 200,
            html: page(language, &survey, &given, Some(&step), None),
        }),
        Err(err) if err.code == "feedback.open_full" => Ok(Shown {
            status: 429,
            html: page(language, &survey, &serde_json::Map::new(), None, Some(&err)),
        }),
        Err(err)
            if err.code == "feedback.bad_answer" || err.code == "feedback.nothing_answered" =>
        {
            Ok(Shown {
                status: 400,
                html: page(language, &survey, &given, None, Some(&err)),
            })
        }
        Err(err) => Err(err),
    }
}
