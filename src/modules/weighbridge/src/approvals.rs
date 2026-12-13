//! What this module does only once somebody else has approved it.
//!
//! An **effect** is the work itself, written as SurrealQL, and it runs inside
//! the approving transaction. That is the whole point: the decision and the
//! thing decided land together or neither lands. A module that did its work
//! after the decision returned would have a window in which the request says
//! approved and nothing has happened.
//!
//! The body is handed three things and nothing else: `$input`, the JSON the
//! asker sent, `$about`, the row the request names, and `$decider`, the person
//! who said yes. It never sees the asker's session, because the asker is not
//! the one acting.
//!
//! An effect names the one `subject` it may be approved under. The subject is
//! what chose the policy deciding it, so a request raised under any other
//! subject — however gentle its policy — cannot run this work.
//!
//! Every effect here must also be listed in `module.toml` under
//! `[extends] approvals`, and its `action` must be an action this build has.
//! Both are checked.

use xlarge_platform::approval::EffectDef;

pub fn definitions() -> Vec<EffectDef> {
    vec![]
}
