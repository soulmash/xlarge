//! The palette's search asks an index, not every row (spec 165).
//!
//! Each list the palette asks builds its search from a literal the module
//! exports, and this file asks the database how it plans that literal. A
//! `CONTAINS` over a folded field was a `TableScan`; a full-text index must
//! answer with `FullTextScan` instead, or a word that matches nothing reads
//! the whole table before it says so.
#![cfg(test)]

use xlarge_platform::db::{Db, Handle, TenantId};
use xlarge_platform::error::Result;
use xlarge_platform::page::{PALETTE_LIMIT, Page};

/// A workspace with the three tables the palette's measurement names. A
/// vertical's own lists are measured where the vertical is (spec 207 step
/// 2.4).
async fn ready() -> Result<Handle> {
    let db = Db::in_memory().await?;
    let handle = db.tenant(&TenantId::parse("acme")?).await?;
    xlarge_platform::identity::migrate(&handle).await?;
    xlarge_module_partners::migrate(&handle).await?;
    xlarge_module_products::migrate(&handle).await?;
    xlarge_module_invoice::migrate(&handle).await?;
    Ok(handle)
}

fn plan_text(plan: &[serde_json::Value]) -> String {
    plan.iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join(" ")
}

async fn plan(handle: &Handle, query: &str) -> Result<String> {
    let plan: Vec<serde_json::Value> = handle
        .conn()
        .query(query)
        .bind(("query", "partner"))
        .await?
        .take(0)?;
    Ok(plan_text(&plan))
}

/// Every searched field the palette asks is answered by an index. The word
/// is one that matches a row in one table and nothing in the others, which
/// is the case that used to read every row of each.
#[tokio::test]
async fn every_searched_list_answers_from_an_index_and_not_the_whole_table() -> Result<()> {
    let handle = ready().await?;
    let cases = [
        (
            "partners",
            format!(
                "SELECT name FROM partner WHERE {} ORDER BY id DESC LIMIT 4 EXPLAIN",
                xlarge_module_partners::actions::SEARCH_FILTER
            ),
        ),
        (
            "products",
            format!(
                "SELECT sku FROM product WHERE {} ORDER BY sku_key ASC LIMIT 4 EXPLAIN",
                xlarge_module_products::actions::SEARCH_FILTER
            ),
        ),
        (
            "invoices",
            format!(
                "SELECT number FROM invoice WHERE {} ORDER BY id DESC LIMIT 4 EXPLAIN",
                xlarge_module_invoice::invoices::SEARCH_FILTER
            ),
        ),
    ];
    for (what, query) in cases {
        let plan = plan(&handle, &query).await?;
        assert!(
            !plan.contains("TableScan"),
            "{what} reads every row: {plan}"
        );
        assert!(
            !plan.contains("unsupported predicate"),
            "{what} is filtered after the read: {plan}"
        );
        assert!(
            plan.contains("FullTextScan"),
            "{what} does not use its full-text index: {plan}"
        );
    }
    Ok(())
}

/// The receivables are a palette list too (spec 165). Their search asks the
/// issued state first, so a workspace full of drafts does not read its entire
/// invoice table to find that none of them is owed.
#[tokio::test]
async fn a_receivables_search_reads_its_state_index_and_not_the_whole_table() -> Result<()> {
    let handle = ready().await?;
    let query = format!(
        "SELECT number FROM invoice WITH INDEX invoice_state \
         WHERE {} ORDER BY id DESC LIMIT 4 EXPLAIN",
        xlarge_module_invoice::collections::RECEIVABLES_SEARCH
    );
    let plan = plan(&handle, &query).await?;
    assert!(
        !plan.contains("TableScan"),
        "receivables reads every row: {plan}"
    );
    assert!(
        !plan.contains("unsupported predicate"),
        "receivables is filtered after the read: {plan}"
    );
    assert!(
        plan.contains("invoice_state"),
        "receivables does not use its state index: {plan}"
    );
    Ok(())
}

/// The palette's three rows need no next page, but a list's own search box
/// does: a person who narrowed a list and asks for more gets the rest, in the
/// order the list showed them (spec 008). Answering every search in the
/// index's own order left the list unable to say where its next page began.
#[tokio::test]
async fn a_list_search_keeps_its_next_page_while_the_palette_does_not() -> Result<()> {
    let handle = ready().await?;
    let found = "Paged walk";
    for n in 0..55 {
        let input: xlarge_module_partners::model::NewPartner =
            serde_json::from_value(serde_json::json!({ "name": format!("{found} {n}") }))
                .expect("a partner");
        xlarge_module_partners::actions::create(&handle, input).await?;
    }

    let first = xlarge_module_partners::actions::list(
        &handle,
        Page {
            cursor: None,
            limit: Some(50),
            query: Some(found.to_string()),
        },
        false,
    )
    .await?;
    assert_eq!(first.rows.len(), 50);
    let next = first
        .next_cursor
        .clone()
        .expect("a list search has a next page");

    let rest = xlarge_module_partners::actions::list(
        &handle,
        Page {
            cursor: Some(next),
            limit: Some(50),
            query: Some(found.to_string()),
        },
        false,
    )
    .await?;
    assert_eq!(rest.rows.len(), 5);
    assert!(rest.next_cursor.is_none(), "the last page has no cursor");

    let palette = xlarge_module_partners::actions::list(
        &handle,
        Page {
            cursor: None,
            limit: Some(PALETTE_LIMIT),
            query: Some(found.to_string()),
        },
        false,
    )
    .await?;
    assert_eq!(palette.rows.len(), PALETTE_LIMIT as usize);
    assert!(
        palette.next_cursor.is_none(),
        "the palette asks for three rows and no next page"
    );
    Ok(())
}
