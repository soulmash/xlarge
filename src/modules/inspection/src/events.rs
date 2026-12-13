//! Approved erasure reaches frozen reports through the outbox. The subscriber
//! is idempotent: an already expired report stays expired, and a held report is
//! only marked for deletion when its legal hold ends.

use xlarge_platform::error::Result;
use xlarge_platform::event::SubscriberDef;

async fn erase(ctx: &xlarge_platform::context::Ctx, entry: &str) -> Result<()> {
    let Some(entry) = xlarge_platform::erasure::entry(ctx.handle(), entry).await? else {
        return Ok(());
    };
    crate::retention::erase_for(ctx, &entry.kind, &entry.record).await?;
    Ok(())
}

pub fn definitions() -> Vec<SubscriberDef> {
    vec![SubscriberDef {
        name: "inspection.erases_reports",
        event: "erasure.done",
        summary: "Expire an erased person's reports, or defer them to the legal hold's end",
        handler: |ctx, event| {
            Box::pin(async move {
                let Some(entry) = event.payload["entry"].as_str() else {
                    return Ok(());
                };
                erase(&ctx, entry).await
            })
        },
    }]
}
