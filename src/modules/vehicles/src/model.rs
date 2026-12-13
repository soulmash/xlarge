//! Vehicles as they cross the wire (spec 114).

use chrono::{DateTime, Utc};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use surrealdb::types::SurrealValue;

// ────────────────────── catalogue and contracts ─────────────────────

/// A brand and model the fleet may name.
#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct VehicleModel {
    pub id: String,
    pub brand: String,
    pub model: String,
    pub category: Option<String>,
    pub archived: bool,
    pub version: i64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewVehicleModel {
    pub brand: String,
    pub model: String,
    #[serde(default)]
    pub category: Option<String>,
}

/// A kind of service: oil change, tyres, and the distance after which it is
/// due again.
#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct ServiceType {
    pub id: String,
    pub code: String,
    pub name: String,
    pub interval_km: Option<i64>,
    pub archived: bool,
    pub version: i64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewServiceType {
    pub code: String,
    pub name: String,
    #[serde(default, deserialize_with = "xlarge_platform::wire::optional_whole")]
    pub interval_km: Option<i64>,
}

/// One contract of a vehicle: lease, traffic insurance, kasko, MTV or HGS.
#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct Contract {
    pub id: String,
    pub vehicle_id: String,
    pub plate: Option<String>,
    pub kind: String,
    pub provider: String,
    pub reference: Option<String>,
    pub start_day: String,
    pub end_day: String,
    pub amount: Decimal,
    pub note: Option<String>,
    pub ended: bool,
    pub version: i64,
}

/// A contract as a list shows it: its row and where it stands today.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ContractShown {
    #[serde(flatten)]
    pub row: Contract,
    /// `ended`, `overdue` past its end, `due` within thirty days, or `running`.
    pub standing: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewContract {
    /// The vehicle's id.
    pub id: String,
    /// The vehicle's version, sent by the form that stands on the vehicle.
    #[serde(default)]
    pub version: Option<i64>,
    pub kind: String,
    pub provider: String,
    #[serde(default)]
    pub reference: Option<String>,
    pub start_day: String,
    pub end_day: String,
    #[serde(default)]
    pub amount: Option<Decimal>,
    #[serde(default)]
    pub note: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ContractChange {
    pub id: String,
    pub version: i64,
    #[serde(default)]
    pub provider: Option<String>,
    #[serde(default)]
    pub reference: Option<String>,
    #[serde(default)]
    pub start_day: Option<String>,
    #[serde(default)]
    pub end_day: Option<String>,
    #[serde(default)]
    pub amount: Option<Decimal>,
    #[serde(default)]
    pub note: Option<String>,
}

/// What one vehicle has cost: its logbook and its contracts.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VehicleCost {
    pub id: String,
    pub plate: String,
    pub make: String,
    pub model: String,
    pub fuel: Decimal,
    pub maintenance: Decimal,
    pub inspections: Decimal,
    pub contracts: Decimal,
    pub total: Decimal,
}

#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct VehicleRow {
    pub id: String,
    pub plate: String,
    pub make: String,
    pub model: String,
    pub year: i64,
    pub state: String,
    pub driver: Option<String>,
    pub asset: Option<String>,
    pub manager: Option<String>,
    pub odometer: i64,
    /// How many kilograms it can carry. None until somebody says.
    pub capacity_kg: Option<Decimal>,
    /// How many cubic metres it can carry.
    pub capacity_m3: Option<Decimal>,
    pub next_inspection: Option<String>,
    pub note: Option<String>,
    /// The chassis number. None until somebody types one.
    pub chassis: Option<String>,
    /// Diesel, gasoline, a hybrid, CNG, LPG, hydrogen or electric.
    pub fuel: Option<String>,
    /// Manual or automatic.
    pub transmission: Option<String>,
    pub seats: Option<i64>,
    pub doors: Option<i64>,
    pub colour: Option<String>,
    /// Where the vehicle is kept.
    pub location: Option<String>,
    pub trailer_hitch: bool,
    pub registered_on: Option<String>,
    /// The next driver, a staff card by id.
    pub next_driver: Option<String>,
    pub created_at: DateTime<Utc>,
    pub version: i64,
}

/// A vehicle as a list shows it: its row, who drives it, and whether its
/// inspection is due within the week or past.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Listed {
    #[serde(flatten)]
    pub row: VehicleRow,
    pub driver_name: Option<String>,
    pub next_driver_name: Option<String>,
    pub asset_code: Option<String>,
    /// `due` within a week, `overdue` past, or the vehicle's state.
    pub standing: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct Driving {
    pub id: String,
    pub employee: String,
    pub from_day: String,
    pub until_day: Option<String>,
    pub by: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DrivingShown {
    #[serde(flatten)]
    pub row: Driving,
    pub employee_name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct LogRow {
    pub id: String,
    pub day: String,
    pub kind: String,
    pub odometer: i64,
    pub litres: Option<Decimal>,
    pub amount: Option<Decimal>,
    pub note: Option<String>,
    pub next_due: Option<String>,
    /// The kind of service this entry was, where the workspace names one.
    pub service_type_code: Option<String>,
    pub service_type_name: Option<String>,
    pub by: String,
    pub created_at: DateTime<Utc>,
}

/// One vehicle open: its row, its logbook newest first, who drove it, and
/// what may be done with it now.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Vehicle {
    #[serde(flatten)]
    pub listed: Listed,
    /// Not `rows`: an answer with rows is read as a list.
    #[serde(rename = "items")]
    pub logs: Vec<LogRow>,
    pub drivers: Vec<DrivingShown>,
    pub litres: Decimal,
    pub spent: Decimal,
    pub active: bool,
    pub in_service: bool,
    pub live: bool,
    pub driven: bool,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewVehicle {
    pub plate: String,
    pub make: String,
    pub model: String,
    #[serde(deserialize_with = "xlarge_platform::wire::whole")]
    pub year: i64,
    /// The odometer when it was registered.
    #[serde(default, deserialize_with = "xlarge_platform::wire::optional_whole")]
    pub odometer: Option<i64>,
    /// The fixed asset it is, by its code, where the workspace keeps assets.
    #[serde(default)]
    pub asset: Option<String>,
    #[serde(default)]
    pub note: Option<String>,
    /// How many kilograms it can carry.
    #[serde(default)]
    pub capacity_kg: Option<Decimal>,
    /// How many cubic metres it can carry.
    #[serde(default)]
    pub capacity_m3: Option<Decimal>,
    /// The chassis number. Absent or blank stores none.
    #[serde(default)]
    pub chassis: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct VehicleChange {
    pub id: String,
    #[serde(default)]
    pub version: Option<i64>,
    #[serde(default)]
    pub make: Option<String>,
    #[serde(default)]
    pub model: Option<String>,
    #[serde(default, deserialize_with = "xlarge_platform::wire::optional_whole")]
    pub year: Option<i64>,
    #[serde(default)]
    pub asset: Option<String>,
    /// Whose bell its inspection rings, by the address they sign in with.
    #[serde(default)]
    pub manager: Option<String>,
    #[serde(default)]
    pub note: Option<String>,
    /// A capacity named, or null to clear it. Absent keeps what is stored.
    #[serde(default, deserialize_with = "xlarge_platform::wire::mentioned_decimal")]
    pub capacity_kg: Option<Option<Decimal>>,
    #[serde(default, deserialize_with = "xlarge_platform::wire::mentioned_decimal")]
    pub capacity_m3: Option<Option<Decimal>>,
    /// A chassis named, or blank to clear it. Absent keeps what is stored.
    #[serde(default)]
    pub chassis: Option<String>,
    /// A fuel named, or blank to clear it. Absent keeps what is stored.
    #[serde(default)]
    pub fuel: Option<String>,
    #[serde(default)]
    pub transmission: Option<String>,
    #[serde(default, deserialize_with = "xlarge_platform::wire::optional_whole")]
    pub seats: Option<i64>,
    #[serde(default, deserialize_with = "xlarge_platform::wire::optional_whole")]
    pub doors: Option<i64>,
    #[serde(default)]
    pub colour: Option<String>,
    #[serde(default)]
    pub location: Option<String>,
    #[serde(default)]
    pub trailer_hitch: Option<bool>,
    #[serde(default)]
    pub registered_on: Option<String>,
    /// A staff card, or blank to clear it. Absent keeps what is stored.
    #[serde(default)]
    pub next_driver: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VehicleFilter {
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
pub struct At {
    pub id: String,
    pub version: i64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct OnDay {
    pub id: String,
    pub version: i64,
    #[serde(default)]
    pub day: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Assigning {
    pub id: String,
    pub version: i64,
    /// The staff card who drives it from now.
    pub employee: String,
    #[serde(default)]
    pub day: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewLog {
    /// The vehicle.
    pub id: String,
    /// The vehicle's version, as the caller read it. A second write from that
    /// same reading is refused, so one click cannot land twice.
    pub version: i64,
    pub kind: String,
    #[serde(default)]
    pub day: Option<String>,
    #[serde(deserialize_with = "xlarge_platform::wire::whole")]
    pub odometer: i64,
    #[serde(default)]
    pub litres: Option<Decimal>,
    #[serde(default)]
    pub amount: Option<Decimal>,
    #[serde(default)]
    pub note: Option<String>,
    /// An inspection: the day the next one is due.
    #[serde(default)]
    pub next_due: Option<String>,
    /// The kind of service, by its code where the workspace names one.
    #[serde(default)]
    pub service_type: Option<String>,
    /// The same, as the form sends it.
    #[serde(default)]
    pub service_type_code: Option<String>,
}

/// A person who signs in, as a picker shows them.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Pickable {
    pub email: String,
    pub name: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ById {
    pub id: String,
}
