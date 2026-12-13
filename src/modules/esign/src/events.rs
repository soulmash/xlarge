//! What this module listens for.
//!
//! A signature does not follow another module's writes (spec 098).

use xlarge_platform::event::SubscriberDef;

pub fn definitions() -> Vec<SubscriberDef> {
    vec![]
}
