//! What this module runs around another module's actions.
//!
//! A signature is its own write. Nothing here reaches into a report.

use xlarge_platform::registry::HookDef;

pub fn definitions() -> Vec<HookDef> {
    vec![]
}
