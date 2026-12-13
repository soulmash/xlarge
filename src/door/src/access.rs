//! Why a person can or cannot open a module (spec 037).
//!
//! Every module the workspace has, with a yes or a no and the reason in words,
//! read from the rule the door applies: a workspace's modules, and of them only
//! those a narrowed person reaches (`Principal::reaches`, which `Ctx::open`
//! reads into what every request may use). Here and not in the platform
//! because a module is named by the first entry it puts in the menu, and the
//! manifests are the product's.

use serde::Deserialize;
use xlarge_platform::context::Ctx;
use xlarge_platform::entitlement;
use xlarge_platform::error::{AppError, Result};
use xlarge_platform::identity::{self, Role, User};
use xlarge_platform::registry::{ActionDef, ActionKind};

use crate::product;

const PERSON: &[&str] = &["email", "name"];

pub fn definitions() -> Vec<ActionDef> {
    vec![
        ActionDef {
            name: "identity.access",
            permission: "identity.read",
            kind: ActionKind::Read,
            confirm: false,
            script_safe: false,
            summary: "Every module of the workspace, and whether one person may open it and why",
            personal: PERSON,
            handler: |ctx, input| {
                Box::pin(async move {
                    let args: ById = xlarge_platform::wire::read(input)?;
                    access(&ctx, &args.id).await
                })
            },
        },
        ActionDef {
            name: "identity.module_access",
            permission: "identity.read",
            kind: ActionKind::Read,
            confirm: false,
            script_safe: false,
            summary: "One module and one person: whether they may open it and why",
            personal: PERSON,
            handler: |ctx, input| {
                Box::pin(async move {
                    let args: ById = xlarge_platform::wire::read(input)?;
                    let (person, module) = args.id.split_once('#').ok_or_else(|| {
                        AppError::not_found("identity.no_such_module").with("module", &args.id)
                    })?;
                    let shown = access(&ctx, person).await?;
                    let row = shown["rows"]
                        .as_array()
                        .and_then(|rows| rows.iter().find(|row| row["module"] == module))
                        .cloned()
                        .ok_or_else(|| AppError::forbidden("identity.only_leaders_explain"))?;
                    Ok(serde_json::json!({ "person": shown["person"], "module": row }))
                })
            },
        },
    ]
}

#[derive(Deserialize)]
struct ById {
    id: String,
}

/// Why, for one row: the word after `identity.access.` in the dictionary.
fn why(person: &User, role: Role, module: &str, in_workspace: bool) -> (bool, &'static str) {
    if !in_workspace {
        return (false, "not_in_workspace");
    }
    if matches!(role, Role::Owner | Role::Manager) {
        return (true, "leader");
    }
    match &person.modules {
        None => (true, "role"),
        Some(modules) if modules.iter().any(|key| key == module) => (true, "chosen"),
        Some(_) => (false, "narrowed_away"),
    }
}

/// What a narrowed person and their leaders may read about them: the owner
/// and the managers about anybody, and a person about themselves.
async fn access(ctx: &Ctx, person: &str) -> Result<serde_json::Value> {
    let found = identity::get_by_id(ctx.handle(), person).await?;
    let mine = ctx.principal().user == found.id;
    // Everybody reads a person's card; only the leaders, and the person
    // themselves, read what they may open. Anybody else is shown no rows, so
    // the card that holds them is not drawn and the screen still opens.
    if !mine && !matches!(ctx.role(), Role::Owner | Role::Manager) {
        return Ok(serde_json::json!({ "person": { "id": found.id }, "rows": [] }));
    }
    let role = found.role()?;
    let manifests = product().manifests()?;
    let mut rows: Vec<(usize, String, serde_json::Value)> = Vec::new();
    for manifest in &manifests {
        let key = manifest.key.as_str();
        if entitlement::is_platform(key) {
            continue;
        }
        let in_workspace = ctx.workspace_has(key);
        let listed = found
            .modules
            .as_ref()
            .is_some_and(|modules| modules.iter().any(|listed| listed == key));
        if !in_workspace && !listed {
            continue;
        }
        let (open, reason) = why(&found, role, key, in_workspace);
        // Named by the first entry it puts in the menu, as the menu shows it.
        let first = manifest.extends.nav.iter().min_by_key(|entry| entry.order);
        let name = first.map_or_else(|| manifest.name.clone(), |entry| entry.label.clone());
        let screen = first.map(|entry| entry.surface.clone());
        rows.push((
            crate::shell::group_rank(&manifest.group),
            name.clone(),
            serde_json::json!({
                "id": format!("{}#{key}", found.id),
                "module": key,
                "name": name,
                "screen": screen,
                "open": open,
                "why": reason,
                // What the screen offers: a leader is never narrowed, and a
                // module the workspace dropped is opened by nobody here.
                "mayClose": open && in_workspace && !matches!(role, Role::Owner | Role::Manager),
                "mayOpen": !open && in_workspace,
            }),
        ));
    }
    rows.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.cmp(&b.1)));
    Ok(serde_json::json!({
        "person": {
            "id": found.id,
            "name": found.name,
            "email": found.email,
            "role": found.role,
            "narrowed": found.modules.is_some(),
        },
        "rows": rows.into_iter().map(|(_, _, row)| row).collect::<Vec<_>>(),
    }))
}
