//! The workspace's expense categories (spec 113, decision 3): six sown, each
//! with the expense account it posts to (770 unless the owner says), and the
//! owner's to rename, send elsewhere, add to and put away.

use xlarge_platform::db::Handle;
use xlarge_platform::error::{AppError, Result};
use xlarge_platform::page::{Listing, Page};
use xlarge_platform::wire::tidy;

use crate::model::{Category, CategoryChange, NewCategory};

/// The categories every workspace starts with, by key; their names are the
/// dictionary's (`expense.category.travel`).
pub const SOWN: [&str; 6] = [
    "travel",
    "meals",
    "accommodation",
    "fuel",
    "office",
    "other",
];

/// Where an expense is posted when nobody says: general administrative
/// expenses.
pub const ACCOUNT: &str = "770";

/// Where a receipt read lands until its person says otherwise.
pub const READ_INTO: &str = "other";

const FIELDS: &str =
    "record::id(id) AS id, name, account, position, archived, reinvoice_product, version";

/// The six, each only where it is not there yet, so sowing again makes
/// nothing more.
pub async fn sow(handle: &Handle) -> Result<usize> {
    let sown: Vec<serde_json::Value> = SOWN
        .iter()
        .enumerate()
        .map(|(at, key)| {
            serde_json::json!({
                "key": key,
                "name": format!("expense.category.{key}"),
                "position": at + 1,
            })
        })
        .collect();
    handle
        .guarded(
            "FOR $one IN $sown {
                 IF array::len(SELECT VALUE id FROM type::record('expense_category', $one.key)) = 0 {
                     CREATE type::record('expense_category', $one.key) SET name = $one.name,
                         account = $account, position = $one.position;
                 };
             };",
        )
        .bind("sown", sown)
        .bind("account", ACCOUNT)
        .run()
        .await?;
    Ok(SOWN.len())
}

/// An account of the chart, by its code: `770`, `770.01`.
pub fn an_account(code: &str, field: &str) -> Result<()> {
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
        Ok(())
    } else {
        Err(AppError::new("expense.bad_account")
            .with("code", code)
            .on_field(field))
    }
}

/// Every category, those in use first in their order, for the owner's list.
pub async fn all(handle: &Handle) -> Result<Vec<Category>> {
    let mut found = handle
        .conn()
        .query(format!(
            "SELECT {FIELDS} FROM expense_category ORDER BY archived, position, name"
        ))
        .await
        .map_err(AppError::from)?;
    found.take(0).map_err(AppError::from)
}

/// The categories a line may be given, for its picker.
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
            "SELECT {FIELDS} FROM type::record('expense_category', $id)"
        ))
        .bind(("id", id.trim().to_string()))
        .await
        .map_err(AppError::from)?;
    let one: Option<Category> = found.take(0).map_err(AppError::from)?;
    one.ok_or_else(|| AppError::not_found("expense.no_such_category").with("category", id))
}

/// A category in use, by its id or its name (a sown one's dictionary code
/// too): its id.
pub async fn named(handle: &Handle, named: &str) -> Result<String> {
    let named = named.trim().trim_start_matches("expense_category:");
    let found = all(handle)
        .await?
        .into_iter()
        .find(|category| category.id == named || category.name.eq_ignore_ascii_case(named));
    match found {
        Some(category) if !category.archived => Ok(category.id),
        Some(_) => Err(AppError::new("expense.category_archived").on_field("category")),
        None => Err(AppError::not_found("expense.no_such_category")
            .with("category", named)
            .on_field("category")),
    }
}

/// A new category, posting where the owner says (770 unless they do).
pub async fn add(handle: &Handle, input: NewCategory) -> Result<Category> {
    let name = tidy(Some(input.name))
        .ok_or_else(|| AppError::new("expense.name_needed").on_field("name"))?;
    let account = tidy(input.account).unwrap_or_else(|| ACCOUNT.to_string());
    an_account(&account, "account")?;
    let id = xlarge_platform::ids::new_id();
    handle
        .guarded(
            "IF array::len(SELECT VALUE id FROM expense_category WHERE name = $name) > 0 {
                 THROW '{\"code\":\"expense.category_taken\",\"field\":\"name\"}'
             };
             CREATE type::record('expense_category', $id) SET name = $name, account = $account,
                 position = 100 + array::len(SELECT VALUE id FROM expense_category);",
        )
        .bind("id", &id)
        .bind("name", name)
        .bind("account", account)
        .run()
        .await?;
    get(handle, &id).await
}

/// A product by the SKU or the id a person typed. The category keeps the SKU.
async fn a_product(handle: &Handle, named: &str) -> Result<String> {
    if let Some(found) = xlarge_module_products::published::by_sku(handle, named).await? {
        return Ok(found.sku);
    }
    if let Some(found) = xlarge_module_products::published::by_id(handle, named).await? {
        return Ok(found.sku);
    }
    Err(AppError::not_found("expense.no_such_product")
        .with("product", named)
        .on_field("reinvoiceProduct"))
}

/// A category renamed, sent to another account, or given the sales product a
/// re-invoiced expense is written as (spec 178, A40). What was already posted
/// stays where it went. An empty product clears it; one left out stays.
pub async fn update(handle: &Handle, change: CategoryChange) -> Result<Category> {
    let was = get(handle, &change.id).await?;
    let account = tidy(change.account);
    if let Some(account) = &account {
        an_account(account, "account")?;
    }
    // Absent leaves the product. Blank clears it. A SKU or an id sets it.
    // The bound product is always a string: a NONE bind is not a value the
    // statement can name, and the refusal would arrive unnamed.
    let (set_product, sku) = match change.reinvoice_product.as_deref().map(str::trim) {
        None => (false, String::new()),
        Some("") => (true, String::new()),
        Some(named) => (true, a_product(handle, named).await?),
    };
    handle
        .guarded(
            "LET $changed = (UPDATE type::record('expense_category', $id) SET
                 name = $name ?? name, account = $account ?? account,
                 reinvoice_product = IF $set_product THEN
                     (IF $sku = '' THEN NONE ELSE $sku END)
                 ELSE reinvoice_product END,
                 version = version + 1
                 WHERE version = $version RETURN VALUE id);
             IF array::len($changed) = 0 { THROW '{\"code\":\"expense.stale\",\"field\":\"version\"}' };",
        )
        .bind("id", &was.id)
        .bind("version", change.version.unwrap_or(was.version))
        .bind("name", tidy(change.name))
        .bind("account", account)
        .bind("set_product", set_product)
        .bind("sku", sku)
        .run()
        .await?;
    get(handle, &was.id).await
}

/// Put away, or brought back: a line already naming it keeps it.
pub async fn set_archived(handle: &Handle, id: &str, archived: bool) -> Result<Category> {
    let was = get(handle, id).await?;
    if was.archived == archived {
        return Ok(was);
    }
    handle
        .guarded(
            "UPDATE type::record('expense_category', $id) SET archived = $archived,
                 version = version + 1;",
        )
        .bind("id", &was.id)
        .bind("archived", archived)
        .run()
        .await?;
    get(handle, &was.id).await
}
