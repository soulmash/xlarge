//! A gauge study and the figures read from its readings (spec 109).
//!
//! The readings are what is kept. Repeatability, reproducibility, %GRR and
//! ndc are worked out when the study is read, and they are not written back.

use rust_decimal::Decimal;
use xlarge_platform::context::Ctx;
use xlarge_platform::db::Handle;
use xlarge_platform::error::{AppError, Result};
use xlarge_platform::ids;
use xlarge_platform::page::{Cursor, Listing, Page};
use xlarge_platform::series;

use crate::model::{
    AnovaLine, Filter, GaugeView, NewReading, NewStudy, ReadingRow, Study, StudyRow,
};
use crate::msa::{self, GaugeError, Observation};

const FIELDS: &str = "record::id(id) AS id, code, name, characteristic";

const READING: &str = "record::id(id) AS id, operator, part, trial, value";

/// A study someone could type by hand, and no larger. The AIAG example is 90.
const MAX_READINGS: usize = 2_000;

fn limited(text: &str, max: usize, field: &'static str) -> Result<String> {
    let text = text.trim();
    if text.is_empty() {
        return Err(AppError::new("field.required").on_field(field));
    }
    if text.chars().count() > max {
        return Err(AppError::new("stats.too_long").on_field(field));
    }
    Ok(text.to_string())
}

fn refused(error: GaugeError) -> AppError {
    match error {
        GaugeError::Unbalanced => AppError::new("stats.unbalanced").on_field("readings"),
        GaugeError::TooFew => AppError::new("stats.too_few").on_field("readings"),
        GaugeError::Repeat => AppError::new("stats.reading_repeat").on_field("readings"),
        GaugeError::NoVariation => AppError::new("stats.no_variation").on_field("readings"),
        GaugeError::NotComputable => AppError::new("stats.not_computable").on_field("readings"),
    }
}

fn observation(reading: &NewReading) -> Result<Observation> {
    if !(1..=100).contains(&reading.trial) {
        return Err(AppError::new("stats.bad_trial").on_field("trial"));
    }
    Ok(Observation {
        operator: limited(&reading.operator, 80, "operator")?,
        part: limited(&reading.part, 80, "part")?,
        trial: reading.trial,
        value: reading.value,
    })
}

fn view(gauge: msa::Gauge) -> GaugeView {
    GaugeView {
        repeatability: gauge.repeatability,
        reproducibility: gauge.reproducibility,
        percent_grr: gauge.percent_grr.to_string(),
        ndc: gauge.ndc,
        band: gauge.band.to_string(),
        pooled: gauge.pooled,
        anova: gauge
            .anova
            .into_iter()
            .map(|line| AnovaLine {
                source: line.source.to_string(),
                df: i64::from(line.df),
                ss: line.ss.to_string(),
            })
            .collect(),
    }
}

pub async fn row(handle: &Handle, id: &str) -> Result<StudyRow> {
    let mut found = handle
        .conn()
        .query(format!(
            "SELECT {FIELDS} FROM type::record('msa_study', $id)"
        ))
        .bind(("id", id.trim().to_string()))
        .await
        .map_err(AppError::from)?;
    let one: Option<StudyRow> = found.take(0).map_err(AppError::from)?;
    one.ok_or_else(|| AppError::not_found("stats.no_such_study").with("id", id))
}

async fn readings_of(handle: &Handle, study: &str) -> Result<Vec<ReadingRow>> {
    let mut found = handle
        .conn()
        .query(format!(
            "SELECT {READING} FROM msa_reading \
             WHERE study = type::record('msa_study', $study) \
             ORDER BY operator ASC, part ASC, trial ASC"
        ))
        .bind(("study", study.to_string()))
        .await
        .map_err(AppError::from)?;
    found.take(0).map_err(AppError::from)
}

pub async fn get(ctx: &Ctx, id: &str) -> Result<Study> {
    let row = row(ctx.handle(), id).await?;
    let readings = readings_of(ctx.handle(), &row.id).await?;
    let observations = readings
        .iter()
        .map(|reading| Observation {
            operator: reading.operator.clone(),
            part: reading.part.clone(),
            trial: reading.trial,
            value: reading.value,
        })
        .collect::<Vec<_>>();
    let gauge = msa::gauge(&observations).map_err(refused)?;
    Ok(Study {
        row,
        readings,
        gauge: view(gauge),
    })
}

pub async fn list(ctx: &Ctx, filter: Filter) -> Result<Listing<StudyRow>> {
    let page = Page {
        cursor: filter.cursor,
        limit: filter.limit.and_then(|limit| u32::try_from(limit).ok()),
        query: filter.query,
    };
    let mut conditions: Vec<&str> = Vec::new();
    let binds = page.query_binds();
    if page.searched().is_some() {
        conditions.push(
            "(fn::fold_key(code) CONTAINS fn::fold_key($query) \
              OR fn::fold_key(name) CONTAINS fn::fold_key($query) \
              OR fn::fold_key(characteristic) CONTAINS fn::fold_key($query))",
        );
    }
    xlarge_platform::page::read(
        ctx.handle(),
        xlarge_platform::page::Source {
            table: "msa_study",
            fields: FIELDS,
            order_by: "id",
            sort_key: xlarge_platform::page::SortKey::Id,
            newest_first: true,
            filter: &conditions,
        },
        &page,
        binds,
        |row: &StudyRow| Cursor::by_id(row.id.clone()),
    )
    .await
}

fn bad_line() -> AppError {
    AppError::new("stats.bad_line").on_field("grid")
}

/// One reading a line: operator, part, repeat, value.
fn readings_from_grid(grid: &str) -> Result<Vec<NewReading>> {
    let mut readings = Vec::new();
    for line in grid.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let bits: Vec<&str> = line.split(',').map(str::trim).collect();
        if bits.len() != 4 || bits.iter().any(|bit| bit.is_empty()) {
            return Err(bad_line());
        }
        let trial: i64 = bits[2].parse().map_err(|_| bad_line())?;
        let value: Decimal = bits[3].parse().map_err(|_| bad_line())?;
        readings.push(NewReading {
            operator: bits[0].to_string(),
            part: bits[1].to_string(),
            trial,
            value,
        });
    }
    Ok(readings)
}

pub async fn open(ctx: &Ctx, mut input: NewStudy) -> Result<Study> {
    let name = limited(&input.name, 200, "name")?;
    let characteristic = limited(&input.characteristic, 200, "characteristic")?;
    if input.readings.is_empty() {
        input.readings = readings_from_grid(input.grid.as_deref().unwrap_or(""))?;
    }
    if input.readings.len() > MAX_READINGS {
        return Err(AppError::new("stats.too_many").on_field("readings"));
    }
    let mut observations = Vec::with_capacity(input.readings.len());
    for reading in &input.readings {
        observations.push(observation(reading)?);
    }
    // Refused before the number is taken, so a study that cannot be read
    // never leaves a hole in the series.
    msa::gauge(&observations).map_err(refused)?;
    let id = ids::new_id();
    let period = series::period_now(ctx.handle(), "stats.msa", ctx.timezone()).await?;
    let take = series::taking("stats.msa", &period, "code")?;
    let mut body = format!(
        "{take}
         CREATE type::record('msa_study', $id) SET
             code = $code, name = $name, characteristic = $characteristic,
             opened_by = type::record('app_user', $me);"
    );
    for index in 0..observations.len() {
        body.push_str(&format!(
            "CREATE msa_reading SET study = type::record('msa_study', $id), \
             operator = $operator{index}, part = $part{index}, trial = $trial{index}, \
             value = type::decimal($value{index});"
        ));
    }
    let mut write = ctx.handle().guarded(body);
    write = write
        .bind("id", &id)
        .bind("name", &name)
        .bind("characteristic", &characteristic)
        .bind("me", ctx.actor());
    for (index, reading) in observations.iter().enumerate() {
        write = write.bind(format!("operator{index}"), reading.operator.clone());
        write = write.bind(format!("part{index}"), reading.part.clone());
        write = write.bind(format!("trial{index}"), reading.trial);
        write = write.bind(
            format!("value{index}"),
            reading.value.normalize().to_string(),
        );
    }
    write.run().await?;
    get(ctx, &id).await
}
