//! What crosses the wire for an employee and a position.
//!
//! Every type a caller writes with refuses a key it does not know
//! (`deny_unknown_fields`). The audit chain keeps what a write was given, for
//! good, so a payload in the previous system's shape — with a blood group, a
//! birth date and an emergency contact in it — would otherwise be accepted,
//! ignored by the handler, and written into the one store nothing can ever be
//! erased from. Refused instead, before anything is written or recorded.

use serde::{Deserialize, Serialize};
use surrealdb::types::SurrealValue;

/// A card, as an owner or a manager sees it.
///
/// Every name here is read through a link at the moment of asking and never
/// stored on the card (docs/invariants.md 483, 489, 491, 492), so a rename is
/// seen everywhere the next time anybody looks.
#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct Employee {
    pub id: String,
    pub name: String,
    pub phone: Option<String>,
    /// The position's code.
    pub position: Option<String>,
    pub position_name: Option<String>,
    pub position_collar: Option<String>,
    /// The department's code.
    pub department: Option<String>,
    pub department_name: Option<String>,
    /// The manager's id.
    pub manager: Option<String>,
    pub manager_name: Option<String>,
    /// The code of the department this person heads, and its name (spec 009).
    pub heads: Option<String>,
    pub heads_name: Option<String>,
    /// Calendar days, `2026-01-15`.
    pub hired_at: Option<String>,
    pub left_at: Option<String>,
    /// The workplace, and why they left (spec 178). Read through the link.
    /// Absent on a before-image written before the columns existed.
    #[serde(default)]
    pub workplace: Option<String>,
    #[serde(default)]
    pub workplace_name: Option<String>,
    #[serde(default)]
    pub leaving_reason: Option<String>,
    #[serde(default)]
    pub leaving_reason_name: Option<String>,
    /// The account this person signs in with, and its address.
    pub user: Option<String>,
    pub user_email: Option<String>,
    pub created_by: String,
    pub created_by_email: Option<String>,
    /// Archived means left.
    pub archived: bool,
    pub version: i64,
    /// The catalogue tags this card carries, by id (spec 178, C38).
    #[serde(default)]
    pub tags: Vec<String>,
}

/// A line of the directory, which everybody in the workspace may read.
///
/// This type is the allow-list. The query projects exactly these columns, and
/// the row is never returned, so a field another module adds to `employees`
/// later is not here until somebody writes it here
/// (`the_directory_can_never_return_a_salary_a_blood_group_or_a_birth_date`).
#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct DirectoryEntry {
    pub id: String,
    pub name: String,
    pub phone: Option<String>,
    /// Names, not codes: this is what a person reads.
    pub position: Option<String>,
    pub department: Option<String>,
    pub manager: Option<String>,
    pub archived: bool,
}

/// A new card. The position and the department are named by their codes, the
/// manager by id. There is no account here: linking one is its own act.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewEmployee {
    pub name: String,
    #[serde(default)]
    pub phone: Option<String>,
    #[serde(default)]
    pub position: Option<String>,
    #[serde(default)]
    pub department: Option<String>,
    #[serde(default)]
    pub manager: Option<String>,
    #[serde(default)]
    pub hired_at: Option<String>,
}

/// What a caller may change, and which of those they mentioned (contract rule
/// 17): absent keeps, `null` clears, a value replaces.
///
/// No account, no leaving day and no archive flag: each of those is its own
/// act, and a caller who sends one here is refused rather than ignored.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Change {
    pub id: String,
    /// The version the caller read. Contract rule 5: no silent overwrite.
    pub version: i64,
    #[serde(default, deserialize_with = "xlarge_platform::wire::mentioned")]
    pub name: Option<String>,
    #[serde(default, deserialize_with = "xlarge_platform::wire::mentioned")]
    pub phone: Option<Option<String>>,
    #[serde(default, deserialize_with = "xlarge_platform::wire::mentioned")]
    pub position: Option<Option<String>>,
    #[serde(default, deserialize_with = "xlarge_platform::wire::mentioned")]
    pub department: Option<Option<String>>,
    #[serde(default, deserialize_with = "xlarge_platform::wire::mentioned")]
    pub manager: Option<Option<String>>,
    #[serde(default, deserialize_with = "xlarge_platform::wire::mentioned")]
    pub hired_at: Option<Option<String>>,
}

/// Who heads a department (spec 009): the department, by its id, and the card
/// that heads it with its name — or neither, when nobody does.
#[derive(Debug, Clone, Default, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct Headed {
    pub id: String,
    pub head: Option<String>,
    pub head_name: Option<String>,
}

/// A department, by its id, as a department's screen asks about it.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InDepartment {
    pub in_department: String,
}

/// Naming who heads a department. `id` is the department's, because the
/// department's screen is about it and a form on it sends it; `head` is a
/// card's id, or `null` for nobody. The key is required, so leaving it out
/// can never take the headship away.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NamingHead {
    pub id: String,
    #[serde(deserialize_with = "xlarge_platform::wire::mentioned")]
    pub head: Option<Option<String>>,
}

/// Somebody leaves, on a day.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Leaving {
    pub id: String,
    pub version: i64,
    pub left_at: String,
    /// A leaving reason's id. Left out, there is none. The same name the card
    /// answers with, so what was chosen is what comes back.
    #[serde(default)]
    pub leaving_reason: Option<String>,
}

/// Somebody who left comes back, on a day.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Rehiring {
    pub id: String,
    pub version: i64,
    pub hired_at: String,
}

/// The account a card belongs to, or `null` to unlink it.
///
/// The key is required: without `default`, a caller who leaves `user` out is
/// refused, so "I forgot to say" can never unlink somebody.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Linking {
    pub id: String,
    pub version: i64,
    #[serde(deserialize_with = "xlarge_platform::wire::mentioned")]
    pub user: Option<Option<String>>,
}

/// An account that can sign in and has no open card: nobody knows who it is
/// at work, or it belongs to somebody who has left and is still open.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Unlinked {
    pub id: String,
    pub email: String,
    pub label: String,
    pub state: String,
    /// The account is linked to a card that has left. It should be closed.
    pub left: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct Position {
    pub id: String,
    pub code: String,
    pub name: String,
    pub collar: String,
    pub sort_order: i64,
    pub archived: bool,
    pub version: i64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewPosition {
    pub code: String,
    pub name: String,
    /// Required: the API never picks a collar for somebody.
    pub collar: String,
    #[serde(default)]
    pub sort_order: Option<i64>,
}

/// The code is not here: it is READONLY once issued.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PositionChange {
    pub id: String,
    pub version: i64,
    #[serde(default, deserialize_with = "xlarge_platform::wire::mentioned")]
    pub name: Option<String>,
    #[serde(default, deserialize_with = "xlarge_platform::wire::mentioned")]
    pub collar: Option<String>,
    #[serde(default, deserialize_with = "xlarge_platform::wire::mentioned")]
    pub sort_order: Option<i64>,
}

/// What a list may be widened or narrowed to, alongside the page.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Filter {
    #[serde(default)]
    pub include_archived: bool,
    /// Only the people who report to this person, by id: the reporting line
    /// on a card's own screen (spec 009).
    #[serde(default)]
    pub reports_to: Option<String>,
    /// Only the people in this department, by the department's id: the
    /// people on a department's screen (spec 009).
    #[serde(default)]
    pub in_department: Option<String>,
    /// Only the people who carry this catalogue tag, by the tag's id
    /// (spec 178, C38).
    #[serde(default)]
    pub tag: Option<String>,
}

/// One name in the employee-tag catalogue.
#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct EmployeeTag {
    pub id: String,
    pub name: String,
    pub archived: bool,
    pub version: i64,
}

/// A new catalogue tag. The name is trimmed and unique folded.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewEmployeeTag {
    pub name: String,
}

/// The tags one card should carry, replacing the set it had.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SetTags {
    pub id: String,
    pub version: i64,
    pub tags: Vec<String>,
}

/// One row by id.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ById {
    pub id: String,
}

// ─────────────────────────────── skills ──────────────────────────────

/// A kind of skill: the workspace's own heading above its skills.
#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct SkillType {
    pub id: String,
    pub code: String,
    pub name: String,
    pub note: Option<String>,
    pub archived: bool,
    pub version: i64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewSkillType {
    pub code: String,
    pub name: String,
    #[serde(default)]
    pub note: Option<String>,
}

/// A skill and the type it belongs to, both read through their links.
#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct Skill {
    pub id: String,
    pub code: String,
    pub name: String,
    pub type_code: Option<String>,
    pub type_name: Option<String>,
    pub level: i64,
    pub note: Option<String>,
    pub archived: bool,
    pub version: i64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewSkill {
    pub code: String,
    pub name: String,
    /// The type's code.
    pub type_code: String,
    #[serde(default, deserialize_with = "xlarge_platform::wire::optional_whole")]
    pub level: Option<i64>,
    #[serde(default)]
    pub note: Option<String>,
}

/// The only parts of a skill an owner changes after it is made. The code,
/// once printed on a résumé, is not one of them.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SkillChange {
    pub id: String,
    pub version: i64,
    #[serde(default, deserialize_with = "xlarge_platform::wire::mentioned")]
    pub name: Option<String>,
    #[serde(default, deserialize_with = "xlarge_platform::wire::mentioned")]
    pub level: Option<i64>,
    #[serde(default, deserialize_with = "xlarge_platform::wire::mentioned")]
    pub note: Option<Option<String>>,
    #[serde(default, deserialize_with = "xlarge_platform::wire::mentioned")]
    pub archived: Option<bool>,
}

/// What a position asks for, with both names read through their links.
#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct PositionSkill {
    pub id: String,
    pub position_id: String,
    pub position_code: String,
    pub position_name: String,
    pub skill_id: String,
    pub skill_code: String,
    pub skill_name: String,
    pub required_level: i64,
    pub version: i64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewPositionSkill {
    /// The position's code.
    pub position: String,
    /// The skill's code.
    pub skill: String,
    #[serde(deserialize_with = "xlarge_platform::wire::whole")]
    pub required_level: i64,
}

/// One person's skill: the level, and where the skill's name is read from.
#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct EmployeeSkill {
    pub id: String,
    pub employee_id: String,
    pub skill_id: String,
    pub skill_code: String,
    pub skill_name: String,
    pub type_name: Option<String>,
    pub level: i64,
    pub years: Option<rust_decimal::Decimal>,
    pub note: Option<String>,
    pub assessed_on: Option<String>,
    pub version: i64,
}

/// A skill set on a card. `employee` names the card when a catalogue screen
/// sets it; on the card's own screen `id` is the card and `employee` is left
/// out.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewEmployeeSkill {
    #[serde(default)]
    pub employee: Option<String>,
    #[serde(default)]
    pub id: Option<String>,
    /// The card's version, sent by the form that stands on the card. A skill
    /// is its own row, so the level is set without a stale check here.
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
    pub years: Option<rust_decimal::Decimal>,
    #[serde(default)]
    pub note: Option<String>,
    #[serde(default)]
    pub assessed_on: Option<String>,
}

/// One line of somebody's résumé.
#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct ResumeLine {
    pub id: String,
    pub employee_id: String,
    pub kind: String,
    pub title: String,
    pub organization: Option<String>,
    pub from_day: Option<String>,
    pub to_day: Option<String>,
    pub detail: Option<String>,
    pub source: Option<String>,
    pub created_at: chrono::DateTime<chrono::Utc>,
    pub version: i64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewResumeLine {
    #[serde(default)]
    pub employee: Option<String>,
    #[serde(default)]
    pub id: Option<String>,
    /// The card's version, sent by the form that stands on the card.
    #[serde(default)]
    pub version: Option<i64>,
    pub kind: String,
    pub title: String,
    #[serde(default)]
    pub organization: Option<String>,
    #[serde(default)]
    pub from_day: Option<String>,
    #[serde(default)]
    pub to_day: Option<String>,
    #[serde(default)]
    pub detail: Option<String>,
}

/// What a card shows when somebody opens their skills: the card's own skills
/// and résumé lines, newest first.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SkillCard {
    pub employee: Employee,
    pub skills: Vec<EmployeeSkill>,
    pub resume: Vec<ResumeLine>,
}

/// One requirement against the people in its position: how many are at or
/// above the level, and how many are below it or have no row at all.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SkillGap {
    pub position: String,
    pub position_code: String,
    pub position_name: String,
    pub skill: String,
    pub skill_code: String,
    pub skill_name: String,
    pub required_level: i64,
    pub people: i64,
    pub covered: i64,
    pub gaps: i64,
}

/// One row, at the version the caller read it at.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct At {
    pub id: String,
    pub version: i64,
}

/// An hourly cost typed by hand (spec 178). Whole kuruş for one hour, from
/// a calendar day. There is no wage here: salary is not on the card, and
/// this figure is never derived from a pay card.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SetHourCost {
    pub employee: String,
    pub kurus: i64,
    pub valid_from: String,
}

/// The rate in force for a person on a day.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct HourCostOn {
    pub employee: String,
    pub on: String,
}

/// What one hour costs, or none when no rate is in force yet.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HourCost {
    pub employee: String,
    pub kurus: i64,
    pub valid_from: String,
}

/// The answer of `employees.hour_cost`.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HourCostNow {
    pub employee: String,
    pub on: String,
    pub kurus: Option<i64>,
}
