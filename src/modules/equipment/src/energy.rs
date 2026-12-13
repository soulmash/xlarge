//! Energy (spec 127): the meters that count electricity in kilowatt-hours,
//! or gas or water in cubic metres, read like any other meter (spec 034);
//! the consumption between two readings still counted, each month's total
//! and twelve months of them, worked out when they are read and never kept
//! (1065). A reading has no cost here, so a month has none.

use chrono::{Datelike, NaiveDate};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use surrealdb::types::SurrealValue;
use xlarge_platform::clock::LocalDay;
use xlarge_platform::company::{self, READ_AND};
use xlarge_platform::db::Handle;
use xlarge_platform::error::{AppError, Result};
use xlarge_platform::registry::{ActionDef, ActionKind};

/// The meters that count energy, and what they count it in.
pub const UNITS: &[&str] = &["kwh", "gas_m3", "water_m3"];

/// The most readings one view reads: a meter read every hour for two years.
/// One past this is read so the answer can say the rest were cut.
pub const MOST_READINGS: usize = 20_000;

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EnergyFilter {
    /// `kwh` (the default), `gas_m3` or `water_m3`.
    #[serde(default)]
    pub unit: Option<String>,
}

/// One month's consumption, for the chart: `2026-10` and how much.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Month {
    pub label: String,
    pub value: Decimal,
}

/// One meter: its last reading and what it used this month.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MeterLine {
    pub id: String,
    pub code: String,
    pub name: String,
    pub last: Option<Decimal>,
    pub this_month: Decimal,
}

/// The consumption between two readings of one meter.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Used {
    pub code: String,
    pub from: Decimal,
    pub to: Decimal,
    pub amount: Decimal,
    pub day: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Energy {
    pub unit: String,
    /// The meters of this unit. Not `rows`: an answer with rows is read as a
    /// list.
    #[serde(rename = "items")]
    pub meters: Vec<MeterLine>,
    /// Twelve months, the oldest first, the last this month.
    pub months: Vec<Month>,
    pub this_month: Decimal,
    /// The latest consumptions, newest first.
    pub used: Vec<Used>,
    /// Older readings were left out so the newest stayed inside the cap.
    pub cut: bool,
}

#[derive(Debug, Clone, Deserialize, SurrealValue)]
struct ReadingOf {
    equipment: String,
    code: String,
    name: String,
    value: Decimal,
    read_at: chrono::DateTime<chrono::Utc>,
}

fn month_of(day: NaiveDate) -> String {
    format!("{:04}-{:02}", day.year(), day.month())
}

/// The twelve months ending with the one `today` is in, the oldest first.
fn twelve_months(today: NaiveDate) -> Vec<String> {
    let mut months = Vec::with_capacity(12);
    let (mut year, mut month) = (today.year(), today.month());
    for _ in 0..12 {
        months.push(format!("{year:04}-{month:02}"));
        if month == 1 {
            year -= 1;
            month = 12;
        } else {
            month -= 1;
        }
    }
    months.reverse();
    months
}

/// The energy of one unit: each meter, each consumption between two of its
/// readings still counted, falling in the month of the later one where the
/// workspace is, and twelve months of totals. At most [`MOST_READINGS`].
pub async fn energy(
    handle: &Handle,
    timezone: &str,
    today: NaiveDate,
    filter: EnergyFilter,
) -> Result<Energy> {
    with_cap(handle, timezone, today, filter, MOST_READINGS).await
}

/// The same view as [`energy`], keeping at most `most` readings.
///
/// The newest are the ones kept, so a meter read today is still in the answer
/// after the cap fills with older ones. `cut` says an older reading was left
/// out. The screen asks [`energy`].
pub async fn with_cap(
    handle: &Handle,
    timezone: &str,
    today: NaiveDate,
    filter: EnergyFilter,
    most: usize,
) -> Result<Energy> {
    let unit = filter.unit.unwrap_or_else(|| "kwh".into());
    if !UNITS.contains(&unit.as_str()) {
        return Err(AppError::new("equipment.not_an_energy_unit").on_field("unit"));
    }
    // One past the cap: the extra row is only how the answer knows it was cut.
    let window = most.saturating_add(1);
    let (open, companies) = company::bound(handle);
    let mut found = handle
        .company_read()
        .conn()
        .query(format!(
            "SELECT record::id(equipment) AS equipment, equipment.code AS code,
                    equipment.name AS name, value, read_at
                 FROM equipment_reading
                 WHERE struck_at = NONE AND equipment.meter_unit = $unit
                   AND equipment.archived = false {}
                 ORDER BY read_at DESC, value DESC LIMIT $window",
            READ_AND
        ))
        .bind(("unit", unit.clone()))
        .bind(("window", window as i64))
        .bind(("xl_open", open))
        .bind(("xl_companies", companies))
        .await
        .map_err(AppError::from)?;
    let mut readings: Vec<ReadingOf> = found.take(0).map_err(AppError::from)?;
    let cut = readings.len() > most;
    if cut {
        readings.truncate(most);
    }
    // The newest were read first. Consumption is the later reading minus the
    // earlier one, so the walk goes forward in time.
    readings.reverse();
    let this = month_of(today);
    let months = twelve_months(today);
    let mut totals: Vec<Decimal> = vec![Decimal::ZERO; months.len()];
    let mut meters: Vec<MeterLine> = Vec::new();
    let mut used: Vec<Used> = Vec::new();
    let mut last_of: Vec<(String, Decimal)> = Vec::new();
    for reading in readings {
        let day = LocalDay::of(reading.read_at, timezone).date;
        let line = match meters
            .iter_mut()
            .position(|one| one.id == reading.equipment)
        {
            Some(at) => at,
            None => {
                meters.push(MeterLine {
                    id: reading.equipment.clone(),
                    code: reading.code.clone(),
                    name: reading.name.clone(),
                    last: None,
                    this_month: Decimal::ZERO,
                });
                meters.len() - 1
            }
        };
        if let Some((_, before)) = last_of.iter().find(|(id, _)| *id == reading.equipment) {
            let amount = reading.value - *before;
            let month = month_of(day);
            if let Some(at) = months.iter().position(|one| *one == month) {
                totals[at] += amount;
            }
            if month == this {
                meters[line].this_month += amount;
            }
            used.push(Used {
                code: reading.code.clone(),
                from: *before,
                to: reading.value,
                amount,
                day: day.format("%Y-%m-%d").to_string(),
            });
        }
        match last_of.iter_mut().find(|(id, _)| *id == reading.equipment) {
            Some(kept) => kept.1 = reading.value,
            None => last_of.push((reading.equipment.clone(), reading.value)),
        }
        meters[line].last = Some(reading.value);
    }
    used.reverse();
    used.truncate(50);
    let this_month = totals.last().copied().unwrap_or_default();
    Ok(Energy {
        unit,
        meters,
        months: months
            .into_iter()
            .zip(totals)
            .map(|(label, value)| Month { label, value })
            .collect(),
        this_month,
        used,
        cut,
    })
}

pub fn definitions() -> Vec<ActionDef> {
    vec![ActionDef {
        name: "equipment.energy",
        permission: "equipment.read",
        kind: ActionKind::Read,
        confirm: false,
        script_safe: true,
        summary: "Electricity, gas or water: each meter, what it used between readings and twelve months of totals",
        personal: &[],
        handler: |ctx, input| {
            Box::pin(async move {
                let filter: EnergyFilter = xlarge_platform::wire::read(input)?;
                let shown = energy(ctx.handle(), ctx.timezone(), ctx.today().date, filter).await?;
                serde_json::to_value(&shown).map_err(|_| AppError::internal("action.bad_output"))
            })
        },
    }]
}
