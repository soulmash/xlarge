//! The bridge from a quality record to one CAPA (spec 100, decision 2).
//!
//! A failing check and a vertical's result out of specification each open a
//! nonconformity in quality. This follows that nonconformity, once, asking
//! quality which one it is through quality's published door. A person
//! opening a nonconformity, an incident or a complaint is offered the same
//! open, and it is the same open: the second time returns the first.

use xlarge_platform::context::Ctx;
use xlarge_platform::error::Result;

use crate::capa;

async fn follow(ctx: &Ctx, nonconformity: Option<String>) -> Result<()> {
    if let Some(id) = nonconformity {
        capa::open_for(ctx, "nonconformity", &id).await?;
    }
    Ok(())
}

/// After `quality.record_check`. A pass does nothing. A failure's
/// nonconformity opens one CAPA; asking again points at that one.
pub async fn follow_check(ctx: &Ctx, answer: &serde_json::Value) -> Result<()> {
    if answer.get("passed").and_then(|value| value.as_bool()) != Some(false) {
        return Ok(());
    }
    let Some(check) = answer.get("id").and_then(|value| value.as_str()) else {
        return Ok(());
    };
    if check.is_empty() {
        return Ok(());
    }
    let opened =
        xlarge_module_quality::published::nonconformity_of_check(ctx.handle(), check).await?;
    follow(ctx, opened).await
}

/// After quality has opened the nonconformity for a result out of
/// specification, named by the result's id as the vertical wrote it. The
/// core calls this from nowhere: a vertical whose results go out of
/// specification calls it from its own subscriber, after quality's (spec 207
/// step 3.C). No nonconformity yet is not a failure: there is nothing to
/// follow.
pub async fn follow_result(ctx: &Ctx, result: &str) -> Result<()> {
    let result = result.trim();
    if result.is_empty() {
        return Ok(());
    }
    let opened =
        xlarge_module_quality::published::nonconformity_of_result(ctx.handle(), result).await?;
    follow(ctx, opened).await
}
