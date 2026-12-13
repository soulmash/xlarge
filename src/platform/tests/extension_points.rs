//! What one module may add to another's tables, and what survives when the
//! owner's schema is applied again.
//!
//! The schema extension point (`[extends] schema` in `module.toml`) is how a
//! cross-module constraint is expressed: a module never reads another module's
//! tables in code, but it may declare a field on one. That only works if the
//! owning module can go on raising its own `schema_version` without quietly
//! removing what a neighbour added — and every module's schema file begins with
//! `DEFINE TABLE OVERWRITE`, which reads as though it would.
//!
//! It does not. This file is the measurement, kept because the answer was
//! expected to be the other way: spec 003 says the extension point is
//! "which the `DEFINE TABLE OVERWRITE` at the top of every schema file fails
//! today", and the experiment says it does not fail it. An expectation that
//! turned out wrong is exactly the kind that comes back, so it is a test rather
//! than a sentence somebody remembers.

use xlarge_platform::db::{Db, Handle, TenantId};
use xlarge_platform::error::Result;

/// A module's own schema file, as every one of them is written: the table
/// `OVERWRITE`, then its own fields.
const OWNERS_SCHEMA: &str = "
DEFINE TABLE OVERWRITE widget SCHEMAFULL;
DEFINE FIELD OVERWRITE name ON widget TYPE string;
DEFINE INDEX OVERWRITE widget_name ON widget FIELDS name UNIQUE;
";

/// What a neighbour declares through the extension point: a field on somebody
/// else's table, an index over it, and a rule that reads it.
const A_NEIGHBOURS_ADDITION: &str = r#"
DEFINE FIELD OVERWRITE colour ON widget TYPE option<string>;
DEFINE INDEX OVERWRITE widget_colour ON widget FIELDS colour;
DEFINE EVENT OVERWRITE widget_colour_is_kept ON TABLE widget
    WHEN $event = "UPDATE" AND $before.colour != NONE AND $after.colour = NONE
    THEN { THROW '{"code":"neighbour.colour_is_not_yours_to_clear"}' };
"#;

async fn ready() -> Result<Handle> {
    let db = Db::in_memory().await?;
    let handle = db.tenant(&TenantId::parse("acme")?).await?;
    handle.conn().query(OWNERS_SCHEMA).await?.check()?;
    handle.conn().query(A_NEIGHBOURS_ADDITION).await?.check()?;
    Ok(handle)
}

#[tokio::test]
async fn a_field_one_module_added_to_another_module_s_table_survives_the_owner_s_next_version()
-> Result<()> {
    let handle = ready().await?;
    handle
        .conn()
        .query("CREATE widget:one SET name = 'First', colour = 'red'")
        .await?
        .check()?;

    // The owner raises its version and applies its own file again, knowing
    // nothing about the neighbour.
    handle.conn().query(OWNERS_SCHEMA).await?.check()?;

    let rows: Vec<serde_json::Value> = handle
        .conn()
        .query("SELECT colour FROM widget:one")
        .await?
        .take(0)?;
    assert_eq!(
        rows.first().and_then(|row| row["colour"].as_str()),
        Some("red"),
        "the row lost a field the owner never knew about"
    );

    let mut info = handle.conn().query("INFO FOR TABLE widget").await?;
    let table: Vec<serde_json::Value> = info.take(0)?;
    let table = table.first().expect("the table is defined");
    for (kind, name) in [
        ("fields", "colour"),
        ("indexes", "widget_colour"),
        ("events", "widget_colour_is_kept"),
    ] {
        assert!(
            table[kind].get(name).is_some(),
            "the owner's DEFINE TABLE OVERWRITE dropped the neighbour's {name} from {kind}"
        );
    }
    Ok(())
}

#[tokio::test]
async fn a_rule_a_neighbour_declared_still_refuses_after_the_owner_reapplies_its_schema()
-> Result<()> {
    // A field surviving is not the same as the rule on it surviving. The
    // constraint is the point of the extension point; the column is only where
    // it lives.
    let handle = ready().await?;
    handle
        .conn()
        .query("CREATE widget:one SET name = 'First', colour = 'red'")
        .await?
        .check()?;
    handle.conn().query(OWNERS_SCHEMA).await?.check()?;

    let refused = handle
        .conn()
        .query("UPDATE widget:one SET colour = NONE")
        .await?
        .check();
    assert!(
        refused.is_err(),
        "the neighbour's rule stopped refusing once the owner reapplied its schema"
    );
    Ok(())
}

#[tokio::test]
async fn the_owner_still_owns_its_own_table() -> Result<()> {
    // The other half: a neighbour adding to a table must not be able to loosen
    // what the owner declared. The owner's unique index is the owner's.
    let handle = ready().await?;
    handle
        .conn()
        .query("CREATE widget:one SET name = 'First'")
        .await?
        .check()?;
    let refused = handle
        .conn()
        .query("CREATE widget:two SET name = 'First'")
        .await?
        .check();
    assert!(
        refused.is_err(),
        "the owner's unique index did not survive the neighbour's additions"
    );
    Ok(())
}

/// A second neighbour, adding its own field to the same table, prefixed with
/// its own key as contract rule 10 asks.
const A_SECOND_NEIGHBOURS_ADDITION: &str = r#"
DEFINE FIELD OVERWRITE stock_shelf ON widget TYPE option<string>;
DEFINE EVENT OVERWRITE widget_shelf_is_kept ON TABLE widget
    WHEN $event = "UPDATE" AND $before.stock_shelf != NONE AND $after.stock_shelf = NONE
    THEN { THROW '{"code":"stock.shelf_is_not_yours_to_clear"}' };
"#;

/// Two modules add to one table, in either order, and the owner applies its
/// schema again after both: every field and every rule of both is still there.
///
/// In other systems the last extension loaded can win silently when two extend
/// one table; this question was put before phase 2's second extension rather
/// than after it.
#[tokio::test]
async fn two_modules_adding_to_the_same_table_both_survive() -> Result<()> {
    for order in [
        [A_NEIGHBOURS_ADDITION, A_SECOND_NEIGHBOURS_ADDITION],
        [A_SECOND_NEIGHBOURS_ADDITION, A_NEIGHBOURS_ADDITION],
    ] {
        let db = Db::in_memory().await?;
        let handle = db.tenant(&TenantId::parse("acme")?).await?;
        handle.conn().query(OWNERS_SCHEMA).await?.check()?;
        for addition in order {
            handle.conn().query(addition).await?.check()?;
        }
        handle
            .conn()
            .query("CREATE widget:one SET name = 'First', colour = 'red', stock_shelf = 'A1'")
            .await?
            .check()?;
        handle.conn().query(OWNERS_SCHEMA).await?.check()?;

        let rows: Vec<serde_json::Value> = handle
            .conn()
            .query("SELECT colour, stock_shelf FROM widget:one")
            .await?
            .take(0)?;
        assert_eq!(rows[0]["colour"], "red");
        assert_eq!(rows[0]["stock_shelf"], "A1");
        for (clear, code) in [
            ("colour", "neighbour.colour_is_not_yours_to_clear"),
            ("stock_shelf", "stock.shelf_is_not_yours_to_clear"),
        ] {
            let refused = handle
                .conn()
                .query(format!("UPDATE widget:one SET {clear} = NONE"))
                .await?
                .check();
            let said = format!("{refused:?}");
            assert!(said.contains(code), "{clear}: {said}");
        }
    }
    Ok(())
}
