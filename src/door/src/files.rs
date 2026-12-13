//! What a file may be recorded as and who reads it, asked of the product
//! (spec 012) wherever a file is attached, read or listed.
//!
//! Asked as guards around the platform's own file actions rather than only at
//! the door's routes, because a file is reached through more than one door:
//! the download link, the action route, a screen whose list is the files, the
//! palette's search. A guard runs before the action whichever of them called
//! it, and whatever the workspace is granted.

use xlarge_platform::context::Ctx;
use xlarge_platform::error::{AppError, Result};
use xlarge_platform::registry::{HookDef, HookResult, Registry, When};

use crate::{Arrived, product};

/// As much of a file's start as a product is shown to say what it is: the
/// "resource header" of the WHATWG MIME Sniffing standard.
pub const HEAD_BYTES: usize = 1445;

fn hooks() -> [HookDef; 3] {
    [
        HookDef {
            name: "door.attach_rule",
            action: "files.attach",
            when: When::Guard,
            summary: "A file is recorded as the product says it is",
            handler: recorded,
        },
        HookDef {
            name: "door.may_read",
            action: "files.get",
            when: When::Guard,
            summary: "A file is read by whoever the product says may read it",
            handler: readable,
        },
        HookDef {
            name: "door.files_listed",
            action: "files.list",
            when: When::Guard,
            summary: "The list of files is open where the product opens it",
            handler: listed,
        },
    ]
}

/// The product's answers, put around the file actions a registry has. Once:
/// a registry that has them already is left as it is.
pub fn answered_by_the_product(registry: &mut Registry) -> Result<()> {
    let missing: Vec<HookDef> = hooks()
        .into_iter()
        .filter(|hook| registry.get(hook.action).is_ok())
        .filter(|hook| !registry.hooks().any(|there| there.name == hook.name))
        .collect();
    registry.add_hooks(missing)
}

fn text<'a>(input: &'a serde_json::Value, field: &str) -> Option<&'a str> {
    input.get(field).and_then(serde_json::Value::as_str)
}

/// `files.attach` records what the product would record. The door's upload
/// asks the product first and sends its answer, which this asks again; a call
/// from anywhere else that claims another type or another record for the same
/// bytes is refused, so a key already in the store is never recorded as a page
/// by somebody who calls the action by hand.
fn recorded(ctx: Ctx, input: serde_json::Value, _: Option<serde_json::Value>) -> HookResult {
    Box::pin(async move {
        // What is not there, or is not this workspace's, is the action's to
        // refuse; its bytes are not read here.
        let Some(key) = text(&input, "key") else {
            return Ok(());
        };
        let prefix = format!("{}/", xlarge_platform::files::prefix_of(ctx.tenant()));
        if !key.starts_with(&prefix) {
            return Ok(());
        }
        let claimed = text(&input, "contentType").unwrap_or("application/octet-stream");
        let about = text(&input, "about");
        let (head, size) = ctx.files().head(key, HEAD_BYTES).await?;
        let answer = product()
            .attach_rule(
                &ctx,
                Arrived {
                    name: text(&input, "name").unwrap_or("file"),
                    content_type: claimed,
                    head: &head,
                    size: size as usize,
                    about,
                },
            )
            .await?;
        if answer.content_type != claimed || answer.about.as_deref() != about {
            return Err(AppError::new("files.recorded_otherwise"));
        }
        Ok(())
    })
}

/// `files.get` answers only somebody the product says may read that file.
fn readable(ctx: Ctx, input: serde_json::Value, _: Option<serde_json::Value>) -> HookResult {
    Box::pin(async move {
        let Some(id) = text(&input, "id") else {
            return Ok(());
        };
        let row = xlarge_platform::files::get(ctx.handle(), id).await?;
        if product().may_read(&ctx, &row).await? {
            Ok(())
        } else {
            Err(AppError::forbidden("files.may_not_read"))
        }
    })
}

/// `files.list` answers only where the product opens the list.
fn listed(ctx: Ctx, _: serde_json::Value, _: Option<serde_json::Value>) -> HookResult {
    Box::pin(async move {
        if product().files_listed(&ctx) {
            Ok(())
        } else {
            Err(AppError::forbidden("files.list_closed"))
        }
    })
}
