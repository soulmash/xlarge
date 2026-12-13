//! An experiment and the effects read from its runs (spec 109).
//!
//! The factors, the levels and the responses are what is kept. The run order
//! is chosen once, from the new id, and kept with the run. The mean and the
//! effects are worked out when the experiment is read.

use std::collections::BTreeMap;

use xlarge_platform::context::Ctx;
use xlarge_platform::db::Handle;
use xlarge_platform::error::{AppError, Result};
use xlarge_platform::ids;
use xlarge_platform::page::{Cursor, Listing, Page};
use xlarge_platform::series;

use crate::factorial::{self, ExperimentError, Run};
use crate::model::{
    EffectLine, Experiment, ExperimentFactor, ExperimentRow, ExperimentRun, Filter, LevelRow,
    NewExperiment, NewRun, RunRow,
};

const FIELDS: &str = "record::id(id) AS id, code, name";

const FACTOR: &str = "record::id(id) AS id, name, position";

const RUN: &str = "record::id(id) AS id, n, run_order, response";

const LEVEL: &str = "record::id(run) AS run, record::id(factor) AS factor, level";

const MAX_RUNS: usize = 2_000;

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

fn refused(error: ExperimentError) -> AppError {
    match error {
        ExperimentError::TooFew => AppError::new("stats.experiment_too_few").on_field("factors"),
        ExperimentError::TooManyFactors => {
            AppError::new("stats.too_many_factors").on_field("factors")
        }
        ExperimentError::BadLevel => AppError::new("stats.experiment_level").on_field("levels"),
        ExperimentError::Unbalanced => {
            AppError::new("stats.experiment_unbalanced").on_field("runs")
        }
    }
}

/// A permutation of 1..=count. The seed is the new id, so a later read does
/// not shuffle again. An integer generator, so the order is not a float.
fn orders(count: usize, seed: u64) -> Vec<i64> {
    let mut place: Vec<usize> = (0..count).collect();
    if count > 1 {
        let mut state = seed | 1;
        for i in (1..count).rev() {
            state = state
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            let j = (state >> 33) as usize % (i + 1);
            place.swap(i, j);
        }
    }
    let mut order = vec![0_i64; count];
    for (at, input) in place.into_iter().enumerate() {
        order[input] = at as i64 + 1;
    }
    order
}

fn seed_of(id: &str) -> u64 {
    let mut seed: u64 = 0x9E37_79B9_7F4A_7C15;
    for byte in id.as_bytes() {
        seed ^= u64::from(*byte);
        seed = seed.wrapping_mul(0x100_0000_01B3);
    }
    seed
}

pub async fn row(handle: &Handle, id: &str) -> Result<ExperimentRow> {
    let mut found = handle
        .conn()
        .query(format!(
            "SELECT {FIELDS} FROM type::record('experiment', $id)"
        ))
        .bind(("id", id.trim().to_string()))
        .await
        .map_err(AppError::from)?;
    let one: Option<ExperimentRow> = found.take(0).map_err(AppError::from)?;
    one.ok_or_else(|| AppError::not_found("stats.no_such_experiment").with("id", id))
}

async fn parts(
    handle: &Handle,
    id: &str,
) -> Result<(Vec<ExperimentFactor>, Vec<RunRow>, Vec<LevelRow>)> {
    let mut found = handle
        .conn()
        .query(format!(
            "SELECT {FACTOR} FROM experiment_factor \
             WHERE experiment = type::record('experiment', $id) ORDER BY position ASC;
             SELECT {RUN} FROM experiment_run \
             WHERE experiment = type::record('experiment', $id) ORDER BY run_order ASC;
             SELECT {LEVEL} FROM experiment_level \
             WHERE experiment = type::record('experiment', $id);"
        ))
        .bind(("id", id.to_string()))
        .await
        .map_err(AppError::from)?;
    let factors: Vec<ExperimentFactor> = found.take(0).map_err(AppError::from)?;
    let runs: Vec<RunRow> = found.take(1).map_err(AppError::from)?;
    let levels: Vec<LevelRow> = found.take(2).map_err(AppError::from)?;
    Ok((factors, runs, levels))
}

fn viewed(
    row: ExperimentRow,
    factors: Vec<ExperimentFactor>,
    runs: Vec<RunRow>,
    levels: Vec<LevelRow>,
) -> Result<Experiment> {
    let position_of: BTreeMap<&str, i64> = factors
        .iter()
        .map(|factor| (factor.id.as_str(), factor.position))
        .collect();
    let mut grouped: BTreeMap<String, Vec<(i64, i64)>> = BTreeMap::new();
    for level in levels {
        let position = position_of.get(level.factor.as_str()).copied().unwrap_or(0);
        grouped
            .entry(level.run)
            .or_default()
            .push((position, level.level));
    }
    let mut shaped = Vec::with_capacity(runs.len());
    for run in &runs {
        let mut pairs = grouped.remove(&run.id).unwrap_or_default();
        pairs.sort_by_key(|(position, _)| *position);
        shaped.push(ExperimentRun {
            id: run.id.clone(),
            n: run.n,
            order: run.run_order,
            response: run.response,
            levels: pairs.into_iter().map(|(_, level)| level).collect(),
        });
    }
    let names: Vec<String> = factors.iter().map(|factor| factor.name.clone()).collect();
    let points = shaped
        .iter()
        .map(|run| Run {
            response: run.response,
            levels: run.levels.clone(),
        })
        .collect::<Vec<_>>();
    let figured = factorial::design(&names, &points).map_err(refused)?;
    Ok(Experiment {
        row,
        factors,
        runs: shaped,
        mean: figured.mean.to_string(),
        effects: figured
            .effects
            .into_iter()
            .map(|effect| EffectLine {
                name: effect.name,
                estimate: effect.estimate.to_string(),
            })
            .collect(),
    })
}

pub async fn get(ctx: &Ctx, id: &str) -> Result<Experiment> {
    let row = row(ctx.handle(), id).await?;
    let (factors, runs, levels) = parts(ctx.handle(), &row.id).await?;
    viewed(row, factors, runs, levels)
}

pub async fn list(ctx: &Ctx, filter: Filter) -> Result<Listing<ExperimentRow>> {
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
              OR fn::fold_key(name) CONTAINS fn::fold_key($query))",
        );
    }
    xlarge_platform::page::read(
        ctx.handle(),
        xlarge_platform::page::Source {
            table: "experiment",
            fields: FIELDS,
            order_by: "id",
            sort_key: xlarge_platform::page::SortKey::Id,
            newest_first: true,
            filter: &conditions,
        },
        &page,
        binds,
        |row: &ExperimentRow| Cursor::by_id(row.id.clone()),
    )
    .await
}

fn bad_line() -> AppError {
    AppError::new("stats.bad_line").on_field("grid")
}

/// One run a line: the response, then one level per factor.
fn runs_from_grid(grid: &str, factors: usize) -> Result<Vec<NewRun>> {
    let mut runs = Vec::new();
    for line in grid.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let bits: Vec<&str> = line.split(',').map(str::trim).collect();
        if bits.len() != factors + 1 || bits.iter().any(|bit| bit.is_empty()) {
            return Err(bad_line());
        }
        let response = bits[0].parse().map_err(|_| bad_line())?;
        let mut levels = Vec::with_capacity(factors);
        for bit in &bits[1..] {
            levels.push(bit.parse().map_err(|_| bad_line())?);
        }
        runs.push(NewRun { response, levels });
    }
    Ok(runs)
}

pub async fn open(ctx: &Ctx, input: NewExperiment) -> Result<Experiment> {
    let name = limited(&input.name, 200, "name")?;
    let supplied = if input.factors.is_empty() {
        input
            .factor_line
            .as_deref()
            .unwrap_or("")
            .split(',')
            .map(str::trim)
            .filter(|part| !part.is_empty())
            .map(str::to_string)
            .collect::<Vec<_>>()
    } else {
        input.factors.clone()
    };
    let mut names = Vec::with_capacity(supplied.len());
    for factor in &supplied {
        let factor = limited(factor, 40, "factors")?;
        if names.iter().any(|kept: &String| kept == &factor) {
            return Err(AppError::new("stats.experiment_level").on_field("factors"));
        }
        names.push(factor);
    }
    let runs = if input.runs.is_empty() {
        runs_from_grid(input.grid.as_deref().unwrap_or(""), names.len())?
    } else {
        input.runs.clone()
    };
    if runs.len() > MAX_RUNS {
        return Err(AppError::new("stats.too_many").on_field("runs"));
    }
    let points = runs
        .iter()
        .map(|run| Run {
            response: run.response,
            levels: run.levels.clone(),
        })
        .collect::<Vec<_>>();
    factorial::design(&names, &points).map_err(refused)?;
    let id = ids::new_id();
    let factor_ids: Vec<String> = (0..names.len()).map(|_| ids::new_id()).collect();
    let run_ids: Vec<String> = (0..points.len()).map(|_| ids::new_id()).collect();
    let order = orders(points.len(), seed_of(&id));
    let period = series::period_now(ctx.handle(), "stats.experiment", ctx.timezone()).await?;
    let take = series::taking("stats.experiment", &period, "code")?;
    let mut body = format!(
        "{take}
         CREATE type::record('experiment', $id) SET
             code = $code, name = $name, opened_by = type::record('app_user', $me);"
    );
    for index in 0..names.len() {
        body.push_str(&format!(
            "CREATE type::record('experiment_factor', $factor{index}) SET \
             experiment = type::record('experiment', $id), \
             name = $factor_name{index}, position = $position{index};"
        ));
    }
    for index in 0..points.len() {
        body.push_str(&format!(
            "CREATE type::record('experiment_run', $run{index}) SET \
             experiment = type::record('experiment', $id), \
             n = $n{index}, run_order = $order{index}, \
             response = type::decimal($response{index});"
        ));
        for factor in 0..names.len() {
            // One parameter per cell of the run-by-factor grid, numbered
            // flat, so its name is a word and one number.
            let cell = index * names.len() + factor;
            body.push_str(&format!(
                "CREATE experiment_level SET \
                 experiment = type::record('experiment', $id), \
                 run = type::record('experiment_run', $run{index}), \
                 factor = type::record('experiment_factor', $factor{factor}), \
                 level = $level{cell};"
            ));
        }
    }
    let mut write = ctx.handle().guarded(body);
    write = write
        .bind("id", &id)
        .bind("name", &name)
        .bind("me", ctx.actor());
    for (index, factor) in names.iter().enumerate() {
        write = write.bind(format!("factor{index}"), &factor_ids[index]);
        write = write.bind(format!("factor_name{index}"), factor);
        write = write.bind(format!("position{index}"), index as i64);
    }
    for (index, run) in points.iter().enumerate() {
        write = write.bind(format!("run{index}"), &run_ids[index]);
        write = write.bind(format!("n{index}"), index as i64);
        write = write.bind(format!("order{index}"), order[index]);
        write = write.bind(
            format!("response{index}"),
            run.response.normalize().to_string(),
        );
        for (factor, level) in run.levels.iter().enumerate() {
            let cell = index * names.len() + factor;
            write = write.bind(format!("level{cell}"), *level);
        }
    }
    write.run().await?;
    get(ctx, &id).await
}
