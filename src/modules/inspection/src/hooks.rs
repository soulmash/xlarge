//! What this module runs around another module's actions. Nothing: an edition
//! that refuses an assignment does that in its own build, on `inspection.assign`.

use xlarge_platform::registry::HookDef;

pub fn definitions() -> Vec<HookDef> {
    vec![]
}
