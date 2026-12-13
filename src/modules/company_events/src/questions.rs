//! Questions on an event, and the answers a registration stores (spec 190).
//!
//! A question is text, one choice or several, asked once for the registration
//! or once for each attendee named on it. The type's default questions are
//! copied when the event is made. The answers are written with the
//! registration, and the event's screen exports them.

use std::collections::{BTreeMap, BTreeSet};

use serde::Serialize;
use surrealdb::types::SurrealValue;
use xlarge_platform::context::Ctx;
use xlarge_platform::db::Handle;
use xlarge_platform::error::{AppError, Result};
use xlarge_platform::ids;
use xlarge_platform::wire::tidy;

use crate::model::{EventQuestion, GivenAnswer, NewQuestion, QuestionRow, RegistrationAnswer};
use crate::types::{choices_of, kind_of, scope_of};

const FIELDS: &str = "record::id(id) AS id, record::id(event) AS event, prompt, kind, scope, \
     choices, created_at";

const ANSWER_FIELDS: &str = "record::id(registration) AS registration, registration.name AS name, \
     registration.email AS email, registration.registered_at AS registered_at, \
     question.prompt AS prompt, question.kind AS kind, question.scope AS scope, \
     question.created_at AS question_at, attendee, text, picked, picked_many";

/// How long a written answer may be.
const TEXT: usize = 500;

/// One answer ready to write, in the shape the registration's query binds.
#[derive(Debug, Clone, Serialize)]
struct AnswerWrite {
    id: String,
    question: String,
    attendee: String,
    text: Option<String>,
    picked: Option<String>,
    picked_many: Vec<String>,
}

#[derive(Debug, Clone, serde::Deserialize, SurrealValue)]
struct AnswerRead {
    registration: String,
    name: String,
    email: String,
    registered_at: chrono::DateTime<chrono::Utc>,
    prompt: String,
    kind: String,
    scope: String,
    question_at: chrono::DateTime<chrono::Utc>,
    attendee: String,
    text: Option<String>,
    picked: Option<String>,
    picked_many: Vec<String>,
}

fn view(row: QuestionRow) -> EventQuestion {
    let choices_line = row.choices.join(", ");
    EventQuestion { row, choices_line }
}

/// The questions on an event, the one added first first.
pub async fn of_event(handle: &Handle, event: &str) -> Result<Vec<EventQuestion>> {
    let mut found = handle
        .conn()
        .query(format!(
            "SELECT {FIELDS} FROM event_question
             WHERE event = type::record('event', $event) ORDER BY created_at, id"
        ))
        .bind(("event", event.to_string()))
        .await
        .map_err(AppError::from)?;
    let rows: Vec<QuestionRow> = found.take(0).map_err(AppError::from)?;
    Ok(rows.into_iter().map(view).collect())
}

/// The answers stored on an event's registrations, the registration made
/// first first, and within it the question added first first.
pub async fn answers_of(handle: &Handle, event: &str) -> Result<Vec<RegistrationAnswer>> {
    let mut found = handle
        .conn()
        .query(format!(
            "SELECT {ANSWER_FIELDS} FROM event_question_answer
             WHERE event = type::record('event', $event)"
        ))
        .bind(("event", event.to_string()))
        .await
        .map_err(AppError::from)?;
    let mut rows: Vec<AnswerRead> = found.take(0).map_err(AppError::from)?;
    rows.sort_by(|left, right| {
        (
            &left.registered_at,
            &left.question_at,
            left.attendee.as_str(),
            left.prompt.as_str(),
        )
            .cmp(&(
                &right.registered_at,
                &right.question_at,
                right.attendee.as_str(),
                right.prompt.as_str(),
            ))
    });
    Ok(rows.into_iter().map(shown).collect())
}

fn shown(row: AnswerRead) -> RegistrationAnswer {
    let answer = match row.kind.as_str() {
        "text" => row.text.unwrap_or_default(),
        "one" => row.picked.unwrap_or_default(),
        _ => row.picked_many.join(", "),
    };
    RegistrationAnswer {
        registration: row.registration,
        name: row.name,
        email: row.email,
        scope: row.scope,
        attendee: row.attendee,
        prompt: row.prompt,
        kind: row.kind,
        answer,
    }
}

/// Add a question while the event is open. The organiser, or a manager.
pub async fn add(ctx: &Ctx, input: NewQuestion) -> Result<EventQuestion> {
    let handle = ctx.handle();
    let event = crate::agenda::row(handle, &input.id).await?;
    crate::agenda::may_change(ctx, &event)?;
    if !crate::agenda::is_open(&event.state) {
        return Err(AppError::new("company_events.question_while_open").on_field("id"));
    }
    let prompt = tidy(Some(input.prompt))
        .ok_or_else(|| AppError::new("company_events.question_prompt_needed").on_field("prompt"))?;
    if prompt.chars().count() > 200 {
        return Err(AppError::new("company_events.question_prompt_long").on_field("prompt"));
    }
    let kind = kind_of(&input.kind)?;
    let scope = scope_of(&input.scope)?;
    let choices = choices_of(input.choices, &kind)?;
    let id = write(handle, &input.id, &prompt, &kind, &scope, &choices).await?;
    one(handle, &id).await
}

/// Copy a type's default questions onto a new event.
pub async fn copy_from_type(handle: &Handle, event: &str, event_type: &str) -> Result<()> {
    for question in crate::types::questions(handle, event_type).await? {
        write(
            handle,
            event,
            &question.prompt,
            &question.kind,
            &question.scope,
            &question.choices,
        )
        .await?;
    }
    Ok(())
}

async fn write(
    handle: &Handle,
    event: &str,
    prompt: &str,
    kind: &str,
    scope: &str,
    choices: &[String],
) -> Result<String> {
    let id = ids::new_id();
    handle
        .guarded(
            "CREATE type::record('event_question', $id) SET
                 event = type::record('event', $event), prompt = $prompt,
                 kind = $kind, scope = $scope, choices = $choices;",
        )
        .bind("id", &id)
        .bind("event", event.to_string())
        .bind("prompt", prompt.to_string())
        .bind("kind", kind.to_string())
        .bind("scope", scope.to_string())
        .bind("choices", choices.to_vec())
        .run()
        .await?;
    Ok(id)
}

async fn one(handle: &Handle, id: &str) -> Result<EventQuestion> {
    let mut found = handle
        .conn()
        .query(format!(
            "SELECT {FIELDS} FROM type::record('event_question', $id)"
        ))
        .bind(("id", id.to_string()))
        .await
        .map_err(AppError::from)?;
    let row: Option<QuestionRow> = found.take(0).map_err(AppError::from)?;
    row.map(view)
        .ok_or_else(|| AppError::not_found("company_events.no_such_question").with("id", id))
}

/// Check the answers against the event's questions. An event with none takes
/// none. Every question is answered: once, when it is asked of the
/// registration, and for every named attendee — the person registering, and
/// anyone else named — when it is asked of each attendee.
pub async fn prepare(
    handle: &Handle,
    event: &str,
    registrant: &str,
    answers: &[GivenAnswer],
) -> Result<Vec<serde_json::Value>> {
    let questions = of_event(handle, event).await?;
    if questions.is_empty() {
        if answers.is_empty() {
            return Ok(Vec::new());
        }
        return Err(AppError::new("company_events.no_such_question").on_field("question"));
    }
    let by_id: BTreeMap<&str, &EventQuestion> = questions
        .iter()
        .map(|question| (question.row.id.as_str(), question))
        .collect();
    let mut prepared = Vec::with_capacity(answers.len());
    let mut seen: BTreeSet<(String, String)> = BTreeSet::new();
    for answer in answers {
        let question = by_id.get(answer.question.as_str()).ok_or_else(|| {
            AppError::not_found("company_events.no_such_question")
                .with("id", answer.question.clone())
                .on_field("question")
        })?;
        let attendee = attendee_of(question.row.scope.as_str(), answer.attendee.clone())?;
        if !seen.insert((question.row.id.clone(), attendee.clone())) {
            return Err(AppError::new("company_events.answer_twice").on_field("question"));
        }
        prepared.push(fit(question, attendee, answer)?);
    }
    let registration: Vec<&EventQuestion> = questions
        .iter()
        .filter(|question| question.row.scope == "registration")
        .collect();
    for question in &registration {
        let count = prepared
            .iter()
            .filter(|row| row.question == question.row.id && row.attendee.is_empty())
            .count();
        if count != 1 {
            return Err(AppError::new("company_events.answers_needed").on_field("answers"));
        }
    }
    let per_attendee: Vec<&EventQuestion> = questions
        .iter()
        .filter(|question| question.row.scope == "attendee")
        .collect();
    if !per_attendee.is_empty() {
        let names: BTreeSet<&str> = prepared
            .iter()
            .filter(|row| {
                per_attendee
                    .iter()
                    .any(|question| question.row.id == row.question)
            })
            .map(|row| row.attendee.as_str())
            .collect();
        if !names.contains(registrant) {
            return Err(AppError::new("company_events.attendee_needed").on_field("attendee"));
        }
        for question in &per_attendee {
            for name in &names {
                let count = prepared
                    .iter()
                    .filter(|row| row.question == question.row.id && row.attendee == *name)
                    .count();
                if count != 1 {
                    return Err(AppError::new("company_events.answers_needed").on_field("answers"));
                }
            }
        }
    }
    prepared
        .into_iter()
        .map(|row| serde_json::to_value(row).map_err(|_| AppError::internal("action.bad_output")))
        .collect()
}

fn attendee_of(scope: &str, attendee: Option<String>) -> Result<String> {
    let name = tidy(attendee);
    match scope {
        "registration" if name.is_some() => {
            Err(AppError::new("company_events.answer_does_not_fit").on_field("attendee"))
        }
        "attendee" => {
            let name = name.ok_or_else(|| {
                AppError::new("company_events.attendee_needed").on_field("attendee")
            })?;
            if name.chars().count() > 120 {
                return Err(AppError::new("company_events.attendee_name_long").on_field("attendee"));
            }
            Ok(name)
        }
        _ => Ok(String::new()),
    }
}

fn fit(question: &EventQuestion, attendee: String, answer: &GivenAnswer) -> Result<AnswerWrite> {
    let text = tidy(answer.text.clone());
    let choice = tidy(answer.choice.clone());
    let choices: Vec<String> = answer
        .choices
        .iter()
        .filter_map(|piece| tidy(Some(piece.clone())))
        .collect();
    let row = match question.row.kind.as_str() {
        "text" => {
            if choice.is_some() || !choices.is_empty() {
                return Err(AppError::new("company_events.answer_does_not_fit").on_field("text"));
            }
            let text = text.ok_or_else(|| {
                AppError::new("company_events.answer_text_needed").on_field("text")
            })?;
            if text.chars().count() > TEXT {
                return Err(AppError::new("company_events.answer_text_long").on_field("text"));
            }
            AnswerWrite {
                id: ids::new_id(),
                question: question.row.id.clone(),
                attendee,
                text: Some(text),
                picked: None,
                picked_many: Vec::new(),
            }
        }
        "one" => {
            if text.is_some() || !choices.is_empty() {
                return Err(AppError::new("company_events.answer_does_not_fit").on_field("choice"));
            }
            let choice = choice.ok_or_else(|| {
                AppError::new("company_events.answer_not_a_choice").on_field("choice")
            })?;
            if !question.row.choices.iter().any(|known| known == &choice) {
                return Err(AppError::new("company_events.answer_not_a_choice").on_field("choice"));
            }
            AnswerWrite {
                id: ids::new_id(),
                question: question.row.id.clone(),
                attendee,
                text: None,
                picked: Some(choice),
                picked_many: Vec::new(),
            }
        }
        _ => {
            if text.is_some() || choice.is_some() || choices.is_empty() {
                return Err(AppError::new("company_events.answer_not_a_choice").on_field("choices"));
            }
            let mut seen = BTreeSet::new();
            for piece in &choices {
                if !question.row.choices.iter().any(|known| known == piece)
                    || !seen.insert(piece.clone())
                {
                    return Err(
                        AppError::new("company_events.answer_not_a_choice").on_field("choices")
                    );
                }
            }
            AnswerWrite {
                id: ids::new_id(),
                question: question.row.id.clone(),
                attendee,
                text: None,
                picked: None,
                picked_many: choices,
            }
        }
    };
    Ok(row)
}
