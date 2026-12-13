//! A list pages by the key it sorts on, and loses nobody.
//!
//! The cursor used to be an id and only an id, whatever the list was sorted by.
//! That is right for a list sorted by id and wrong for every other list, and it
//! is wrong in the way nobody notices: ask for "the rows after id X" in name
//! order and you get a different set from "the rows after name Y" — so a row
//! comes back twice and a row never comes back at all. A list with fifty rows
//! and one page hides it completely.
//!
//! So each of these walks a whole table one small page at a time and asserts
//! the only two things that matter: every row was seen, and none of them twice.
//! Sorted by a code that is unique, by a name that is not, and by a date that
//! several rows share — because equal sort values are exactly where a cursor
//! that is only half the key comes apart.

use std::collections::BTreeSet;

use surrealdb::types::SurrealValue;
use xlarge_platform::db::{Db, Handle, TenantId};
use xlarge_platform::error::{AppError, Result};
use xlarge_platform::page::{self, Cursor, Page, SortKey, Source};

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, SurrealValue)]
struct Row {
    id: String,
    code: String,
    name: String,
    at: chrono::DateTime<chrono::Utc>,
    size: rust_decimal::Decimal,
}

const FIELDS: &str = "record::id(id) AS id, code, name, at, size";

/// Thirty rows: codes all different, names in groups of three, dates in groups
/// of five. Nothing sorts uniquely except the code, which is the point.
async fn ready(rows: usize) -> Result<Handle> {
    let db = Db::in_memory().await?;
    let handle = db.tenant(&TenantId::parse("acme")?).await?;
    handle
        .conn()
        .query(
            "DEFINE TABLE OVERWRITE thing SCHEMAFULL;
             DEFINE FIELD OVERWRITE code ON thing TYPE string;
             DEFINE FIELD OVERWRITE name ON thing TYPE string;
             DEFINE FIELD OVERWRITE at ON thing TYPE datetime;
             DEFINE FIELD OVERWRITE size ON thing TYPE decimal;",
        )
        .await
        .map_err(AppError::from)?
        .check()
        .map_err(AppError::from)?;

    let day = chrono::DateTime::parse_from_rfc3339("2026-01-01T00:00:00Z")
        .expect("a date")
        .with_timezone(&chrono::Utc);
    for n in 0..rows {
        handle
            .conn()
            .query(
                "CREATE type::record('thing', $id) SET
                     code = $code, name = $name, at = $at, size = type::decimal($size)",
            )
            // Ids deliberately not in the same order as anything else: a cursor
            // that quietly falls back to the id would still pass if they were.
            .bind(("id", format!("id{:03}", (rows - n) * 7 % rows)))
            .bind(("code", format!("C{n:03}")))
            .bind(("name", format!("Name {}", n / 3)))
            .bind(("at", day + chrono::Duration::days((n / 5) as i64)))
            // Several rows share a size, and one of them is a fraction: a
            // number sort key is not unique, so the compound condition with the
            // id tiebreak is the branch that runs.
            .bind(("size", format!("{}.25", n / 4)))
            .await
            .map_err(AppError::from)?
            .check()
            .map_err(AppError::from)?;
    }
    Ok(handle)
}

/// Walk the whole table in pages of `limit`, and say what was seen.
async fn walk(
    handle: &Handle,
    // `&'static str`, because that is what `Source` takes: a sort column is
    // the code's own words and never a caller's.
    order_by: &'static str,
    sort_key: SortKey,
    newest_first: bool,
    limit: u32,
    sort_of: impl Fn(&Row) -> String,
) -> Result<Vec<(String, String)>> {
    let mut seen = Vec::new();
    let mut cursor: Option<String> = None;
    // A ceiling, so a cursor that never advances is a failed test rather than a
    // test that never ends.
    for _ in 0..100 {
        let page = Page {
            cursor: cursor.clone(),
            limit: Some(limit),
            query: None,
        };
        let listing: page::Listing<Row> = page::read(
            handle,
            Source {
                table: "thing",
                fields: FIELDS,
                order_by,
                sort_key,
                newest_first,
                filter: &[],
            },
            &page,
            vec![],
            |row| Cursor {
                sort: Some(sort_of(row)),
                id: row.id.clone(),
            },
        )
        .await?;
        seen.extend(
            listing
                .rows
                .iter()
                .map(|row| (row.id.clone(), sort_of(row))),
        );
        match listing.next_cursor {
            Some(next) => cursor = Some(next),
            None => return Ok(seen),
        }
    }
    panic!("the cursor never reached the end; it is not advancing");
}

/// The rows came back in the order the list asked for.
///
/// Separate from `assert_whole`, and needed beside it: completeness says every
/// row was visited once, which stays true if the order is reversed. The
/// newest-first test asserted only completeness, so a `DESC` paired with the
/// wrong comparison — the one mistake that shape can make — would have left it
/// green.
fn assert_ordered(seen: &[(String, String)], newest_first: bool, how: &str) {
    let values: Vec<&String> = seen.iter().map(|(_, sort)| sort).collect();
    let mut wanted = values.clone();
    wanted.sort();
    if newest_first {
        wanted.reverse();
    }
    assert_eq!(
        values, wanted,
        "sorted by {how}: the rows came back in the wrong order"
    );
}

fn assert_whole(seen: &[(String, String)], rows: usize, how: &str) {
    let unique: BTreeSet<&String> = seen.iter().map(|(id, _)| id).collect();
    assert_eq!(
        unique.len(),
        seen.len(),
        "sorted by {how}: {} row(s) came back more than once",
        seen.len() - unique.len()
    );
    assert_eq!(
        seen.len(),
        rows,
        "sorted by {how}: {} of {rows} rows were seen",
        seen.len()
    );
}

#[tokio::test]
async fn a_list_sorted_by_code_pages_without_repeating_or_losing_a_row() -> Result<()> {
    let handle = ready(30).await?;
    for limit in [1, 2, 7, 29, 30] {
        let seen = walk(&handle, "code", SortKey::Text, false, limit, |row| {
            row.code.clone()
        })
        .await?;
        assert_whole(&seen, 30, &format!("code, {limit} at a time"));
    }
    Ok(())
}

#[tokio::test]
async fn a_list_sorted_by_a_name_several_rows_share_pages_without_repeating_or_losing_a_row()
-> Result<()> {
    // Ten names, three rows each. A cursor that is only a name cannot say which
    // of the three it stopped at, so this is where half a key comes apart.
    let handle = ready(30).await?;
    for limit in [1, 2, 3, 4, 7] {
        let seen = walk(&handle, "name", SortKey::Text, false, limit, |row| {
            row.name.clone()
        })
        .await?;
        assert_whole(&seen, 30, &format!("name, {limit} at a time"));
    }
    Ok(())
}

#[tokio::test]
async fn a_list_sorted_by_a_date_several_rows_share_pages_without_repeating_or_losing_a_row()
-> Result<()> {
    // Six days, five rows each — and a date is not text, so the cursor has to
    // be cast back to a datetime or it matches nothing and the second page is
    // empty, which reads exactly like the end of the list.
    let handle = ready(30).await?;
    for limit in [1, 4, 5, 6, 11] {
        let seen = walk(&handle, "at", SortKey::Time, false, limit, |row| {
            row.at.to_rfc3339()
        })
        .await?;
        assert_whole(&seen, 30, &format!("at, {limit} at a time"));
    }
    Ok(())
}

#[tokio::test]
async fn the_newest_first_order_pages_the_same_way_backwards() -> Result<()> {
    let handle = ready(30).await?;
    let seen = walk(&handle, "at", SortKey::Time, true, 4, |row| {
        row.at.to_rfc3339()
    })
    .await?;
    assert_whole(&seen, 30, "at, newest first");
    // And that it really is backwards. Completeness alone stays true when the
    // order is reversed, so this is the half that says `DESC` and `<` were
    // paired the right way round.
    assert_ordered(&seen, true, "at, newest first");
    Ok(())
}

#[tokio::test]
async fn a_list_sorted_by_its_own_id_still_pages() -> Result<()> {
    // The case every list in the product had before this, and the one most
    // likely to be broken by making the others work.
    let handle = ready(30).await?;
    let seen = walk(&handle, "id", SortKey::Id, false, 4, |row| row.id.clone()).await?;
    assert_whole(&seen, 30, "id");
    // And in order, which is the other half of what a sorted list promises.
    let mut sorted = seen.clone();
    sorted.sort();
    assert_eq!(seen, sorted, "the rows did not come back in id order");
    Ok(())
}

#[tokio::test]
async fn the_rows_come_back_in_the_order_the_list_asked_for() -> Result<()> {
    // Paging without repeating is not the same as paging in order: a cursor
    // could satisfy the first and shuffle the second.
    let handle = ready(30).await?;
    let by_code = walk(&handle, "code", SortKey::Text, false, 4, |row| {
        row.code.clone()
    })
    .await?;

    let all: Vec<Row> = handle
        .conn()
        .query(format!("SELECT {FIELDS} FROM thing ORDER BY code ASC"))
        .await
        .map_err(AppError::from)?
        .take(0)
        .map_err(AppError::from)?;
    let expected: Vec<String> = all.iter().map(|row| row.id.clone()).collect();
    let paged: Vec<String> = by_code.into_iter().map(|(id, _)| id).collect();
    assert_eq!(paged, expected, "paging changed the order");
    Ok(())
}

/// A list sorted by a column that can be empty keeps every row, both ways.
///
/// `NONE` is not the empty string. In SurrealDB `NONE < ''` is **true** and
/// `NONE > ''` is **false** — measured, not assumed — so a cursor that stood in
/// for an absent value with `""` asked for "the rows after the empty string".
/// Going up, every remaining empty row was silently dropped and the list looked
/// complete; going down, all of them matched every time and the same page came
/// back for ever. `products` already keeps its barcode this way, and a lot's
/// expiry date is the next one.
#[tokio::test]
async fn a_list_sorted_by_a_column_that_can_be_empty_loses_nothing() -> Result<()> {
    let db = Db::in_memory().await?;
    let handle = db.tenant(&TenantId::parse("acme")?).await?;
    handle
        .conn()
        .query(
            "DEFINE TABLE OVERWRITE label SCHEMAFULL;
             DEFINE FIELD OVERWRITE tag ON label TYPE option<string>;",
        )
        .await
        .map_err(AppError::from)?
        .check()
        .map_err(AppError::from)?;

    // Nine rows: four with a tag, five without, interleaved by id so that a
    // cursor quietly falling back to the id would still pass.
    let rows = [
        ("id1", Some("alpha")),
        ("id2", None),
        ("id3", Some("bravo")),
        ("id4", None),
        ("id5", None),
        ("id6", Some("charlie")),
        ("id7", None),
        ("id8", Some("delta")),
        ("id9", None),
    ];
    for (id, tag) in rows {
        handle
            .conn()
            .query("CREATE type::record('label', $id) SET tag = $tag")
            .bind(("id", id.to_string()))
            .bind(("tag", tag.map(str::to_string)))
            .await
            .map_err(AppError::from)?
            .check()
            .map_err(AppError::from)?;
    }

    #[derive(serde::Deserialize, surrealdb::types::SurrealValue)]
    struct Row {
        id: String,
        tag: Option<String>,
    }

    for newest_first in [false, true] {
        let mut seen: Vec<String> = Vec::new();
        let mut cursor: Option<String> = None;
        // bounded: nine rows in pages of two is five passes; twenty is a
        // ceiling, not a count, and the assertion below fails long before it.
        for _ in 0..20 {
            let listing: page::Listing<Row> = page::read(
                &handle,
                Source {
                    table: "label",
                    fields: "record::id(id) AS id, tag",
                    order_by: "tag",
                    sort_key: SortKey::Text,
                    newest_first,
                    filter: &[],
                },
                &Page {
                    cursor: cursor.clone(),
                    limit: Some(2),
                    query: None,
                },
                vec![],
                |row: &Row| match &row.tag {
                    Some(tag) => page::Cursor::at(tag.clone(), row.id.clone()),
                    None => page::Cursor::absent(row.id.clone()),
                },
            )
            .await?;
            seen.extend(listing.rows.iter().map(|row| row.id.clone()));
            assert!(
                seen.len() <= rows.len(),
                "the same rows are coming back: {seen:?}"
            );
            match listing.next_cursor {
                Some(next) => cursor = Some(next),
                None => break,
            }
        }

        let mut unique = seen.clone();
        unique.sort();
        unique.dedup();
        assert_eq!(
            unique.len(),
            rows.len(),
            "newest_first={newest_first}: nine rows went in and {} distinct came out — {seen:?}",
            unique.len()
        );
        assert_eq!(seen.len(), rows.len(), "no row came back twice: {seen:?}");
    }
    Ok(())
}

/// A list sorted by a number pages without repeating or losing a row.
///
/// `SortKey::Number` was exercised by nothing: its `type::decimal` cast and its
/// compound condition — the branch with the most ways to be wrong, because the
/// sort value repeats and the id tiebreak has to carry the rest — had never
/// run. `stock` pages by quantity and by value, so this is the branch the next
/// module lives on.
#[tokio::test]
async fn a_list_sorted_by_a_number_several_rows_share_pages_without_repeating_or_losing_a_row()
-> Result<()> {
    let handle = ready(30).await?;
    for newest_first in [false, true] {
        let seen = walk(&handle, "size", SortKey::Number, newest_first, 4, |row| {
            row.size.to_string()
        })
        .await?;
        assert_whole(&seen, 30, "size");
        // Sorted as numbers, not as text: `10.25` is above `9.25` and would be
        // below it if the cast were missing and the column compared as a
        // string.
        let values: Vec<rust_decimal::Decimal> = seen
            .iter()
            .map(|(_, sort)| sort.parse().expect("a decimal"))
            .collect();
        let mut wanted = values.clone();
        wanted.sort();
        if newest_first {
            wanted.reverse();
        }
        assert_eq!(values, wanted, "size, newest_first={newest_first}");
    }
    Ok(())
}

/// A made-up cursor is refused, not handed to the database.
///
/// `Cursor::decode` checks only that the length prefix parses, so `"3:abc"` and
/// `"1:x"` were shaped well enough to get through and reached the database as
/// `type::record('thing', '')` or `type::datetime('abc')`. The database refused
/// them, and the caller was answered with a 500 carrying a sentence about
/// record ids — for a stale bookmark, which is the caller's mistake and has a
/// refusal of its own.
///
/// Through `page::read`, not through the predicate underneath it: a check that
/// calls the rule directly stays green when nothing calls the rule.
#[tokio::test]
async fn a_made_up_cursor_is_refused_rather_than_sent_to_the_database() -> Result<()> {
    let handle = ready(5).await?;

    let ask = async |cursor: &str, order_by: &'static str, sort_key| {
        page::read::<Row>(
            &handle,
            Source {
                table: "thing",
                fields: FIELDS,
                order_by,
                sort_key,
                newest_first: false,
                filter: &[],
            },
            &Page {
                cursor: Some(cursor.to_string()),
                limit: Some(2),
                query: None,
            },
            vec![],
            |row: &Row| Cursor::at(row.code.clone(), row.id.clone()),
        )
        .await
    };

    for (cursor, order_by, sort_key) in [
        // Shaped right, means nothing: the two halves of an id cursor disagree.
        ("3:abcxyz", "id", SortKey::Id),
        // An id cursor with no id at all.
        ("0:", "id", SortKey::Id),
        // A date list and a cursor that is not a date.
        ("5:01ABCnotadate", "at", SortKey::Time),
        // A number list and a cursor that is not a number.
        ("5:01ABCtwelve", "size", SortKey::Number),
    ] {
        let refused = ask(cursor, order_by, sort_key)
            .await
            .expect_err("a made-up cursor must be refused");
        assert_eq!(
            refused.code, "page.bad_cursor",
            "{cursor} on a {sort_key:?} list was answered with {refused:?} rather than a refusal \
             the caller can read"
        );
        assert_eq!(refused.field.as_deref(), Some("cursor"));
    }
    Ok(())
}
