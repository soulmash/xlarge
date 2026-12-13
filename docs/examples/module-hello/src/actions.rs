//! What a caller may do with a greeting.

use xlarge_platform::db::Handle;
use xlarge_platform::error::{AppError, Result};
use xlarge_platform::ids;
use xlarge_platform::page::{Cursor, Listing, Page};
use xlarge_platform::registry::{ActionDef, ActionKind, SubjectDef};

use crate::model::{NewRecord, Record};

const FIELDS: &str = "record::id(id) AS id, words, archived, version";

pub async fn create(handle: &Handle, input: NewRecord) -> Result<Record> {
    let mut response = handle
        .conn()
        .query(format!(
            "CREATE type::record('greeting', $id) SET words = $words RETURN {FIELDS}"
        ))
        .bind(("id", ids::new_id()))
        .bind(("words", input.words.trim().to_string()))
        .await
        .map_err(AppError::from)?;
    let row: Option<Record> = response.take(0).map_err(AppError::from)?;
    row.ok_or_else(|| AppError::internal("hello.not_created"))
}

pub async fn list(handle: &Handle, page: Page, include_archived: bool) -> Result<Listing<Record>> {
    // Through the platform's pager rather than a query of this module's own.
    // Sorted by `words`, which is what a person reading the list expects —
    // and the cursor follows the sort key, not the id, so a page boundary in the
    // middle of a run of equal values neither repeats a row nor loses one.
    // A literal, so the tenant-boundary scan can see everything that reaches
    // the query. The pager joins what is here with the cursor's own condition.
    let filter: &[&str] = if include_archived {
        &[]
    } else {
        &["archived = false"]
    };
    xlarge_platform::page::read(
        handle,
        xlarge_platform::page::Source {
            table: "greeting",
            fields: FIELDS,
            order_by: "words",
            sort_key: xlarge_platform::page::SortKey::Text,
            newest_first: false,
            filter,
        },
        &page,
        vec![],
        |row: &Record| Cursor::at(row.words.clone(), row.id.clone()),
    )
    .await
}

/// The starting data this module brings when a workspace is allowed to use it.
///
/// Safe to run twice on its own, and asked only once in any case:
/// `seed::once` records in the workspace's own database that it happened.
pub async fn seed(handle: &Handle) -> Result<usize> {
    create(
        handle,
        NewRecord {
            words: "Hello".into(),
        },
    )
    .await?;
    Ok(1)
}

/// What each of this module's writes is about, for the chain (spec 008): the
/// kind of record, and the field its id is in. A record's history is the
/// chain's entries about it, so a write left out here is recorded but not
/// findable from its record.
pub const SUBJECTS: &[SubjectDef] = &[SubjectDef {
    action: "hello.create",
    kind: "greeting",
    id: "id",
}];

pub fn definitions() -> Vec<ActionDef> {
    vec![
        ActionDef {
            name: "hello.create",
            permission: "hello.write",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: true,
            summary: "Add a greeting",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let input: NewRecord =
                        serde_json::from_value(input).map_err(|err| AppError::bad_input(&err))?;
                    let record = create(ctx.handle(), input).await?;
                    serde_json::to_value(record)
                        .map_err(|_| AppError::internal("action.bad_output"))
                })
            },
        },
        ActionDef {
            name: "hello.list",
            permission: "hello.read",
            kind: ActionKind::Read,
            confirm: false,
            script_safe: true,
            summary: "A page of greetings",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let page: Page = xlarge_platform::wire::read(input)?;
                    let listing = list(ctx.handle(), page, false).await?;
                    serde_json::to_value(listing)
                        .map_err(|_| AppError::internal("action.bad_output"))
                })
            },
        },
        ActionDef {
            name: "hello.greet",
            permission: "hello.read",
            kind: ActionKind::Read,
            confirm: false,
            script_safe: true,
            summary: "Say the first greeting this workspace has",
            personal: &[],
            handler: |ctx, _| {
                Box::pin(async move {
                    let listing = list(ctx.handle(), Page::default(), false).await?;
                    let words = listing
                        .rows
                        .first()
                        .map(|row| row.words.clone())
                        .ok_or_else(|| AppError::not_found("hello.nothing_to_say"))?;
                    Ok(serde_json::json!({ "words": words }))
                })
            },
        },
    ]
}
