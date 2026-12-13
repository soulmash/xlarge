//! Recruitment as it crosses the wire (spec 119).

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use surrealdb::types::SurrealValue;

#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct Opening {
    pub id: String,
    pub company: String,
    pub code: String,
    pub title: String,
    pub department: Option<String>,
    pub position: Option<String>,
    pub sought: i64,
    pub hired: i64,
    pub description: Option<String>,
    /// The local part of the address a mail to this opening lands on.
    #[serde(default)]
    pub alias: Option<String>,
    pub state: String,
    pub closed_on: Option<String>,
    pub created_at: DateTime<Utc>,
    pub version: i64,
}

/// One opening as its screen shows it: its row, the department's name and
/// what may be done with it now.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OpeningShown {
    #[serde(flatten)]
    pub row: Opening,
    pub department_name: Option<String>,
    /// The address a mail to this opening lands on, while it is open.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub alias_address: Option<String>,
    pub open: bool,
    pub closed: bool,
    /// Not `rows`: an answer with rows is read as a list.
    #[serde(rename = "items")]
    pub applicants: Vec<ApplicantRow>,
    /// Where this page of applicants stopped, when another page exists.
    /// One page is 500, which is what the opening already showed; a smaller
    /// page would hide people that screen shows today.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub applicants_cursor: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct Stage {
    pub id: String,
    pub company: String,
    pub kind: String,
    pub name: Option<String>,
    /// The owner's name, or the dictionary's code for a sown key; filled in
    /// as it is read.
    pub label: String,
    pub position: i64,
    pub archived: bool,
    pub version: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct ApplicantRow {
    pub id: String,
    pub company: String,
    pub opening: String,
    pub opening_code: String,
    pub opening_title: String,
    pub name: String,
    pub email: Option<String>,
    pub phone: Option<String>,
    pub notes: Option<String>,
    pub cv: Option<String>,
    pub stage: String,
    pub stage_kind: String,
    pub stage_name: Option<String>,
    /// The owner's name, or the dictionary's code for a sown stage; filled
    /// in as it is read.
    pub stage_label: String,
    pub reason: Option<String>,
    pub card: Option<String>,
    pub erased: bool,
    pub rejected_on: Option<String>,
    pub pool_consent_on: Option<String>,
    pub pool_consent_how: Option<String>,
    pub pool_withdrawn_on: Option<String>,
    pub created_at: DateTime<Utc>,
    pub version: i64,
    /// The source and the degree, by catalogue id, the salaries in whole
    /// minor currency units, and the tags this applicant carries (spec 178, C46).
    #[serde(default)]
    pub source: Option<String>,
    #[serde(default)]
    pub degree: Option<String>,
    #[serde(default)]
    pub expected_kurus: Option<i64>,
    #[serde(default)]
    pub offered_kurus: Option<i64>,
    #[serde(default)]
    pub tags: Vec<String>,
    /// What the opening's survey scored for them, when they answered it
    /// (spec 178, C46/B38), and the stage the survey belongs to.
    #[serde(default)]
    pub survey_score: Option<i64>,
    #[serde(default)]
    pub survey_passed: Option<bool>,
    #[serde(default)]
    pub survey_answered_at: Option<DateTime<Utc>>,
    #[serde(default)]
    pub survey_stage: Option<String>,
    #[serde(default)]
    pub survey_stage_name: Option<String>,
    /// The stage's owner name or dictionary code, filled in as it is read.
    #[serde(default)]
    pub survey_stage_label: String,
}

/// One question of an opening's survey, as it is kept and scored.
#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct SurveyQuestion {
    pub id: String,
    pub text: String,
    /// `choice` or `text`.
    pub kind: String,
    #[serde(default)]
    pub options: Vec<String>,
    #[serde(default)]
    pub after: String,
    #[serde(default)]
    pub when: String,
    #[serde(default)]
    pub points: i64,
    #[serde(default)]
    pub correct: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct OpeningSurvey {
    pub id: String,
    pub company: String,
    pub opening: String,
    pub title: String,
    pub questions: Vec<SurveyQuestion>,
    pub pass_score: i64,
    /// The stage entering which sends this survey; none when it is sent by
    /// hand only (spec 178, C46).
    #[serde(default)]
    pub stage: Option<String>,
    #[serde(default)]
    pub stage_name: Option<String>,
    pub version: i64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewOpeningSurvey {
    /// The opening's id.
    pub opening: String,
    pub title: String,
    #[serde(default)]
    pub pass_score: Option<i64>,
    /// The stage entering which sends the survey; none leaves it manual.
    #[serde(default)]
    pub stage: Option<String>,
    pub questions: Vec<SurveyQuestion>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SurveyOf {
    pub opening: String,
}

/// What sending a survey gave back for one applicant: the link, shown for the
/// mail, and the digest never.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SentSurvey {
    pub applicant: String,
    pub name: String,
    pub link: String,
    pub secret: String,
    pub sent_to: Option<String>,
}

/// What a visitor may answer: the survey's questions without the answers.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AnsweringSurvey {
    pub title: String,
    pub questions: Vec<SurveyQuestion>,
    pub pass_score: i64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SurveyAnswer {
    pub token: String,
    #[serde(default)]
    pub answers: serde_json::Map<String, serde_json::Value>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SurveyResult {
    pub score: i64,
    pub passed: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct Move {
    /// Each stage by its label: the owner's name, or the dictionary's code.
    pub from_stage: Option<String>,
    pub to_stage: String,
    pub by: String,
    pub at: DateTime<Utc>,
}

/// One applicant as their screen shows them: the row, the moves and what may
/// be done now.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ApplicantShown {
    #[serde(flatten)]
    pub row: ApplicantRow,
    /// Not `rows`: an answer with rows is read as a list.
    #[serde(rename = "items")]
    pub moves: Vec<Move>,
    /// Still in an open stage, with one after it.
    pub may_advance: bool,
    /// In the last open stage: hiring is next.
    pub may_hire: bool,
    pub may_reject: bool,
    /// In the pool by their own consent, not withdrawn; and whether a
    /// consent may be recorded now.
    pub pooled: bool,
    pub may_pool: bool,
    /// A reply can go back to the address they wrote from.
    pub may_reply: bool,
    /// What was written back, oldest first. Not `rows`: an answer with rows
    /// is read as a list.
    pub replies: Vec<Reply>,
}

/// One reply sent back to an applicant; erasure leaves its history, not its body.
#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct Reply {
    pub id: String,
    pub body: Option<String>,
    pub by: String,
    pub at: DateTime<Utc>,
}

/// What `recruitment.reply` is given: the applicant, and the words.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Replying {
    pub id: String,
    pub body: String,
}

/// An applicant's consent to be kept for later openings: the day it was
/// given and how.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Pooling {
    pub id: String,
    pub version: i64,
    pub given_on: String,
    pub how: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewOpening {
    pub title: String,
    #[serde(default)]
    pub department: Option<String>,
    #[serde(default)]
    pub position: Option<String>,
    #[serde(deserialize_with = "xlarge_platform::wire::whole")]
    pub sought: i64,
    #[serde(default)]
    pub description: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewApplicant {
    /// The opening, by its id; on the opening's own screen, its `id`.
    #[serde(default)]
    pub opening: Option<String>,
    #[serde(default)]
    pub id: Option<String>,
    pub name: String,
    #[serde(default)]
    pub email: Option<String>,
    #[serde(default)]
    pub phone: Option<String>,
    #[serde(default)]
    pub notes: Option<String>,
    /// The CV, uploaded first.
    #[serde(default)]
    pub cv: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct At {
    pub id: String,
    pub version: i64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Rejecting {
    pub id: String,
    pub version: i64,
    pub reason: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ById {
    pub id: String,
}

/// One opening, and the page of its applicants. `cursor` is the previous
/// page's `applicantsCursor`, absent for the first page.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OpeningAsk {
    pub id: String,
    #[serde(default)]
    pub cursor: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OpeningFilter {
    #[serde(default)]
    pub state: Option<String>,
    #[serde(default)]
    pub query: Option<String>,
    #[serde(default)]
    pub cursor: Option<String>,
    #[serde(default)]
    pub limit: Option<i64>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewStage {
    pub name: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct StageChange {
    pub id: String,
    /// The version read; a stage picked from a list is changed at the one
    /// it has now.
    #[serde(default)]
    pub version: Option<i64>,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default, deserialize_with = "xlarge_platform::wire::optional_whole")]
    pub position: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    pub keep_days: i64,
    pub version: i64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SettingsChange {
    /// What a card corrected in place sends beside the value.
    #[serde(default)]
    pub id: Option<String>,
    #[serde(default)]
    pub version: i64,
    #[serde(deserialize_with = "xlarge_platform::wire::whole")]
    pub keep_days: i64,
}

// ────────────────────────────── skills ──────────────────────────────

/// One skill on an applicant's answer, with the skill's name read through
/// its link.
#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct ApplicantSkill {
    pub id: String,
    pub applicant_id: String,
    pub skill_id: String,
    pub skill_code: String,
    pub skill_name: String,
    pub level: i64,
    pub note: Option<String>,
    pub version: i64,
}

/// A skill put on an applicant. On their own screen `id` is the applicant;
/// from a list `applicant` names them.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewApplicantSkill {
    #[serde(default)]
    pub applicant: Option<String>,
    #[serde(default)]
    pub id: Option<String>,
    /// The applicant's version, sent by the form that stands on them.
    #[serde(default)]
    pub version: Option<i64>,
    /// The skill's code.
    #[serde(default)]
    pub skill: Option<String>,
    /// The same, as the form sends it.
    #[serde(default)]
    pub skill_code: Option<String>,
    #[serde(deserialize_with = "xlarge_platform::wire::whole")]
    pub level: i64,
    #[serde(default)]
    pub note: Option<String>,
}

// ───────────────────────── depth (spec 178, C46) ─────────────────────────

/// One name in a catalogue: a source, a tag or a degree.
#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct CatalogueRow {
    pub id: String,
    pub company: String,
    pub name: String,
    pub archived: bool,
    pub version: i64,
}

/// A name added to a catalogue.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewCatalogue {
    pub name: String,
}

/// The interviewers of one opening, replacing the set it had.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SetInterviewers {
    pub id: String,
    pub version: i64,
    pub interviewers: Vec<String>,
}

/// The interviewers an opening carries after they were written.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Interviewers {
    pub id: String,
    pub version: i64,
    pub interviewers: Vec<String>,
}

/// An interview: a time on the calendar for one applicant.
#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct Interview {
    pub id: String,
    pub applicant: String,
    pub opening: String,
    pub day: String,
    pub starts_at: DateTime<Utc>,
    pub ends_at: DateTime<Utc>,
    pub note: Option<String>,
    pub version: i64,
}

/// A time arranged for an applicant. The day on the calendar is the day
/// `starts` falls on where the workspace is.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewInterview {
    pub applicant: String,
    pub starts: String,
    pub ends: String,
    #[serde(default)]
    pub note: Option<String>,
}

/// One interviewer's rating of one interview, from 1 to 5, once.
#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct Rating {
    pub id: String,
    pub interview: String,
    pub employee: String,
    pub rating: i64,
    pub note: Option<String>,
    pub version: i64,
}

/// A rating given by one interviewer.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewRating {
    pub interview: String,
    pub employee: String,
    #[serde(deserialize_with = "xlarge_platform::wire::whole")]
    pub rating: i64,
    #[serde(default)]
    pub note: Option<String>,
}

/// The tags one applicant should carry, replacing the set they had.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ApplicantTags {
    pub id: String,
    pub version: i64,
    pub tags: Vec<String>,
}

/// The source, the degree and the two salaries. A salary is whole minor currency units.
/// Absent, or null, clears that one.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Particulars {
    pub id: String,
    pub version: i64,
    #[serde(default)]
    pub source: Option<String>,
    #[serde(default)]
    pub degree: Option<String>,
    #[serde(default, deserialize_with = "xlarge_platform::wire::optional_whole")]
    pub expected_kurus: Option<i64>,
    #[serde(default, deserialize_with = "xlarge_platform::wire::optional_whole")]
    pub offered_kurus: Option<i64>,
}
