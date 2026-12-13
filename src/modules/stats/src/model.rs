//! A gauge study, as it crosses the wire (spec 109).
//!
//! The gauge block is computed when the study is read. It is not a column.

use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use surrealdb::types::SurrealValue;

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ById {
    pub id: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Filter {
    #[serde(default)]
    pub cursor: Option<String>,
    #[serde(default)]
    pub limit: Option<i64>,
    #[serde(default)]
    pub query: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewReading {
    pub operator: String,
    pub part: String,
    pub trial: i64,
    pub value: Decimal,
}

/// Opening a study. Every reading comes with it, and the study is kept as
/// those readings: a figure cannot be sent in.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewStudy {
    pub name: String,
    pub characteristic: String,
    /// The readings, when the caller already has them as rows.
    #[serde(default)]
    pub readings: Vec<NewReading>,
    /// The same readings, one to a line: operator, part, repeat, value.
    /// Used when `readings` is empty, which is how the screen sends them.
    #[serde(default)]
    pub grid: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct StudyRow {
    pub id: String,
    pub code: String,
    pub name: String,
    pub characteristic: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct ReadingRow {
    pub id: String,
    pub operator: String,
    pub part: String,
    pub trial: i64,
    pub value: Decimal,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AnovaLine {
    pub source: String,
    pub df: i64,
    pub ss: String,
}

/// Read from the readings on the way out. `repeatability` and
/// `reproducibility` are the 6σ study variations.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GaugeView {
    pub repeatability: Decimal,
    pub reproducibility: Decimal,
    pub percent_grr: String,
    pub ndc: Option<i64>,
    pub band: String,
    pub pooled: bool,
    pub anova: Vec<AnovaLine>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Study {
    #[serde(flatten)]
    pub row: StudyRow,
    pub readings: Vec<ReadingRow>,
    pub gauge: GaugeView,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewCapReading {
    pub value: Decimal,
    /// Absent means the readings are one subgroup.
    #[serde(default)]
    pub subgroup: Option<i64>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewCapability {
    pub name: String,
    pub characteristic: String,
    #[serde(default)]
    pub lsl: Option<Decimal>,
    #[serde(default)]
    pub usl: Option<Decimal>,
    /// The readings, when the caller already has them as rows.
    #[serde(default)]
    pub readings: Vec<NewCapReading>,
    /// The same readings, one value to a line, with an optional subgroup
    /// after a comma. Used when `readings` is empty.
    #[serde(default)]
    pub grid: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct CapabilityRow {
    pub id: String,
    pub code: String,
    pub name: String,
    pub characteristic: String,
    pub lsl: Option<Decimal>,
    pub usl: Option<Decimal>,
}

#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct CapReading {
    pub id: String,
    pub n: i64,
    pub subgroup: i64,
    pub value: Decimal,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HistogramBar {
    pub from: Decimal,
    pub to: Decimal,
    pub count: i64,
}

/// The indices and the histogram are read from the readings. A missing Cp
/// means the study has only one limit.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CapabilityStudy {
    #[serde(flatten)]
    pub row: CapabilityRow,
    pub readings: Vec<CapReading>,
    pub mean: Decimal,
    pub within: Decimal,
    pub overall: Decimal,
    pub cp: Option<String>,
    pub cpk: Option<String>,
    pub pp: Option<String>,
    pub ppk: Option<String>,
    pub histogram: Vec<HistogramBar>,
}

/// One run of a full factorial. `levels` lines up with `factors`, each −1 or +1.
/// An effect cannot be sent in.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewRun {
    pub response: Decimal,
    pub levels: Vec<i64>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewExperiment {
    pub name: String,
    /// The factor names, when the caller already has them as a list.
    #[serde(default)]
    pub factors: Vec<String>,
    /// The same names on one line, separated by commas. Used when `factors`
    /// is empty, which is how the screen sends them.
    #[serde(default)]
    pub factor_line: Option<String>,
    /// The runs, when the caller already has them as rows.
    #[serde(default)]
    pub runs: Vec<NewRun>,
    /// One run a line: the response, then one level (−1 or 1) per factor.
    /// Used when `runs` is empty.
    #[serde(default)]
    pub grid: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct ExperimentRow {
    pub id: String,
    pub code: String,
    pub name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct ExperimentFactor {
    pub id: String,
    pub name: String,
    pub position: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct RunRow {
    pub id: String,
    pub n: i64,
    pub run_order: i64,
    pub response: Decimal,
}

#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct LevelRow {
    pub run: String,
    pub factor: String,
    pub level: i64,
}

/// A run as it is read back. `order` is the order chosen when the experiment
/// was opened.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExperimentRun {
    pub id: String,
    pub n: i64,
    pub order: i64,
    pub response: Decimal,
    pub levels: Vec<i64>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EffectLine {
    pub name: String,
    pub estimate: String,
}

/// The mean and the effects are read from the runs.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Experiment {
    #[serde(flatten)]
    pub row: ExperimentRow,
    pub factors: Vec<ExperimentFactor>,
    pub runs: Vec<ExperimentRun>,
    pub mean: String,
    pub effects: Vec<EffectLine>,
}
