//! Trainings, certificates and badges as they cross the wire (spec 120).

use chrono::{DateTime, Utc};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use surrealdb::types::SurrealValue;

#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct Training {
    pub id: String,
    pub code: String,
    pub title: String,
    pub kind: String,
    pub hours: Decimal,
    pub validity_months: Option<i64>,
    pub archived: bool,
    pub version: i64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewTraining {
    pub code: String,
    pub title: String,
    pub kind: String,
    #[serde(default)]
    pub hours: Option<Decimal>,
    #[serde(default, deserialize_with = "xlarge_platform::wire::optional_whole")]
    pub validity_months: Option<i64>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TrainingChange {
    pub id: String,
    /// The version read; a training picked from a list is changed at the one
    /// it has now.
    #[serde(default)]
    pub version: Option<i64>,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub kind: Option<String>,
    #[serde(default)]
    pub hours: Option<Decimal>,
    #[serde(default, deserialize_with = "xlarge_platform::wire::optional_whole")]
    pub validity_months: Option<i64>,
}

/// A record as it is kept, with the names read through its links.
#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct RecordRow {
    pub id: String,
    pub employee: String,
    pub employee_name: String,
    pub training: Option<String>,
    pub training_code: Option<String>,
    /// The training's title, or the certification's own.
    pub title: String,
    pub completed_on: String,
    pub expires_on: Option<String>,
    pub file: Option<String>,
    pub corrects: Option<String>,
    pub replaced_by: Option<String>,
    /// The revision a pass completed, when the record came from a course.
    pub course_revision: Option<String>,
    /// The attempt that pass was, when the record came from a course.
    pub attempt: Option<String>,
    pub created_at: DateTime<Utc>,
}

/// A record as a list shows it: its row and where it stands today.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Record {
    #[serde(flatten)]
    pub row: RecordRow,
    /// `expired`, `due` within 30 days, `valid`, or `lasting` with no expiry.
    pub standing: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewRecord {
    /// The staff card, by its id; on a card's own screen, its `id`.
    #[serde(default)]
    pub employee: Option<String>,
    #[serde(default)]
    pub id: Option<String>,
    /// The training, by its id or code; none for a certification.
    #[serde(default)]
    pub training: Option<String>,
    /// A certification's own name, where it is no training's.
    #[serde(default)]
    pub title: Option<String>,
    pub completed_on: String,
    /// Typed, or the day plus the training's validity.
    #[serde(default)]
    pub expires_on: Option<String>,
    #[serde(default)]
    pub file: Option<String>,
    /// The record this one corrects.
    #[serde(default)]
    pub corrects: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RecordFilter {
    #[serde(default)]
    pub standing: Option<String>,
    #[serde(default)]
    pub query: Option<String>,
    #[serde(default)]
    pub cursor: Option<String>,
    #[serde(default)]
    pub limit: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct Badge {
    pub id: String,
    pub name: String,
    pub icon: String,
    pub archived: bool,
    pub version: i64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewBadge {
    pub name: String,
    pub icon: String,
}

/// An award, the badge's name and icon and who gave it read through their
/// links, never copied (490).
#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct Award {
    pub id: String,
    pub badge: String,
    pub badge_name: String,
    pub badge_icon: String,
    pub employee: String,
    pub employee_name: String,
    pub note: Option<String>,
    pub awarded_by: String,
    pub awarded_at: DateTime<Utc>,
    pub revoked_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Awarding {
    pub badge: String,
    /// The staff card; on a card's own screen, its `id`.
    #[serde(default)]
    pub employee: Option<String>,
    #[serde(default)]
    pub id: Option<String>,
    #[serde(default)]
    pub note: Option<String>,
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

/// A staff card's trainings, courses and competence, for its screen.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OfCard {
    pub id: String,
    pub any: bool,
    /// Not `rows`: an answer with rows is read as a list.
    #[serde(rename = "items")]
    pub records: Vec<Record>,
    pub badges: Vec<Award>,
    pub courses: Vec<MyTraining>,
    pub competence: Vec<Evidence>,
}

/// A year's trainings in figures (spec 102 reads them): records completed,
/// their hours, and certificates expired by the year's end and not renewed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Figures {
    pub year: i32,
    pub completed: usize,
    pub hours: Decimal,
    pub expired: usize,
}

/// A course as the editor lists it (spec 168): the draft it can still change
/// and the revision it has published, when it has.
#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct Course {
    pub id: String,
    pub code: String,
    pub title: String,
    pub summary: String,
    pub training: Option<String>,
    pub training_code: Option<String>,
    pub method: Option<String>,
    pub iso: Option<String>,
    pub pass_mark: i64,
    pub draft: String,
    pub draft_number: i64,
    pub published: Option<String>,
    pub published_number: Option<i64>,
    pub archived: bool,
    pub version: i64,
}

/// A new course. An omitted pass mark is 80. An omitted field that names
/// something else names nothing.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewCourse {
    pub code: String,
    pub title: String,
    #[serde(default)]
    pub summary: Option<String>,
    #[serde(default)]
    pub training: Option<String>,
    #[serde(default)]
    pub method: Option<String>,
    #[serde(default)]
    pub iso: Option<String>,
    #[serde(default, deserialize_with = "xlarge_platform::wire::optional_whole")]
    pub pass_mark: Option<i64>,
}

/// What may change on a course. A field left out is left as it is.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CourseChange {
    pub id: String,
    /// The version read. Omitted, the course is saved at the one it has now.
    #[serde(default, deserialize_with = "xlarge_platform::wire::optional_whole")]
    pub version: Option<i64>,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub summary: Option<String>,
    #[serde(default)]
    pub training: Option<String>,
    #[serde(default)]
    pub method: Option<String>,
    #[serde(default)]
    pub iso: Option<String>,
    #[serde(default, deserialize_with = "xlarge_platform::wire::optional_whole")]
    pub pass_mark: Option<i64>,
}

/// Publish or archive, at the version read. Omitted, at the one it has now.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CourseAt {
    pub id: String,
    #[serde(default, deserialize_with = "xlarge_platform::wire::optional_whole")]
    pub version: Option<i64>,
}

/// A lesson of one revision, in the order it is read (spec 168).
#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct Lesson {
    pub id: String,
    pub revision: String,
    pub position: i64,
    pub title: String,
    pub kind: String,
    pub body: Option<String>,
    pub file: Option<String>,
}

/// A lesson added to the course's draft, or that lesson replaced. An absent
/// id adds one at the next position. The whole lesson is sent: a text lesson
/// has words and no file, and a video has a file.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct LessonSave {
    pub course: String,
    #[serde(default)]
    pub id: Option<String>,
    pub title: String,
    pub kind: String,
    #[serde(default)]
    pub body: Option<String>,
    #[serde(default)]
    pub file: Option<String>,
}

/// A lesson taken off the course's draft. The ones after it move up.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct LessonAt {
    pub course: String,
    pub id: String,
}

/// The lessons of one revision. A draft is an administrator's; a published
/// revision is anyone's who can read trainings.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct LessonsOf {
    pub id: String,
}

/// A question of one revision, as the editor sees it, correct index included.
/// 0 is the first choice.
#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct Question {
    pub id: String,
    pub revision: String,
    pub position: i64,
    pub prompt: String,
    pub choices: Vec<String>,
    pub correct: i64,
}

/// A question added to the course's draft, or that question replaced. An
/// absent id adds one at the next position. Choices are one a line. The
/// correct choice is a number, and 0 is the first line.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct QuestionSave {
    pub course: String,
    #[serde(default)]
    pub id: Option<String>,
    pub prompt: String,
    pub choices: String,
    #[serde(deserialize_with = "xlarge_platform::wire::whole")]
    pub correct: i64,
}

/// A question taken off the course's draft. The ones after it move up.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct QuestionAt {
    pub course: String,
    pub id: String,
}

/// A published course, as a person sees it, with that person's own latest
/// score when they have one. Another person's score is not on this row.
#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct OfferedCourse {
    pub id: String,
    pub code: String,
    pub title: String,
    pub summary: String,
    pub pass_mark: i64,
    pub published: String,
    pub published_number: i64,
    pub score: Option<i64>,
    pub passed: Option<bool>,
}

/// A lesson of a published course, with the course it belongs to so a list
/// of every published course can still say which.
#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct OpenLesson {
    pub id: String,
    pub course: String,
    pub code: String,
    pub revision: String,
    pub position: i64,
    pub title: String,
    pub kind: String,
    pub body: Option<String>,
    pub file: Option<String>,
}

/// A question of a published course, without the correct index.
#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct OpenQuestion {
    pub id: String,
    pub course: String,
    pub code: String,
    pub revision: String,
    pub position: i64,
    pub prompt: String,
    pub choices: Vec<String>,
    /// The choices on one line, so a table can show them.
    pub line: String,
}

/// One sitting. The answers and the score are the person's.
#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct Attempt {
    pub id: String,
    pub revision: String,
    pub employee: String,
    pub started_at: DateTime<Utc>,
    pub finished_at: Option<DateTime<Utc>>,
    pub answers: Option<Vec<i64>>,
    pub score: Option<i64>,
    pub passed: Option<bool>,
}

/// Which course to start. The person is whoever is signed in.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AttemptStart {
    pub course: String,
}

/// The answers handed in. There is no score field: a client that sends one
/// is refused. An array is what the API sends; a line of commas is what a
/// form sends.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Finish {
    pub course: String,
    #[serde(deserialize_with = "answers_of")]
    pub answers: Vec<i64>,
}

/// One attempt, to read its score. An administrator may read any; anyone
/// else only their own.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AttemptAt {
    pub id: String,
}

/// A course handed to a role or one staff card. The target is
/// `role:operator` or `person:<employees id>`. The due day is a day.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Assign {
    pub course: String,
    pub target: String,
    pub due_on: String,
    #[serde(default)]
    pub note: Option<String>,
}

/// What one save did. A second save of the same course and target reuses
/// the row and adds only people who were not enrolled.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Assigned {
    pub id: String,
    pub course: String,
    pub target: String,
    pub due_on: String,
    pub note: Option<String>,
    pub added: i64,
    pub skipped: i64,
    pub enrolled: i64,
}

/// One assignment, as an administrator lists them. `skipped` is how many
/// active accounts of the role had no staff card the last time it was saved.
#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct Assignment {
    pub id: String,
    pub course: String,
    pub code: String,
    pub title: String,
    pub target: String,
    pub due_on: String,
    pub note: Option<String>,
    pub skipped: i64,
    pub archived: bool,
}

/// One course on the caller's own list. Late is read: the due day is before
/// today and they have not passed the revision published now.
#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct MyTraining {
    pub id: String,
    pub course: String,
    pub code: String,
    pub title: String,
    pub due_on: String,
    pub passed: bool,
    pub late: bool,
    pub score: Option<i64>,
}

/// One person enrolled on a course, as an administrator reads the results.
#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct CourseResult {
    pub id: String,
    pub course: String,
    pub code: String,
    pub title: String,
    pub employee: String,
    pub name: String,
    pub due_on: String,
    pub passed: bool,
    pub late: bool,
    pub score: Option<i64>,
    pub skipped: i64,
}

/// Evidence recorded by hand: a method or a free title, never both.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewCompetence {
    pub employee: String,
    #[serde(default)]
    pub method: Option<String>,
    #[serde(default)]
    pub title: Option<String>,
    pub assessed_on: String,
    #[serde(default)]
    pub expires_on: Option<String>,
    #[serde(default)]
    pub iso: Option<String>,
    #[serde(default)]
    pub note: Option<String>,
    #[serde(default)]
    pub file: Option<String>,
    /// The evidence this row corrects. The earlier row stays, marked replaced.
    #[serde(default)]
    pub corrects: Option<String>,
}

/// A list of evidence, narrowed by where it stands today.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EvidenceFilter {
    #[serde(default)]
    pub standing: Option<String>,
    #[serde(default)]
    pub query: Option<String>,
    #[serde(default)]
    pub cursor: Option<String>,
    #[serde(default)]
    pub limit: Option<i64>,
}

/// One competence record as a list shows it. Standing is read, never kept.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Evidence {
    pub id: String,
    pub employee: String,
    pub employee_name: String,
    pub method: Option<String>,
    pub method_code: Option<String>,
    /// A free title, where the row names no method.
    pub title: Option<String>,
    /// The method's code, or the free title.
    pub label: String,
    pub course_revision: Option<String>,
    pub attempt: Option<String>,
    pub assessor: String,
    pub assessed_on: String,
    pub expires_on: Option<String>,
    pub iso: Option<String>,
    pub note: Option<String>,
    pub corrects: Option<String>,
    pub replaced_by: Option<String>,
    /// `expired`, `due` within 30 days, `valid`, or `lasting` with no expiry.
    pub standing: String,
}

fn answers_of<'de, D>(deserializer: D) -> Result<Vec<i64>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Raw {
        List(Vec<AnswerOne>),
        Line(String),
    }
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum AnswerOne {
        Number(i64),
        Text(String),
    }
    let one = |text: &str| -> Result<i64, D::Error> {
        text.trim()
            .parse::<i64>()
            .map_err(|_| serde::de::Error::custom("not a whole number"))
    };
    match Raw::deserialize(deserializer)? {
        Raw::List(list) => list
            .into_iter()
            .map(|item| match item {
                AnswerOne::Number(n) => Ok(n),
                AnswerOne::Text(text) => one(&text),
            })
            .collect(),
        Raw::Line(text) => text
            .split(',')
            .map(str::trim)
            .filter(|part| !part.is_empty())
            .map(one)
            .collect(),
    }
}
