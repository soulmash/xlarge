//! The programs, their rules and their rewards.

use super::{PROGRAM_FIELDS, REWARD_FIELDS, RULE_FIELDS, bare, kind_ok, reward, stale};
use rust_decimal::Decimal;
use xlarge_platform::company::{self, READ_AND, READ_IN};
use xlarge_platform::db::Handle;
use xlarge_platform::error::{AppError, Result};
use xlarge_platform::ids;
use xlarge_platform::page::{Cursor, Listing, Page};

use crate::model::{Filter, NewProgram, NewReward, NewRule, Program, ProgramChange, Reward, Rule};

pub async fn programs(handle: &Handle, page: Page, filter: Filter) -> Result<Listing<Program>> {
    let mut conditions: Vec<&'static str> = Vec::new();
    if !filter.include_inactive {
        conditions.push("active = true");
    }
    if page.searched().is_some() {
        conditions.push(
            "(fn::fold_key(code) CONTAINS fn::fold_key($query) \
              OR fn::fold_key(name) CONTAINS fn::fold_key($query))",
        );
    }
    let mut binds = page.query_binds();
    company::extend_binds(handle, &mut binds);
    conditions.push(READ_IN);
    xlarge_platform::page::read(
        handle,
        xlarge_platform::page::Source {
            table: "loyalty_program",
            fields: PROGRAM_FIELDS,
            order_by: "name",
            sort_key: xlarge_platform::page::SortKey::Text,
            newest_first: false,
            filter: &conditions,
        },
        &page,
        binds,
        |row: &Program| Cursor::at(row.name.clone(), row.id.clone()),
    )
    .await
}

pub async fn program(handle: &Handle, id: &str) -> Result<Program> {
    let (open, companies) = company::bound(handle);
    let mut response = handle
        .company_read()
        .conn()
        .query(format!(
            "SELECT {PROGRAM_FIELDS} FROM type::record('loyalty_program', $id)
             WHERE {READ_IN}"
        ))
        .bind(("id", bare(id).to_string()))
        .bind(("xl_open", open))
        .bind(("xl_companies", companies))
        .await
        .map_err(AppError::from)?;
    let row: Option<Program> = response.take(0).map_err(AppError::from)?;
    row.ok_or_else(|| AppError::not_found("loyalty.no_such_program").on_field("program"))
}

pub async fn add_program(handle: &Handle, input: NewProgram) -> Result<Program> {
    let kind = input.kind.trim().to_lowercase();
    if !kind_ok(&kind) {
        return Err(AppError::new("loyalty.bad_kind").on_field("kind"));
    }
    let points = input.points_per_kurus.unwrap_or(Decimal::ZERO);
    let percent = input.percent.unwrap_or(Decimal::ZERO);
    if points < Decimal::ZERO {
        return Err(AppError::new("loyalty.bad_points").on_field("points_per_kurus"));
    }
    if !(Decimal::ZERO..=Decimal::ONE_HUNDRED).contains(&percent) {
        return Err(AppError::new("loyalty.bad_percent").on_field("percent"));
    }
    let id = ids::new_id();
    let company_id = company::write_company(handle, None)?;
    let (open, companies) = company::bound(handle);
    handle
        .guarded(format!(
            "IF array::len(SELECT VALUE id FROM loyalty_program
                 WHERE code = $code
                   AND company = type::record('company', $company)
                   {READ_AND}) > 0 {{
                 THROW '{{\"code\":\"loyalty.program_taken\",\"field\":\"code\"}}'
             }};
             CREATE type::record('loyalty_program', $id) SET
                 company = type::record('company', $company),
                 code = $code, name = $name, kind = $kind,
                 points_per_kurus = <decimal>$points, percent = <decimal>$percent,
                 buy_qty = $buy_qty, get_qty = $get_qty,
                 product = IF $product = '' THEN NONE
                     ELSE type::record('product', $product) END;",
        ))
        .bind("id", id.clone())
        .bind("company", company_id)
        .bind("xl_open", open)
        .bind("xl_companies", companies)
        .bind("code", input.code.trim().to_string())
        .bind("name", input.name.trim().to_string())
        .bind("kind", kind)
        .bind("points", points.to_string())
        .bind("percent", percent.to_string())
        .bind("buy_qty", input.buy_qty.unwrap_or(0))
        .bind("get_qty", input.get_qty.unwrap_or(0))
        .bind(
            "product",
            input
                .product
                .as_deref()
                .map(bare)
                .unwrap_or_default()
                .to_string(),
        )
        .run()
        .await?;
    program(handle, &id).await
}

pub async fn change_program(handle: &Handle, change: ProgramChange) -> Result<Program> {
    let (open, companies) = company::bound(handle);
    let mut response = handle
        .company_read()
        .conn()
        .query(format!(
            "UPDATE type::record('loyalty_program', $id) SET
                 name = IF $set_name THEN $name ELSE name END,
                 active = IF $set_active THEN $active ELSE active END,
                 version = version + 1
             WHERE version = $version AND {READ_IN} RETURN {PROGRAM_FIELDS}"
        ))
        .bind(("id", bare(&change.id).to_string()))
        .bind(("xl_open", open))
        .bind(("xl_companies", companies))
        .bind(("version", change.version))
        .bind(("set_name", change.name.is_some()))
        .bind(("name", change.name.unwrap_or_default().trim().to_string()))
        .bind(("set_active", change.active.is_some()))
        .bind(("active", change.active.unwrap_or(true)))
        .await
        .map_err(AppError::from)?;
    let rows: Vec<Program> = response.take(0).map_err(AppError::from)?;
    rows.into_iter().next().ok_or_else(|| stale(&change.id))
}

// ───────────────────────────── rules and rewards ─────────────────────────────

pub async fn rules(handle: &Handle, page: Page, filter: Filter) -> Result<Listing<Rule>> {
    let mut conditions: Vec<&'static str> = Vec::new();
    let mut binds = page.query_binds();
    company::extend_binds(handle, &mut binds);
    if let Some(program) = filter.program.filter(|id| !id.trim().is_empty()) {
        conditions.push("program = type::record('loyalty_program', $program)");
        binds.push((
            "program",
            serde_json::Value::String(bare(&program).to_string()),
        ));
    }
    if !filter.include_inactive {
        conditions.push("active = true");
    }
    conditions.push(READ_IN);
    xlarge_platform::page::read(
        handle,
        xlarge_platform::page::Source {
            table: "loyalty_rule",
            fields: RULE_FIELDS,
            order_by: "name",
            sort_key: xlarge_platform::page::SortKey::Text,
            newest_first: false,
            filter: &conditions,
        },
        &page,
        binds,
        |row: &Rule| Cursor::at(row.name.clone(), row.id.clone()),
    )
    .await
}

pub async fn add_rule(handle: &Handle, input: NewRule) -> Result<Rule> {
    let kind = input.kind.trim().to_lowercase();
    if !["earn", "redeem", "min_spend"].contains(&kind.as_str()) {
        return Err(AppError::new("loyalty.bad_rule_kind").on_field("kind"));
    }
    let program = program(handle, &input.program).await?;
    let company_id = company::write_company(handle, Some(&program.company))?;
    let mut response = handle
        .company_read()
        .conn()
        .query(format!(
            "CREATE type::record('loyalty_rule', $id) SET
                 company = type::record('company', $company),
                 program = type::record('loyalty_program', $program),
                 name = $name, kind = $kind,
                 min_spend_kurus = $min, points = $points,
                 percent = IF $percent = NONE THEN NONE ELSE <decimal>$percent END
             RETURN {RULE_FIELDS}"
        ))
        .bind(("id", ids::new_id()))
        .bind(("company", company_id))
        .bind(("program", program.id))
        .bind(("name", input.name.trim().to_string()))
        .bind(("kind", kind))
        .bind(("min", input.min_spend_kurus.unwrap_or(0)))
        .bind(("points", input.points.unwrap_or(0)))
        .bind(("percent", input.percent.map(|p| p.to_string())))
        .await
        .map_err(AppError::from)?;
    let row: Option<Rule> = response.take(0).map_err(AppError::from)?;
    row.ok_or_else(|| AppError::internal("loyalty.not_created"))
}

pub async fn rewards(handle: &Handle, page: Page, filter: Filter) -> Result<Listing<Reward>> {
    let mut conditions: Vec<&'static str> = Vec::new();
    let mut binds = page.query_binds();
    company::extend_binds(handle, &mut binds);
    if let Some(program) = filter.program.filter(|id| !id.trim().is_empty()) {
        conditions.push("program = type::record('loyalty_program', $program)");
        binds.push((
            "program",
            serde_json::Value::String(bare(&program).to_string()),
        ));
    }
    if !filter.include_inactive {
        conditions.push("active = true");
    }
    if page.searched().is_some() {
        conditions.push("fn::fold_key(name) CONTAINS fn::fold_key($query)");
    }
    conditions.push(READ_IN);
    xlarge_platform::page::read(
        handle,
        xlarge_platform::page::Source {
            table: "loyalty_reward",
            fields: REWARD_FIELDS,
            order_by: "name",
            sort_key: xlarge_platform::page::SortKey::Text,
            newest_first: false,
            filter: &conditions,
        },
        &page,
        binds,
        |row: &Reward| Cursor::at(row.name.clone(), row.id.clone()),
    )
    .await
}

pub async fn add_reward(handle: &Handle, input: NewReward) -> Result<Reward> {
    let kind = input.kind.trim().to_lowercase();
    if !["discount", "free_item", "gift"].contains(&kind.as_str()) {
        return Err(AppError::new("loyalty.bad_reward_kind").on_field("kind"));
    }
    if input.points_cost < 0 {
        return Err(AppError::new("loyalty.bad_points").on_field("points_cost"));
    }
    let program = program(handle, &input.program).await?;
    let company_id = company::write_company(handle, Some(&program.company))?;
    let id = ids::new_id();
    handle
        .guarded(
            "CREATE type::record('loyalty_reward', $id) SET
                 company = type::record('company', $company),
                 program = type::record('loyalty_program', $program),
                 name = $name, kind = $kind, points_cost = $cost,
                 percent = IF $has_percent THEN <decimal>$percent ELSE NONE END,
                 amount_kurus = IF $has_amount THEN $amount ELSE NONE END,
                 product = IF $has_product THEN type::record('product', $product) ELSE NONE END;",
        )
        .bind("id", id.clone())
        .bind("company", company_id)
        .bind("program", program.id)
        .bind("name", input.name.trim().to_string())
        .bind("kind", kind)
        .bind("cost", input.points_cost)
        .bind("has_percent", input.percent.is_some())
        .bind(
            "percent",
            input
                .percent
                .map(|p| p.to_string())
                .unwrap_or_else(|| "0".to_string()),
        )
        .bind("has_amount", input.amount_kurus.is_some())
        .bind("amount", input.amount_kurus.unwrap_or(0))
        .bind("has_product", input.product.is_some())
        .bind(
            "product",
            input
                .product
                .as_deref()
                .map(bare)
                .unwrap_or_default()
                .to_string(),
        )
        .run()
        .await?;
    reward(handle, &id).await
}
