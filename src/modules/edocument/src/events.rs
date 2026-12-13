//! What this module listens for. Nothing: an incoming file is handed in, it
//! is not an event from another module.

use xlarge_platform::event::SubscriberDef;

pub fn definitions() -> Vec<SubscriberDef> {
    vec![]
}
