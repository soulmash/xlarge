//! The mail add-in's log (spec 192, group E): a mail read in Outlook or Gmail
//! is kept on the partner it belongs to, so the conversation is in one place
//! when somebody opens the card.

use serde::{Deserialize, Serialize};
use surrealdb::types::SurrealValue;
use xlarge_platform::context::Ctx;
use xlarge_platform::db::Handle;
use xlarge_platform::error::{AppError, Result};

/// One logged mail as the card reads it.
#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct Logged {
    pub id: String,
    pub partner: String,
    pub partner_name: Option<String>,
    pub subject: String,
    pub from_address: String,
    pub received_at: Option<String>,
    pub note: Option<String>,
    pub created_at: chrono::DateTime<chrono::Utc>,
    pub created_by: String,
    pub version: i64,
}

const FIELDS: &str = "record::id(id) AS id, record::id(partner) AS partner, partner.name AS partner_name, \
                      subject, from_address, received_at, note, created_at, created_by.email AS created_by, version";

/// What the add-in sends when somebody logs a mail.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Entry {
    pub partner: String,
    pub subject: String,
    pub from: String,
    #[serde(default)]
    pub received_at: Option<String>,
    #[serde(default)]
    pub note: Option<String>,
}

/// Keep one mail on one partner.
pub async fn log(ctx: &Ctx, entry: Entry) -> Result<Logged> {
    let subject = entry.subject.trim().to_string();
    if subject.is_empty() {
        return Err(AppError::new("communication.mail_needs_a_subject").on_field("subject"));
    }
    // The same cap as an announcement's title.
    if subject.chars().count() > 200 {
        return Err(AppError::new("communication.say_it").on_field("subject"));
    }
    let from = entry.from.trim().to_lowercase();
    if !from.contains('@') {
        return Err(AppError::new("communication.mail_bad_address").on_field("from"));
    }
    let id = xlarge_platform::ids::new_id();
    let mut found = ctx
        .handle()
        .conn()
        .query(format!(
            "LET $partner = type::record('partner', $partner_id);
             IF !record::exists($partner) {{ THROW '{{\"code\":\"communication.mail_no_partner\",\"field\":\"partner\"}}' }};
             CREATE type::record('logged_mail', $id) SET
                 partner = $partner, subject = $subject, from_address = $from,
                 received_at = $received_at, note = $note,
                 created_by = type::record('app_user', $by)
             RETURN {FIELDS}"
        ))
        .bind(("id", id))
        .bind(("partner_id", entry.partner.clone()))
        .bind(("subject", subject))
        .bind(("from", from))
        .bind(("received_at", entry.received_at))
        .bind(("note", entry.note.map(|note| note.trim().to_string())))
        .bind(("by", ctx.principal().user.clone()))
        .await
        .and_then(|response| response.check())
        .map_err(AppError::from)?;
    // The CREATE is the third statement, after the LET and the IF.
    found
        .take::<Option<Logged>>(2)
        .map_err(AppError::from)?
        .ok_or_else(|| AppError::internal("communication.mail_not_logged"))
}

/// The mails logged on one partner, newest first.
pub async fn of_partner(handle: &Handle, partner: &str) -> Result<Vec<Logged>> {
    let mut found = handle
        .conn()
        .query(format!(
            "SELECT {FIELDS} FROM logged_mail
             WHERE partner = type::record('partner', $partner)
             ORDER BY created_at DESC LIMIT 50"
        ))
        .bind(("partner", partner.to_string()))
        .await
        .map_err(AppError::from)?;
    found.take(0).map_err(AppError::from)
}
