use serde::Deserialize;

use crate::error::AppError;
use crate::files::{self, NewAttachment, Retention};
use crate::identity::Role;
use crate::page::Page;
use crate::registry::{ActionDef, ActionKind};

use super::shared::{ById, out, read};

/// The picture a workspace prints its pages on. An attachment's id, because a
/// `file` box has already sent the bytes by the time a form is submitted.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Logo {
    logo: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Attaching {
    key: String,
    name: String,
    #[serde(default = "octet_stream")]
    content_type: String,
    #[serde(default)]
    about: Option<String>,
    #[serde(default)]
    retention: Option<String>,
}

fn octet_stream() -> String {
    "application/octet-stream".to_string()
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct About {
    #[serde(default)]
    about: Option<String>,
}

pub(super) fn definitions() -> Vec<ActionDef> {
    vec![
        ActionDef {
            name: "files.attach",
            permission: "files.write",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "Record a file that was uploaded, and what it belongs to",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let args: Attaching = read(input)?;
                    // The bytes arrived at the door, under this tenant's own
                    // prefix; what is checked here is that they are where they
                    // say they are and that nobody is pointing at somebody
                    // else's file.
                    let prefix = format!("{}/", files::prefix_of(ctx.tenant()));
                    if !args.key.starts_with(&prefix) {
                        return Err(AppError::forbidden("files.not_yours").with("key", args.key));
                    }
                    // And not a file that is already kept: its bytes are the
                    // ones swept up below.
                    if files::is_attached(ctx.handle(), &args.key).await? {
                        return Err(
                            AppError::conflict("files.already_attached").with("key", args.key)
                        );
                    }
                    let bytes = ctx.files().get(&args.key).await?;
                    let retention = args
                        .retention
                        .as_deref()
                        .map(str::parse::<Retention>)
                        .transpose()?
                        .unwrap_or(Retention::Ordinary);
                    let attached = files::attach(
                        ctx.handle(),
                        ctx.files(),
                        ctx.tenant(),
                        &ctx.principal().user,
                        NewAttachment {
                            name: &args.name,
                            content_type: &args.content_type,
                            bytes,
                            about: args.about,
                            retention,
                        },
                    )
                    .await?;
                    // The bytes were written again under the key the row owns,
                    // so the one the door used is swept up.
                    if attached.key != args.key {
                        ctx.files().delete(&args.key).await?;
                    }
                    out(&attached)
                })
            },
        },
        ActionDef {
            name: "files.list",
            permission: "files.read",
            kind: ActionKind::Read,
            confirm: false,
            script_safe: false,
            summary: "Files, all of them or the ones on one record",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let args: About = read(input.clone())?;
                    let page: Page = read(input)?;
                    let mut listing = files::list_page(ctx.handle(), &page, args.about).await?;
                    // A file whose module permission the reader lacks is not
                    // named either. The cursor is the page's last row read,
                    // so a page may come back shorter and the next one still
                    // follows on.
                    listing
                        .rows
                        .retain(|row| files::may_read(ctx.principal(), row).is_ok());
                    out(&listing)
                })
            },
        },
        ActionDef {
            name: "files.get",
            permission: "files.read",
            kind: ActionKind::Read,
            confirm: false,
            script_safe: false,
            summary: "One file's name, type, size and what it belongs to",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let args: ById = read(input)?;
                    let found = files::get(ctx.handle(), &args.id).await?;
                    files::may_read(ctx.principal(), &found)?;
                    out(&found)
                })
            },
        },
        ActionDef {
            name: "files.remove",
            permission: "files.write",
            kind: ActionKind::Write,
            confirm: true,
            script_safe: false,
            summary: "Delete a file, unless it is one the law says to keep",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let args: ById = read(input)?;
                    let before = files::get(ctx.handle(), &args.id).await?;
                    // An ordinary file is the uploader's. A manager or the
                    // owner may still take it, but another operator may not
                    // use `files.write` to delete somebody else's work.
                    if before.created_by != ctx.actor()
                        && !matches!(ctx.role(), Role::Owner | Role::Manager)
                    {
                        return Err(
                            AppError::forbidden("files.not_the_uploader").with("id", &args.id)
                        );
                    }
                    ctx.remember(&before);
                    files::remove(ctx.handle(), ctx.files(), &args.id).await?;
                    out(&serde_json::json!({ "id": args.id, "removed": true }))
                })
            },
        },
        ActionDef {
            name: "branding.get",
            permission: "branding.read",
            kind: ActionKind::Read,
            confirm: false,
            script_safe: false,
            summary: "What this workspace's printed pages carry",
            personal: &[],
            handler: |ctx, _input| {
                Box::pin(async move { out(&crate::branding::get(ctx.handle()).await?) })
            },
        },
        ActionDef {
            name: "branding.set_logo",
            // Whoever runs the business, and not whoever happens to be
            // printing a page: the same reach as inviting somebody, which is
            // the closest thing to it this product already has.
            permission: "branding.write",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "Put this workspace's own logo at the top of its printed pages",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let args: Logo = read(input)?;
                    out(&crate::branding::set_logo(&ctx, &args.logo).await?)
                })
            },
        },
    ]
}
