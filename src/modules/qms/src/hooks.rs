//! What this module runs around another module's actions.
//!
//! A failing check already opened its nonconformity. The hook follows it
//! with one CAPA (spec 100, decision 2). It cannot refuse the check: the
//! check is written either way.

use xlarge_platform::registry::{HookDef, When};

use crate::bridges;

pub fn definitions() -> Vec<HookDef> {
    vec![HookDef {
        name: "qms.follows_a_failing_check",
        action: "quality.record_check",
        when: When::After,
        summary: "A failing check's nonconformity opens one CAPA",
        handler: |ctx, _input, answer| {
            Box::pin(async move {
                bridges::follow_check(&ctx, answer.as_ref().unwrap_or(&serde_json::Value::Null))
                    .await
            })
        },
    }]
}
