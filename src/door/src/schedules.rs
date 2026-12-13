//! The screens a leader may have sent as a report on a schedule (spec 133):
//! a list or a report the person may open, read by a query and shown in a
//! table, about no one record. The platform keeps the schedules and runs
//! them (`xlarge_platform::report_schedules`); which screens there are is the
//! door's to say, as it draws them.

use xlarge_catalog::SurfaceDef;
use xlarge_platform::context::Ctx;
use xlarge_platform::error::Result;
use xlarge_platform::registry::{ActionDef, ActionKind};

use crate::product;

/// Whether a screen is one a report is sent of: a query, a table and no
/// record it is about.
pub fn is_a_report(def: &SurfaceDef) -> bool {
    def.query.is_some()
        && def.about.is_none()
        && !crate::http::columns_of(def, str::to_string).is_empty()
}

/// The screens this person may have sent, by their title (a code the
/// picker translates), the key typed narrowing them.
async fn screens(ctx: &Ctx, typed: Option<&str>) -> Result<serde_json::Value> {
    let registry = crate::registry()?;
    let typed = typed
        .map(|typed| xlarge_platform::import::fold(typed.trim()))
        .unwrap_or_default();
    let mut rows: Vec<serde_json::Value> = Vec::new();
    for (key, text) in product().surfaces() {
        let Ok(def) = SurfaceDef::parse(text) else {
            continue;
        };
        if !is_a_report(&def) || !crate::shell::may_open(ctx, &registry, key) {
            continue;
        }
        let Some(query) = def.query.as_ref() else {
            continue;
        };
        if registry.authorize(ctx, &query.action).is_err() {
            continue;
        }
        if !typed.is_empty() && !xlarge_platform::import::fold(key).contains(typed.as_str()) {
            continue;
        }
        rows.push(serde_json::json!({ "key": key, "name": def.title, "period": def.period }));
    }
    rows.sort_by(|a, b| a["key"].as_str().cmp(&b["key"].as_str()));
    Ok(serde_json::json!({ "rows": rows }))
}

pub fn definitions() -> Vec<ActionDef> {
    vec![ActionDef {
        name: "reports.sendable",
        permission: xlarge_platform::report_schedules::ADMIN,
        kind: ActionKind::Read,
        confirm: false,
        script_safe: false,
        summary: "The screens a leader may have sent as a report on a schedule",
        personal: &[],
        handler: |ctx, input| {
            Box::pin(async move {
                let typed = input.get("query").and_then(|query| query.as_str());
                screens(&ctx, typed).await
            })
        },
    }]
}
