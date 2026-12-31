//! SMS from this workspace (spec 192): one provider, its key sealed under the
//! server's sealing key, a message sent through the platform's port, a
//! per-tenant counter, and the opt-out list campaigns honour.
//!
//! Nothing is called until the owner turns the channel on and a key opens. A
//! missing key is said on the settings screen, and `send` refuses before the
//! port is reached.

use std::future::Future;
use std::pin::Pin;

use serde::{Deserialize, Serialize};
use surrealdb::types::SurrealValue;
use xlarge_platform::context::Ctx;
use xlarge_platform::db::Handle;
use xlarge_platform::error::{AppError, Result};
use xlarge_platform::identity::Role;
use xlarge_platform::second_step;
use xlarge_platform::sms::{self, IletiMerkezi, Message, Netgsm, Receipt, Report, Sms, Twilio};

/// The providers this round ships an adapter for.
pub const PROVIDERS: [&str; 3] = ["netgsm", "iletimerkezi", "twilio"];

const SETTINGS_FIELDS: &str = "open, provider, sender, version";
const STALE: &str = "{\"code\":\"communication.stale\",\"field\":\"version\"}";

/// The settings row.
#[derive(Debug, Clone, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    pub open: bool,
    pub provider: String,
    pub sender: Option<String>,
    pub version: i64,
}

/// What the settings screen is shown. Never the key.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Shown {
    pub open: bool,
    pub provider: String,
    pub sender: Option<String>,
    pub key_set: bool,
    pub can_keep_a_secret: bool,
    /// The switch is on, a key opens and a sender is named.
    pub configured: bool,
    /// The switch is on and there is nothing to call with: the screen says so.
    pub missing_key: bool,
    /// What the counter shows for today and this month, beside the model usage
    /// counter (the `iap` row).
    pub sent_today: i64,
    pub sent_month: i64,
    /// What the credit wallet has left (spec 192, the `iap` row).
    pub credits_left: i64,
    pub by_state: Vec<Count>,
    pub version: i64,
}

/// What the owner sends to turn the channel on or change it. A field that is
/// not sent keeps what is stored.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Setting {
    #[serde(default)]
    pub open: Option<bool>,
    #[serde(default)]
    pub provider: Option<String>,
    /// Empty takes the sender off.
    #[serde(default)]
    pub sender: Option<String>,
    /// The new key. Empty keeps the one already sealed.
    #[serde(default)]
    pub key: Option<String>,
    #[serde(default)]
    pub version: Option<i64>,
}

/// A message just sent.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Sent {
    pub to: String,
    pub id: String,
    pub state: String,
}

/// What one day's counter says.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Counter {
    pub day: String,
    pub sent: i64,
    pub by_state: Vec<Count>,
}

#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct Count {
    pub state: String,
    pub count: i64,
}

/// An opt-out as the screen reads it.
#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct OptOut {
    pub id: String,
    pub phone: Option<String>,
    pub reason: Option<String>,
    pub at: chrono::DateTime<chrono::Utc>,
    pub withdrawn_on: Option<String>,
    pub version: i64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct OptingOut {
    pub phone: String,
    #[serde(default)]
    pub reason: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct OptingIn {
    pub phone: String,
    pub version: i64,
}

/// What one SMS send takes.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SmsSend {
    pub to: String,
    pub body: String,
    /// `transactional` (the default), `marketing` or `receipt`.
    #[serde(default)]
    pub kind: Option<String>,
}

/// What sending many takes.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SmsSendMany {
    pub to: Vec<String>,
    pub body: String,
    #[serde(default)]
    pub kind: Option<String>,
}

/// A provider's message id.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SmsById {
    pub id: String,
}

/// The row, or the defaults when nothing was saved. A workspace with no row is
/// off, with Netgsm named but no sender and no key.
pub async fn settings(handle: &Handle) -> Result<Settings> {
    let mut found = handle
        .conn()
        .query(format!(
            "SELECT {SETTINGS_FIELDS} FROM ONLY type::record('sms_settings', 'the')"
        ))
        .await
        .map_err(AppError::from)?;
    let row: Option<Settings> = found.take(0).map_err(AppError::from)?;
    Ok(row.unwrap_or(Settings {
        open: false,
        provider: "netgsm".into(),
        sender: None,
        version: 0,
    }))
}

async fn open_secret(handle: &Handle) -> Result<Option<String>> {
    let mut found = handle
        .conn()
        .query("SELECT sealed, key_id FROM ONLY type::record('sms_secret', 'the')")
        .await
        .map_err(AppError::from)?;
    let kept: Option<Kept> = found.take(0).map_err(AppError::from)?;
    let Some(kept) = kept else {
        return Ok(None);
    };
    let Some(key) = second_step::key() else {
        return Ok(None);
    };
    if kept.key_id != key.id() {
        return Ok(None);
    }
    let opened = key.open(&kept.sealed)?;
    Ok(String::from_utf8(opened).ok())
}

#[derive(Debug, Clone, Deserialize, SurrealValue)]
struct Kept {
    sealed: String,
    key_id: String,
}

async fn counter_figures(handle: &Handle, today: &str, month: &str) -> Result<(i64, i64)> {
    #[derive(Deserialize, SurrealValue)]
    struct Figure {
        count: i64,
    }
    let mut found = handle
        .conn()
        .query("SELECT count() AS count FROM sms_message WHERE day = $today GROUP ALL;")
        .bind(("today", today.to_string()))
        .await
        .map_err(AppError::from)?;
    let today: Option<Figure> = found.take(0).map_err(AppError::from)?;
    let mut found = handle
        .conn()
        .query(
            "SELECT count() AS count FROM sms_message
             WHERE string::starts_with(day, $month) GROUP ALL;",
        )
        .bind(("month", month.to_string()))
        .await
        .map_err(AppError::from)?;
    let month: Option<Figure> = found.take(0).map_err(AppError::from)?;
    Ok((today.map_or(0, |f| f.count), month.map_or(0, |f| f.count)))
}

pub async fn shown(handle: &Handle, today: &str, month: &str) -> Result<Shown> {
    let row = settings(handle).await?;
    let key_set = open_secret(handle).await?.is_some();
    let sender = row.sender.clone().filter(|text| !text.trim().is_empty());
    let (sent_today, sent_month) = counter_figures(handle, today, month).await?;
    let by_state = counter(handle, today).await?.by_state;
    Ok(Shown {
        open: row.open,
        provider: row.provider,
        sender,
        key_set,
        can_keep_a_secret: second_step::key().is_some(),
        configured: row.open && key_set,
        missing_key: row.open && !key_set,
        sent_today,
        sent_month,
        credits_left: xlarge_module_partners::published::wallet(handle)
            .await?
            .left,
        by_state,
        version: row.version,
    })
}

/// Turn the channel on or change it. The owner's alone: it writes to people
/// outside. A key typed here is sealed; no answer ever carries it back.
pub async fn set_settings(ctx: &Ctx, asked: Setting) -> Result<Shown> {
    if ctx.role() != Role::Owner {
        return Err(AppError::forbidden("communication.owner_sets_this"));
    }
    let provider = asked
        .provider
        .map(|named| {
            sms::provider(&named)
                .map(|known| known.to_string())
                .ok_or_else(|| AppError::new("communication.sms_bad_provider").on_field("provider"))
        })
        .transpose()?;
    let sender = asked.sender.map(|text| text.trim().to_string());
    let typed = asked
        .key
        .map(|text| text.trim().to_string())
        .filter(|text| !text.is_empty());
    if typed.is_some() && second_step::key().is_none() {
        return Err(AppError::new("communication.sms_no_sealing_key").on_field("key"));
    }
    let has_key = open_secret(ctx.handle()).await?.is_some();
    if asked.open == Some(true) && !has_key && typed.is_none() {
        return Err(AppError::new("communication.sms_needs_key").on_field("key"));
    }
    let (sealed, key_id) = match typed {
        Some(key) => {
            let sealing = second_step::key()
                .ok_or_else(|| AppError::new("communication.sms_no_sealing_key").on_field("key"))?;
            (
                Some(sealing.seal(key.as_bytes())?),
                Some(sealing.id().to_string()),
            )
        }
        None => (None, None),
    };
    ctx.handle()
        .guarded(format!(
            "LET $was = type::record('sms_settings', 'the').*;
             IF $was != NONE AND $version != $was.version {{ THROW '{STALE}' }};
             UPSERT type::record('sms_settings', 'the') SET
                 open = $open ?? $was.open ?? false,
                 provider = $provider ?? $was.provider ?? 'netgsm',
                 sender = IF ($sender ?? NONE) = NONE THEN $was.sender
                          ELSE IF $sender = '' THEN NONE ELSE $sender END,
                 version = ($was.version ?? 0) + 1;
             IF $sealed {{ UPSERT type::record('sms_secret', 'the') SET
                 sealed = $sealed, key_id = $key_id }};"
        ))
        .bind("version", asked.version.unwrap_or(0))
        .bind("open", asked.open)
        .bind("provider", provider)
        .bind("sender", sender)
        .bind("sealed", sealed)
        .bind("key_id", key_id)
        .run()
        .await?;
    let today = ctx.today().date.format("%Y-%m-%d").to_string();
    let month = ctx.today().date.format("%Y-%m").to_string();
    shown(ctx.handle(), &today, &month).await
}

/// The port one message goes through: the wired stand-in in a test, otherwise
/// the adapter the settings name. `None` when the switch is off or no key
/// opens: nothing is called.
pub async fn gateway(handle: &Handle) -> Result<Option<Channel>> {
    let row = settings(handle).await?;
    if !row.open || row.sender.as_deref().unwrap_or_default().trim().is_empty() {
        return Ok(None);
    }
    let Some(opened) = open_secret(handle).await? else {
        return Ok(None);
    };
    if let Some(wired) = sms::wired() {
        return Ok(Some(Channel::Wired(wired)));
    }
    let pieces: Vec<&str> = opened.split('\n').collect();
    let channel = match row.provider.as_str() {
        "netgsm" => {
            let [username, password] = [
                pieces.first().copied().unwrap_or_default(),
                pieces.get(1).copied().unwrap_or_default(),
            ];
            Channel::Netgsm(Netgsm::new(
                username,
                password,
                row.sender.unwrap_or_default(),
            ))
        }
        "iletimerkezi" => {
            let [key, hash] = [
                pieces.first().copied().unwrap_or_default(),
                pieces.get(1).copied().unwrap_or_default(),
            ];
            Channel::IletiMerkezi(IletiMerkezi::new(key, hash, row.sender.unwrap_or_default()))
        }
        "twilio" => {
            let [account, token] = [
                pieces.first().copied().unwrap_or_default(),
                pieces.get(1).copied().unwrap_or_default(),
            ];
            Channel::Twilio(Twilio::new(account, token, row.sender.unwrap_or_default()))
        }
        _ => return Ok(None),
    };
    Ok(Some(channel))
}

/// One adapter, or the test's stand-in.
pub enum Channel {
    Wired(&'static dyn Sms),
    Netgsm(Netgsm),
    IletiMerkezi(IletiMerkezi),
    Twilio(Twilio),
}

impl Sms for Channel {
    fn send<'a>(
        &'a self,
        message: &'a Message,
    ) -> Pin<Box<dyn Future<Output = Result<Receipt>> + Send + 'a>> {
        match self {
            Channel::Wired(gateway) => gateway.send(message),
            Channel::Netgsm(gateway) => gateway.send(message),
            Channel::IletiMerkezi(gateway) => gateway.send(message),
            Channel::Twilio(gateway) => gateway.send(message),
        }
    }

    fn send_many<'a>(
        &'a self,
        messages: &'a [Message],
    ) -> Pin<Box<dyn Future<Output = Result<Vec<Receipt>>> + Send + 'a>> {
        match self {
            Channel::Wired(gateway) => gateway.send_many(messages),
            Channel::Netgsm(gateway) => gateway.send_many(messages),
            Channel::IletiMerkezi(gateway) => gateway.send_many(messages),
            Channel::Twilio(gateway) => gateway.send_many(messages),
        }
    }

    fn report<'a>(
        &'a self,
        id: &'a str,
    ) -> Pin<Box<dyn Future<Output = Result<Report>> + Send + 'a>> {
        match self {
            Channel::Wired(gateway) => gateway.report(id),
            Channel::Netgsm(gateway) => gateway.report(id),
            Channel::IletiMerkezi(gateway) => gateway.report(id),
            Channel::Twilio(gateway) => gateway.report(id),
        }
    }
}

fn number(raw: &str) -> Result<String> {
    xlarge_platform::phone::kept(Some(raw.to_string()))?
        .ok_or_else(|| AppError::new("communication.sms_not_a_number").on_field("phone"))
}

/// Whether this number asked not to be written to.
pub async fn opted_out(handle: &Handle, phone: &str) -> Result<bool> {
    let mut found = handle
        .conn()
        .query(
            "SELECT VALUE record::id(id) FROM sms_opt_out
             WHERE phone = $phone AND withdrawn_on = NONE LIMIT 1",
        )
        .bind(("phone", phone.to_string()))
        .await
        .map_err(AppError::from)?;
    let found: Vec<String> = found.take(0).map_err(AppError::from)?;
    Ok(!found.is_empty())
}

/// Send one message. A marketing message is refused for a number on the
/// opt-out list; a receipt and a transactional message are not marketing.
pub async fn send(ctx: &Ctx, to: &str, body: &str, kind: &str) -> Result<Sent> {
    xlarge_platform::gate::reached(xlarge_platform::gate::Gate::Outgoing)?;
    if !matches!(kind, "transactional" | "marketing" | "receipt") {
        return Err(AppError::new("communication.sms_bad_kind").on_field("kind"));
    }
    if body.trim().is_empty() {
        return Err(AppError::new("communication.sms_needs_body").on_field("body"));
    }
    // The same cap as an announcement's body. The provider is not asked.
    if body.trim().chars().count() > 20_000 {
        return Err(AppError::new("communication.say_it").on_field("body"));
    }
    let phone = number(to)?;
    if kind == "marketing" && opted_out(ctx.handle(), &phone).await? {
        return Err(AppError::new("communication.sms_opted_out").on_field("phone"));
    }
    let channel = gateway(ctx.handle())
        .await?
        .ok_or_else(|| AppError::new("communication.sms_not_configured"))?;
    // A missing channel spends nothing. A send that fails after the channel
    // is open still spends: this only stops the unconfigured case.
    xlarge_module_partners::published::charge(ctx.handle(), "sms", Some("sms")).await?;
    let settings = settings(ctx.handle()).await?;
    let receipt = channel
        .send(&Message {
            to: phone.clone(),
            body: body.trim().to_string(),
        })
        .await?;
    record(ctx, &phone, kind, &settings.provider, &receipt.id, "sent").await?;
    Ok(Sent {
        to: phone,
        id: receipt.id,
        state: "sent".into(),
    })
}

/// Send the same words to many numbers, each recorded once.
pub async fn send_many(ctx: &Ctx, to: &[String], body: &str, kind: &str) -> Result<Vec<Sent>> {
    let mut out = Vec::with_capacity(to.len());
    for one in to {
        out.push(send(ctx, one, body, kind).await?);
    }
    Ok(out)
}

async fn record(
    ctx: &Ctx,
    phone: &str,
    kind: &str,
    provider: &str,
    provider_id: &str,
    state: &str,
) -> Result<()> {
    let today = ctx.today().date.format("%Y-%m-%d").to_string();
    let person = ctx.principal().user.clone();
    ctx.handle()
        .guarded(
            "CREATE sms_message SET phone = $phone, kind = $kind, provider = $provider,
                 provider_id = $provider_id, state = $state, day = $day,
                 sent_by = type::record('app_user', $person);",
        )
        .bind("phone", phone.to_string())
        .bind("kind", kind.to_string())
        .bind("provider", provider.to_string())
        .bind("provider_id", provider_id.to_string())
        .bind("state", state.to_string())
        .bind("day", today)
        .bind("person", person)
        .run()
        .await?;
    Ok(())
}

/// A delivery report, and the counter row it moves.
pub async fn report(ctx: &Ctx, id: &str) -> Result<Report> {
    let channel = gateway(ctx.handle())
        .await?
        .ok_or_else(|| AppError::new("communication.sms_not_configured"))?;
    let report = channel.report(id).await?;
    ctx.handle()
        .guarded("UPDATE sms_message SET state = $state WHERE provider_id = $id;")
        .bind("state", report.state.as_str().to_string())
        .bind("id", id.to_string())
        .run()
        .await?;
    Ok(report)
}

pub async fn counter(handle: &Handle, day: &str) -> Result<Counter> {
    let mut found = handle
        .conn()
        .query(
            "SELECT state, count() AS count FROM sms_message
             WHERE day = $day GROUP BY state ORDER BY state;",
        )
        .bind(("day", day.to_string()))
        .await
        .map_err(AppError::from)?;
    let by_state: Vec<Count> = found.take(0).map_err(AppError::from)?;
    let sent = by_state.iter().map(|one| one.count).sum();
    Ok(Counter {
        day: day.to_string(),
        sent,
        by_state,
    })
}

/// A number asks not to be written to. Kept as proof; a second ask changes
/// nothing.
pub async fn opt_out(ctx: &Ctx, asked: OptingOut) -> Result<OptOut> {
    let phone = number(&asked.phone)?;
    ctx.handle()
        .guarded(
            "IF array::len(SELECT VALUE id FROM sms_opt_out WHERE phone = $phone) = 0 {
                 CREATE sms_opt_out SET phone = $phone, reason = $reason;
             } ELSE {
                 UPDATE sms_opt_out SET withdrawn_on = NONE, version = version + 1
                 WHERE phone = $phone AND withdrawn_on != NONE;
             };",
        )
        .bind("phone", phone.clone())
        .bind("reason", asked.reason.map(|text| text.trim().to_string()))
        .run()
        .await?;
    one_opt_out(ctx.handle(), &phone)
        .await?
        .ok_or_else(|| AppError::internal("communication.sms_opt_out_not_kept"))
}

pub async fn opt_in(ctx: &Ctx, asked: OptingIn) -> Result<OptOut> {
    let phone = number(&asked.phone)?;
    let today = ctx.today().date.format("%Y-%m-%d").to_string();
    let mut found = ctx
        .handle()
        .guarded(
            "UPDATE sms_opt_out SET withdrawn_on = $today, version = version + 1
             WHERE phone = $phone AND withdrawn_on = NONE AND version = $version
             RETURN record::id(id) AS id, phone, reason, at, withdrawn_on, version;",
        )
        .bind("phone", phone.clone())
        .bind("today", today)
        .bind("version", asked.version)
        .run()
        .await?;
    let rows: Vec<OptOut> = found.take(0)?;
    rows.into_iter()
        .next()
        .ok_or_else(|| AppError::new("communication.stale").on_field("version"))
}

async fn one_opt_out(handle: &Handle, phone: &str) -> Result<Option<OptOut>> {
    let mut found = handle
        .conn()
        .query(
            "SELECT record::id(id) AS id, phone, reason, at, withdrawn_on, version
             FROM sms_opt_out WHERE phone = $phone LIMIT 1",
        )
        .bind(("phone", phone.to_string()))
        .await
        .map_err(AppError::from)?;
    let rows: Vec<OptOut> = found.take(0).map_err(AppError::from)?;
    Ok(rows.into_iter().next())
}

pub async fn opt_outs(handle: &Handle) -> Result<Vec<OptOut>> {
    let mut found = handle
        .conn()
        .query(
            "SELECT record::id(id) AS id, phone, reason, at, withdrawn_on, version
             FROM sms_opt_out ORDER BY at DESC LIMIT 2000;",
        )
        .await
        .map_err(AppError::from)?;
    found.take(0).map_err(AppError::from)
}
