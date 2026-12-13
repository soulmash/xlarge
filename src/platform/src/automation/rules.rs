use serde::{Deserialize, Serialize};
use serde_json::Value;
use surrealdb::types::SurrealValue;

use crate::context::Ctx;
use crate::error::{AppError, Result};
use crate::identity::{self, Role};
use crate::registry::{ActionDef, ActionKind, calling};

use super::core::armed;
use super::input::{page_of, rule_key};
use super::run::due;
use super::{Put, RemoveRule, SetRule, save};

pub async fn list(ctx: &Ctx, input: Value) -> Result<Value> {
    let page = page_of(input)?;
    if !armed(ctx).await {
        return Ok(serde_json::json!({ "rows": [] }));
    }
    let owners = managed_owners(ctx).await?;
    #[derive(Deserialize, SurrealValue)]
    struct Named {
        id: String,
        name: String,
        model: String,
        trigger: String,
        enabled: bool,
    }
    #[derive(Serialize)]
    #[serde(rename_all = "camelCase")]
    struct Shown {
        id: String,
        name: String,
        model: String,
        when: String,
        enabled: bool,
    }
    let listing = crate::page::read(
        ctx.handle(),
        crate::page::Source {
            table: "automation_rule",
            fields: "record::id(id) AS id, name, model, trigger, enabled",
            order_by: "name",
            sort_key: crate::page::SortKey::Text,
            newest_first: false,
            filter: &["record::id(owner) IN $owners"],
        },
        &page,
        vec![("owners", serde_json::json!(owners))],
        |row: &Named| crate::page::Cursor::at(row.name.clone(), row.id.clone()),
    )
    .await?;
    let shown = crate::page::Listing {
        rows: listing
            .rows
            .into_iter()
            .map(|rule| Shown {
                id: rule.id,
                name: rule.name,
                model: rule.model,
                when: rule.trigger,
                enabled: rule.enabled,
            })
            .collect(),
        next_cursor: listing.next_cursor,
    };
    crate::page::answer(shown).await
}

/// Turn a rule on or off, at the version the caller read.
async fn set_enabled(ctx: &Ctx, input: Value) -> Result<Value> {
    let asked: SetRule = crate::wire::read(input)?;
    let id = rule_key(&asked.id)?;
    let owner = managed_owner_of(ctx, &id).await?;
    ctx.handle()
        .guarded(
            "LET $found = (SELECT version, record::id(owner) AS owner
                 FROM ONLY type::record('automation_rule', $id));
             IF $found = NONE OR $found.owner != $owner {
                 THROW '{\"code\":\"automation.no_such_rule\",\"field\":\"id\"}'
             };
             LET $moved = (UPDATE type::record('automation_rule', $id) SET
                 enabled = $enabled, version = version + 1
             WHERE version = $version RETURN VALUE id);
             IF array::len($moved) = 0 {
                 THROW '{\"code\":\"automation.stale\",\"field\":\"version\"}'
             };",
        )
        .bind("id", id.clone())
        .bind("owner", owner)
        .bind("enabled", asked.enabled)
        .bind("version", asked.version)
        .run()
        .await?;
    Ok(serde_json::json!({ "id": id, "enabled": asked.enabled }))
}

/// Remove a rule and its actions, at the version the caller read. Runs stay,
/// so the history of what already happened is still there.
async fn remove_rule(ctx: &Ctx, input: Value) -> Result<Value> {
    let asked: RemoveRule = crate::wire::read(input)?;
    let id = rule_key(&asked.id)?;
    let owner = managed_owner_of(ctx, &id).await?;
    ctx.handle()
        .guarded(
            "LET $found = (SELECT version, record::id(owner) AS owner
                 FROM ONLY type::record('automation_rule', $id));
             IF $found = NONE OR $found.owner != $owner {
                 THROW '{\"code\":\"automation.no_such_rule\",\"field\":\"id\"}'
             };
             IF $found.version != $version {
                 THROW '{\"code\":\"automation.stale\",\"field\":\"version\"}'
             };
             LET $actions = (SELECT VALUE record::id(id) FROM automation_action
                 WHERE rule = type::record('automation_rule', $id));
             DELETE automation_secret WHERE action IN $actions;
             DELETE automation_action WHERE rule = type::record('automation_rule', $id);
             DELETE type::record('automation_rule', $id);",
        )
        .bind("id", id.clone())
        .bind("owner", owner)
        .bind("version", asked.version)
        .run()
        .await?;
    Ok(serde_json::json!({ "id": id }))
}

/// Whether `ctx` may see and change a rule `owner` wrote. A rule runs as its
/// author, so changing one, or turning it on again, is acting for them: the
/// author may, and so may someone who acts for every company the author is
/// in. A rule of an owner, or of an author who cannot be read, is an owner's
/// to change. The machine sees every company and every rule.
async fn manages(ctx: &Ctx, owner: &str) -> Result<bool> {
    if ctx.sees_every_company() || ctx.principal().user == owner {
        return Ok(true);
    }
    let author = identity::get_by_id(ctx.handle(), owner)
        .await
        .ok()
        .and_then(|user| user.role().ok());
    if !matches!(author, Some(role) if role != Role::Owner) && ctx.role() != Role::Owner {
        return Ok(false);
    }
    let mine = ctx.companies();
    Ok(identity::companies_of(ctx.handle(), owner)
        .await?
        .iter()
        .all(|company| mine.contains(company)))
}

/// The authors whose rules `ctx` sees.
async fn managed_owners(ctx: &Ctx) -> Result<Vec<String>> {
    let mut response = ctx
        .handle()
        .conn()
        .query("array::distinct((SELECT VALUE record::id(owner) FROM automation_rule))")
        .await
        .map_err(AppError::from)?;
    let owners: Vec<String> = response.take(0).map_err(AppError::from)?;
    let mut managed = Vec::new();
    for owner in owners {
        if manages(ctx, &owner).await? {
            managed.push(owner);
        }
    }
    Ok(managed)
}

/// The author of rule `id`, when `ctx` may change it. A rule another
/// person may not see is not there for them.
async fn managed_owner_of(ctx: &Ctx, id: &str) -> Result<String> {
    let mut response = ctx
        .handle()
        .conn()
        .query("SELECT VALUE record::id(owner) FROM ONLY type::record('automation_rule', $id)")
        .bind(("id", id.to_string()))
        .await
        .map_err(AppError::from)?;
    let owner: Option<String> = response.take(0).map_err(AppError::from)?;
    match owner {
        Some(owner) if manages(ctx, &owner).await? => Ok(owner),
        _ => Err(AppError::new("automation.no_such_rule").on_field("id")),
    }
}

/// Consider the rules for one write. A failure here is the caller's to log:
fn definitions_inner() -> Vec<ActionDef> {
    vec![
        ActionDef {
            name: "automation.rules",
            permission: "automation.read",
            kind: ActionKind::Read,
            confirm: false,
            script_safe: false,
            summary: "The automation rules of this workspace",
            personal: &[],
            handler: |ctx, input| Box::pin(async move { list(&ctx, input).await }),
        },
        ActionDef {
            name: "automation.put",
            permission: "automation.admin",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "Save an automation rule owned by the person asking",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let asked: Put = crate::wire::read(input)?;
                    let owner = ctx.principal().user.clone();
                    // Outside a call there is no registry, and no table is open.
                    let registry = calling().unwrap_or_default();
                    save(&registry, &ctx, &owner, asked).await
                })
            },
        },
        ActionDef {
            name: "automation.set",
            permission: "automation.admin",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "Turn an automation rule on or off, at the version last read",
            personal: &[],
            handler: |ctx, input| Box::pin(async move { set_enabled(&ctx, input).await }),
        },
        ActionDef {
            name: "automation.remove",
            permission: "automation.admin",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "Remove an automation rule and its actions, at the version last read",
            personal: &[],
            handler: |ctx, input| Box::pin(async move { remove_rule(&ctx, input).await }),
        },
        ActionDef {
            name: "automation.due",
            permission: "automation.write",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "Run the automation rules whose date or schedule is due",
            personal: &[],
            handler: |ctx, _input| {
                Box::pin(async move { due(&calling().unwrap_or_default(), &ctx).await })
            },
        },
    ]
}

/// The actions a workspace can call.
pub fn definitions() -> Vec<ActionDef> {
    definitions_inner()
}
