use xlarge_platform::context::Ctx;
use xlarge_platform::db::Handle;
use xlarge_platform::error::{AppError, Result};
use xlarge_platform::ids;
use xlarge_platform::page::{Cursor, Listing, Page};

use crate::model::{Account, AccountChange, AccountFilter, NewAccount};

use super::{ACCOUNT_FIELDS, KINDS, tidy};

pub async fn account(handle: &Handle, id: &str) -> Result<Account> {
    let mut response = handle
        .conn()
        .query(format!(
            "SELECT {ACCOUNT_FIELDS} FROM type::record('account', $id)"
        ))
        .bind(("id", id.trim().to_string()))
        .await
        .map_err(AppError::from)?;
    let found: Option<Account> = response.take(0).map_err(AppError::from)?;
    found.ok_or_else(|| AppError::not_found("accounting.no_such_account").on_field("id"))
}

/// An account by its code: `120`.
pub async fn by_code(handle: &Handle, code: &str) -> Result<Option<Account>> {
    let mut response = handle
        .conn()
        .query(format!(
            "SELECT {ACCOUNT_FIELDS} FROM account WHERE code = $code LIMIT 1"
        ))
        .bind(("code", code.trim().to_ascii_uppercase()))
        .await
        .map_err(AppError::from)?;
    let found: Vec<Account> = response.take(0).map_err(AppError::from)?;
    Ok(found.into_iter().next())
}

/// A page of accounts by code: those in use, or every one when asked.
pub async fn accounts(
    handle: &Handle,
    page: Page,
    filter: AccountFilter,
) -> Result<Listing<Account>> {
    let mut conditions: Vec<&'static str> = Vec::new();
    if tidy(filter.show).as_deref() != Some("all") {
        conditions.push("archived = false");
    }
    if page.searched().is_some() {
        conditions.push(
            "(fn::fold_key(code) CONTAINS fn::fold_key($query) OR fn::fold_key(name) CONTAINS fn::fold_key($query))",
        );
    }
    let binds = page.query_binds();
    xlarge_platform::page::read(
        handle,
        xlarge_platform::page::Source {
            table: "account",
            fields: ACCOUNT_FIELDS,
            order_by: "code",
            sort_key: xlarge_platform::page::SortKey::Text,
            newest_first: false,
            filter: &conditions,
        },
        &page,
        binds,
        |row: &Account| Cursor::at(row.code.clone(), row.id.clone()),
    )
    .await
}

pub async fn add_account(ctx: &Ctx, input: NewAccount) -> Result<Account> {
    let handle = ctx.handle();
    let code = input.code.trim().to_ascii_uppercase();
    let name =
        tidy(Some(input.name)).ok_or_else(|| AppError::new("field.required").on_field("name"))?;
    let kind = input.kind.trim().to_string();
    if !KINDS.contains(&kind.as_str()) {
        return Err(AppError::new("accounting.no_such_kind").on_field("kind"));
    }
    if by_code(handle, &code).await?.is_some() {
        return Err(AppError::conflict("accounting.code_taken")
            .with("code", &code)
            .on_field("code"));
    }
    let id = ids::new_id();
    handle
        .guarded(
            "CREATE type::record('account', $id) SET code = $code, name = $name, kind = $kind;",
        )
        .bind("id", id.clone())
        .bind("code", code)
        .bind("name", name)
        .bind("kind", kind)
        .run()
        .await
        .map_err(|err| {
            if err.code == "db.invalid" || err.code.contains("matches") {
                AppError::new("accounting.bad_code").on_field("code")
            } else {
                err
            }
        })?;
    account(handle, &id).await
}

/// Its name changed, or archived and restored.
pub async fn update_account(ctx: &Ctx, change: AccountChange) -> Result<Account> {
    let handle = ctx.handle();
    let found = account(handle, &change.id).await?;
    if found.version != change.version {
        return Err(AppError::conflict("accounting.stale").on_field("version"));
    }
    handle
        .guarded(format!(
            "LET $changed = (UPDATE type::record('account', $id) SET name = $name ?? name,
                 archived = $archived ?? archived, version = version + 1
             WHERE version = $version RETURN VALUE id);
             IF array::len($changed) = 0 {{ THROW '{MOVED}' }};"
        ))
        .bind("id", found.id.clone())
        .bind("name", tidy(change.name))
        .bind("archived", change.archived)
        .bind("version", change.version)
        .run()
        .await?;
    account(handle, &found.id).await
}

/// What a write answers when its row moved after it was read: its version is
/// no longer the one the person saw, and nothing was changed (spec 071).
pub(crate) const MOVED: &str = r#"{"code":"accounting.stale","field":"version"}"#;

/// The accounts a workspace starts with: the Turkish uniform chart. Sown
/// again, only a code that is missing is added, and a name already set stays
/// (docs/invariants.md 443, 447).
pub async fn seed(handle: &Handle) -> Result<usize> {
    Ok(crate::chart::load(handle, crate::chart::TEMPLATE)
        .await?
        .added)
}
