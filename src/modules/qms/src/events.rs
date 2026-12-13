//! What this module listens for. Nothing.
//!
//! In the commercial tier this module followed a vertical's event for a
//! result out of specification. The core names no vertical's event (spec
//! 207 step 3.C): quality opens the nonconformity, and the vertical's own
//! glue, which hears its own event, follows it with one CAPA through
//! `bridges::follow_result` (spec 100, decision 2).

use xlarge_platform::event::SubscriberDef;

pub fn definitions() -> Vec<SubscriberDef> {
    vec![]
}
