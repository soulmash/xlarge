//! A mail written from one of the workspace's ready texts (spec 178).
//!
//! The texts themselves are `content_templates`'s, a module above the
//! platform: the platform's automation engine and a record's message box may
//! not reach into it. They ask through this port instead, and the host wires
//! the module's answer when it mounts it (ADR 0050). A host that mounts the
//! platform without that module leaves the port unanswered: a template is
//! then unknown and nothing is sent from one.
//!
//! A ready text carries a subject and a body, both filled from the record it
//! is about, and its language is its own. A text with no subject is only words
//! for a screen's box and is not offered as a mail template.

use std::future::Future;
use std::pin::Pin;
use std::sync::OnceLock;

use crate::context::Ctx;
use crate::error::{AppError, Result};
use crate::registry::{ActionDef, ActionKind};
use crate::wire::read;

/// One ready text, filled from the record a message is about.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct Filled {
    pub id: String,
    pub title: String,
    pub language: String,
    pub subject: Option<String>,
    pub body: String,
    pub missing: Vec<String>,
}

/// A ready text offered as a mail template, before it is filled.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct Known {
    pub id: String,
    pub title: String,
    pub language: String,
    pub subject: String,
}

/// What the port is asked to fill.
#[derive(Debug, Clone)]
pub struct Ask<'a> {
    /// The ready text.
    pub template: &'a str,
    /// The record it is filled from.
    pub about: &'a str,
}

/// What a module answers with. One answer per process, set by the host alone,
/// as every port here is.
pub trait MailTemplates: Send + Sync {
    fn fill<'a>(
        &'a self,
        ctx: &'a Ctx,
        asked: &'a Ask,
    ) -> Pin<Box<dyn Future<Output = Result<Option<Filled>>> + Send + 'a>>;

    fn of_kind<'a>(
        &'a self,
        ctx: &'a Ctx,
        kind: &'a str,
        language: Option<&'a str>,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<Known>>> + Send + 'a>>;
}

static TEMPLATES: OnceLock<&'static dyn MailTemplates> = OnceLock::new();

/// The host calls this from `registry`, once, when it mounts the modules.
pub fn wire(templates: &'static dyn MailTemplates) -> bool {
    TEMPLATES.set(templates).is_ok()
}

/// A template filled from a record, or nothing when no module is mounted to
/// answer or there is no such text.
pub async fn fill(ctx: &Ctx, template: &str, about: &str) -> Result<Option<Filled>> {
    match TEMPLATES.get() {
        Some(port) => port.fill(ctx, &Ask { template, about }).await,
        None => Ok(None),
    }
}

/// The mail templates of a kind of record, in the language asked where one is.
pub async fn of_kind(ctx: &Ctx, kind: &str, language: Option<&str>) -> Result<Vec<Known>> {
    match TEMPLATES.get() {
        Some(port) => port.of_kind(ctx, kind, language).await,
        None => Ok(Vec::new()),
    }
}

#[derive(Debug, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct OfKind {
    kind: String,
    #[serde(default)]
    language: Option<String>,
}

#[derive(Debug, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Fill {
    template: String,
    about: String,
}

fn out<T: serde::Serialize>(value: &T) -> Result<serde_json::Value> {
    serde_json::to_value(value).map_err(|_| AppError::internal("action.bad_output"))
}

/// The reads a record's message box and a mail action use to offer a template
/// and to fill the chosen one. The text itself is the module's; this is only
/// the platform's way in.
pub fn definitions() -> Vec<ActionDef> {
    vec![
        ActionDef {
            name: "mail.templates",
            permission: "content_templates.read",
            kind: ActionKind::Read,
            confirm: false,
            script_safe: false,
            summary: "The workspace's mail templates for a kind of record",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let asked: OfKind = read(input)?;
                    let rows = of_kind(&ctx, &asked.kind, asked.language.as_deref()).await?;
                    out(&serde_json::json!({ "rows": rows }))
                })
            },
        },
        ActionDef {
            name: "mail.template",
            permission: "content_templates.read",
            kind: ActionKind::Read,
            confirm: false,
            script_safe: false,
            summary: "A mail template's subject and body, filled from the record",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let asked: Fill = read(input)?;
                    let filled = fill(&ctx, &asked.template, &asked.about)
                        .await?
                        .ok_or_else(|| {
                            AppError::not_found("mail.no_such_template")
                                .with("id", asked.template.clone())
                        })?;
                    out(&filled)
                })
            },
        },
    ]
}
