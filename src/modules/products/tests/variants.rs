//! Attributes, variants and the migration of spec 187.
//!
//! Each test tries to break a rule the schema or the module promises: a variant
//! created for a combination nobody asked for, the one past the limit, a value
//! of an attribute the product does not vary by, and an old product that must
//! read exactly the same after its default variant is written.

use serde_json::{Value, json};
use xlarge_module_products::model::{
    Change, NewAttribute, NewAttributeValue, NewRecord, NewVariant, ProductAttributes, Record,
    VariantFilter, VariantPick,
};
use xlarge_module_products::{actions, published, variants};
use xlarge_platform::context::Ctx;
use xlarge_platform::db::{Db, Handle, TenantId};
use xlarge_platform::error::Result;
use xlarge_platform::files::Store;
use xlarge_platform::identity::{self, NewUser, Role};
use xlarge_platform::page::Page;
use xlarge_platform::registry::Registry;
use xlarge_platform::tenant;

async fn ready() -> Result<Handle> {
    let db = Db::in_memory().await?;
    let handle = db.tenant(&TenantId::parse("acme")?).await?;
    xlarge_platform::identity::migrate(&handle).await?;
    xlarge_module_uom::migrate(&handle).await?;
    xlarge_module_uom::actions::seed(&handle).await?;
    xlarge_module_products::migrate(&handle).await?;
    xlarge_module_products::seed(&handle).await?;
    Ok(handle)
}

async fn product(handle: &Handle, sku: &str, barcode: Option<&str>) -> Result<Record> {
    actions::create(
        handle,
        NewRecord {
            sku: sku.into(),
            name: sku.into(),
            barcode: barcode.map(str::to_string),
            customs_code: None,
            unit: "PCS".into(),
            kind: None,
        },
    )
    .await
}

async fn attribute(
    handle: &Handle,
    name: &str,
    values: &[&str],
) -> Result<xlarge_module_products::model::Attribute> {
    variants::add_attribute(
        handle,
        NewAttribute {
            name: name.into(),
            values: values.iter().map(|value| value.to_string()).collect(),
            sequence: None,
        },
    )
    .await
}

fn values_of(attribute: &xlarge_module_products::model::Attribute) -> Vec<String> {
    attribute
        .values
        .iter()
        .map(|value| value.id.clone())
        .collect()
}

async fn signed_in(db: &Db, handle: &Handle, who: &str) -> Result<Ctx> {
    let grant = identity::sign_in(
        handle,
        &format!("{who}@acme.test"),
        "a long enough password",
    )
    .await?;
    Ctx::open(db, &Store::in_memory(), "acme", &grant.token).await
}

/// The default variant is the product itself: same code, same barcode, nothing
/// written on the product row.
#[tokio::test]
async fn a_new_product_has_one_default_variant_of_itself() -> Result<()> {
    let handle = ready().await?;
    let made = product(&handle, "TSHIRT", Some("8690000000017")).await?;
    let all = variants::live(&handle, &made.id, false).await?;
    assert_eq!(all.len(), 1, "one default variant, not a grid");
    assert_eq!(all[0].code, made.sku);
    assert_eq!(all[0].barcode.as_deref(), Some("8690000000017"));
    assert!(all[0].is_default);
    assert_eq!(all[0].price_extra, 0);
    assert_eq!(all[0].cost, 0);
    assert_eq!(made.variant_limit, 200);
    Ok(())
}

/// Attributes and their values are declared once, and a product says which of
/// them it varies by. Taking an attribute away from a product is refused while
/// a live variant names one of its values.
#[tokio::test]
async fn a_product_varies_by_the_attributes_it_names() -> Result<()> {
    let handle = ready().await?;
    let size = attribute(&handle, "Size", &["S", "M", "L"]).await?;
    assert_eq!(size.values.len(), 3);
    assert_eq!(
        size.values
            .iter()
            .map(|value| value.value.as_str())
            .collect::<Vec<_>>(),
        ["S", "M", "L"],
        "the order a person typed is the order shown"
    );
    let colour = attribute(&handle, "Colour", &["Red", "Blue"]).await?;

    // One name, whatever case it was typed in, inside the attribute.
    let taken = variants::add_attribute(
        &handle,
        NewAttribute {
            name: "colour".into(),
            values: vec!["Green".into()],
            sequence: None,
        },
    )
    .await;
    assert_eq!(
        taken.expect_err("a duplicate attribute name").code,
        "products.attribute_taken"
    );

    let blue = colour
        .values
        .iter()
        .find(|value| value.value == "Blue")
        .expect("Blue")
        .id
        .clone();
    let twice = variants::add_attribute_value(
        &handle,
        NewAttributeValue {
            attribute: colour.id.clone(),
            value: "blue".into(),
            sequence: None,
        },
    )
    .await;
    assert_eq!(
        twice.expect_err("the same value in another case").code,
        "products.attribute_value_taken"
    );

    let made = product(&handle, "TSHIRT", None).await?;
    let updated = variants::set_on_product(
        &handle,
        ProductAttributes {
            id: made.id.clone(),
            version: made.version,
            attributes: vec![size.id.clone(), colour.id.clone()],
        },
    )
    .await?;
    assert_eq!(updated.version, made.version + 1);
    assert_eq!(
        variants::of_product(&handle, &made.id).await?,
        vec![size.id.clone(), colour.id.clone()]
    );

    // A variant of a value the product does not vary by is refused.
    let s = values_of(&size)[0].clone();
    let not_here = product(&handle, "MUG", None).await?;
    let err = variants::first_use(
        &handle,
        VariantPick {
            product: not_here.id.clone(),
            values: vec![s.clone()],
        },
    )
    .await;
    assert_eq!(
        err.expect_err("size is not one of the mug's attributes")
            .code,
        "products.attribute_not_on_product"
    );

    // A live variant of the product holds its attribute in place.
    let variant = variants::first_use(
        &handle,
        VariantPick {
            product: made.id.clone(),
            values: vec![s, blue],
        },
    )
    .await?;
    let current = actions::get(&handle, &made.id).await?;
    let err = variants::set_on_product(
        &handle,
        ProductAttributes {
            id: made.id.clone(),
            version: current.version,
            attributes: vec![colour.id.clone()],
        },
    )
    .await;
    assert_eq!(
        err.expect_err("a live variant still names a size").code,
        "products.attribute_in_use"
    );

    // Archiving the variant lets the attribute go, and an archived attribute
    // cannot be put back on a product.
    variants::archive_variant(&handle, &variant.id, variant.version).await?;
    let current = actions::get(&handle, &made.id).await?;
    variants::set_on_product(
        &handle,
        ProductAttributes {
            id: made.id.clone(),
            version: current.version,
            attributes: vec![colour.id.clone()],
        },
    )
    .await?;
    assert_eq!(
        variants::of_product(&handle, &made.id).await?,
        vec![colour.id.clone()]
    );
    variants::archive_attribute(&handle, &colour.id, colour.version).await?;
    let current = actions::get(&handle, &made.id).await?;
    let err = variants::set_on_product(
        &handle,
        ProductAttributes {
            id: made.id.clone(),
            version: current.version,
            attributes: vec![colour.id.clone()],
        },
    )
    .await;
    assert_eq!(
        err.expect_err("an archived attribute").code,
        "products.attribute_archived"
    );
    Ok(())
}

/// A combination is written the first time it is used, and not again; the one
/// past the product's limit is refused, with the limit the product says.
#[tokio::test]
async fn a_variant_is_written_when_first_used_and_the_limit_refuses_more() -> Result<()> {
    let handle = ready().await?;
    let size = attribute(&handle, "Size", &["S", "M"]).await?;
    let colour = attribute(&handle, "Colour", &["Red", "Blue"]).await?;
    let made = product(&handle, "TSHIRT-B", None).await?;
    variants::set_on_product(
        &handle,
        ProductAttributes {
            id: made.id.clone(),
            version: made.version,
            attributes: vec![size.id.clone(), colour.id.clone()],
        },
    )
    .await?;

    // Two variants besides the default, for this test.
    handle
        .conn()
        .query(
            "UPDATE type::record('product', $id)
             SET variant_limit = 2, version = version + 1",
        )
        .bind(("id", made.id.clone()))
        .await?
        .check()
        .map_err(xlarge_platform::error::AppError::from)?;

    let s = values_of(&size)[0].clone();
    let red = values_of(&colour)[0].clone();
    let m = values_of(&size)[1].clone();
    let blue = values_of(&colour)[1].clone();

    let first = variants::first_use(
        &handle,
        VariantPick {
            product: made.id.clone(),
            values: vec![s.clone(), red.clone()],
        },
    )
    .await?;
    assert_eq!(first.code, "TSHIRT-B-S-Red");
    assert!(first.values.iter().any(|value| value.value == "S"));
    let again = variants::first_use(
        &handle,
        VariantPick {
            product: made.id.clone(),
            values: vec![red.clone(), s.clone()],
        },
    )
    .await?;
    assert_eq!(
        again.id, first.id,
        "the order of values is not a second variant"
    );
    assert_eq!(variants::live(&handle, &made.id, false).await?.len(), 2);

    let past = variants::first_use(
        &handle,
        VariantPick {
            product: made.id.clone(),
            values: vec![m.clone(), blue.clone()],
        },
    )
    .await;
    assert_eq!(
        past.expect_err("the limit is two, and the default plus one is two")
            .code,
        "products.variant_limit"
    );

    // With room, a variant carries its own code, barcode and whole kuruş.
    handle
        .conn()
        .query(
            "UPDATE type::record('product', $id)
             SET variant_limit = 3, version = version + 1",
        )
        .bind(("id", made.id.clone()))
        .await?
        .check()
        .map_err(xlarge_platform::error::AppError::from)?;
    let written = variants::add_variant(
        &handle,
        NewVariant {
            product: made.id.clone(),
            code: Some("TS-M-BLUE".into()),
            barcode: Some("8690000000024".into()),
            values: vec![m.clone(), blue.clone()],
            price_extra: Some(2_500),
            cost: Some(1_200),
        },
    )
    .await?;
    assert_eq!(written.code, "TS-M-BLUE");
    assert_eq!(written.barcode.as_deref(), Some("8690000000024"));
    assert_eq!(written.price_extra, 2_500);
    assert_eq!(written.cost, 1_200);

    let same = variants::add_variant(
        &handle,
        NewVariant {
            product: made.id.clone(),
            code: Some("OTHER".into()),
            barcode: None,
            values: vec![blue.clone(), m.clone()],
            price_extra: None,
            cost: None,
        },
    )
    .await;
    assert_eq!(
        same.expect_err("this combination is already written").code,
        "products.variant_exists"
    );

    // A variant names one value per attribute.
    let twice = variants::first_use(
        &handle,
        VariantPick {
            product: made.id.clone(),
            values: vec![s.clone(), m.clone()],
        },
    )
    .await;
    assert_eq!(
        twice.expect_err("two sizes, no colour").code,
        "products.variant_attribute_twice"
    );

    let not_here = not_varying(&handle).await?;
    let not_here = variants::first_use(
        &handle,
        VariantPick {
            product: not_here,
            values: vec![s],
        },
    )
    .await;
    assert_eq!(
        not_here
            .expect_err("the plain product varies by nothing")
            .code,
        "products.attribute_not_on_product"
    );
    Ok(())
}

async fn not_varying(handle: &Handle) -> Result<String> {
    Ok(product(handle, "PLAIN", None).await?.id)
}

/// An old product gains one default variant and reads exactly as it did: same
/// SKU, barcode and version, and no data moves (spec 187).
#[tokio::test]
async fn an_old_product_reads_the_same_after_the_migration() -> Result<()> {
    let handle = ready().await?;
    let mut response = handle
        .conn()
        .query("SELECT VALUE record::id(id) FROM uom WHERE code = 'PCS' LIMIT 1")
        .await
        .map_err(xlarge_platform::error::AppError::from)?;
    let unit: Option<String> = response
        .take(0)
        .map_err(xlarge_platform::error::AppError::from)?;
    let unit = unit.expect("PCS is seeded");

    // A row written the way the workspace held it before this module had
    // variants: no variant table row behind it.
    let id = "legacy1";
    handle
        .conn()
        .query(
            "CREATE type::record('product', $id) SET
                 sku = 'OLD-1', name = 'Old product', barcode = '8690000000031',
                 unit = type::record('uom', $unit)",
        )
        .bind(("id", id))
        .bind(("unit", unit))
        .await
        .map_err(xlarge_platform::error::AppError::from)?
        .check()
        .map_err(xlarge_platform::error::AppError::from)?;

    let before = actions::get(&handle, id).await?;
    assert!(variants::live(&handle, id, true).await?.is_empty());
    assert_eq!(xlarge_module_products::seed(&handle).await?, Some(1));

    let after = actions::get(&handle, id).await?;
    assert_eq!(after.sku, before.sku);
    assert_eq!(after.name, before.name);
    assert_eq!(after.barcode, before.barcode);
    assert_eq!(after.unit, before.unit);
    assert_eq!(after.version, before.version, "nothing was written on it");
    assert_eq!(after.archived, before.archived);

    let made = variants::live(&handle, id, true).await?;
    assert_eq!(made.len(), 1);
    assert_eq!(made[0].code, before.sku);
    assert_eq!(made[0].barcode, before.barcode);
    assert!(made[0].is_default);

    // Running it again is a no-op, which is what makes it safe at every boot.
    assert_eq!(xlarge_module_products::seed(&handle).await?, None);
    assert_eq!(variants::live(&handle, id, true).await?.len(), 1);
    Ok(())
}

/// A page of variants narrows to one product and leaves archived rows out
/// unless asked.
#[tokio::test]
async fn a_variant_list_pages_for_one_product() -> Result<()> {
    let handle = ready().await?;
    let size = attribute(&handle, "Size", &["S"]).await?;
    let made = product(&handle, "CAP", None).await?;
    variants::set_on_product(
        &handle,
        ProductAttributes {
            id: made.id.clone(),
            version: made.version,
            attributes: vec![size.id.clone()],
        },
    )
    .await?;
    let only = values_of(&size)[0].clone();
    let variant = variants::first_use(
        &handle,
        VariantPick {
            product: made.id.clone(),
            values: vec![only],
        },
    )
    .await?;
    variants::archive_variant(&handle, &variant.id, variant.version).await?;
    product(&handle, "HOODIE", None).await?;

    let listed = variants::list(
        &handle,
        Page::default(),
        VariantFilter {
            product: Some(made.id.clone()),
            include_archived: false,
        },
    )
    .await?;
    assert_eq!(listed.rows.len(), 1, "the default variant only");
    assert!(listed.rows[0].is_default);
    let all = variants::list(
        &handle,
        Page::default(),
        VariantFilter {
            product: Some(made.id.clone()),
            include_archived: true,
        },
    )
    .await?;
    assert_eq!(all.rows.len(), 2);
    Ok(())
}

/// The door asks for `products.read` before showing a variant and
/// `products.write` before changing one; a staff member may look and not write.
#[tokio::test]
async fn only_a_writer_may_change_attributes_or_variants() -> Result<()> {
    let db = Db::in_memory().await?;
    tenant::create(
        &db,
        tenant::NewTenant {
            key: "acme".into(),
            name: "Acme".into(),
            timezone: None,
            base_currency: None,
            state: None,
        },
    )
    .await?;
    let handle = db.tenant(&TenantId::parse("acme")?).await?;
    identity::migrate(&handle).await?;
    xlarge_module_uom::migrate(&handle).await?;
    xlarge_module_uom::actions::seed(&handle).await?;
    xlarge_module_products::migrate(&handle).await?;
    xlarge_platform::entitlement::grant(&db, "acme", "products", Some("for a test".into()), None)
        .await?;
    for (email, role) in [
        ("owner@acme.test", Role::Owner),
        ("staff@acme.test", Role::Staff),
    ] {
        identity::create_user(
            &handle,
            NewUser {
                email: email.into(),
                name: email.into(),
                role,
                password: Some("a long enough password".into()),
            },
        )
        .await?;
    }
    let mut registry = Registry::new();
    registry.add(actions::definitions())?;
    let owner = signed_in(&db, &handle, "owner").await?;
    let staff = signed_in(&db, &handle, "staff").await?;

    let made = registry
        .call(
            &owner,
            "products.add_attribute",
            json!({"name": "Size", "values": ["S"]}),
        )
        .await?;
    let err = registry
        .call(&staff, "products.add_attribute", json!({"name": "Colour"}))
        .await
        .expect_err("staff may not write products");
    assert_eq!(err.code, "action.not_allowed");
    registry
        .call(&staff, "products.attributes", json!({}))
        .await?;

    let product = registry
        .call(
            &owner,
            "products.create",
            json!({"sku": "GATE-1", "name": "Gate", "unit": "PCS"}),
        )
        .await?;
    let err = registry
        .call(
            &staff,
            "products.add_variant",
            json!({"product": product["id"], "values": [made["values"][0]["id"]]}),
        )
        .await
        .expect_err("staff may not write a variant");
    assert_eq!(err.code, "action.not_allowed");

    let listed: Value = registry
        .call(
            &staff,
            "products.variants",
            json!({"product": product["id"]}),
        )
        .await?;
    assert_eq!(listed["rows"].as_array().map(Vec::len), Some(1));
    Ok(())
}

/// Another module names a variant through what this one publishes: the
/// default when none is asked, the asked one when it belongs, and nothing
/// when it belongs to somebody else (spec 187).
#[tokio::test]
async fn a_line_asks_for_a_variant_through_the_port() -> Result<()> {
    use xlarge_module_products::published;
    let handle = ready().await?;
    let size = attribute(&handle, "Size", &["M"]).await?;
    let made = product(&handle, "SHIRT", None).await?;
    variants::set_on_product(
        &handle,
        ProductAttributes {
            id: made.id.clone(),
            version: made.version,
            attributes: vec![size.id.clone()],
        },
    )
    .await?;
    let medium = variants::add_variant(
        &handle,
        NewVariant {
            product: made.id.clone(),
            code: None,
            barcode: None,
            values: values_of(&size),
            price_extra: Some(1_500),
            cost: Some(800),
        },
    )
    .await?;
    assert_eq!(medium.price_extra, 1_500);

    let default = published::default_variant(&handle, &made.id)
        .await?
        .expect("every product has a default");
    assert!(default.is_default);
    assert_eq!(default.product, made.id);
    assert_eq!(default.price_extra, 0);

    let named = published::variant_for(&handle, &made.id, Some(&medium.id))
        .await?
        .expect("the asked variant");
    assert_eq!(named.id, medium.id);
    assert_eq!(named.price_extra, 1_500);
    assert!(!named.is_default);

    let other = product(&handle, "HAT", None).await?;
    assert!(
        published::variant_for(&handle, &other.id, Some(&medium.id))
            .await?
            .is_none(),
        "a variant of the shirt is not a variant of the hat"
    );
    Ok(())
}

/// A picker types a piece of the code, in the wrong case, and a sentence no
/// row holds. The list has to answer both, or the receipt form's box looks
/// like it searches and does not (spec 187).
#[tokio::test]
async fn a_variant_list_is_searched_by_its_code() -> Result<()> {
    let handle = ready().await?;
    let size = attribute(&handle, "Size", &["M", "S"]).await?;
    let made = product(&handle, "SHIRT", None).await?;
    variants::set_on_product(
        &handle,
        ProductAttributes {
            id: made.id.clone(),
            version: made.version,
            attributes: vec![size.id.clone()],
        },
    )
    .await?;
    let medium_value = size
        .values
        .iter()
        .find(|value| value.value == "M")
        .expect("M");
    let medium = variants::add_variant(
        &handle,
        NewVariant {
            product: made.id.clone(),
            code: Some("SHIRT-M".into()),
            barcode: None,
            values: vec![medium_value.id.clone()],
            price_extra: None,
            cost: None,
        },
    )
    .await?;

    let found = variants::list(
        &handle,
        Page {
            query: Some("shirt-m".into()),
            ..Page::default()
        },
        VariantFilter::default(),
    )
    .await?;
    assert_eq!(found.rows.len(), 1);
    assert_eq!(found.rows[0].id, medium.id);

    let none = variants::list(
        &handle,
        Page {
            query: Some("no row holds this".into()),
            ..Page::default()
        },
        VariantFilter::default(),
    )
    .await?;
    assert!(none.rows.is_empty());
    Ok(())
}

fn change(value: Value) -> Change {
    serde_json::from_value(value).expect("a change")
}

fn the_default(
    rows: &[xlarge_module_products::model::Variant],
) -> &xlarge_module_products::model::Variant {
    rows.iter()
        .find(|row| row.is_default)
        .expect("the default variant")
}

/// A product's barcode and its default variant's are one barcode. The variant
/// code stays the SKU, and a change that does not name the barcode leaves it.
#[tokio::test]
async fn a_changed_barcode_is_written_on_the_default_variant() -> Result<()> {
    let handle = ready().await?;
    let size = attribute(&handle, "Size", &["S"]).await?;
    let made = product(&handle, "TSHIRT-C", Some("8690000000017")).await?;
    variants::set_on_product(
        &handle,
        ProductAttributes {
            id: made.id.clone(),
            version: made.version,
            attributes: vec![size.id.clone()],
        },
    )
    .await?;
    let other = variants::add_variant(
        &handle,
        NewVariant {
            product: made.id.clone(),
            code: Some("TSHIRT-C-S".into()),
            barcode: Some("8690000000093".into()),
            values: values_of(&size),
            price_extra: None,
            cost: None,
        },
    )
    .await?;
    assert_eq!(other.barcode.as_deref(), Some("8690000000093"));
    let current = actions::get(&handle, &made.id).await?;

    let changed = actions::update(
        &handle,
        &made.id,
        change(json!({ "version": current.version, "barcode": "8690000000024" })),
    )
    .await?;
    assert_eq!(changed.barcode.as_deref(), Some("8690000000024"));
    let rows = variants::live(&handle, &made.id, false).await?;
    let default = the_default(&rows);
    assert_eq!(default.barcode.as_deref(), Some("8690000000024"));
    assert_eq!(
        default.code, "TSHIRT-C",
        "the SKU cannot change, so the code stays"
    );

    let taken = actions::update(
        &handle,
        &made.id,
        change(json!({ "version": changed.version, "barcode": "8690000000093" })),
    )
    .await
    .expect_err("another variant already answers to that barcode");
    assert_eq!(taken.code, "products.scan_code_taken");
    let kept = actions::get(&handle, &made.id).await?;
    assert_eq!(
        kept.barcode.as_deref(),
        Some("8690000000024"),
        "the product keeps its barcode when the default variant cannot take the new one"
    );
    assert_eq!(
        the_default(&variants::live(&handle, &made.id, false).await?)
            .barcode
            .as_deref(),
        Some("8690000000024")
    );

    let cleared = actions::update(
        &handle,
        &made.id,
        change(json!({ "version": kept.version, "barcode": serde_json::Value::Null })),
    )
    .await?;
    assert_eq!(cleared.barcode, None);
    assert_eq!(
        the_default(&variants::live(&handle, &made.id, false).await?).barcode,
        None
    );

    let renamed = actions::update(
        &handle,
        &made.id,
        change(json!({ "version": cleared.version, "name": "Tee" })),
    )
    .await?;
    assert_eq!(renamed.name, "Tee");
    assert_eq!(
        the_default(&variants::live(&handle, &made.id, false).await?).barcode,
        None,
        "a change that does not name the barcode leaves the variant's"
    );
    Ok(())
}

/// Bringing a variant back counts, the same way creating one does. At the
/// limit the archived one stays archived.
#[tokio::test]
async fn a_restored_variant_is_refused_when_the_live_count_is_at_the_limit() -> Result<()> {
    let handle = ready().await?;
    let size = attribute(&handle, "Size", &["S", "M"]).await?;
    let made = product(&handle, "TSHIRT-D", None).await?;
    variants::set_on_product(
        &handle,
        ProductAttributes {
            id: made.id.clone(),
            version: made.version,
            attributes: vec![size.id.clone()],
        },
    )
    .await?;
    handle
        .conn()
        .query(
            "UPDATE type::record('product', $id)
             SET variant_limit = 2, version = version + 1",
        )
        .bind(("id", made.id.clone()))
        .await?
        .check()
        .map_err(xlarge_platform::error::AppError::from)?;

    let small = values_of(&size)[0].clone();
    let medium = values_of(&size)[1].clone();
    let first = variants::add_variant(
        &handle,
        NewVariant {
            product: made.id.clone(),
            code: Some("TSHIRT-D-S".into()),
            barcode: None,
            values: vec![small],
            price_extra: None,
            cost: None,
        },
    )
    .await?;
    let away = variants::archive_variant(&handle, &first.id, first.version).await?;
    assert!(away.archived);
    variants::add_variant(
        &handle,
        NewVariant {
            product: made.id.clone(),
            code: Some("TSHIRT-D-M".into()),
            barcode: None,
            values: vec![medium],
            price_extra: None,
            cost: None,
        },
    )
    .await?;
    assert_eq!(variants::live(&handle, &made.id, false).await?.len(), 2);

    let err = variants::restore_variant(&handle, &away.id, away.version)
        .await
        .expect_err("the live count is already the limit");
    assert_eq!(err.code, "products.variant_limit");
    let still = variants::get_variant(&handle, &away.id).await?;
    assert!(still.archived, "a refused restore leaves the variant away");
    assert_eq!(variants::live(&handle, &made.id, false).await?.len(), 2);
    Ok(())
}

/// A product's SKU and barcode, and a variant's code and barcode, are one
/// scan. The default variant may repeat its own product, and one product's
/// barcode may still be another's SKU. Anything else is a second answer for
/// the same label.
#[tokio::test]
async fn a_variant_code_and_a_product_code_are_one_scan() -> Result<()> {
    let handle = ready().await?;
    let size = attribute(&handle, "Size", &["S", "M"]).await?;
    let shirt = product(&handle, "SHIRT", Some("8690000000100")).await?;
    variants::set_on_product(
        &handle,
        ProductAttributes {
            id: shirt.id.clone(),
            version: shirt.version,
            attributes: vec![size.id.clone()],
        },
    )
    .await?;
    let small = values_of(&size)[0].clone();
    let medium = values_of(&size)[1].clone();

    // Another product's SKU, used as this variant's barcode.
    let valve = product(&handle, "VALVE-1", None).await?;
    let taken = variants::add_variant(
        &handle,
        NewVariant {
            product: shirt.id.clone(),
            code: Some("SHIRT-S".into()),
            barcode: Some(valve.sku.clone()),
            values: vec![small.clone()],
            price_extra: None,
            cost: None,
        },
    )
    .await;
    assert_eq!(
        taken.expect_err("a variant barcode that is a SKU").code,
        "products.scan_code_taken"
    );

    // Another product's barcode, used as this variant's code.
    let pump = product(&handle, "PUMP-1", Some("8690000000200")).await?;
    let taken = variants::add_variant(
        &handle,
        NewVariant {
            product: shirt.id.clone(),
            code: Some("8690000000200".into()),
            barcode: Some("8690000000300".into()),
            values: vec![small.clone()],
            price_extra: None,
            cost: None,
        },
    )
    .await;
    assert_eq!(
        taken
            .expect_err("a variant code that is a product barcode")
            .code,
        "products.scan_code_taken"
    );

    let sized = variants::add_variant(
        &handle,
        NewVariant {
            product: shirt.id.clone(),
            code: Some("SHIRT-S".into()),
            barcode: Some("8690000000300".into()),
            values: vec![small],
            price_extra: None,
            cost: None,
        },
    )
    .await?;

    // The other way: a product barcode that a variant code already answers.
    let hat = product(&handle, "HAT-1", None).await?;
    let moved = actions::update(
        &handle,
        &hat.id,
        change(json!({ "version": hat.version, "barcode": "SHIRT-S" })),
    )
    .await;
    assert_eq!(
        moved
            .expect_err("a product barcode that is a variant code")
            .code,
        "products.scan_code_taken"
    );
    assert_eq!(actions::get(&handle, &hat.id).await?.barcode, None);

    // And a variant barcode that is another variant's code.
    let other = product(&handle, "CAP-1", None).await?;
    variants::set_on_product(
        &handle,
        ProductAttributes {
            id: other.id.clone(),
            version: other.version,
            attributes: vec![size.id.clone()],
        },
    )
    .await?;
    let crossed = variants::add_variant(
        &handle,
        NewVariant {
            product: other.id.clone(),
            code: Some("CAP-M".into()),
            barcode: Some("SHIRT-S".into()),
            values: vec![medium],
            price_extra: None,
            cost: None,
        },
    )
    .await;
    assert_eq!(
        crossed
            .expect_err("a variant barcode that is a variant code")
            .code,
        "products.scan_code_taken"
    );

    // The variant's own code is the product, and the answer names the variant.
    let scanned = actions::scan(&handle, "SHIRT-S").await?;
    assert_eq!(scanned.sku, "SHIRT");
    assert_eq!(scanned.scanned_variant.as_deref(), Some(sized.id.as_str()));
    let by_barcode = actions::scan(&handle, "8690000000300").await?;
    assert_eq!(
        by_barcode.scanned_variant.as_deref(),
        Some(sized.id.as_str())
    );
    let by_sku = actions::scan(&handle, "SHIRT").await?;
    assert!(
        by_sku.scanned_variant.is_none(),
        "the product's own SKU is not a variant scan"
    );
    let found = published::by_sku_or_barcode(&handle, "8690000000300").await?;
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].id, shirt.id);
    assert_eq!(found[0].variant.as_deref(), Some(sized.id.as_str()));
    let by_code = published::by_sku_or_barcode(&handle, "SHIRT-S").await?;
    assert_eq!(by_code.len(), 1);
    assert_eq!(by_code[0].variant.as_deref(), Some(sized.id.as_str()));

    // What was already true stays true: a barcode may be another product's SKU.
    actions::create(
        &handle,
        NewRecord {
            sku: pump.barcode.clone().expect("the pump's barcode"),
            name: "The other valve".into(),
            barcode: Some(pump.sku.clone()),
            customs_code: None,
            unit: "PCS".into(),
            kind: None,
        },
    )
    .await?;
    let scanned_pump = actions::scan(&handle, &pump.sku).await?;
    assert_eq!(scanned_pump.sku, "8690000000200");
    Ok(())
}
