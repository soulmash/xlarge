//! What crosses the wire for an instrument, its maintenance and its plans.
//!
//! Every type a caller writes with refuses a key it does not know
//! (`deny_unknown_fields`, contract rule 19): a work centre, a state or a day
//! sent where none is taken is refused, not quietly ignored and then kept in
//! the audit chain.

use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use surrealdb::types::SurrealValue;

/// An instrument or an asset, as the register holds it.
#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct Equipment {
    pub id: String,
    pub company: String,
    pub code: String,
    /// The folded code the unique index and the list's order are built on.
    #[serde(skip_serializing)]
    pub code_key: String,
    pub name: String,
    pub category: Option<String>,
    pub serial_no: Option<String>,
    pub location: Option<String>,
    /// The parent. One instrument names it by code, which a correction sends
    /// back. The register's list names it by id, so a row nests under the
    /// parent already on the page.
    pub parent: Option<String>,
    /// The parent's code, on both, so the register can show it.
    pub parent_code: Option<String>,
    /// The maintenance team that looks after it, by id.
    pub team: Option<String>,
    /// The employee it is assigned to, by card id.
    pub holder: Option<String>,
    /// What its meter counts: `hours`, `cycles` or `km`, if it has one.
    pub meter_unit: Option<String>,
    /// The last reading still counted.
    pub last_reading: Option<Decimal>,
    pub archived: bool,
    pub version: i64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewEquipment {
    pub code: String,
    pub name: String,
    #[serde(default)]
    pub category: Option<String>,
    #[serde(default)]
    pub serial_no: Option<String>,
    #[serde(default)]
    pub location: Option<String>,
    /// The parent's code.
    #[serde(default)]
    pub parent: Option<String>,
    /// A maintenance team's id.
    #[serde(default)]
    pub team: Option<String>,
    #[serde(default)]
    pub meter_unit: Option<String>,
}

/// What may change: absent keeps, `null` clears, a value replaces (rule 17).
/// No code — it is READONLY — and no archive flag, which is its own act.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Change {
    pub id: String,
    pub version: i64,
    #[serde(default, deserialize_with = "xlarge_platform::wire::mentioned")]
    pub name: Option<String>,
    #[serde(default, deserialize_with = "xlarge_platform::wire::mentioned")]
    pub category: Option<Option<String>>,
    #[serde(default, deserialize_with = "xlarge_platform::wire::mentioned")]
    pub serial_no: Option<Option<String>>,
    #[serde(default, deserialize_with = "xlarge_platform::wire::mentioned")]
    pub location: Option<Option<String>>,
    #[serde(default, deserialize_with = "xlarge_platform::wire::mentioned")]
    pub parent: Option<Option<String>>,
    /// The team's id: absent keeps, `null` clears, a value replaces.
    #[serde(default, deserialize_with = "xlarge_platform::wire::mentioned")]
    pub team: Option<Option<String>>,
    #[serde(default, deserialize_with = "xlarge_platform::wire::mentioned")]
    pub meter_unit: Option<Option<String>>,
}

/// A piece of maintenance work.
#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct Request {
    pub id: String,
    pub company: String,
    /// The instrument's code.
    pub equipment: String,
    pub title: String,
    pub description: Option<String>,
    /// `corrective` or `preventive`.
    pub kind: String,
    /// `low`, `normal`, `high` or `urgent`.
    pub priority: String,
    /// `new`, `in_progress`, `done` or `cancelled`.
    pub state: String,
    /// The workspace's own stage, and the words a reader sees for it.
    pub stage: Option<String>,
    /// The stage's own name, when somebody gave it one.
    #[serde(skip_serializing)]
    pub stage_name: Option<String>,
    pub stage_label: Option<String>,
    /// How long the work took, in whole minutes.
    pub duration_minutes: Option<i64>,
    /// The assignee's card id, and their name read through the link.
    pub assignee: Option<String>,
    pub assignee_name: Option<String>,
    /// The team the request landed on.
    pub team: Option<String>,
    /// The plan that raised it, and the day it was raised for.
    pub plan: Option<String>,
    pub due_on: Option<String>,
    /// The reading it fell due at, when its plan's meter raised it.
    pub due_meter: Option<Decimal>,
    /// What the work cost, in the workspace's base currency.
    pub cost: Option<Decimal>,
    pub started_on: Option<String>,
    pub done_on: Option<String>,
    /// When it was asked for; the list's order.
    pub created_at: chrono::DateTime<chrono::Utc>,
    pub version: i64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewRequest {
    /// The instrument's code.
    pub equipment: String,
    pub title: String,
    #[serde(default)]
    pub description: Option<String>,
    /// `corrective` unless said otherwise.
    #[serde(default)]
    pub kind: Option<String>,
    /// `low`, `normal`, `high` or `urgent`; normal when empty.
    #[serde(default)]
    pub priority: Option<String>,
    /// An employee's card id.
    #[serde(default)]
    pub assignee: Option<String>,
    /// A team's id. Absent copies the instrument's team.
    #[serde(default)]
    pub team: Option<String>,
}

/// What may change on a request. Never its state, its kind or its instrument.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RequestChange {
    pub id: String,
    pub version: i64,
    #[serde(default, deserialize_with = "xlarge_platform::wire::mentioned")]
    pub title: Option<String>,
    #[serde(default, deserialize_with = "xlarge_platform::wire::mentioned")]
    pub description: Option<Option<String>>,
    #[serde(default, deserialize_with = "xlarge_platform::wire::mentioned")]
    pub assignee: Option<Option<String>>,
    /// How long the work took, in whole minutes; absent keeps it.
    #[serde(default, deserialize_with = "xlarge_platform::wire::mentioned_whole")]
    pub duration_minutes: Option<i64>,
}

/// A request moved to a state, or to one of the workspace's stages. The day
/// is the workspace's, never the caller's. Exactly one of `state` and `stage`
/// says where it goes; a stage's kind is the state it becomes.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Moving {
    /// The request's id.
    pub id: String,
    /// `in_progress`, `done` or `cancelled`.
    #[serde(default)]
    pub state: Option<String>,
    /// One of the workspace's stages, by id.
    #[serde(default)]
    pub stage: Option<String>,
    /// What the work cost, said with the step (spec 034); absent keeps it.
    #[serde(default, deserialize_with = "xlarge_platform::wire::mentioned_decimal")]
    pub cost: Option<Option<rust_decimal::Decimal>>,
}

/// One of the workspace's maintenance stages (spec 178).
#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct Stage {
    pub id: String,
    pub company: String,
    pub name: Option<String>,
    /// The dictionary key of a sown stage, or the name a person gave.
    pub label: String,
    /// `new`, `in_progress`, `done` or `cancelled`.
    pub kind: String,
    pub position: i64,
    pub archived: bool,
    pub version: i64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewStage {
    pub name: String,
    /// The state it stands for; `in_progress` when not said.
    #[serde(default)]
    pub kind: Option<String>,
    #[serde(default, deserialize_with = "xlarge_platform::wire::optional_whole")]
    pub position: Option<i64>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct StageChange {
    pub id: String,
    #[serde(default)]
    pub version: Option<i64>,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub kind: Option<String>,
    #[serde(default, deserialize_with = "xlarge_platform::wire::optional_whole")]
    pub position: Option<i64>,
}

/// Routine work on a schedule.
#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct Plan {
    pub id: String,
    pub company: String,
    /// The instrument's code.
    pub equipment: String,
    pub title: String,
    pub interval_days: i64,
    pub next_due_on: String,
    /// Every so many of the instrument's units, and the reading it is next
    /// due at (none until the instrument has a reading).
    pub interval_meter: Option<Decimal>,
    pub next_meter_due: Option<Decimal>,
    pub archived: bool,
    pub version: i64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewPlan {
    pub equipment: String,
    pub title: String,
    /// A whole number of days; a screen sends it as the text typed.
    #[serde(deserialize_with = "xlarge_platform::wire::whole")]
    pub interval_days: i64,
    pub next_due_on: String,
    /// Due by the meter too, every so many units; an empty box is none.
    #[serde(default, deserialize_with = "xlarge_platform::wire::mentioned_decimal")]
    pub interval_meter: Option<Option<Decimal>>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PlanChange {
    pub id: String,
    pub version: i64,
    #[serde(default, deserialize_with = "xlarge_platform::wire::mentioned")]
    pub title: Option<String>,
    #[serde(default, deserialize_with = "xlarge_platform::wire::mentioned_whole")]
    pub interval_days: Option<i64>,
    #[serde(default, deserialize_with = "xlarge_platform::wire::mentioned")]
    pub next_due_on: Option<String>,
    #[serde(default, deserialize_with = "xlarge_platform::wire::mentioned_decimal")]
    pub interval_meter: Option<Option<Decimal>>,
    #[serde(default, deserialize_with = "xlarge_platform::wire::mentioned_decimal")]
    pub next_meter_due: Option<Option<Decimal>>,
}

/// What a due-date run did.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Raised {
    pub raised: u32,
    pub already_raised: u32,
    /// Plans this run could not raise. The others were still raised.
    pub failed: Vec<String>,
}

/// A due-date run takes no input: the day is the workspace's, so a caller
/// cannot pick one.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Nothing {}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Filter {
    #[serde(default)]
    pub include_archived: bool,
    #[serde(default)]
    pub include_closed: bool,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ById {
    pub id: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct At {
    pub id: String,
    pub version: i64,
}

/// Somebody saying something is broken (spec 034).
#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct Fault {
    pub id: String,
    pub company: String,
    pub title: String,
    pub description: Option<String>,
    pub location: Option<String>,
    /// The instrument's code, when it names one.
    pub equipment: Option<String>,
    pub equipment_name: Option<String>,
    /// `low`, `medium`, `high` or `critical`.
    pub severity: String,
    /// What the list sorts by: open first, then the most severe, the newest.
    #[serde(skip_serializing)]
    pub list_key: String,
    /// Whether it stops the instrument being used.
    pub stops_use: bool,
    /// `reported`, `acknowledged`, `in_progress` or `resolved`.
    pub state: String,
    /// The reporter's account id, and whether it is the person reading.
    pub reporter: String,
    /// The request that fixes it, its title and its state.
    pub request: Option<String>,
    pub request_title: Option<String>,
    pub request_state: Option<String>,
    pub resolved_at: Option<chrono::DateTime<chrono::Utc>>,
    pub resolution: Option<String>,
    /// When it was reported.
    pub created_at: chrono::DateTime<chrono::Utc>,
    pub version: i64,
    /// What a screen offers on it, said by the server.
    #[serde(default)]
    pub open: bool,
    #[serde(default)]
    pub acknowledgeable: bool,
    #[serde(default)]
    pub startable: bool,
    /// Open, naming an instrument, and with no request yet.
    #[serde(default)]
    pub requestable: bool,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewFault {
    pub title: String,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub location: Option<String>,
    /// The instrument's code, when it is known.
    #[serde(default)]
    pub equipment: Option<String>,
    /// Medium when empty.
    #[serde(default)]
    pub severity: Option<String>,
    /// Whether it stops the instrument being used; no unless said.
    #[serde(default)]
    pub stops_use: Option<bool>,
}

/// What may change on an open fault: never its state, its request, its stamp
/// or who reported it (contract rule 17).
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct FaultChange {
    pub id: String,
    pub version: i64,
    #[serde(default, deserialize_with = "xlarge_platform::wire::mentioned")]
    pub title: Option<String>,
    #[serde(default, deserialize_with = "xlarge_platform::wire::mentioned")]
    pub description: Option<Option<String>>,
    #[serde(default, deserialize_with = "xlarge_platform::wire::mentioned")]
    pub location: Option<Option<String>>,
    #[serde(default, deserialize_with = "xlarge_platform::wire::mentioned")]
    pub equipment: Option<Option<String>>,
    #[serde(default, deserialize_with = "xlarge_platform::wire::mentioned")]
    pub severity: Option<String>,
    #[serde(default, deserialize_with = "xlarge_platform::wire::mentioned")]
    pub stops_use: Option<bool>,
}

/// A fault resolved, with what was done if anybody says.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Resolving {
    pub id: String,
    pub version: i64,
    #[serde(default)]
    pub resolution: Option<String>,
}

/// A fault put with a request already open for its instrument.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Linking {
    pub id: String,
    pub version: i64,
    /// The request's id.
    pub request: String,
}

/// What the fault list is narrowed by, on the server.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FaultFilter {
    /// `open` (the default), `all`, or one state.
    #[serde(default)]
    pub state: Option<String>,
    #[serde(default)]
    pub severity: Option<String>,
    /// An instrument's code.
    #[serde(default)]
    pub equipment: Option<String>,
    /// Only those the person reading reported.
    #[serde(default)]
    pub mine: bool,
    /// An instrument's id, for its own screen.
    #[serde(default)]
    pub of: Option<String>,
}

/// What an instrument's meter read (spec 034).
#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct Reading {
    pub id: String,
    pub value: Decimal,
    pub read_at: chrono::DateTime<chrono::Utc>,
    /// Who recorded it: an account id.
    pub recorded_by: String,
    pub struck_at: Option<chrono::DateTime<chrono::Utc>>,
    pub struck_why: Option<String>,
    /// Whether it still counts: not struck out.
    pub counted: bool,
    pub version: i64,
}

/// A reading of an instrument's meter, as its screen sends it: the
/// instrument's id, and what the meter shows. The moment is the server's.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewReading {
    pub id: String,
    pub value: Decimal,
}

/// The instrument's last counted reading struck out, with why.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Striking {
    /// The instrument's id.
    pub id: String,
    pub struck_why: String,
}

/// What a piece of work cost, said while it is in progress or once it is
/// done; empty clears it. The version is the one the screen read.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Costing {
    /// The request's id.
    pub id: String,
    pub version: i64,
    #[serde(default, deserialize_with = "xlarge_platform::wire::mentioned_decimal")]
    pub cost: Option<Option<Decimal>>,
}

/// The window reliability is read over: the last 30, 90 or 365 of the
/// workspace's days; and, for the cost, the days the work was done between.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Window {
    #[serde(default)]
    pub days: Option<String>,
    #[serde(default)]
    pub from: Option<String>,
    #[serde(default)]
    pub to: Option<String>,
    /// One instrument, for its own screen.
    #[serde(default)]
    pub id: Option<String>,
}

/// One instrument's cost and reliability, worked out when asked.
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Line {
    pub id: String,
    pub code: String,
    pub name: String,
    /// Its requests, and what they cost; a request with no cost is counted
    /// and adds nothing.
    pub requests: i64,
    pub cost: Decimal,
    /// The same with every part below it in the tree.
    pub requests_with_parts: i64,
    pub cost_with_parts: Decimal,
    /// Stretches of down time in the window, two at once being one.
    pub failures: i64,
    pub down_hours: Decimal,
    /// Mean hours to repair, mean hours up between failures, and the share of
    /// the window it was up, in per cent; none where there was no failure.
    pub mttr_hours: Option<Decimal>,
    pub mtbf_hours: Option<Decimal>,
    pub availability: Decimal,
}

/// An instrument booked from one instant to another (spec 034).
#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct Booking {
    pub id: String,
    pub company: String,
    /// The instrument's id, its code and its name.
    pub equipment_id: String,
    pub equipment: String,
    pub equipment_name: String,
    pub purpose: String,
    pub note: Option<String>,
    /// From when, up to and not including when.
    pub starts_at: chrono::DateTime<chrono::Utc>,
    pub ends_at: chrono::DateTime<chrono::Utc>,
    /// Who booked it: an account id, and the name on their employee's card,
    /// or their address where they have none (what employees and the platform
    /// publish).
    pub booked_by: String,
    pub booked_by_name: Option<String>,
    /// `booked` or `cancelled`.
    pub state: String,
    pub cancelled_at: Option<chrono::DateTime<chrono::Utc>>,
    pub cancelled_by: Option<String>,
    pub created_at: chrono::DateTime<chrono::Utc>,
    pub version: i64,
    /// Still holding its time, which is what a screen offers to cancel.
    #[serde(default)]
    pub live: bool,
    /// Its instrument is out of service now: an open fault says it cannot be
    /// used. Worked out when read, never kept; a booking made before the
    /// instrument stopped is kept, and marked by this.
    #[serde(default)]
    pub out_of_service: bool,
}

/// A booking, as a form sends it: the instrument, and the two times as typed
/// where the workspace is (`2026-10-09T14:30`) or with their own offset.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewBooking {
    /// The instrument's id, which a form on its own screen sends.
    #[serde(default)]
    pub id: Option<String>,
    /// Or its code, which the bookings screen's picker sends.
    #[serde(default)]
    pub equipment: Option<String>,
    pub starts_at: String,
    pub ends_at: String,
    pub purpose: String,
    #[serde(default)]
    pub note: Option<String>,
}

/// What the bookings are narrowed by: one instrument, by its code or its id.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BookingFilter {
    #[serde(default)]
    pub equipment: Option<String>,
    /// An instrument's id, for its own screen.
    #[serde(default)]
    pub of: Option<String>,
}

/// A maintenance team (spec 178).
#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct Team {
    pub id: String,
    pub company: String,
    pub name: String,
    pub version: i64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewTeam {
    pub name: String,
}

/// One person on a team. Adding the same person again is the same row.
#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct Member {
    pub id: String,
    pub team: String,
    pub employee: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewMember {
    pub team: String,
    pub employee: String,
}

/// An instrument assigned to an employee. `employee` is required on the wire:
/// a value assigns, `null` clears. Missing the key is a bad call.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Assign {
    pub id: String,
    pub version: i64,
    pub employee: Option<String>,
}

/// A part taken off a shelf for an open request. The request's version is
/// checked and not moved: several parts can be taken at the version the
/// caller read.
#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct Part {
    pub id: String,
    pub request: String,
    pub sku: String,
    pub name: String,
    pub qty: Decimal,
    pub lot: Option<String>,
    pub shelf: String,
    pub version: i64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct UsePart {
    /// The request's id.
    pub id: String,
    pub version: i64,
    /// A product's SKU or barcode.
    pub product: String,
    pub qty: Decimal,
    #[serde(default)]
    pub lot: Option<String>,
    /// The shelf's code. Absent takes the first shelf in use.
    #[serde(default)]
    pub shelf: Option<String>,
}
