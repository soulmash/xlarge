//! What this module listens for, from the outbox, after the fact.

use xlarge_platform::event::SubscriberDef;

pub fn definitions() -> Vec<SubscriberDef> {
    vec![SubscriberDef {
        name: "hello.notices_a_partner",
        event: "partners.created",
        summary: "Stamp the partner with when it was first greeted",
        handler: |ctx, event| {
            Box::pin(async move {
                let Some(id) = event.payload["id"].as_str() else {
                    // A payload this subscriber cannot read is not an error it
                    // can fix by being asked again, so it says it is done.
                    return Ok(());
                };
                ctx.handle()
                    .conn()
                    .query(
                        "UPDATE type::record('partner', $id)
                         SET hello_greeted_at = time::now(), version += 1
                         WHERE hello_greeted_at IS NONE",
                    )
                    .bind(("id", id.to_string()))
                    .await
                    .map_err(xlarge_platform::AppError::from)?
                    .check()
                    .map_err(xlarge_platform::AppError::from)?;
                Ok::<(), xlarge_platform::AppError>(())
            })
        },
    }]
}
