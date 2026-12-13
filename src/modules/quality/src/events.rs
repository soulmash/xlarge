//! What this module listens for, and what it does about it (spec 022).
//!
//! A laboratory result out of specification opens a nonconformity, once per
//! sample test, through the event the laboratory writes — so `lab_results`
//! knows nothing of `quality`, and a workspace without this module loses
//! nothing of the laboratory's.

use xlarge_platform::event::SubscriberDef;

pub fn definitions() -> Vec<SubscriberDef> {
    vec![SubscriberDef {
        name: "quality.opens_a_nonconformity_for_a_result",
        event: "lab_results.out_of_spec",
        summary: "Open a nonconformity for a laboratory result out of specification, once",
        handler: |ctx, event| {
            Box::pin(async move { crate::issues::from_result(&ctx, &event.payload).await })
        },
    }]
}
