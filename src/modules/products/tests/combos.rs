//! A combo is chosen from groups, and its price splits in whole kuruş (spec 178).

use xlarge_module_products::actions;
use xlarge_module_products::combos::{self, ComboDraft, ComboPick, GroupDraft};
use xlarge_module_products::model::NewRecord;
use xlarge_platform::db::{Db, Handle, TenantId};
use xlarge_platform::error::Result;

async fn ready() -> Result<Handle> {
    let db = Db::in_memory().await?;
    let handle = db.tenant(&TenantId::parse("acme")?).await?;
    xlarge_platform::identity::migrate(&handle).await?;
    xlarge_module_uom::migrate(&handle).await?;
    xlarge_module_uom::actions::seed(&handle).await?;
    xlarge_module_products::migrate(&handle).await?;
    Ok(handle)
}

async fn product(handle: &Handle, sku: &str) -> Result<xlarge_module_products::model::Record> {
    actions::create(
        handle,
        NewRecord {
            sku: sku.into(),
            name: sku.into(),
            barcode: None,
            customs_code: None,
            unit: "PCS".into(),
            kind: None,
        },
    )
    .await
}

#[tokio::test]
async fn a_combo_is_chosen_from_its_groups_and_a_new_set_replaces_them() -> Result<()> {
    let handle = ready().await?;
    let meal = product(&handle, "MEAL").await?;
    let cola = product(&handle, "COLA").await?;
    let tea = product(&handle, "TEA").await?;
    let fries = product(&handle, "FRIES").await?;
    let cake = product(&handle, "CAKE").await?;

    let saved = combos::set(
        &handle,
        ComboDraft {
            product: meal.id.clone(),
            version: meal.version,
            groups: vec![
                GroupDraft {
                    name: " Drink ".into(),
                    pick: Some(1),
                    products: vec![cola.id.clone(), tea.id.clone()],
                },
                GroupDraft {
                    name: "Side".into(),
                    pick: None,
                    products: vec![fries.id.clone()],
                },
                GroupDraft {
                    name: "Sweet".into(),
                    pick: Some(1),
                    products: vec![cake.id.clone()],
                },
            ],
        },
    )
    .await?;
    assert_eq!(saved.groups.len(), 3);
    assert_eq!(saved.groups[0].name, "Drink");
    assert_eq!(saved.groups[0].pick, 1);
    assert_eq!(saved.groups[1].pick, 1);

    let chosen = combos::chosen(
        &handle,
        &meal.id,
        &[
            ComboPick {
                group: saved.groups[0].id.clone(),
                products: vec![tea.id.clone()],
            },
            ComboPick {
                group: saved.groups[1].id.clone(),
                products: vec![fries.id.clone()],
            },
            ComboPick {
                group: saved.groups[2].id.clone(),
                products: vec![cake.id.clone()],
            },
        ],
    )
    .await?;
    assert_eq!(
        chosen,
        vec![tea.id.clone(), fries.id.clone(), cake.id.clone()]
    );

    let wrong = combos::chosen(
        &handle,
        &meal.id,
        &[
            ComboPick {
                group: saved.groups[0].id.clone(),
                products: vec![fries.id.clone()],
            },
            ComboPick {
                group: saved.groups[1].id.clone(),
                products: vec![fries.id.clone()],
            },
            ComboPick {
                group: saved.groups[2].id.clone(),
                products: vec![cake.id.clone()],
            },
        ],
    )
    .await;
    assert_eq!(
        wrong.expect_err("not a drink").code,
        "products.combo_choice"
    );

    let too_many = combos::set(
        &handle,
        ComboDraft {
            product: meal.id.clone(),
            version: meal.version,
            groups: vec![GroupDraft {
                name: "Drink".into(),
                pick: Some(2),
                products: vec![cola.id.clone()],
            }],
        },
    )
    .await;
    assert_eq!(
        too_many.expect_err("pick past the group").code,
        "products.combo_pick"
    );

    let stale = combos::set(
        &handle,
        ComboDraft {
            product: meal.id.clone(),
            version: meal.version,
            groups: vec![GroupDraft {
                name: "Only".into(),
                pick: Some(1),
                products: vec![cola.id.clone()],
            }],
        },
    )
    .await;
    assert_eq!(
        stale.expect_err("the first save moved the version").code,
        "products.stale"
    );

    let current = actions::get(&handle, &meal.id).await?;
    let replaced = combos::set(
        &handle,
        ComboDraft {
            product: meal.id.clone(),
            version: current.version,
            groups: vec![GroupDraft {
                name: "Only".into(),
                pick: Some(1),
                products: vec![cola.id],
            }],
        },
    )
    .await?;
    assert_eq!(replaced.groups.len(), 1);
    assert_eq!(replaced.groups[0].products.len(), 1);

    let itself = combos::set(
        &handle,
        ComboDraft {
            product: meal.id.clone(),
            version: current.version + 1,
            groups: vec![GroupDraft {
                name: "Loop".into(),
                pick: Some(1),
                products: vec![meal.id.clone()],
            }],
        },
    )
    .await;
    assert_eq!(
        itself.expect_err("a combo is not its own choice").code,
        "products.combo_choice"
    );
    Ok(())
}

/// Saving groups moves the product's version by one, with those groups. The
/// version the caller read is then stale, and the groups stay.
#[tokio::test]
async fn a_combo_save_moves_the_version_only_with_its_groups() -> Result<()> {
    let handle = ready().await?;
    let meal = product(&handle, "MEAL-V").await?;
    let cola = product(&handle, "COLA-V").await?;
    let tea = product(&handle, "TEA-V").await?;
    let before = actions::get(&handle, &meal.id).await?;

    let saved = combos::set(
        &handle,
        ComboDraft {
            product: meal.id.clone(),
            version: before.version,
            groups: vec![GroupDraft {
                name: "Drink".into(),
                pick: Some(1),
                products: vec![cola.id.clone()],
            }],
        },
    )
    .await?;
    assert_eq!(saved.groups.len(), 1);
    let after = actions::get(&handle, &meal.id).await?;
    assert_eq!(after.version, before.version + 1);

    let stale = combos::set(
        &handle,
        ComboDraft {
            product: meal.id.clone(),
            version: before.version,
            groups: vec![GroupDraft {
                name: "Other".into(),
                pick: Some(1),
                products: vec![tea.id.clone()],
            }],
        },
    )
    .await;
    assert_eq!(
        stale.expect_err("the save moved the version").code,
        "products.stale"
    );
    let still = combos::get(&handle, &meal.id).await?;
    assert_eq!(still.groups.len(), 1);
    assert_eq!(still.groups[0].name, "Drink");
    assert_eq!(still.groups[0].products, vec![cola.id]);
    let kept = actions::get(&handle, &meal.id).await?;
    assert_eq!(kept.version, after.version);
    Ok(())
}
