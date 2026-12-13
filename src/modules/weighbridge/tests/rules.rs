//! Every rule this module promises (spec 127), with a test that tries to break
//! it: a ticket's net read from its weights, the second typed once; in unless
//! said; deleted softly with the reason, a second deletion no fault; and one
//! workspace's never another's.

use xlarge_module_weighbridge::model::{Deleting, Filter, NewTicket, Second};
use xlarge_module_weighbridge::tickets;
use xlarge_platform::context::Ctx;
use xlarge_platform::db::{Db, Handle, TenantId};
use xlarge_platform::error::Result;
use xlarge_platform::files::Store;
use xlarge_platform::identity::{self, NewUser, Role};
use xlarge_platform::registry::Registry;
use xlarge_platform::tenant;

async fn workspace(db: &Db, key: &str) -> Result<Handle> {
    tenant::create(
        db,
        tenant::NewTenant {
            key: key.into(),
            name: key.into(),
            timezone: Some("UTC".into()),
            base_currency: None,
            state: None,
        },
    )
    .await?;
    for module in ["weighbridge", "partners"] {
        xlarge_platform::entitlement::grant(db, key, module, None, None).await?;
    }
    let handle = db.tenant(&TenantId::parse(key)?).await?;
    identity::migrate(&handle).await?;
    xlarge_module_partners::migrate(&handle).await?;
    xlarge_module_weighbridge::migrate(&handle).await?;
    Ok(handle)
}

async fn signed_in(db: &Db, handle: &Handle, key: &str, email: &str, role: Role) -> Result<Ctx> {
    identity::create_user(
        handle,
        NewUser {
            email: email.into(),
            name: email.into(),
            role,
            password: Some("a long enough password".into()),
        },
    )
    .await?;
    let grant = identity::sign_in(handle, email, "a long enough password").await?;
    Ctx::open(db, &Store::in_memory(), key, &grant.token).await
}

fn refused_with(found: Result<impl std::fmt::Debug>, code: &str) {
    match found {
        Err(err) => assert_eq!(err.code, code, "{err:?}"),
        Ok(answer) => panic!("expected {code}, got {answer:?}"),
    }
}

fn a_truck(plate: &str, first: i64, second: Option<i64>) -> NewTicket {
    NewTicket {
        plate: plate.into(),
        partner: None,
        product: None,
        direction: None,
        unit: None,
        first,
        second,
        note: None,
    }
}

#[tokio::test]
async fn a_ticket_of_14250_and_5120_kg_nets_9130_and_is_deleted_with_the_reason() -> Result<()> {
    let db = Db::in_memory().await?;
    let handle = workspace(&db, "acme").await?;
    let mia = signed_in(&db, &handle, "acme", "mia@example.com", Role::Operator).await?;
    let made = tickets::create(&mia, a_truck("34 abc 123", 14_250, None)).await?;
    // invariant 1047: in unless said; the plate as one word.
    assert_eq!(
        (
            made.row.direction.as_str(),
            made.row.plate.as_str(),
            made.net
        ),
        ("in", "34ABC123", None)
    );
    assert!(made.row.code.starts_with("KNT-"), "{}", made.row.code);
    let weighed = tickets::second(
        &mia,
        Second {
            id: made.row.id.clone(),
            version: made.row.version,
            second: 5_120,
        },
    )
    .await?;
    assert_eq!(weighed.net, Some(9_130));
    refused_with(
        tickets::second(
            &mia,
            Second {
                id: made.row.id.clone(),
                version: weighed.row.version,
                second: 5_000,
            },
        )
        .await,
        "weighbridge.second_once",
    );
    // Lighter first, heavier second: the net is the same either way.
    let out = tickets::create(
        &mia,
        NewTicket {
            direction: Some("out".into()),
            ..a_truck("06 XY 9", 5_120, Some(14_250))
        },
    )
    .await?;
    assert_eq!(out.net, Some(9_130));
    refused_with(
        tickets::create(&mia, a_truck("06 XY 9", 0, None)).await,
        "weighbridge.bad_weight",
    );
    refused_with(
        tickets::create(
            &mia,
            NewTicket {
                direction: Some("sideways".into()),
                ..a_truck("06 XY 9", 100, None)
            },
        )
        .await,
        "weighbridge.in_or_out",
    );

    // invariant 917: deleted with the reason, softly; a second time deletes
    // nothing and is no fault; the number stays taken.
    refused_with(
        tickets::delete(
            &mia,
            Deleting {
                id: made.row.id.clone(),
                reason: " ".into(),
            },
        )
        .await,
        "weighbridge.say_why",
    );
    let gone = tickets::delete(
        &mia,
        Deleting {
            id: made.row.id.clone(),
            reason: "Weighed twice by mistake".into(),
        },
    )
    .await?;
    assert_eq!(gone["deleted"], 1);
    let again = tickets::delete(
        &mia,
        Deleting {
            id: made.row.id.clone(),
            reason: "Again".into(),
        },
    )
    .await?;
    assert_eq!(again["deleted"], 0);
    let kept = tickets::ticket(&mia, &made.row.id).await?;
    assert!(kept.row.deleted_at.is_some() && !kept.live);
    assert_eq!(kept.row.reason.as_deref(), Some("Weighed twice by mistake"));
    let listed = tickets::list(&mia, Filter::default()).await?;
    assert_eq!(listed.rows.len(), 1, "the deleted one is not listed");
    let next = tickets::create(&mia, a_truck("35 K 1", 1_000, None)).await?;
    assert_ne!(next.row.code, made.row.code);
    Ok(())
}

#[tokio::test]
async fn a_ticket_in_grams_keeps_every_gram() -> Result<()> {
    let db = Db::in_memory().await?;
    let handle = workspace(&db, "acme").await?;
    let mia = signed_in(&db, &handle, "acme", "mia@example.com", Role::Operator).await?;
    let mut registry = Registry::new();
    registry.add(xlarge_module_weighbridge::actions::definitions())?;
    let made = registry
        .call(
            &mia,
            "weighbridge.create",
            serde_json::json!({"plate": "34 G 123", "unit": "g", "first": 12_345}),
        )
        .await?;
    assert_eq!(made["unit"], "g");
    assert_eq!(made["first"], 12_345);
    let weighed = registry
        .call(
            &mia,
            "weighbridge.second",
            serde_json::json!({
                "id": made["id"], "version": made["version"], "second": 5_120
            }),
        )
        .await?;
    assert_eq!(weighed["second"], 5_120);
    assert_eq!(weighed["net"], 7_225);
    let mut found = handle
        .conn()
        .query("SELECT VALUE first_g FROM type::record('weighing', $id)")
        .bind(("id", made["id"].as_str().unwrap_or_default().to_string()))
        .await?;
    let grams: Vec<i64> = found.take(0)?;
    assert_eq!(grams, [12_345]);
    Ok(())
}

#[tokio::test]
async fn a_ticket_from_before_grams_keeps_its_kilograms() -> Result<()> {
    let db = Db::in_memory().await?;
    tenant::create(
        &db,
        tenant::NewTenant {
            key: "acme".into(),
            name: "acme".into(),
            timezone: Some("UTC".into()),
            base_currency: None,
            state: None,
        },
    )
    .await?;
    let handle = db.tenant(&TenantId::parse("acme")?).await?;
    identity::migrate(&handle).await?;
    let mia = signed_in(&db, &handle, "acme", "mia@example.com", Role::Operator).await?;
    handle
        .conn()
        .query(
            "CREATE weighing SET code = 'KNT-2026-0001', plate = '34OLD1', direction = 'in',
                 first_kg = 12, second_kg = 5, deleted_at = time::now(),
                 deleted_by = type::record('app_user', $me), reason = 'Duplicate', version = 1,
                 created_by = type::record('app_user', $me)",
        )
        .bind(("me", mia.actor().to_string()))
        .await?
        .check()?;
    xlarge_module_weighbridge::migrate(&handle).await?;
    let mut found = handle
        .conn()
        .query("SELECT first_g, second_g, unit FROM weighing")
        .await?;
    let rows: Vec<serde_json::Value> = found.take(0)?;
    assert_eq!(rows[0]["first_g"], 12_000);
    assert_eq!(rows[0]["second_g"], 5_000);
    assert_eq!(rows[0]["unit"], "kg");
    Ok(())
}

/// A ticket from before grams that was never weighed a second time converts
/// too: `NONE * 1000` is an error on SurrealDB 3.3.5, and stopped the boot.
#[tokio::test]
async fn a_ticket_from_before_grams_with_one_weight_converts() -> Result<()> {
    let db = Db::in_memory().await?;
    tenant::create(
        &db,
        tenant::NewTenant {
            key: "acme".into(),
            name: "acme".into(),
            timezone: Some("UTC".into()),
            base_currency: None,
            state: None,
        },
    )
    .await?;
    let handle = db.tenant(&TenantId::parse("acme")?).await?;
    identity::migrate(&handle).await?;
    let mia = signed_in(&db, &handle, "acme", "mia@example.com", Role::Operator).await?;
    handle
        .conn()
        .query(
            "CREATE weighing:old CONTENT { code: 'KNT-2026-0002', plate: '34OLD2', direction: 'in',
                 first_kg: 12, version: 1, created_by: type::record('app_user', $me) };",
        )
        .bind(("me", mia.actor().to_string()))
        .await?
        .check()?;
    xlarge_module_weighbridge::migrate(&handle).await?;
    let mut found = handle
        .conn()
        .query("SELECT first_g, second_g, first_kg, unit FROM weighing:old")
        .await?;
    let rows: Vec<serde_json::Value> = found.take(0)?;
    assert_eq!(rows[0]["first_g"], 12_000, "{rows:?}");
    assert!(rows[0]["second_g"].is_null(), "{rows:?}");
    assert!(rows[0]["first_kg"].is_null(), "{rows:?}");
    Ok(())
}

#[tokio::test]
async fn one_workspace_s_tickets_are_another_s_never() -> Result<()> {
    // invariant 1020: another workspace lists and opens none of them.
    let db = Db::in_memory().await?;
    let handle = workspace(&db, "acme").await?;
    let mia = signed_in(&db, &handle, "acme", "mia@example.com", Role::Operator).await?;
    let made = tickets::create(&mia, a_truck("34 ABC 123", 14_250, None)).await?;
    let other = workspace(&db, "globex").await?;
    let sam = signed_in(&db, &other, "globex", "sam@example.com", Role::Owner).await?;
    refused_with(
        tickets::ticket(&sam, &made.row.id).await,
        "weighbridge.no_such_ticket",
    );
    assert!(
        tickets::list(&sam, Filter::default())
            .await?
            .rows
            .is_empty()
    );
    Ok(())
}

#[tokio::test]
async fn delete_through_the_registry_refuses_an_operator_and_accepts_a_manager() -> Result<()> {
    // Spec 127: delete is a manager's. The function itself does not check the
    // role; the door does. Calling the function skips that check.
    let db = Db::in_memory().await?;
    let handle = workspace(&db, "acme").await?;
    let mia = signed_in(&db, &handle, "acme", "mia@example.com", Role::Operator).await?;
    let leo = signed_in(&db, &handle, "acme", "leo@example.com", Role::Manager).await?;
    let made = tickets::create(&mia, a_truck("34 ABC 123", 14_250, None)).await?;
    let mut registry = Registry::new();
    registry.add(xlarge_module_weighbridge::actions::definitions())?;
    let ask = serde_json::json!({
        "id": made.row.id,
        "reason": "Weighed twice by mistake",
    });
    refused_with(
        registry.call(&mia, "weighbridge.delete", ask.clone()).await,
        "action.not_allowed",
    );
    let kept = tickets::ticket(&mia, &made.row.id).await?;
    assert!(
        kept.row.deleted_at.is_none(),
        "the operator deleted nothing"
    );
    let gone = registry.call(&leo, "weighbridge.delete", ask).await?;
    assert_eq!(gone["deleted"], 1);
    let after = tickets::ticket(&leo, &made.row.id).await?;
    assert!(after.row.deleted_at.is_some() && !after.live);
    Ok(())
}

/// The partner and the product on a ticket are the names from the day it was
/// written. Renaming either afterwards leaves the ticket as it was. A ticket
/// written before the names were copied gets them once, from the rows as they
/// are now, and a later statement cannot replace the copy.
#[tokio::test]
async fn a_ticket_keeps_the_partner_and_product_names_from_the_day_it_was_written() -> Result<()> {
    let db = Db::in_memory().await?;
    tenant::create(
        &db,
        tenant::NewTenant {
            key: "acme".into(),
            name: "acme".into(),
            timezone: Some("UTC".into()),
            base_currency: None,
            state: None,
        },
    )
    .await?;
    for module in ["uom", "partners", "products", "weighbridge"] {
        xlarge_platform::entitlement::grant(&db, "acme", module, None, None).await?;
    }
    let handle = db.tenant(&TenantId::parse("acme")?).await?;
    identity::migrate(&handle).await?;
    xlarge_module_uom::migrate(&handle).await?;
    xlarge_module_uom::seed(&handle).await?;
    xlarge_module_partners::migrate(&handle).await?;
    xlarge_module_products::migrate(&handle).await?;
    xlarge_module_weighbridge::migrate(&handle).await?;
    let mia = signed_in(&db, &handle, "acme", "mia@example.com", Role::Operator).await?;

    let partner = xlarge_module_partners::actions::create(
        &handle,
        xlarge_module_partners::model::NewPartner {
            name: "Mill".into(),
            ..xlarge_module_partners::model::NewPartner::default()
        },
    )
    .await?;
    let product = xlarge_module_products::actions::create(
        &handle,
        xlarge_module_products::model::NewRecord {
            sku: "WHEAT".into(),
            name: "Wheat".into(),
            barcode: None,
            customs_code: None,
            unit: "KG".into(),
            kind: None,
        },
    )
    .await?;
    let made = tickets::create(
        &mia,
        NewTicket {
            partner: Some(partner.id.clone()),
            product: Some(product.id.clone()),
            ..a_truck("34 ABC 123", 14_250, None)
        },
    )
    .await?;
    assert_eq!(made.row.partner_name.as_deref(), Some("Mill"));
    assert_eq!(made.row.product_name.as_deref(), Some("Wheat"));

    xlarge_module_partners::actions::update(
        &handle,
        &partner.id,
        xlarge_module_partners::model::PartnerEdit {
            version: partner.version,
            name: Some("Mill Ltd".into()),
            ..xlarge_module_partners::model::PartnerEdit::default()
        },
    )
    .await?;
    xlarge_module_products::actions::update(
        &handle,
        &product.id,
        xlarge_module_products::model::Change {
            version: product.version,
            name: Some("Flour".into()),
            ..xlarge_module_products::model::Change::default()
        },
    )
    .await?;
    let kept = tickets::ticket(&mia, &made.row.id).await?;
    assert_eq!(kept.row.partner_name.as_deref(), Some("Mill"));
    assert_eq!(kept.row.product_name.as_deref(), Some("Wheat"));

    // A ticket from before the names were stored: the ids are there, the
    // names are not. The next migrate copies them, and only that once.
    handle
        .conn()
        .query(
            "CREATE weighing SET code = 'KNT-2099-0099', plate = '35ZZ1',
                 partner = $partner, product = $product, direction = 'in',
                 unit = 'kg', first_g = 1000000, created_by = type::record('app_user', $me)",
        )
        .bind(("partner", partner.id.clone()))
        .bind(("product", product.id.clone()))
        .bind(("me", mia.actor().to_string()))
        .await?
        .check()?;
    xlarge_module_weighbridge::migrate(&handle).await?;
    let mut found = handle
        .conn()
        .query("SELECT VALUE record::id(id) FROM weighing WHERE code = 'KNT-2099-0099'")
        .await?;
    let id: Option<String> = found.take(0)?;
    let copied = tickets::ticket(&mia, id.as_deref().unwrap_or("")).await?;
    assert_eq!(copied.row.partner_name.as_deref(), Some("Mill Ltd"));
    assert_eq!(copied.row.product_name.as_deref(), Some("Flour"));

    let rewritten = handle
        .conn()
        .query(
            "UPDATE type::record('weighing', $id) SET partner_name = 'Other',
                 version += 1",
        )
        .bind(("id", made.row.id.clone()))
        .await
        .map_err(xlarge_platform::error::AppError::from)?
        .check();
    assert!(rewritten.is_err(), "the copied partner name was replaced");
    let still = tickets::ticket(&mia, &made.row.id).await?;
    assert_eq!(still.row.partner_name.as_deref(), Some("Mill"));
    Ok(())
}
