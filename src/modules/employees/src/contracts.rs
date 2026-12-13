//! Workplaces, leaving reasons, and the contract history (spec 178, C38).
//!
//! The wage is not on the card. It is whole kuruş on the contract that covers
//! a day. Payroll reads that row; this module is the only one that writes it.

use serde::{Deserialize, Serialize};
use surrealdb::types::SurrealValue;
use xlarge_platform::context::Ctx;
use xlarge_platform::db::Handle;
use xlarge_platform::error::{AppError, Result};
use xlarge_platform::ids;
use xlarge_platform::page::{self, Cursor, Listing, Page, SortKey, Source};
use xlarge_platform::registry::{ActionDef, ActionKind};
use xlarge_platform::wire::{self, tidy};

use crate::actions::{self, PERSONAL};
use crate::model::{At, Employee};

const PLACE_KINDS: &[&str] = &["office", "branch", "home"];
const CONTRACT_KINDS: &[&str] = &["fixed", "open", "part"];

#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct Workplace {
    pub id: String,
    pub name: String,
    pub kind: String,
    pub archived: bool,
    pub version: i64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewWorkplace {
    pub name: String,
    pub kind: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SetWorkplace {
    pub id: String,
    pub version: i64,
    #[serde(deserialize_with = "xlarge_platform::wire::mentioned")]
    pub workplace: Option<Option<String>>,
}

#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct Reason {
    pub id: String,
    pub name: String,
    pub archived: bool,
    pub version: i64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewReason {
    pub name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct Contract {
    pub id: String,
    pub employee: String,
    pub employee_name: Option<String>,
    pub starts_on: String,
    pub ends_on: Option<String>,
    pub kind: String,
    pub wage_kurus: i64,
    pub calendar: Option<String>,
    pub version: i64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewContract {
    pub employee: String,
    pub starts_on: String,
    #[serde(default)]
    pub ends_on: Option<String>,
    pub kind: String,
    #[serde(deserialize_with = "xlarge_platform::wire::whole")]
    pub wage_kurus: i64,
    #[serde(default)]
    pub calendar: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct EndContract {
    pub id: String,
    pub version: i64,
    pub ends_on: String,
}

#[derive(Debug, Deserialize, SurrealValue)]
struct Flag {
    archived: bool,
}

fn name_of(text: String) -> Result<String> {
    tidy(Some(text)).ok_or_else(|| AppError::new("employees.name_needed").on_field("name"))
}

/// A leaving reason the workspace still offers, or none.
pub async fn require_reason(handle: &Handle, id: Option<String>) -> Result<Option<String>> {
    let Some(id) = tidy(id) else {
        return Ok(None);
    };
    let mut response = handle
        .conn()
        .query("SELECT archived FROM type::record('leaving_reason', $id)")
        .bind(("id", id.clone()))
        .await
        .map_err(AppError::from)?;
    let row: Option<Flag> = response.take(0).map_err(AppError::from)?;
    match row {
        None => Err(AppError::new("employees.no_such_reason").on_field("leaving_reason")),
        Some(row) if row.archived => {
            Err(AppError::new("employees.reason_archived").on_field("leaving_reason"))
        }
        Some(_) => Ok(Some(id)),
    }
}

async fn require_workplace(handle: &Handle, id: Option<String>) -> Result<Option<String>> {
    let Some(id) = tidy(id) else {
        return Ok(None);
    };
    let mut response = handle
        .conn()
        .query("SELECT archived FROM type::record('workplace', $id)")
        .bind(("id", id.clone()))
        .await
        .map_err(AppError::from)?;
    let row: Option<Flag> = response.take(0).map_err(AppError::from)?;
    match row {
        None => Err(AppError::new("employees.no_such_workplace").on_field("workplace")),
        Some(row) if row.archived => {
            Err(AppError::new("employees.workplace_archived").on_field("workplace"))
        }
        Some(_) => Ok(Some(id)),
    }
}

const PLACE_FIELDS: &str = "record::id(id) AS id, name, kind, archived, version";
const REASON_FIELDS: &str = "record::id(id) AS id, name, archived, version";

/// The workplaces, by name. A picker types into this list, so a word narrows it.
pub async fn workplaces(handle: &Handle, page: &Page) -> Result<Listing<Workplace>> {
    let mut filter = Vec::new();
    if page.searched().is_some() {
        filter.push("fn::fold_key(name) CONTAINS fn::fold_key($query)");
    }
    page::read(
        handle,
        Source {
            table: "workplace",
            fields: PLACE_FIELDS,
            order_by: "name",
            sort_key: SortKey::Text,
            newest_first: false,
            filter: &filter,
        },
        page,
        page.query_binds(),
        |row: &Workplace| Cursor::at(row.name.clone(), row.id.clone()),
    )
    .await
}

pub async fn add_workplace(handle: &Handle, input: NewWorkplace) -> Result<Workplace> {
    let name = name_of(input.name)?;
    if !PLACE_KINDS.contains(&input.kind.as_str()) {
        return Err(AppError::new("employees.bad_place_kind").on_field("kind"));
    }
    let id = ids::new_id();
    handle
        .guarded("CREATE type::record('workplace', $id) SET name = $name, kind = $kind")
        .bind("id", &id)
        .bind("name", name)
        .bind("kind", input.kind)
        .run()
        .await
        .map_err(|err| {
            if err.code == "db.duplicate" {
                AppError::new("employees.place_name_taken").on_field("name")
            } else {
                err
            }
        })?;
    workplace(handle, &id).await
}

async fn workplace(handle: &Handle, id: &str) -> Result<Workplace> {
    let mut response = handle
        .conn()
        .query(
            "SELECT record::id(id) AS id, name, kind, archived, version
             FROM type::record('workplace', $id)",
        )
        .bind(("id", id.to_string()))
        .await
        .map_err(AppError::from)?;
    let row: Option<Workplace> = response.take(0).map_err(AppError::from)?;
    row.ok_or_else(|| AppError::not_found("employees.no_such_workplace").with("id", id))
}

pub async fn archive_workplace(handle: &Handle, at: At) -> Result<Workplace> {
    let wrote = actions::touched(
        handle
            .guarded(
                "UPDATE type::record('workplace', $id)
                     SET archived = true, version = version + 1
                     WHERE version = $version
                     RETURN VALUE record::id(id)",
            )
            .bind("id", &at.id)
            .bind("version", at.version),
    )
    .await?;
    if !wrote {
        return Err(actions::stale(&at.id));
    }
    workplace(handle, &at.id).await
}

pub async fn set_workplace(handle: &Handle, input: SetWorkplace) -> Result<Employee> {
    let Some(place) = input.workplace else {
        return Err(AppError::new("employees.say_which_workplace").on_field("workplace"));
    };
    let card = actions::get(handle, &input.id).await?;
    if card.archived {
        return Err(AppError::new("employees.already_left")
            .with("id", &input.id)
            .on_field("workplace"));
    }
    let place = require_workplace(handle, place).await?;
    let wrote = actions::touched(
        handle
            .guarded(
                "UPDATE type::record('employees', $id)
                     SET workplace = IF ($place ?? NONE) = NONE THEN NONE
                         ELSE type::record('workplace', $place) END,
                         version = version + 1
                     WHERE version = $version AND archived = false
                     RETURN VALUE record::id(id)",
            )
            .bind("id", &input.id)
            .bind("version", input.version)
            .bind("place", place),
    )
    .await?;
    if !wrote {
        return Err(actions::stale(&input.id));
    }
    actions::get(handle, &input.id).await
}

/// The leaving reasons, by name. A picker types into this list.
pub async fn leaving_reasons(handle: &Handle, page: &Page) -> Result<Listing<Reason>> {
    let mut filter = Vec::new();
    if page.searched().is_some() {
        filter.push("fn::fold_key(name) CONTAINS fn::fold_key($query)");
    }
    page::read(
        handle,
        Source {
            table: "leaving_reason",
            fields: REASON_FIELDS,
            order_by: "name",
            sort_key: SortKey::Text,
            newest_first: false,
            filter: &filter,
        },
        page,
        page.query_binds(),
        |row: &Reason| Cursor::at(row.name.clone(), row.id.clone()),
    )
    .await
}

/// One office and one reason, so a new workspace's card can name them.
/// A second seeder that loses the name is fine: the row is already there.
pub async fn seed(handle: &Handle) -> Result<()> {
    ensure_workplace(handle).await?;
    ensure_reason(handle).await
}

async fn ensure_workplace(handle: &Handle) -> Result<()> {
    let page = Page {
        limit: Some(1),
        ..Page::default()
    };
    if !workplaces(handle, &page).await?.rows.is_empty() {
        return Ok(());
    }
    let made = add_workplace(
        handle,
        NewWorkplace {
            name: "Head office".into(),
            kind: "office".into(),
        },
    )
    .await;
    if made.is_err() && workplaces(handle, &page).await?.rows.is_empty() {
        made?;
    }
    Ok(())
}

async fn ensure_reason(handle: &Handle) -> Result<()> {
    let page = Page {
        limit: Some(1),
        ..Page::default()
    };
    if !leaving_reasons(handle, &page).await?.rows.is_empty() {
        return Ok(());
    }
    let made = add_leaving_reason(
        handle,
        NewReason {
            name: "Resignation".into(),
        },
    )
    .await;
    if made.is_err() && leaving_reasons(handle, &page).await?.rows.is_empty() {
        made?;
    }
    Ok(())
}

pub async fn add_leaving_reason(handle: &Handle, input: NewReason) -> Result<Reason> {
    let name = name_of(input.name)?;
    let id = ids::new_id();
    handle
        .guarded("CREATE type::record('leaving_reason', $id) SET name = $name")
        .bind("id", &id)
        .bind("name", name)
        .run()
        .await
        .map_err(|err| {
            if err.code == "db.duplicate" {
                AppError::new("employees.reason_name_taken").on_field("name")
            } else {
                err
            }
        })?;
    reason(handle, &id).await
}

async fn reason(handle: &Handle, id: &str) -> Result<Reason> {
    let mut response = handle
        .conn()
        .query(
            "SELECT record::id(id) AS id, name, archived, version
             FROM type::record('leaving_reason', $id)",
        )
        .bind(("id", id.to_string()))
        .await
        .map_err(AppError::from)?;
    let row: Option<Reason> = response.take(0).map_err(AppError::from)?;
    row.ok_or_else(|| AppError::not_found("employees.no_such_reason").with("id", id))
}

const CONTRACT_FIELDS: &str = "record::id(id) AS id, record::id(employee) AS employee, \
     employee.name AS employee_name, starts_on, ends_on, kind, wage_kurus, calendar, version";

/// Where one contract sits in the list: the name, then the start day.
///
/// Length-prefixed, because a name can hold any character the start day uses
/// as a separator. The start day is `YYYY-MM-DD`, so the bytes after the name
/// are the day.
fn contract_place(name: &str, starts_on: &str) -> String {
    // Built by hand. A format template is a hole, and this string is a cursor,
    // not a table name: the scan cannot tell those apart.
    let mut place = name.len().to_string();
    place.push(':');
    place.push_str(name);
    place.push_str(starts_on);
    place
}

fn contract_place_of(sort: &str) -> Result<(&str, &str)> {
    let bad = || AppError::new("page.bad_cursor").on_field("cursor");
    let (len, rest) = sort.split_once(':').ok_or_else(bad)?;
    let len: usize = len.parse().map_err(|_| bad())?;
    let name = rest.get(..len).ok_or_else(bad)?;
    let starts = rest
        .get(len..)
        .filter(|day| !day.is_empty())
        .ok_or_else(bad)?;
    Ok((name, starts))
}

/// One page of the contract history, by the person's name, and within that
/// by the later start day.
///
/// The screen key stays `contracts`. A list answer is `{ rows, nextCursor }`;
/// the door lifts `rows` onto that key, so the table still draws a list.
///
/// `page::read` compares the same text it orders by. Measured here: `ORDER BY
/// employee_name` follows the name, and `WHERE employee_name` matches nothing,
/// while `WHERE employee.name` compares the name. The cursor therefore filters
/// on the path and the page orders on the alias.
pub async fn contracts(handle: &Handle, page: &Page) -> Result<Listing<Contract>> {
    let mut conditions = Vec::new();
    if page.searched().is_some() {
        conditions.push("(fn::fold_key(employee.name) CONTAINS fn::fold_key($query))".to_string());
    }
    let cursor = page.cursor.as_deref().map(Cursor::decode).transpose()?;
    let place = match &cursor {
        Some(at) if at.id.is_empty() => {
            return Err(AppError::new("page.bad_cursor").on_field("cursor"));
        }
        Some(at) => Some(contract_place_of(at.sort.as_deref().unwrap_or_default())?),
        None => None,
    };
    if place.is_some() {
        conditions.push(
            "(employee.name > $after_name \
              OR (employee.name = $after_name AND starts_on < $after_starts) \
              OR (employee.name = $after_name AND starts_on = $after_starts \
                  AND id > type::record('employment_contract', $after_id)))"
                .to_string(),
        );
    }
    let where_clause = if conditions.is_empty() {
        String::new()
    } else {
        format!("WHERE {}", conditions.join(" AND "))
    };
    let timeout = xlarge_platform::db::read_timeout_clause();
    let _held = handle.list_rows(page.probe()).await?;
    let mut query = handle.conn().query(format!(
        "SELECT {CONTRACT_FIELDS} FROM employment_contract {where_clause} \
         ORDER BY employee_name ASC, starts_on DESC, id ASC LIMIT $limit {timeout}"
    ));
    query = query.bind(("limit", page.probe()));
    if let (Some(at), Some((name, starts))) = (&cursor, place) {
        query = query
            .bind(("after_name", name.to_string()))
            .bind(("after_starts", starts.to_string()))
            .bind(("after_id", at.id.clone()));
    }
    for (name, value) in page.query_binds() {
        query = query.bind((name, value));
    }
    let mut response = query.await.map_err(AppError::from)?;
    let rows: Vec<Contract> = response.take(0).map_err(AppError::from)?;
    Ok(Listing::from_probe(rows, page, |row| {
        Cursor::at(
            contract_place(
                &row.employee_name.clone().unwrap_or_default(),
                &row.starts_on,
            ),
            row.id.clone(),
        )
    }))
}

pub async fn contract(handle: &Handle, id: &str) -> Result<Contract> {
    let mut response = handle
        .conn()
        .query(format!(
            "SELECT {CONTRACT_FIELDS} FROM type::record('employment_contract', $id)"
        ))
        .bind(("id", id.to_string()))
        .await
        .map_err(AppError::from)?;
    let row: Option<Contract> = response.take(0).map_err(AppError::from)?;
    row.ok_or_else(|| AppError::not_found("employees.no_such_contract").with("id", id))
}

/// A new engagement. The working calendar is checked only where the workspace
/// has attendance; otherwise the id is kept as the caller wrote it.
pub async fn add_contract(ctx: &Ctx, input: NewContract) -> Result<Contract> {
    let handle = ctx.handle();
    let card = actions::get(handle, &input.employee).await?;
    if card.archived {
        return Err(AppError::new("employees.not_employed").on_field("employee"));
    }
    if !CONTRACT_KINDS.contains(&input.kind.as_str()) {
        return Err(AppError::new("employees.bad_contract_kind").on_field("kind"));
    }
    if input.wage_kurus <= 0 {
        return Err(AppError::new("employees.bad_wage").on_field("wageKurus"));
    }
    let starts_on = actions::day(&input.starts_on, "startsOn")?;
    let ends_on = tidy(input.ends_on)
        .map(|text| actions::day(&text, "endsOn"))
        .transpose()?;
    if ends_on.as_ref().is_some_and(|end| end < &starts_on) {
        return Err(AppError::new("employees.contract_ends_first").on_field("endsOn"));
    }
    let calendar = tidy(input.calendar);
    if let Some(calendar) = &calendar
        && ctx.workspace_has("attendance")
    {
        let there = xlarge_module_attendance::published::calendar_exists(handle, calendar).await?;
        if !there {
            return Err(AppError::new("employees.no_such_calendar").on_field("calendar"));
        }
    }
    let id = ids::new_id();
    handle
        .guarded(
            "CREATE type::record('employment_contract', $id) SET
                 employee = type::record('employees', $employee),
                 starts_on = $starts_on, ends_on = $ends_on ?? NONE, kind = $kind,
                 wage_kurus = $wage, calendar = $calendar ?? NONE,
                 created_by = type::record('app_user', $me)",
        )
        .bind("id", &id)
        .bind("employee", &card.id)
        .bind("starts_on", starts_on)
        .bind("ends_on", ends_on)
        .bind("kind", input.kind)
        .bind("wage", input.wage_kurus)
        .bind("calendar", calendar)
        .bind("me", actions::author(ctx))
        .run()
        .await
        .map_err(|err| {
            if err.code == "db.duplicate" {
                AppError::new("employees.contract_overlaps").on_field("startsOn")
            } else {
                err
            }
        })?;
    contract(handle, &id).await
}

pub async fn end_contract(handle: &Handle, input: EndContract) -> Result<Contract> {
    let ends_on = actions::day(&input.ends_on, "endsOn")?;
    let wrote = actions::touched(
        handle
            .guarded(
                "UPDATE type::record('employment_contract', $id)
                     SET ends_on = $ends_on, version = version + 1
                     WHERE version = $version
                     RETURN VALUE record::id(id)",
            )
            .bind("id", &input.id)
            .bind("version", input.version)
            .bind("ends_on", ends_on),
    )
    .await?;
    if !wrote {
        return Err(match contract(handle, &input.id).await {
            Ok(_) => actions::stale(&input.id),
            Err(err) => err,
        });
    }
    contract(handle, &input.id).await
}

pub fn definitions() -> Vec<ActionDef> {
    vec![
        ActionDef {
            name: "employees.workplaces",
            permission: "employees.admin",
            kind: ActionKind::Read,
            confirm: false,
            script_safe: true,
            summary: "The workplaces a card may name: an office, a branch or a home",
            personal: PERSONAL,
            handler: |ctx, input| {
                Box::pin(async move {
                    let page: Page = wire::read(input)?;
                    actions::answer(workplaces(ctx.handle(), &page).await?)
                })
            },
        },
        ActionDef {
            name: "employees.add_workplace",
            permission: "employees.admin",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "Add a workplace",
            personal: PERSONAL,
            handler: |ctx, input| {
                Box::pin(async move {
                    let input: NewWorkplace = wire::read(input)?;
                    actions::answer(add_workplace(ctx.handle(), input).await?)
                })
            },
        },
        ActionDef {
            name: "employees.archive_workplace",
            permission: "employees.admin",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "Put a workplace away without removing it",
            personal: PERSONAL,
            handler: |ctx, input| {
                Box::pin(async move {
                    let at: At = wire::read(input)?;
                    ctx.remember(&workplace(ctx.handle(), &at.id).await?);
                    actions::answer(archive_workplace(ctx.handle(), at).await?)
                })
            },
        },
        ActionDef {
            name: "employees.set_workplace",
            permission: "employees.admin",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "Say where somebody works, or that they have no workplace",
            personal: PERSONAL,
            handler: |ctx, input| {
                Box::pin(async move {
                    let input: SetWorkplace = wire::read(input)?;
                    ctx.remember(&actions::get(ctx.handle(), &input.id).await?);
                    actions::answer(set_workplace(ctx.handle(), input).await?)
                })
            },
        },
        ActionDef {
            name: "employees.leaving_reasons",
            permission: "employees.admin",
            kind: ActionKind::Read,
            confirm: false,
            script_safe: true,
            summary: "The reasons the workspace records when somebody leaves",
            personal: PERSONAL,
            handler: |ctx, input| {
                Box::pin(async move {
                    let page: Page = wire::read(input)?;
                    actions::answer(leaving_reasons(ctx.handle(), &page).await?)
                })
            },
        },
        ActionDef {
            name: "employees.add_leaving_reason",
            permission: "employees.admin",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "Add a leaving reason",
            personal: PERSONAL,
            handler: |ctx, input| {
                Box::pin(async move {
                    let input: NewReason = wire::read(input)?;
                    actions::answer(add_leaving_reason(ctx.handle(), input).await?)
                })
            },
        },
        ActionDef {
            name: "employees.contracts",
            permission: "employees.admin",
            kind: ActionKind::Read,
            confirm: false,
            script_safe: false,
            summary: "Every employment contract, with its wage in whole kuruş",
            personal: PERSONAL,
            handler: |ctx, input| {
                Box::pin(async move {
                    let page: Page = wire::read(input)?;
                    actions::answer(contracts(ctx.handle(), &page).await?)
                })
            },
        },
        ActionDef {
            name: "employees.add_contract",
            permission: "employees.admin",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "Add an employment contract: the days, the kind, the wage in kuruş, the calendar",
            personal: PERSONAL,
            handler: |ctx, input| {
                Box::pin(async move {
                    let input: NewContract = wire::read(input)?;
                    actions::answer(add_contract(&ctx, input).await?)
                })
            },
        },
        ActionDef {
            name: "employees.end_contract",
            permission: "employees.admin",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "End an employment contract on a day",
            personal: PERSONAL,
            handler: |ctx, input| {
                Box::pin(async move {
                    let input: EndContract = wire::read(input)?;
                    ctx.remember(&contract(ctx.handle(), &input.id).await?);
                    actions::answer(end_contract(ctx.handle(), input).await?)
                })
            },
        },
    ]
}
