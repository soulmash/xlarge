//! What this module runs around another module's actions. Nothing: a draft is
//! confirmed by its own action, not by a hook on purchase.

use xlarge_platform::registry::HookDef;

pub fn definitions() -> Vec<HookDef> {
    vec![]
}
