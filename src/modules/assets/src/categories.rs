//! The workspace's asset categories (spec 114, decision 2): five sown, each
//! with the account its assets stand on, the one their depreciation
//! accumulates on (257) and the one it is an expense of (770), the owner's to
//! rename, send elsewhere, add to and put away.

use xlarge_platform::db::Handle;
use xlarge_platform::error::{AppError, Result};
use xlarge_platform::page::{Listing, Page};
use xlarge_platform::wire::tidy;

use crate::model::{Category, CategoryChange, NewCategory};

/// The categories every workspace starts with, by key, and the account each
/// one's assets stand on.
pub const SOWN: [(&str, &str); 5] = [
    ("machinery", "253"),
    ("vehicles", "254"),
    ("furniture", "255"),
    ("computers", "255"),
    ("other", "255"),
];

pub const DEPRECIATION: &str = "257";
pub const EXPENSE: &str = "770";

const FIELDS: &str = "record::id(id) AS id, name, asset_account, depreciation_account, \
     expense_account, position, archived, version";

/// The five, each only where it is not there yet, so sowing again makes
/// nothing more.
pub async fn sow(handle: &Handle) -> Result<usize> {
    let sown: Vec<serde_json::Value> = SOWN
        .iter()
        .enumerate()
        .map(|(at, (key, account))| {
            serde_json::json!({
                "key": key,
                "name": format!("assets.category.{key}"),
                "account": account,
                "position": at + 1,
            })
        })
        .collect();
    handle
        .guarded(
            "FOR $one IN $sown {
                 IF array::len(SELECT VALUE id FROM type::record('asset_category', $one.key)) = 0 {
                     CREATE type::record('asset_category', $one.key) SET name = $one.name,
                         asset_account = $one.account, depreciation_account = $depreciation,
                         expense_account = $expense, position = $one.position;
                 };
             };",
        )
        .bind("sown", sown)
        .bind("depreciation", DEPRECIATION)
        .bind("expense", EXPENSE)
        .run()
        .await?;
    Ok(SOWN.len())
}

/// An account of the chart, by its code: `253`, `257.01`.
pub fn an_account(code: &str, field: &str) -> Result<String> {
    let code = code.trim().to_ascii_uppercase();
    let mut parts = code.split('.');
    let head = parts.next().unwrap_or_default();
    let fine = head.len() == 3
        && head.chars().all(|c| c.is_ascii_digit())
        && parts.all(|part| {
            (1..=6).contains(&part.len())
                && part
                    .chars()
                    .all(|c| c.is_ascii_digit() || c.is_ascii_uppercase())
        });
    if fine {
        Ok(code)
    } else {
        Err(AppError::new("assets.bad_account")
            .with("code", code)
            .on_field(field))
    }
}

fn account_or(code: Option<String>, default: &str, field: &str) -> Result<String> {
    match tidy(code) {
        Some(code) => an_account(&code, field),
        None => Ok(default.to_string()),
    }
}

fn account_if(code: Option<String>, field: &str) -> Result<Option<String>> {
    tidy(code).map(|code| an_account(&code, field)).transpose()
}

/// Every category, those in use first in their order.
pub async fn all(handle: &Handle) -> Result<Vec<Category>> {
    let mut found = handle
        .conn()
        .query(format!(
            "SELECT {FIELDS} FROM asset_category ORDER BY archived, position, name"
        ))
        .await
        .map_err(AppError::from)?;
    found.take(0).map_err(AppError::from)
}

/// The categories an asset may be given, for its picker.
pub async fn choices(handle: &Handle, page: &Page) -> Result<Listing<Category>> {
    let rows = all(handle)
        .await?
        .into_iter()
        .filter(|category| !category.archived)
        .filter(|category| {
            page.searched().is_none_or(|query| {
                xlarge_platform::i18n::fold_key(&category.name)
                    .contains(&xlarge_platform::i18n::fold_key(query))
            })
        })
        .collect();
    Ok(Listing {
        rows,
        next_cursor: None,
    })
}

pub async fn get(handle: &Handle, id: &str) -> Result<Category> {
    let mut found = handle
        .conn()
        .query(format!(
            "SELECT {FIELDS} FROM type::record('asset_category', $id)"
        ))
        .bind(("id", id.trim().to_string()))
        .await
        .map_err(AppError::from)?;
    let one: Option<Category> = found.take(0).map_err(AppError::from)?;
    one.ok_or_else(|| AppError::not_found("assets.no_such_category").with("category", id))
}

/// A category in use, by its id or its name: its id.
pub async fn named(handle: &Handle, named: &str) -> Result<String> {
    let named = named.trim().trim_start_matches("asset_category:");
    let found = all(handle)
        .await?
        .into_iter()
        .find(|category| category.id == named || category.name.eq_ignore_ascii_case(named));
    match found {
        Some(category) if !category.archived => Ok(category.id),
        Some(_) => Err(AppError::new("assets.category_archived").on_field("category")),
        None => Err(AppError::not_found("assets.no_such_category")
            .with("category", named)
            .on_field("category")),
    }
}

/// A new category, with its three accounts (255, 257 and 770 where not said).
pub async fn add(handle: &Handle, input: NewCategory) -> Result<Category> {
    let name = tidy(Some(input.name))
        .ok_or_else(|| AppError::new("assets.name_needed").on_field("name"))?;
    let asset_account = account_or(input.asset_account, "255", "assetAccount")?;
    let depreciation = account_or(
        input.depreciation_account,
        DEPRECIATION,
        "depreciationAccount",
    )?;
    let expense = account_or(input.expense_account, EXPENSE, "expenseAccount")?;
    let id = xlarge_platform::ids::new_id();
    handle
        .guarded(
            "IF array::len(SELECT VALUE id FROM asset_category WHERE name = $name) > 0 {
                 THROW '{\"code\":\"assets.category_taken\",\"field\":\"name\"}'
             };
             CREATE type::record('asset_category', $id) SET name = $name,
                 asset_account = $asset_account, depreciation_account = $depreciation,
                 expense_account = $expense,
                 position = 100 + array::len(SELECT VALUE id FROM asset_category);",
        )
        .bind("id", &id)
        .bind("name", name)
        .bind("asset_account", asset_account)
        .bind("depreciation", depreciation)
        .bind("expense", expense)
        .run()
        .await?;
    get(handle, &id).await
}

/// A category renamed or sent to other accounts, from then on: what was
/// already posted stays where it went.
pub async fn update(handle: &Handle, change: CategoryChange) -> Result<Category> {
    let was = get(handle, &change.id).await?;
    let asset_account = account_if(change.asset_account, "assetAccount")?;
    let depreciation = account_if(change.depreciation_account, "depreciationAccount")?;
    let expense = account_if(change.expense_account, "expenseAccount")?;
    handle
        .guarded(
            "LET $changed = (UPDATE type::record('asset_category', $id) SET
                 name = $name ?? name, asset_account = $asset_account ?? asset_account,
                 depreciation_account = $depreciation ?? depreciation_account,
                 expense_account = $expense ?? expense_account, version = version + 1
                 WHERE version = $version RETURN VALUE id);
             IF array::len($changed) = 0 { THROW '{\"code\":\"assets.stale\",\"field\":\"version\"}' };",
        )
        .bind("id", &was.id)
        .bind("version", change.version.unwrap_or(was.version))
        .bind("name", tidy(change.name))
        .bind("asset_account", asset_account)
        .bind("depreciation", depreciation)
        .bind("expense", expense)
        .run()
        .await?;
    get(handle, &was.id).await
}

/// Put away, or brought back: an asset already in it keeps it.
pub async fn set_archived(handle: &Handle, id: &str, archived: bool) -> Result<Category> {
    let was = get(handle, id).await?;
    if was.archived == archived {
        return Ok(was);
    }
    handle
        .guarded(
            "UPDATE type::record('asset_category', $id) SET archived = $archived,
                 version = version + 1;",
        )
        .bind("id", &was.id)
        .bind("archived", archived)
        .run()
        .await?;
    get(handle, &was.id).await
}
