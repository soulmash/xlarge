//! What this module listens for, and what it does about it.
//!
//! A subscriber is the opposite arrangement from a hook. A hook runs inside
//! another module's call and may refuse it; a subscriber runs afterwards, from
//! the outbox, and cannot refuse anything — by the time it runs, the write is
//! committed and its caller has been answered.
//!
//! So: a rule that must stop a write is a hook. Work that must not make the
//! write wait is a subscriber. A subscriber may fail, and is asked again next
//! pass, five times, and then set aside with its reason on it.
//!
//! Every name here must also be listed in `module.toml` under
//! `[extends] events`. Both directions are checked.
//!
//! ```ignore
//! SubscriberDef {
//!     name: "content_templates.posts_the_receipt",
//!     event: "stock.received",
//!     summary: "Write the receipt into the ledger",
//!     handler: |ctx, event| Box::pin(async move { Ok(()) }),
//! }
//! ```

use xlarge_platform::event::SubscriberDef;

pub fn definitions() -> Vec<SubscriberDef> {
    vec![]
}
