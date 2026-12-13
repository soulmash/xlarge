//! A category's accounts and tax, and a product that takes them when it has
//! none of its own (spec 178). Posting is not involved: a sale still posts to
//! the sale profile.

use serde_json::json;
use xlarge_module_products::actions;
use xlarge_module_products::categories;
use xlarge_module_products::model::{CategoryChange, Change, NewCategory, NewRecord};
use xlarge_module_products::published;
use xlarge_platform::db::{Db, Handle, TenantId};
use xlarge_platform::error::{AppError, Result};

async fn ready() -> Result<Handle> {
    let db = Db::in_memory().await?;
    let handle = db.tenant(&TenantId::parse("acme")?).await?;
    xlarge_platform::identity::migrate(&handle).await?;
    xlarge_module_uom::migrate(&handle).await?;
    xlarge_module_uom::actions::seed(&handle).await?;
    xlarge_module_products::migrate(&handle).await?;
    Ok(handle)
}

fn product(sku: &str) -> NewRecord {
    NewRecord {
        sku: sku.into(),
        name: sku.into(),
        barcode: None,
        customs_code: None,
        unit: "KG".into(),
        kind: None,
    }
}

fn change(value: serde_json::Value) -> Change {
    serde_json::from_value(value).expect("a change")
}

#[tokio::test]
async fn a_product_without_its_own_takes_the_category() -> Result<()> {
    let handle = ready().await?;
    let category = categories::add(
        &handle,
        NewCategory {
            name: "  Chemicals ".into(),
            income_account: Some("600".into()),
            expense_account: Some("621.01".into()),
            tax: Some("kdv20".into()),
        },
    )
    .await?;
    assert_eq!(category.name, "Chemicals");
    assert_eq!(category.income_account.as_deref(), Some("600"));
    assert_eq!(category.expense_account.as_deref(), Some("621.01"));
    assert_eq!(
        category.tax.as_deref(),
        Some("KDV20"),
        "a tax code is kept in capitals"
    );

    let made = actions::create(&handle, product("ACID")).await?;
    assert_eq!(made.category, None);
    assert_eq!(made.income_account, None);
    assert_eq!(made.expense_account, None);
    assert_eq!(made.tax, None);

    let sitting = actions::update(
        &handle,
        &made.id,
        change(json!({ "version": made.version, "category": category.id })),
    )
    .await?;
    assert_eq!(sitting.category.as_deref(), Some(category.id.as_str()));
    assert_eq!(sitting.income_account.as_deref(), Some("600"));
    assert_eq!(sitting.expense_account.as_deref(), Some("621.01"));
    assert_eq!(sitting.tax.as_deref(), Some("KDV20"));
    assert_eq!(
        published::accounts_of(&handle, &made.id).await?,
        Some(published::Accounts {
            category: Some(category.id.clone()),
            income_account: Some("600".into()),
            expense_account: Some("621.01".into()),
            tax: Some("KDV20".into()),
        })
    );

    // The category's account is read, not copied: changing it changes the product.
    let moved = categories::update(
        &handle,
        CategoryChange {
            id: category.id.clone(),
            version: category.version,
            name: None,
            income_account: Some(Some("601".into())),
            expense_account: None,
            tax: None,
            formula_code: None,
        },
    )
    .await?;
    let followed = actions::get(&handle, &made.id).await?;
    assert_eq!(followed.income_account.as_deref(), Some("601"));
    assert_eq!(followed.expense_account.as_deref(), Some("621.01"));
    assert_eq!(followed.tax.as_deref(), Some("KDV20"));

    // Its own replaces only that one. The others stay the category's.
    let own = actions::update(
        &handle,
        &made.id,
        change(json!({
            "version": followed.version,
            "incomeAccount": "610",
            "tax": "oiv"
        })),
    )
    .await?;
    assert_eq!(own.income_account.as_deref(), Some("610"));
    assert_eq!(own.expense_account.as_deref(), Some("621.01"));
    assert_eq!(own.tax.as_deref(), Some("OIV"));

    let again = categories::update(
        &handle,
        CategoryChange {
            id: category.id.clone(),
            version: moved.version,
            name: None,
            income_account: Some(Some("602".into())),
            expense_account: None,
            tax: None,
            formula_code: None,
        },
    )
    .await?;
    let kept = actions::get(&handle, &made.id).await?;
    assert_eq!(
        kept.income_account.as_deref(),
        Some("610"),
        "a product's own account is not replaced when the category moves"
    );

    // Clearing the override returns to the category, which has since moved.
    let cleared = actions::update(
        &handle,
        &made.id,
        change(json!({ "version": kept.version, "incomeAccount": null })),
    )
    .await?;
    assert_eq!(cleared.income_account.as_deref(), Some("602"));
    assert_eq!(cleared.tax.as_deref(), Some("OIV"));

    // No category, and its own accounts, stays its own.
    let lone = actions::create(&handle, product("ALONE")).await?;
    let lone = actions::update(
        &handle,
        &lone.id,
        change(json!({
            "version": lone.version,
            "incomeAccount": "600.a1",
            "expenseAccount": "770",
            "tax": "KDV10"
        })),
    )
    .await?;
    assert_eq!(lone.category, None);
    assert_eq!(lone.income_account.as_deref(), Some("600.A1"));
    assert_eq!(lone.expense_account.as_deref(), Some("770"));
    assert_eq!(lone.tax.as_deref(), Some("KDV10"));

    let err = actions::update(
        &handle,
        &lone.id,
        change(json!({ "version": lone.version, "incomeAccount": "12" })),
    )
    .await
    .expect_err("not an account");
    assert_eq!(err.code, "products.bad_account");
    assert_eq!(err.field.as_deref(), Some("incomeAccount"));

    let err = actions::update(
        &handle,
        &lone.id,
        change(json!({ "version": lone.version, "tax": "has a space" })),
    )
    .await
    .expect_err("not a tax code");
    assert_eq!(err.code, "products.bad_tax");

    let err = actions::update(
        &handle,
        &lone.id,
        change(json!({ "version": lone.version, "category": "missing" })),
    )
    .await
    .expect_err("no such category");
    assert_eq!(err.code, "products.no_such_category");
    assert_eq!(err.field.as_deref(), Some("category"));

    let err = categories::add(
        &handle,
        NewCategory {
            name: "chemicals".into(),
            income_account: None,
            expense_account: None,
            tax: None,
        },
    )
    .await
    .expect_err("the same name in another case");
    assert_eq!(err.code, "products.category_taken");

    let err = categories::add(
        &handle,
        NewCategory {
            name: "   ".into(),
            income_account: None,
            expense_account: None,
            tax: None,
        },
    )
    .await
    .expect_err("a blank name");
    assert_eq!(err.code, "products.category_name");

    let err = categories::add(
        &handle,
        NewCategory {
            name: "x".repeat(81),
            income_account: Some("nope".into()),
            expense_account: None,
            tax: None,
        },
    )
    .await
    .expect_err("the name is too long, and the account is not reached");
    assert_eq!(err.code, "products.category_name");

    let err = handle
        .conn()
        .query("DELETE type::record('product_category', $id)")
        .bind(("id", category.id.clone()))
        .await
        .map_err(AppError::from)?
        .check()
        .map_err(AppError::from)
        .expect_err("a category deleted");
    assert_eq!(err.code, "products.category_kept");
    assert_eq!(
        categories::get(&handle, &category.id)
            .await?
            .income_account
            .as_deref(),
        Some("602")
    );
    assert_eq!(again.income_account.as_deref(), Some("602"));

    assert!(
        published::accounts_of(&handle, "no-such-product")
            .await?
            .is_none()
    );
    Ok(())
}

#[tokio::test]
async fn a_tax_formula_reads_weight_volume_and_the_category_code() -> Result<()> {
    let handle = ready().await?;
    let category = categories::add(
        &handle,
        NewCategory {
            name: "Measured".into(),
            income_account: None,
            expense_account: None,
            tax: None,
        },
    )
    .await?;
    let category = categories::update(
        &handle,
        CategoryChange {
            id: category.id.clone(),
            version: category.version,
            name: None,
            income_account: None,
            expense_account: None,
            tax: None,
            formula_code: Some(Some(rust_decimal::Decimal::from(4))),
        },
    )
    .await?;
    assert_eq!(category.formula_code, rust_decimal::Decimal::from(4));
    let made = actions::create(&handle, product("wgt-1")).await?;
    let kept = actions::update(
        &handle,
        &made.id,
        Change {
            version: made.version,
            category: Some(Some(category.id)),
            weight: Some(Some(rust_decimal::Decimal::new(15, 1))),
            volume: Some(Some(rust_decimal::Decimal::new(2, 1))),
            ..Change::default()
        },
    )
    .await?;
    assert_eq!(kept.weight, rust_decimal::Decimal::new(15, 1));
    assert_eq!(kept.volume, rust_decimal::Decimal::new(2, 1));
    let facts = published::formula_facts(&handle, "WGT-1").await?;
    assert_eq!(facts.weight, rust_decimal::Decimal::new(15, 1));
    assert_eq!(facts.volume, rust_decimal::Decimal::new(2, 1));
    assert_eq!(facts.category, rust_decimal::Decimal::from(4));
    let refused = actions::update(
        &handle,
        &made.id,
        Change {
            version: kept.version,
            weight: Some(Some(rust_decimal::Decimal::new(-1, 0))),
            ..Change::default()
        },
    )
    .await
    .expect_err("a negative weight");
    assert_eq!(refused.code, "products.measure_negative");
    assert_eq!(
        published::formula_facts(&handle, "missing").await?,
        published::FormulaFacts::zero()
    );
    Ok(())
}
