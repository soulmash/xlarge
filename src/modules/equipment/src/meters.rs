//! An instrument's meter (spec 034): what it counts, what it read, and a
//! reading struck out when it was wrong.
//!
//! The rules are the schema's (`equipment_reading_*`): a reading needs a
//! meter, is never lower than the last still counted, is stamped by the
//! server, and is struck out with who and why, never changed. Two readings of
//! one instrument at once meet on its key row, so the second, run again, sees
//! the first.

use xlarge_platform::company::{self, READ_IN};
use xlarge_platform::db::Handle;
use xlarge_platform::error::{AppError, Result};
use xlarge_platform::ids;
use xlarge_platform::page::{Cursor, Listing, Page, SortKey, Source};
use xlarge_platform::registry::{ActionDef, ActionKind};

use crate::model::{ById, NewReading, Reading, Striking};

const READING_FIELDS: &str = "record::id(id) AS id, value, read_at, \
     record::id(recorded_by) AS recorded_by, struck_at, struck_why, \
     struck_at = NONE AS counted, version";

/// A reading of an instrument's meter, by the person signed in, now.
pub async fn record(handle: &Handle, by: &str, input: NewReading) -> Result<Reading> {
    let equipment = crate::published::by_id(handle, &input.id)
        .await?
        .ok_or_else(|| AppError::not_found("equipment.no_such_equipment").on_field("equipment"))?;
    let company_id = company::write_company(handle, Some(&equipment.company))?;
    let id = ids::new_id();
    handle
        .guarded(
            "CREATE type::record('equipment_reading', $id) SET
                 company = type::record('company', $company),
                 equipment = type::record('equipment', $equipment),
                 value = type::decimal($value),
                 recorded_by = type::record('app_user', $by)",
        )
        .bind("id", &id)
        .bind("company", company_id)
        .bind("equipment", &input.id)
        .bind("value", input.value.to_string())
        .bind("by", by)
        .run()
        .await
        .map_err(|err| {
            if err.code == "db.invalid_value" && err.field.as_deref() == Some("equipment") {
                AppError::new("equipment.no_such_equipment").on_field("equipment")
            } else {
                err
            }
        })?;
    reading(handle, &id)
        .await
        .map_err(|_| AppError::internal("equipment.reading_not_created"))
}

pub async fn reading(handle: &Handle, id: &str) -> Result<Reading> {
    let (open, companies) = company::bound(handle);
    let mut response = handle
        .company_read()
        .conn()
        .query(format!(
            "SELECT {READING_FIELDS} FROM type::record('equipment_reading', $id) WHERE {}",
            READ_IN
        ))
        .bind(("id", id.to_string()))
        .bind(("xl_open", open))
        .bind(("xl_companies", companies))
        .await
        .map_err(AppError::from)?;
    let row: Option<Reading> = response.take(0).map_err(AppError::from)?;
    row.ok_or_else(|| AppError::not_found("equipment.reading_not_found").with("id", id))
}

/// The instrument's last reading still counted, struck out with why: the one
/// a wrong reading always is, since a too-high one blocks every honest one
/// after it. Answers it.
pub async fn strike_last(handle: &Handle, by: &str, striking: Striking) -> Result<Reading> {
    let equipment = crate::published::by_id(handle, &striking.id)
        .await?
        .ok_or_else(|| AppError::not_found("equipment.no_such_equipment").on_field("equipment"))?;
    company::write_company(handle, Some(&equipment.company))?;
    let why = xlarge_platform::wire::tidy(Some(striking.struck_why))
        .ok_or_else(|| AppError::new("equipment.reading_strike_needs_why").on_field("struckWhy"))?;
    let mut committed = handle
        .guarded(
            "LET $last = (SELECT VALUE id FROM equipment_reading
                          WHERE equipment = type::record('equipment', $equipment)
                                AND struck_at = NONE
                          ORDER BY value DESC, read_at DESC LIMIT 1)[0];
             IF $last = NONE {
                 THROW '{\"code\":\"equipment.no_reading\",\"field\":\"struckWhy\"}'
             };
             UPDATE type::record('equipment_reading', record::id($last)) SET
                 struck_at = time::now(), struck_by = type::record('app_user', $by),
                 struck_why = $why, version = version + 1;
             RETURN record::id($last);",
        )
        .bind("equipment", &striking.id)
        .bind("by", by)
        .bind("why", why)
        .run()
        .await?;
    let id: Option<String> = committed.answer()?;
    let id = id.ok_or_else(|| AppError::internal("equipment.reading_not_struck"))?;
    reading(handle, &id).await
}

/// One instrument's readings, newest first, struck ones included.
pub async fn list(handle: &Handle, equipment: &str, page: Page) -> Result<Listing<Reading>> {
    if crate::published::by_id(handle, equipment).await?.is_none() {
        return Ok(Listing {
            rows: Vec::new(),
            next_cursor: None,
        });
    }
    let mut binds = vec![(
        "equipment",
        serde_json::Value::String(equipment.to_string()),
    )];
    company::extend_binds(handle, &mut binds);
    xlarge_platform::page::read(
        handle,
        Source {
            table: "equipment_reading",
            fields: READING_FIELDS,
            order_by: "read_at",
            sort_key: SortKey::Time,
            newest_first: true,
            filter: &["equipment = type::record('equipment', $equipment)", READ_IN],
        },
        &page,
        binds,
        |row: &Reading| Cursor::at(row.read_at.to_rfc3339(), row.id.clone()),
    )
    .await
}

fn answer<T: serde::Serialize>(value: T) -> Result<serde_json::Value> {
    serde_json::to_value(value).map_err(|_| AppError::internal("action.bad_output"))
}

pub fn definitions() -> Vec<ActionDef> {
    vec![
        ActionDef {
            name: "equipment.readings",
            permission: "equipment.read",
            kind: ActionKind::Read,
            confirm: false,
            script_safe: true,
            summary: "One instrument's meter readings, newest first, struck ones included",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let page: Page = xlarge_platform::wire::read(input.clone())?;
                    let of: ById = xlarge_platform::wire::read(input)?;
                    answer(list(ctx.handle(), &of.id, page).await?)
                })
            },
        },
        ActionDef {
            name: "equipment.record_reading",
            permission: "equipment.write",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: true,
            summary: "Record what an instrument's meter shows now",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let input: NewReading = xlarge_platform::wire::read(input)?;
                    answer(record(ctx.handle(), &ctx.principal().user, input).await?)
                })
            },
        },
        ActionDef {
            name: "equipment.strike_reading",
            permission: "equipment.write",
            kind: ActionKind::Write,
            // It changes what every later reading is compared with.
            confirm: true,
            script_safe: false,
            summary: "Strike out an instrument's last meter reading as wrong, saying why",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let striking: Striking = xlarge_platform::wire::read(input)?;
                    answer(strike_last(ctx.handle(), &ctx.principal().user, striking).await?)
                })
            },
        },
    ]
}
