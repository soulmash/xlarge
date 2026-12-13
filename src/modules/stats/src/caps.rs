//! A capability study and the indices read from its readings (spec 109).
//!
//! The readings and the limits are what is kept. Cp, Cpk, Pp, Ppk and the
//! histogram are worked out when the study is read.

use rust_decimal::Decimal;
use xlarge_platform::context::Ctx;
use xlarge_platform::db::Handle;
use xlarge_platform::error::{AppError, Result};
use xlarge_platform::ids;
use xlarge_platform::page::{Cursor, Listing, Page};
use xlarge_platform::series;

use crate::capability::{self, CapabilityError, Reading};
use crate::model::{
    CapReading, CapabilityRow, CapabilityStudy, Filter, HistogramBar, NewCapReading, NewCapability,
};

const FIELDS: &str = "record::id(id) AS id, code, name, characteristic, lsl, usl";

const READING: &str = "record::id(id) AS id, n, subgroup, value";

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

fn refused(error: CapabilityError) -> AppError {
    match error {
        CapabilityError::TooFew => AppError::new("stats.capability_too_few").on_field("readings"),
        CapabilityError::NoVariation => AppError::new("stats.no_variation").on_field("readings"),
        CapabilityError::NotComputable => {
            AppError::new("stats.not_computable").on_field("readings")
        }
    }
}

pub async fn row(handle: &Handle, id: &str) -> Result<CapabilityRow> {
    let mut found = handle
        .conn()
        .query(format!(
            "SELECT {FIELDS} FROM type::record('capability_study', $id)"
        ))
        .bind(("id", id.trim().to_string()))
        .await
        .map_err(AppError::from)?;
    let one: Option<CapabilityRow> = found.take(0).map_err(AppError::from)?;
    one.ok_or_else(|| AppError::not_found("stats.no_such_capability").with("id", id))
}

async fn readings_of(handle: &Handle, study: &str) -> Result<Vec<CapReading>> {
    let mut found = handle
        .conn()
        .query(format!(
            "SELECT {READING} FROM capability_reading \
             WHERE study = type::record('capability_study', $study) ORDER BY n ASC"
        ))
        .bind(("study", study.to_string()))
        .await
        .map_err(AppError::from)?;
    found.take(0).map_err(AppError::from)
}

fn viewed(row: CapabilityRow, readings: Vec<CapReading>) -> Result<CapabilityStudy> {
    let points = readings
        .iter()
        .map(|reading| Reading {
            subgroup: reading.subgroup,
            value: reading.value,
        })
        .collect::<Vec<_>>();
    let figured = capability::capability(&points, row.lsl, row.usl).map_err(refused)?;
    Ok(CapabilityStudy {
        row,
        readings,
        mean: figured.mean,
        within: figured.within,
        overall: figured.overall,
        cp: figured.cp.map(|value| value.to_string()),
        cpk: figured.cpk.map(|value| value.to_string()),
        pp: figured.pp.map(|value| value.to_string()),
        ppk: figured.ppk.map(|value| value.to_string()),
        histogram: figured
            .histogram
            .into_iter()
            .map(|bar| HistogramBar {
                from: bar.from,
                to: bar.to,
                count: bar.count,
            })
            .collect(),
    })
}

pub async fn get(ctx: &Ctx, id: &str) -> Result<CapabilityStudy> {
    let row = row(ctx.handle(), id).await?;
    let readings = readings_of(ctx.handle(), &row.id).await?;
    viewed(row, readings)
}

pub async fn list(ctx: &Ctx, filter: Filter) -> Result<Listing<CapabilityRow>> {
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
            table: "capability_study",
            fields: FIELDS,
            order_by: "id",
            sort_key: xlarge_platform::page::SortKey::Id,
            newest_first: true,
            filter: &conditions,
        },
        &page,
        binds,
        |row: &CapabilityRow| Cursor::by_id(row.id.clone()),
    )
    .await
}

fn bad_line() -> AppError {
    AppError::new("stats.bad_line").on_field("grid")
}

/// One value a line, with an optional subgroup after a comma.
fn readings_from_grid(grid: &str) -> Result<Vec<NewCapReading>> {
    let mut readings = Vec::new();
    for line in grid.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let bits: Vec<&str> = line.split(',').map(str::trim).collect();
        if bits.is_empty() || bits.len() > 2 || bits.iter().any(|bit| bit.is_empty()) {
            return Err(bad_line());
        }
        let value: Decimal = bits[0].parse().map_err(|_| bad_line())?;
        let subgroup = if bits.len() == 2 {
            Some(bits[1].parse::<i64>().map_err(|_| bad_line())?)
        } else {
            None
        };
        readings.push(NewCapReading { value, subgroup });
    }
    Ok(readings)
}

pub async fn open(ctx: &Ctx, mut input: NewCapability) -> Result<CapabilityStudy> {
    let name = limited(&input.name, 200, "name")?;
    let characteristic = limited(&input.characteristic, 200, "characteristic")?;
    if input.readings.is_empty() {
        input.readings = readings_from_grid(input.grid.as_deref().unwrap_or(""))?;
    }
    if input.lsl.is_none() && input.usl.is_none() {
        return Err(AppError::new("stats.need_limit").on_field("usl"));
    }
    if let (Some(low), Some(high)) = (input.lsl, input.usl)
        && low >= high
    {
        return Err(AppError::new("stats.limits_crossed").on_field("lsl"));
    }
    if input.readings.len() > MAX_READINGS {
        return Err(AppError::new("stats.too_many").on_field("readings"));
    }
    if input.readings.len() < 2 {
        return Err(AppError::new("stats.capability_too_few").on_field("readings"));
    }
    let points = input
        .readings
        .iter()
        .map(|reading| Reading {
            subgroup: reading.subgroup.unwrap_or(1),
            value: reading.value,
        })
        .collect::<Vec<_>>();
    capability::capability(&points, input.lsl, input.usl).map_err(refused)?;
    let id = ids::new_id();
    let period = series::period_now(ctx.handle(), "stats.capability", ctx.timezone()).await?;
    let take = series::taking("stats.capability", &period, "code")?;
    let mut body = format!(
        "{take}
         CREATE type::record('capability_study', $id) SET
             code = $code, name = $name, characteristic = $characteristic,
             lsl = IF $lsl = NONE THEN NONE ELSE type::decimal($lsl) END,
             usl = IF $usl = NONE THEN NONE ELSE type::decimal($usl) END,
             opened_by = type::record('app_user', $me);"
    );
    for index in 0..points.len() {
        body.push_str(&format!(
            "CREATE capability_reading SET study = type::record('capability_study', $id), \
             n = $n{index}, subgroup = $subgroup{index}, value = type::decimal($value{index});"
        ));
    }
    let mut write = ctx.handle().guarded(body);
    write = write
        .bind("id", &id)
        .bind("name", &name)
        .bind("characteristic", &characteristic)
        .bind("lsl", input.lsl.map(|value| value.normalize().to_string()))
        .bind("usl", input.usl.map(|value| value.normalize().to_string()))
        .bind("me", ctx.actor());
    for (index, reading) in points.iter().enumerate() {
        write = write.bind(format!("n{index}"), index as i64);
        write = write.bind(format!("subgroup{index}"), reading.subgroup);
        write = write.bind(
            format!("value{index}"),
            reading.value.normalize().to_string(),
        );
    }
    write.run().await?;
    get(ctx, &id).await
}
