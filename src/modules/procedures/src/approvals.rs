//! What this module does only once somebody else has approved it.
//!
//! Review and approval are this module's own writes. The schema refuses the
//! operator's name on either one.

use xlarge_platform::approval::EffectDef;

pub fn definitions() -> Vec<EffectDef> {
    vec![]
}
