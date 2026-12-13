//! A granted install request turns the module on through the host (ADR 0050).
//! The call lives in this file so `modules.rs` still names each module once.

use std::sync::Arc;

use xlarge_platform::context::Ctx;

/// The host calls this from `registry`, once, when it mounts the modules.
pub fn wire() {
    xlarge_platform::install::turn_on_with(Arc::new(|ctx, module| {
        Box::pin(async move { turn_on(&ctx, &module).await })
    }));
}

async fn turn_on(ctx: &Ctx, module: &str) -> xlarge_platform::error::Result<()> {
    crate::workspace::turn_on_asked(ctx, module).await
}
