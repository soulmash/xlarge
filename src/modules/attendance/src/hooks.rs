//! What this module runs around another module's actions.
//!
//! An approved leave's days belong on the timesheet the moment it is approved
//! (spec 178, gap list C, task 56). The write has already happened, so this is
//! an after hook: it cannot refuse the approval, and a failure is logged and
//! the call succeeds. The rows are rebuilt from the approved request itself,
//! so approving again writes the same days rather than a second set.

use xlarge_platform::registry::{HookDef, When};

pub fn definitions() -> Vec<HookDef> {
    vec![HookDef {
        name: "attendance.leave_is_on_the_timesheet",
        action: "attendance.approve",
        when: When::After,
        summary: "Write an approved leave's days onto the timesheet",
        handler: |ctx, _input, answer| {
            Box::pin(async move {
                let Some(answer) = answer else {
                    return Ok(());
                };
                if answer.get("state").and_then(|value| value.as_str()) != Some("approved") {
                    return Ok(());
                }
                let person = answer
                    .get("person")
                    .and_then(|value| value.as_str())
                    .unwrap_or("");
                let from = answer
                    .get("fromDay")
                    .and_then(|value| value.as_str())
                    .unwrap_or("");
                let to = answer
                    .get("toDay")
                    .and_then(|value| value.as_str())
                    .unwrap_or("");
                if person.is_empty() || from.is_empty() || to.is_empty() {
                    return Ok(());
                }
                crate::entries::sync_leave(ctx.handle(), person, from, to).await
            })
        },
    }]
}
