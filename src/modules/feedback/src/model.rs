//! Suggestions and surveys as they cross the wire (spec 129).

use serde::{Deserialize, Serialize};
use surrealdb::types::SurrealValue;

#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct SuggestionRow {
    pub id: String,
    pub text: String,
    pub writer: Option<String>,
    pub writer_email: Option<String>,
    pub received_on: String,
    pub state: String,
    pub reason: Option<String>,
    pub reviewed_by_email: Option<String>,
    pub reviewed_on: Option<String>,
    pub version: i64,
}

/// A suggestion with what may be done with it now.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Suggestion {
    #[serde(flatten)]
    pub row: SuggestionRow,
    pub unnamed: bool,
    pub may_take_up: bool,
    pub may_decide: bool,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewSuggestion {
    pub text: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Deciding {
    pub id: String,
    pub version: i64,
    #[serde(default)]
    pub reason: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct At {
    pub id: String,
    pub version: i64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ById {
    pub id: String,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SuggestionFilter {
    /// `open` (the default: received or under review), `decided`, `mine`, `all`.
    #[serde(default)]
    pub show: Option<String>,
    #[serde(default)]
    pub query: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct Question {
    pub id: String,
    /// `scale` (one to five), `choice` or `text`.
    pub kind: String,
    pub text: String,
    #[serde(default)]
    pub options: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct SurveyRow {
    pub id: String,
    pub title: String,
    pub questions: Vec<Question>,
    pub opens_on: String,
    pub closes_on: String,
    /// Who made it, read through the account each time.
    pub created_by_email: Option<String>,
    pub answers: i64,
    pub version: i64,
}

/// One question's results, counted without names: a scale's mean and its
/// counts by step, a choice's counts by option, a text's answers as given;
/// `spread` the counts in a line, for the table.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct QuestionResult {
    pub id: String,
    pub text: String,
    pub kind: String,
    pub answered: i64,
    pub mean: Option<rust_decimal::Decimal>,
    pub counts: Vec<Count>,
    pub spread: String,
    pub texts: Vec<String>,
}

/// One text answer, beside its question, for the table of them.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TextAnswer {
    pub question: String,
    pub text: String,
}

/// A question as its answer's box shows it: its words, and what may be
/// picked (a scale's one to five, a choice's options), or a box to write in.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Slot {
    pub id: String,
    pub text: String,
    pub picks: bool,
    pub writes: bool,
    pub options: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Count {
    pub label: String,
    pub value: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Survey {
    #[serde(flatten)]
    pub row: SurveyRow,
    /// `coming`, `open` or `closed`, read.
    pub standing: String,
    /// Whether this person has answered it already.
    pub answered: bool,
    /// Whether this person may answer it now: open, and not answered.
    pub may_answer: bool,
    /// Whether a manager may close it: not closed yet.
    pub may_close: bool,
    /// Shown only when at least five have answered.
    pub results_shown: bool,
    /// Not `rows`: an answer with rows is read as a list.
    #[serde(rename = "items")]
    pub results: Vec<QuestionResult>,
    pub texts: Vec<TextAnswer>,
    /// The questions as the answer's boxes, the first twelve.
    pub slots: Vec<Slot>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewSurvey {
    pub title: String,
    /// One question a line: `scale: How do you rate the canteen?`,
    /// `choice: Which day suits? | Monday | Friday`, `text: Anything else?`.
    pub questions: String,
    pub opens_on: String,
    pub closes_on: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Answering {
    pub id: String,
    /// Each question's answer by its id: a number 1 to 5, an option, a text.
    #[serde(default)]
    pub answers: Option<serde_json::Map<String, serde_json::Value>>,
    /// The same, as the screen's form sends them: `q1`, `q2`, beside
    /// whatever else the form carries, which is not read.
    #[serde(flatten)]
    pub given: serde_json::Map<String, serde_json::Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    pub reviewers: Vec<String>,
    pub version: i64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Reviewing {
    /// A reviewer, by e-mail.
    pub person: String,
    #[serde(default)]
    pub remove: Option<bool>,
    /// The settings version this name was read at. Zero when there is no row yet.
    #[serde(default)]
    pub version: i64,
}
