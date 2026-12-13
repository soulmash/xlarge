//! What this module runs around another module's actions.
//!
//! Two before-hooks, because a before-hook is the only thing in the product
//! that can refuse another module's write, and the fixture exists to prove that
//! it can — on an ordinary action, and on an **approval step**.
//!
//! The second one is the more interesting. The approval primitive belongs to
//! the platform and knows nothing about greetings; a module reaches into a
//! decision the same way it reaches into any other action, by naming it. So a
//! module can add its own rule to who may decide what, without the primitive
//! growing a place to put it.

use xlarge_platform::error::AppError;
use xlarge_platform::registry::{HookDef, When};

pub fn definitions() -> Vec<HookDef> {
    vec![
        HookDef {
            // On the partner's code, not its name: a partner's name is a
            // person's for a sole trader, and a hook of another module is
            // never handed what an action marks personal (spec 030).
            name: "hello.no_spaces_in_partner_codes",
            action: "partners.create",
            when: When::Before,
            summary: "A partner's code has no spaces in it",
            handler: |_, input, _| {
                Box::pin(async move {
                    let code = input["code"].as_str().unwrap_or_default();
                    if code.trim().contains(char::is_whitespace) {
                        return Err(AppError::new("hello.no_space_in_code").on_field("code"));
                    }
                    Ok(())
                })
            },
        },
        HookDef {
            name: "hello.a_greeting_is_never_rejected",
            // An approval step is an action like any other, and this module is
            // not the platform: it reaches in from outside, by name.
            action: "approvals.decide",
            when: When::Before,
            summary: "A greeting is welcomed or it waits; it is never rejected",
            handler: |ctx, input, _| {
                Box::pin(async move {
                    if input["decision"] != "rejected" {
                        return Ok(());
                    }
                    // Which request this step belongs to is the primitive's to
                    // answer; this module only decides what to do about it.
                    let step = input["step"].as_str().unwrap_or_default();
                    let waiting = xlarge_platform::approval::waiting_on(ctx.handle(), step).await?;
                    if waiting.subject == "hello.greeting" {
                        return Err(AppError::new("hello.never_rejected").on_field("decision"));
                    }
                    Ok(())
                })
            },
        },
    ]
}
