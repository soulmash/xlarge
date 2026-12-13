//! Outgoing mail (spec 076): every mail a workspace sends to somebody outside
//! it, through one outbox.
//!
//! A module queues a mail (`queue`): its kind, what it is about, the address,
//! the words and the files. The same kind about the same thing to the same
//! address is queued once, by a unique index, so approving twice or a worker
//! started twice sends nothing twice. A worker (`drain`, the job `mail.send`)
//! claims what is due, one row at a time at its version, takes one from the
//! workspace's hour and month and from the server's day, and hands it to the
//! mail server: taken is sent; not now is tried again after a minute, ten
//! minutes, an hour and six hours, and given up after the fifth try, the owner
//! told once; refused for good because of the address holds that address back
//! in this workspace until a manager allows it again.
//!
//! A person's own sign-in code, an invitation and a customer's decision code
//! are not here: they go at once (`mail::send`), and a queue behind a limit
//! would keep somebody at the door.
//!
//! The address is personal. It is never in a log or the chain, and it is
//! cleared from a row 90 days after the mail was sent or given up (`forget`).

use std::sync::Arc;

use chrono::{DateTime, Datelike, Duration, TimeZone, Timelike, Utc};
use serde::{Deserialize, Serialize};
use surrealdb::types::SurrealValue;

use crate::company::READ_IN;
use crate::context::Ctx;
use crate::db::Handle;
use crate::error::{AppError, Result};
use crate::mail::{Answer, Enclosed, Letter};

/// How long after each failed try the next one waits, in seconds.
pub const LADDER: [i64; 4] = [60, 600, 3_600, 21_600];
/// Tries before a mail is given up.
pub const ATTEMPTS: i64 = 5;
/// How long a sent or given-up mail keeps its address.
pub const KEPT_DAYS: i64 = 90;
/// A claim older than this was a worker that stopped half way: the mail waits
/// again.
pub const CLAIM_MINUTES: i64 = 10;
/// How many a pass sends at most, per workspace.
const PER_PASS: i64 = 20;

/// The owner's and the managers' (spec 076).
pub const ADMIN: &str = "mail.admin";

/// So many mails an hour per workspace, set by whoever runs the server.
pub const PER_HOUR: &str = "XLARGE_MAIL_PER_HOUR";
/// So many a month per workspace.
pub const PER_MONTH: &str = "XLARGE_MAIL_PER_MONTH";
/// So many a day over every workspace together: the hosted service's sender is
/// shared with other products' sign-in codes.
pub const PER_DAY: &str = "XLARGE_MAIL_PER_DAY";
/// The product a hosted server's mail is signed with, after the workspace's
/// name: "Acme Laboratory · Yerly XL".
pub const SIGNED_AS: &str = "XLARGE_MAIL_SIGNED_AS";

const FIELDS: &str = "record::id(id) AS id, kind, about, address, subject, body, files, state, \
                      attempts, next_at, last_error, sent_at, created_at, created_by, version";

/// One mail, as the outbox keeps it.
#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct Mail {
    pub id: String,
    pub kind: String,
    pub about: String,
    pub address: Option<String>,
    /// The mail's subject, said `title` on the wire: a free text, where
    /// `subject` elsewhere in this product names a closed set.
    #[serde(rename = "title")]
    pub subject: String,
    pub body: String,
    pub files: Vec<String>,
    pub state: String,
    pub attempts: i64,
    pub next_at: DateTime<Utc>,
    pub last_error: Option<String>,
    pub sent_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
    pub created_by: Option<String>,
    pub version: i64,
}

/// A mail to queue.
#[derive(Debug, Clone)]
pub struct Outgoing {
    pub kind: String,
    pub about: String,
    pub address: String,
    pub subject: String,
    pub body: String,
    pub files: Vec<String>,
    /// For a person to correct and send, rather than for the worker.
    pub draft: bool,
    /// The person the mail is for, as `table:id` — a laboratory's customer,
    /// `partner:…` — when there is one: erasing them clears its address and
    /// words at once (spec 030).
    pub for_whom: Option<String>,
}

/// Who a mail is handed to: the mail server this server names, or a stand-in
/// a test answers with.
#[derive(Clone)]
pub enum Post {
    Server,
    StandIn(Arc<dyn Fn(&Letter) -> Answer + Send + Sync>),
}

impl Post {
    pub fn current() -> Self {
        Post::Server
    }

    pub fn stand_in(answer: impl Fn(&Letter) -> Answer + Send + Sync + 'static) -> Self {
        Post::StandIn(Arc::new(answer))
    }

    /// Hand a letter over: to the workspace's own mail server when it has
    /// one in use, else to the one this server names.
    async fn hand(&self, own: Option<&crate::mail::Mailer>, letter: &Letter) -> Answer {
        match self {
            Post::Server => crate::mail::deliver(own, letter).await,
            Post::StandIn(answer) => answer(letter),
        }
    }
}

/// A file a mail carries that is made when it goes rather than kept: a
/// screen's printed page about one record, in a language — a test report.
/// Written into a mail's files as `made:<surface>|<about>|<language>`.
const MADE: &str = "made:";

/// A file to make when the mail goes.
pub fn made_file(surface: &str, about: &str, language: &str) -> String {
    format!("{MADE}{surface}|{about}|{language}")
}

/// What makes such a file: the door, which draws screens, says it once
/// (`make_files_with`). A mail whose file cannot be made waits, as one the
/// mail server put off does.
pub type Maker = Arc<
    dyn Fn(Ctx, crate::shared::Shared) -> futures::future::BoxFuture<'static, Result<Enclosed>>
        + Send
        + Sync,
>;

static MAKER: std::sync::OnceLock<Maker> = std::sync::OnceLock::new();

/// Say, once, how a made file is made. A second call is ignored.
pub fn make_files_with(maker: Maker) {
    let _ = MAKER.set(maker);
}

/// Whether an address is one a mail can be sent to.
fn an_address(address: &str) -> bool {
    address.parse::<lettre::Address>().is_ok()
}

fn digest(text: &str) -> String {
    crate::identity::digest_of(text)
}

/// The address as it is compared: what one person types twice the same way.
fn folded(address: &str) -> String {
    address.trim().to_lowercase()
}

/// Queue one mail. `None` when the same kind about the same thing was already
/// queued for this address: once is the rule, not an error.
pub async fn queue(ctx: &Ctx, mail: Outgoing) -> Result<Option<Mail>> {
    // Every mail leaves through this queue. A draft waits for a person to
    // send it, and leaves nothing yet.
    if !mail.draft {
        crate::gate::reached(crate::gate::Gate::Outgoing)?;
    }
    let address = mail.address.trim().to_string();
    if !an_address(&address) {
        return Err(AppError::new("field.not_an_email").on_field("address"));
    }
    if mail.subject.trim().is_empty() {
        return Err(AppError::new("field.required").on_field("subject"));
    }
    let once = digest(&format!(
        "{}|{}|{}",
        mail.kind,
        mail.about,
        folded(&address)
    ));
    let by = ctx.principal().user.clone();
    let company = company_for(ctx.handle(), &mail.about).await?;
    let response = ctx
        .handle()
        .conn()
        .query(format!(
            "CREATE type::record('mail', $id) SET
                 kind = $kind, about = $about, address = $address, once = $once,
                 subject = $subject, body = $body, files = $files,
                 state = $state, created_by = $by ?? NONE, for_whom = $for_whom ?? NONE,
                 company = type::record('company', $company)
             RETURN {FIELDS}"
        ))
        .bind(("id", crate::ids::new_id()))
        .bind(("company", company))
        .bind(("kind", mail.kind))
        .bind(("about", mail.about))
        .bind(("address", address))
        .bind(("once", once))
        .bind(("subject", mail.subject.trim().to_string()))
        .bind(("body", mail.body))
        .bind(("files", mail.files))
        .bind(("for_whom", mail.for_whom))
        .bind(("state", if mail.draft { "draft" } else { "waiting" }))
        .bind(("by", (!by.is_empty()).then_some(by)))
        .await;
    // A unique index refuses at either edge, as a notice's does (notify::raise).
    let taken = match response {
        Ok(mut response) => response.take(0).map_err(AppError::from),
        Err(err) => Err(AppError::from(err)),
    };
    match taken {
        Ok(row) => Ok(row),
        Err(err) if err.code == "db.duplicate" => Ok(None),
        Err(err) => Err(err),
    }
}

/// The company a new mail belongs to: the company of the
/// tagged record it is about, or else the one its sender is working in. A mail
/// queued by the machine about nothing tagged is the workspace's first
/// company's, `company:the`. Queuing is never refused for its company: the
/// module that queues has already decided the person may act on the record.
async fn company_for(handle: &Handle, about: &str) -> Result<String> {
    if let Some((table, id)) = about.split_once(':')
        && let Some(owner) = crate::company::of_record(handle, table, id).await?
    {
        return Ok(owner);
    }
    Ok(working_in(handle))
}

/// The company the request works in: its current one, else the first it
/// belongs to, else the workspace's first company (the machine's).
fn working_in(handle: &Handle) -> String {
    let scope = handle.company_scope();
    scope
        .current
        .or_else(|| scope.companies.first().cloned())
        .unwrap_or_else(|| crate::identity::DEFAULT_COMPANY.to_string())
}

/// One mail by its id, when it is in a company this request sees. Another
/// company's mail is `mail.not_found`, the same answer as no mail at all.
pub async fn get(handle: &Handle, id: &str) -> Result<Mail> {
    let (open, companies) = crate::company::bound(handle);
    let mut response = handle
        .company_read()
        .conn()
        .query(format!(
            "SELECT {FIELDS} FROM type::record('mail', $id) WHERE {READ_IN}"
        ))
        .bind(("id", id.to_string()))
        .bind(("xl_open", open))
        .bind(("xl_companies", companies))
        .await
        .map_err(AppError::from)?;
    let row: Option<Mail> = response.take(0).map_err(AppError::from)?;
    row.ok_or_else(|| AppError::not_found("mail.not_found").with("id", id))
}

/// A limit set by whoever runs the server, if any.
fn limit(variable: &str) -> Option<i64> {
    std::env::var(variable)
        .ok()
        .and_then(|value| value.trim().parse::<i64>().ok())
        .filter(|cap| *cap >= 0)
}

/// The limits this pass works to.
#[derive(Debug, Clone, Copy, Default)]
pub struct Limits {
    pub per_hour: Option<i64>,
    pub per_month: Option<i64>,
    pub per_day: Option<i64>,
}

impl Limits {
    pub fn from_environment() -> Self {
        Self {
            per_hour: limit(PER_HOUR),
            per_month: limit(PER_MONTH),
            per_day: limit(PER_DAY),
        }
    }
}

fn hour_key(now: DateTime<Utc>) -> String {
    format!("h{}", now.format("%Y%m%d%H"))
}

fn month_key(now: DateTime<Utc>) -> String {
    format!("m{}", now.format("%Y%m"))
}

fn day_key(now: DateTime<Utc>) -> String {
    format!("d{}", now.format("%Y%m%d"))
}

fn next_hour(now: DateTime<Utc>) -> DateTime<Utc> {
    let start = now
        .with_minute(0)
        .and_then(|at| at.with_second(0))
        .and_then(|at| at.with_nanosecond(0))
        .unwrap_or(now);
    start + Duration::hours(1)
}

fn next_day(now: DateTime<Utc>) -> DateTime<Utc> {
    Utc.with_ymd_and_hms(now.year(), now.month(), now.day(), 0, 0, 0)
        .single()
        .unwrap_or(now)
        + Duration::days(1)
}

fn next_month(now: DateTime<Utc>) -> DateTime<Utc> {
    let (year, month) = if now.month() == 12 {
        (now.year() + 1, 1)
    } else {
        (now.year(), now.month() + 1)
    };
    Utc.with_ymd_and_hms(year, month, 1, 0, 0, 0)
        .single()
        .unwrap_or(now + Duration::days(31))
}

/// The two counts, each a table of its own, named here and never passed in.
#[derive(Debug, Clone, Copy)]
enum Count {
    /// A workspace's hour and month.
    Workspace,
    /// The server's day, in the platform's database.
    Server,
}

impl Count {
    fn table(self) -> &'static str {
        match self {
            Count::Workspace => "mail_count",
            Count::Server => "mail_day",
        }
    }

    /// The row is born at nought, and one statement adds one only below the
    /// cap: two workers racing for the last one write the same row, so one of
    /// them finds it full.
    fn take(self) -> &'static str {
        match self {
            Count::Workspace => {
                "INSERT IGNORE INTO mail_count { id: type::record('mail_count', $key), sent: 0 };
                 UPDATE type::record('mail_count', $key) SET sent += 1 WHERE sent < $cap
                     RETURN VALUE sent;"
            }
            Count::Server => {
                "INSERT IGNORE INTO mail_day { id: type::record('mail_day', $key), sent: 0 };
                 UPDATE type::record('mail_day', $key) SET sent += 1 WHERE sent < $cap
                     RETURN VALUE sent;"
            }
        }
    }
}

/// Take one from a count, if there is room under `cap`.
async fn take_one(handle: &Handle, count: Count, key: &str, cap: i64) -> Result<bool> {
    let statement: &'static str = count.take();
    let mut response = handle
        .guarded(statement)
        .bind("key", key)
        .bind("cap", cap)
        .run()
        .await?;
    let taken: Vec<i64> = response.take(1)?;
    Ok(!taken.is_empty())
}

/// Give one back: a try that never reached the mail server spent nothing.
async fn give_back(handle: &Handle, count: Count, key: &str) -> Result<()> {
    handle
        .guarded("UPDATE type::record($table, $key) SET sent -= 1 WHERE sent > 0;")
        .bind("table", count.table())
        .bind("key", key)
        .run()
        .await?;
    Ok(())
}

/// How many went in the count named, nought when none did.
async fn counted(handle: &Handle, count: Count, key: &str) -> Result<i64> {
    let mut response = handle
        .conn()
        .query("SELECT VALUE sent FROM type::record($table, $key)")
        .bind(("table", count.table()))
        .bind(("key", key.to_string()))
        .await
        .map_err(AppError::from)?;
    let sent: Vec<i64> = response.take(0).map_err(AppError::from)?;
    Ok(sent.first().copied().unwrap_or(0))
}

/// Where a workspace stands against its limits, for the Sent mail screen.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Standing {
    pub this_hour: i64,
    pub per_hour: Option<i64>,
    pub this_month: i64,
    pub per_month: Option<i64>,
}

pub async fn standing(handle: &Handle, limits: Limits, now: DateTime<Utc>) -> Result<Standing> {
    Ok(Standing {
        this_hour: counted(handle, Count::Workspace, &hour_key(now)).await?,
        per_hour: limits.per_hour,
        this_month: counted(handle, Count::Workspace, &month_key(now)).await?,
        per_month: limits.per_month,
    })
}

/// What one pass did.
#[derive(Debug, Clone, Default, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Drained {
    pub sent: usize,
    pub later: usize,
    pub held: usize,
    pub given_up: usize,
    /// Waiting for the next hour, month or day.
    pub over_a_limit: usize,
    /// Claimed by another worker first.
    pub taken_by_another: usize,
}

#[derive(Debug, Deserialize, SurrealValue)]
struct Due {
    id: String,
    version: i64,
    /// The company it belongs to (`mail.company`), whose Reply-To it carries.
    company: String,
}

/// The name a workspace's mail comes from, and where answers to its first
/// company's mail went before each company said its own (`tenant.reply_to`).
pub(crate) async fn sender(ctx: &Ctx) -> Result<(String, Option<String>)> {
    let platform = ctx.platform().await?;
    let mut response = platform
        .conn()
        .query("SELECT name, reply_to FROM ONLY type::record('tenant', $key)")
        .bind(("key", ctx.tenant().as_str().to_string()))
        .await
        .map_err(AppError::from)?;
    let row: Option<serde_json::Value> = response.take(0).map_err(AppError::from)?;
    let row = row.unwrap_or_default();
    let name = row["name"]
        .as_str()
        .unwrap_or(ctx.tenant().as_str())
        .to_string();
    let reply_to = row["reply_to"].as_str().map(str::to_string);
    let signed = std::env::var(SIGNED_AS)
        .ok()
        .map(|product| product.trim().to_string())
        .filter(|product| !product.is_empty());
    Ok((
        signed.map_or_else(|| name.clone(), |product| format!("{name} · {product}")),
        reply_to,
    ))
}

/// Send what is due in this workspace (spec 076): the job `mail.send`.
pub async fn drain(ctx: &Ctx, post: &Post, limits: Limits) -> Result<Drained> {
    let handle = ctx.handle();
    let mut done = Drained::default();
    // A worker that stopped between claiming and answering left its mail
    // claimed: it waits again, at a new version.
    handle
        .guarded(format!(
            "UPDATE mail SET state = 'waiting', claimed_at = NONE, version += 1
             WHERE state = 'sending' AND claimed_at < time::now() - {CLAIM_MINUTES}m;"
        ))
        .run()
        .await?;
    forget(handle).await?;

    // `mail_due` is `(state, next_ns)`. `next_ns` is nanoseconds, so the range
    // is time order; a datetime index is not (ADR 0043).
    let mut response = handle
        .conn()
        .query(format!(
            "SELECT record::id(id) AS id, version,
                 record::id(company ?? type::record('company', 'the')) AS company
             FROM mail
             WHERE state = 'waiting' AND next_ns <= time::nano()
             ORDER BY next_at
             LIMIT {PER_PASS}"
        ))
        .await
        .map_err(AppError::from)?;
    let due: Vec<Due> = response.take(0).map_err(AppError::from)?;
    if due.is_empty() {
        return Ok(done);
    }
    let (from_name, earlier) = sender(ctx).await?;
    let replies = replies(handle, earlier).await?;
    let platform = ctx.platform().await?;
    // The operator's mail server comes first; without one, the workspace's
    // own, when its owner entered one (spec 076).
    let own = match post {
        Post::Server => crate::mail_server::in_use(handle).await?,
        Post::StandIn(_) => None,
    };

    for one in due {
        // Claimed at the version read, in one statement: of eight workers
        // reading the same row, one moves it on and the rest find nothing.
        let mut claimed = handle
            .guarded(format!(
                "UPDATE type::record('mail', $id) SET state = 'sending',
                     claimed_at = time::now(), version += 1
                 WHERE state = 'waiting' AND version = $version
                 RETURN {FIELDS};"
            ))
            .bind("id", one.id.as_str())
            .bind("version", one.version)
            .run()
            .await?;
        let claimed: Vec<Mail> = claimed.take(0)?;
        let Some(mail) = claimed.into_iter().next() else {
            done.taken_by_another += 1;
            continue;
        };
        let now = Utc::now();
        let Some(address) = mail.address.clone() else {
            settle(handle, &mail, "given_up", None, Some("mail.no_address"), 0).await?;
            done.given_up += 1;
            continue;
        };

        // Held back: the address said for good that it cannot receive.
        let held = digest(&folded(&address));
        let mut found = handle
            .conn()
            .query("SELECT VALUE record::id(id) FROM type::record('mail_held', $held)")
            .bind(("held", held.clone()))
            .await
            .map_err(AppError::from)?;
        let found: Vec<String> = found.take(0).map_err(AppError::from)?;
        if !found.is_empty() {
            settle(handle, &mail, "held", None, Some("mail.held"), 0).await?;
            done.held += 1;
            continue;
        }

        // The limits: the server's day, the workspace's month and hour.
        let mut taken: Vec<(Handle, Count, String)> = Vec::new();
        let mut wait_until = None;
        if let Some(cap) = limits.per_day {
            if take_one(&platform, Count::Server, &day_key(now), cap).await? {
                taken.push((platform.clone(), Count::Server, day_key(now)));
            } else {
                wait_until = Some(next_day(now));
            }
        }
        // The hour and the month are counted with or without a limit, so the
        // Sent mail screen says what went; past a limit the mail waits.
        if wait_until.is_none() {
            let cap = limits.per_month.unwrap_or(i64::MAX);
            if take_one(handle, Count::Workspace, &month_key(now), cap).await? {
                taken.push((handle.clone(), Count::Workspace, month_key(now)));
            } else {
                wait_until = Some(next_month(now));
                crate::notify::raise(
                    handle,
                    crate::notify::Message::to(
                        crate::notify::To::Role(crate::identity::Role::Owner),
                        "mail.alert.month_full",
                    )
                    .at(crate::notify::Level::Warning)
                    .with(serde_json::json!({ "limit": cap.to_string() }))
                    .pointing_at("screen:mail.list")
                    .once_about("mail.month_full", month_key(now)),
                )
                .await?;
            }
        }
        if wait_until.is_none() {
            let cap = limits.per_hour.unwrap_or(i64::MAX);
            if take_one(handle, Count::Workspace, &hour_key(now), cap).await? {
                taken.push((handle.clone(), Count::Workspace, hour_key(now)));
            } else {
                wait_until = Some(next_hour(now));
            }
        }
        if let Some(until) = wait_until {
            for (on, count, key) in &taken {
                give_back(on, *count, key).await?;
            }
            wait(handle, &mail, until).await?;
            done.over_a_limit += 1;
            continue;
        }

        // A file that cannot be read or made now is a mail that waits, as
        // one the mail server put off does: nothing goes without its file.
        let answer = match enclosed(ctx, &mail.files).await {
            Ok(files) => {
                let letter = Letter {
                    from_name: from_name.clone(),
                    reply_to: replies.get(&one.company).cloned(),
                    to: address.clone(),
                    subject: mail.subject.clone(),
                    body: mail.body.clone(),
                    files,
                };
                post.hand(own.as_ref(), &letter).await
            }
            Err(err) => {
                tracing::warn!(code = err.code, "a file a mail carries was not ready");
                Answer::Later(err.code)
            }
        };
        match answer {
            Answer::Taken => {
                settle(handle, &mail, "sent", None, None, 1).await?;
                done.sent += 1;
            }
            Answer::Later(why) => {
                for (on, count, key) in &taken {
                    give_back(on, *count, key).await?;
                }
                let attempts = mail.attempts + 1;
                if attempts >= ATTEMPTS {
                    settle(handle, &mail, "given_up", None, Some(&why), 1).await?;
                    tell_the_owner(handle, &mail).await?;
                    done.given_up += 1;
                } else {
                    let step = usize::try_from(attempts - 1)
                        .unwrap_or(0)
                        .min(LADDER.len() - 1);
                    let next = now + Duration::seconds(LADDER[step]);
                    settle(handle, &mail, "waiting", Some(next), Some(&why), 1).await?;
                    done.later += 1;
                }
            }
            Answer::Never { recipient, why } => {
                if recipient {
                    handle
                        .guarded(
                            "UPSERT type::record('mail_held', $held) SET address = $address,
                                 why = $why, held_at = time::now();",
                        )
                        .bind("held", held.as_str())
                        .bind("address", address.as_str())
                        .bind("why", why.as_str())
                        .run()
                        .await?;
                    settle(handle, &mail, "held", None, Some(&why), 1).await?;
                    done.held += 1;
                } else {
                    settle(handle, &mail, "given_up", None, Some(&why), 1).await?;
                    tell_the_owner(handle, &mail).await?;
                    done.given_up += 1;
                }
            }
        }
    }
    Ok(done)
}

/// Where answers go, by company: each company's own (`company.reply_to`), and
/// for the first company, until it says its own, the workspace's from before.
async fn replies(
    handle: &Handle,
    earlier: Option<String>,
) -> Result<std::collections::HashMap<String, String>> {
    let mut response = handle
        .conn()
        .query("SELECT record::id(id) AS id, reply_to FROM company WHERE reply_to != NONE")
        .await
        .map_err(AppError::from)?;
    let rows: Vec<serde_json::Value> = response.take(0).map_err(AppError::from)?;
    let mut replies: std::collections::HashMap<String, String> = rows
        .into_iter()
        .filter_map(|row| {
            Some((
                row["id"].as_str()?.to_string(),
                row["reply_to"].as_str()?.to_string(),
            ))
        })
        .collect();
    if let Some(earlier) = earlier {
        replies
            .entry(crate::identity::DEFAULT_COMPANY.to_string())
            .or_insert(earlier);
    }
    Ok(replies)
}

/// The files a mail carries, read from this workspace's store.
async fn enclosed(ctx: &Ctx, files: &[String]) -> Result<Vec<Enclosed>> {
    let mut out = Vec::with_capacity(files.len());
    for id in files {
        if let Some(made) = id.strip_prefix(MADE) {
            let mut parts = made.splitn(3, '|');
            let (Some(surface), Some(about), Some(language)) =
                (parts.next(), parts.next(), parts.next())
            else {
                return Err(AppError::internal("mail.file_not_made"));
            };
            let maker = MAKER
                .get()
                .ok_or_else(|| AppError::internal("mail.file_not_made"))?;
            let what =
                crate::shared::Shared::new(ctx.tenant(), surface, about, language, Utc::now());
            out.push(maker(ctx.clone(), what).await?);
            continue;
        }
        let (attachment, bytes) = crate::files::read(ctx.handle(), ctx.files(), id).await?;
        out.push(Enclosed {
            name: attachment.name.clone(),
            content_type: attachment.content_type.clone(),
            bytes,
        });
    }
    Ok(out)
}

/// Move a claimed mail on, at the version it was claimed at.
async fn settle(
    handle: &Handle,
    mail: &Mail,
    state: &str,
    next_at: Option<DateTime<Utc>>,
    why: Option<&str>,
    tried: i64,
) -> Result<()> {
    // At the version the claim left it: a row moved meanwhile is refused as
    // stale rather than answered as written (spec 072).
    handle
        .guarded(
            "LET $moved = (UPDATE type::record('mail', $id) SET state = $state,
                 attempts += $tried, last_error = $why ?? NONE, claimed_at = NONE,
                 next_at = IF $next THEN <datetime> $next ELSE next_at END,
                 sent_at = IF $state = 'sent' THEN time::now() ELSE sent_at END,
                 version += 1
             WHERE version = $version RETURN VALUE id);
             IF array::len($moved) = 0 { THROW '{\"code\":\"mail.stale\"}' };",
        )
        .bind("id", mail.id.as_str())
        .bind("state", state)
        .bind("tried", tried)
        .bind("why", why.map(str::to_string))
        .bind("next", next_at.map(|at| at.to_rfc3339()))
        .bind("version", mail.version)
        .run()
        .await?;
    Ok(())
}

/// Put a claimed mail back to wait for a limit's next window, no try spent.
async fn wait(handle: &Handle, mail: &Mail, until: DateTime<Utc>) -> Result<()> {
    settle(
        handle,
        mail,
        "waiting",
        Some(until),
        Some("mail.over_a_limit"),
        0,
    )
    .await
}

/// The owner, told once about a mail given up.
async fn tell_the_owner(handle: &Handle, mail: &Mail) -> Result<()> {
    crate::notify::raise(
        handle,
        crate::notify::Message::to(
            crate::notify::To::Role(crate::identity::Role::Owner),
            "mail.alert.given_up",
        )
        .at(crate::notify::Level::Warning)
        .with(serde_json::json!({ "subject": mail.subject }))
        .pointing_at("screen:mail.list")
        .once_about("mail.given_up", mail.id.clone()),
    )
    .await?;
    Ok(())
}

/// Clear the address of every mail sent or given up more than 90 days ago —
/// the row stays, for the counts — and let go of an address held back as
/// long: a mailbox that did not exist may exist now. Run on every pass, and by
/// the daily job `mail.forget`. Says how many mails it cleared.
pub async fn forget(handle: &Handle) -> Result<usize> {
    // The links handed out that are past their moment go the same night.
    crate::shared::sweep(handle).await?;
    let mut response = handle
        .guarded(format!(
            "UPDATE mail SET address = NONE, version += 1
             WHERE address != NONE AND state IN ['sent', 'given_up', 'held']
                 AND (sent_at ?? created_at) < time::now() - {KEPT_DAYS}d
             RETURN VALUE record::id(id);
             DELETE mail_held WHERE held_at < time::now() - {KEPT_DAYS}d;"
        ))
        .run()
        .await?;
    let cleared: Vec<String> = response.take(0)?;
    Ok(cleared.len())
}

/// The statement that clears what a mail holds of a person: its address and
/// words. The row stays, for the counts. `person` is a SurrealQL expression
/// naming the person, `table:id`.
pub(crate) fn forget_person_sql(person: &str) -> String {
    format!(
        "UPDATE mail SET address = NONE, body = '', version += 1\n    \
         WHERE for_whom = {person} AND (address != NONE OR body != '');\n"
    )
}

/// Clear what the outbox holds of a person for a module erasing in its own
/// sweep (spec 030, spec 076): the address and the words. The row stays, for
/// the counts.
pub async fn forget_person(handle: &Handle, person: &str) -> Result<()> {
    handle
        .guarded(forget_person_sql("$person"))
        .bind("person", person.to_string())
        .run()
        .await?;
    Ok(())
}

/// A page of the outbox, newest first: the Sent mail screen. Another
/// company's mail is not named.
pub async fn page(handle: &Handle, page: &crate::page::Page) -> Result<crate::page::Listing<Mail>> {
    let mut binds = Vec::new();
    crate::company::extend_binds(handle, &mut binds);
    crate::page::read(
        handle,
        crate::page::Source {
            table: "mail",
            fields: FIELDS,
            order_by: "id",
            sort_key: crate::page::SortKey::Id,
            newest_first: true,
            filter: &[READ_IN],
        },
        page,
        binds,
        |mail: &Mail| crate::page::Cursor::by_id(mail.id.clone()),
    )
    .await
}

/// One mail as its screen shows it: the mail, and what may be done with it.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Opened {
    #[serde(flatten)]
    pub mail: Mail,
    /// Given up or held back, with an address still on it.
    pub may_send_again: bool,
    pub is_draft: bool,
}

pub async fn open(handle: &Handle, id: &str) -> Result<Opened> {
    let mail = get(handle, id).await?;
    Ok(Opened {
        may_send_again: matches!(mail.state.as_str(), "given_up" | "held")
            && mail.address.is_some(),
        is_draft: mail.state == "draft",
        mail,
    })
}

/// Send a mail given up or held back again, at the version read: tried from
/// the first again, now, and its address no longer held back — a manager
/// pressing this is a manager saying the address can receive.
pub async fn again(ctx: &Ctx, id: &str, version: i64) -> Result<Mail> {
    let mail = get(ctx.handle(), id).await?;
    if !matches!(mail.state.as_str(), "given_up" | "held") {
        return Err(AppError::new("mail.not_again").on_field("id"));
    }
    let Some(address) = mail.address.clone() else {
        return Err(AppError::new("mail.no_address").on_field("id"));
    };
    ctx.handle()
        .guarded(
            "DELETE type::record('mail_held', $held);
             LET $moved = (UPDATE type::record('mail', $id) SET state = 'waiting',
                 attempts = 0, last_error = NONE, next_at = time::now(), version += 1
             WHERE version = $version AND state IN ['given_up', 'held'] RETURN VALUE id);
             IF array::len($moved) = 0 { THROW '{\"code\":\"mail.stale\",\"field\":\"version\"}' };",
        )
        .bind("held", digest(&folded(&address)))
        .bind("id", id)
        .bind("version", version)
        .run()
        .await?;
    get(ctx.handle(), id).await
}

/// A draft corrected by a person before it goes.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Correcting {
    pub id: String,
    pub version: i64,
    #[serde(default)]
    pub address: Option<String>,
    #[serde(default, rename = "title")]
    pub subject: Option<String>,
    #[serde(default)]
    pub body: Option<String>,
}

/// Correct a draft's address, subject or words, at the version read; a box
/// left empty keeps what was there. A draft sent to another address takes that
/// address's place in the rule of once: the same mail already queued for it is
/// refused.
pub async fn correct(ctx: &Ctx, input: Correcting) -> Result<Mail> {
    let given = |value: Option<String>| value.filter(|text| !text.trim().is_empty());
    let input = Correcting {
        address: given(input.address),
        subject: given(input.subject),
        body: given(input.body),
        ..input
    };
    let mail = get(ctx.handle(), &input.id).await?;
    if mail.state != "draft" {
        return Err(AppError::new("mail.not_a_draft").on_field("id"));
    }
    let address = input
        .address
        .map(|address| address.trim().to_string())
        .or(mail.address.clone())
        .unwrap_or_default();
    if !an_address(&address) {
        return Err(AppError::new("field.not_an_email").on_field("address"));
    }
    let subject = input
        .subject
        .map(|subject| subject.trim().to_string())
        .unwrap_or(mail.subject.clone());
    if subject.is_empty() {
        return Err(AppError::new("field.required").on_field("subject"));
    }
    let body = input.body.unwrap_or(mail.body.clone());
    let once = digest(&format!(
        "{}|{}|{}",
        mail.kind,
        mail.about,
        folded(&address)
    ));
    let written = ctx
        .handle()
        .guarded(
            "LET $moved = (UPDATE type::record('mail', $id) SET address = $address,
                 subject = $subject, body = $body, once = $once, version += 1
             WHERE version = $version AND state = 'draft' RETURN VALUE id);
             IF array::len($moved) = 0 { THROW '{\"code\":\"mail.stale\",\"field\":\"version\"}' };",
        )
        .bind("id", input.id.as_str())
        .bind("address", address.as_str())
        .bind("subject", subject.as_str())
        .bind("body", body.as_str())
        .bind("once", once.as_str())
        .bind("version", input.version)
        .run()
        .await;
    match written {
        Ok(_) => get(ctx.handle(), &input.id).await,
        Err(err) if err.code == "db.duplicate" => {
            Err(AppError::new("mail.already_queued").on_field("address"))
        }
        Err(err) => Err(err),
    }
}

/// Send a draft as it is now, at the version read.
pub async fn send_draft(ctx: &Ctx, id: &str, version: i64) -> Result<Mail> {
    let mail = get(ctx.handle(), id).await?;
    if mail.state != "draft" {
        return Err(AppError::new("mail.not_a_draft").on_field("id"));
    }
    ctx.handle()
        .guarded(
            "LET $moved = (UPDATE type::record('mail', $id) SET state = 'waiting',
                 next_at = time::now(), version += 1
             WHERE version = $version AND state = 'draft' RETURN VALUE id);
             IF array::len($moved) = 0 { THROW '{\"code\":\"mail.stale\",\"field\":\"version\"}' };",
        )
        .bind("id", id)
        .bind("version", version)
        .run()
        .await?;
    get(ctx.handle(), id).await
}

/// Where a workspace's mail stands, for the top of the Sent mail screen: this
/// hour's and this month's, against their limits where there are limits, and
/// where answers go.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Shown {
    pub hour: String,
    pub month: String,
    pub reply_to: Option<String>,
}

pub async fn shown(ctx: &Ctx, limits: Limits) -> Result<Shown> {
    let standing = standing(ctx.handle(), limits, Utc::now()).await?;
    let against = |count: i64, cap: Option<i64>| match cap {
        Some(cap) => format!("{count} / {cap}"),
        None => count.to_string(),
    };
    Ok(Shown {
        hour: against(standing.this_hour, standing.per_hour),
        month: against(standing.this_month, standing.per_month),
        reply_to: reply_to_of(ctx, &working_in(ctx.handle())).await?,
    })
}

/// Where answers to one company's mail go.
async fn reply_to_of(ctx: &Ctx, company: &str) -> Result<Option<String>> {
    let earlier = sender(ctx).await?.1;
    Ok(replies(ctx.handle(), earlier).await?.remove(company))
}

/// Say where answers to one company's mail go; nothing, and none.
/// The company named, or the one the request works in; a person
/// sets only a company they belong to, so a manager of one company never
/// takes another's answers.
pub async fn set_reply_to(
    ctx: &Ctx,
    address: Option<String>,
    company: Option<String>,
) -> Result<Option<String>> {
    let address = address
        .map(|address| address.trim().to_string())
        .filter(|address| !address.is_empty());
    if let Some(address) = address.as_deref()
        && !an_address(address)
    {
        return Err(AppError::new("field.not_an_email").on_field("address"));
    }
    let current = working_in(ctx.handle());
    let company = crate::company::write_company(
        ctx.handle(),
        Some(
            company
                .as_deref()
                .map(str::trim)
                .filter(|named| !named.is_empty())
                .unwrap_or(&current),
        ),
    )?;
    let mut written = ctx
        .handle()
        .guarded(
            "UPDATE type::record('company', $company) SET reply_to = $address ?? NONE,
                 version += 1 RETURN VALUE record::id(id);",
        )
        .bind("company", company.as_str())
        .bind("address", address.clone())
        .run()
        .await?;
    let written: Vec<String> = written.take(0)?;
    if written.is_empty() {
        return Err(AppError::not_found("identity.no_such_company").with("company", company));
    }
    // The workspace's address from before was the first company's: said
    // again, it gives way to the company's own.
    if company == crate::identity::DEFAULT_COMPANY {
        ctx.platform()
            .await?
            .guarded(
                "UPDATE type::record('tenant', $key) SET reply_to = NONE, version += 1
                 WHERE reply_to != NONE;",
            )
            .bind("key", ctx.tenant().as_str())
            .run()
            .await?;
    }
    Ok(address)
}

#[derive(Debug, Deserialize)]
struct ById {
    id: String,
}

#[derive(Debug, Deserialize)]
struct AtVersion {
    id: String,
    version: i64,
}

#[derive(Debug, Deserialize)]
struct ReplyTo {
    #[serde(default)]
    address: Option<String>,
    #[serde(default)]
    company: Option<String>,
}

/// What each write of the outbox is about, for the chain (spec 008): the mail.
pub const SUBJECTS: &[crate::registry::SubjectDef] = &[
    crate::registry::SubjectDef {
        action: "mail.again",
        kind: "mail",
        id: "id",
    },
    crate::registry::SubjectDef {
        action: "mail.correct",
        kind: "mail",
        id: "id",
    },
    crate::registry::SubjectDef {
        action: "mail.send_draft",
        kind: "mail",
        id: "id",
    },
];

/// The address is personal: never shown to an agent that reads answers
/// masked, and kept out of the chain (spec 076).
const ADDRESSED: &[&str] = &["address"];

/// The outbox's actions (spec 076): its jobs, and the Sent mail screen's.
pub fn definitions() -> Vec<crate::registry::ActionDef> {
    use crate::registry::{ActionDef, ActionKind};
    vec![
        ActionDef {
            name: "mail.send",
            permission: "platform.admin",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "Send the mail that is due, within the limits, and try again what the mail server put off",
            personal: &[],
            handler: |ctx, _input| {
                Box::pin(async move {
                    let done = drain(&ctx, &Post::current(), Limits::from_environment()).await?;
                    serde_json::to_value(done).map_err(|_| AppError::internal("action.bad_output"))
                })
            },
        },
        ActionDef {
            name: "mail.forget",
            permission: "platform.admin",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "Clear the address of every mail sent or given up more than 90 days ago",
            personal: &[],
            handler: |ctx, _input| {
                Box::pin(async move {
                    let cleared = forget(ctx.handle()).await?;
                    Ok(serde_json::json!({ "cleared": cleared }))
                })
            },
        },
        ActionDef {
            name: "mail.list",
            permission: ADMIN,
            kind: ActionKind::Read,
            confirm: false,
            script_safe: false,
            summary: "Every mail the workspace sent or is sending, newest first",
            personal: ADDRESSED,
            handler: |ctx, input| {
                Box::pin(async move {
                    let at: crate::page::Page = crate::wire::read(input)?;
                    let listing = page(ctx.handle(), &at).await?;
                    crate::page::answer(listing).await
                })
            },
        },
        ActionDef {
            name: "mail.one",
            permission: ADMIN,
            kind: ActionKind::Read,
            confirm: false,
            script_safe: false,
            summary: "One mail: its words, its state, and what may be done with it",
            personal: ADDRESSED,
            handler: |ctx, input| {
                Box::pin(async move {
                    let at: ById = crate::wire::read(input)?;
                    let opened = open(ctx.handle(), &at.id).await?;
                    serde_json::to_value(opened)
                        .map_err(|_| AppError::internal("action.bad_output"))
                })
            },
        },
        ActionDef {
            name: "mail.standing",
            permission: ADMIN,
            kind: ActionKind::Read,
            confirm: false,
            script_safe: false,
            summary: "This hour's and this month's mail against their limits, and where answers go",
            personal: &[],
            handler: |ctx, _input| {
                Box::pin(async move {
                    let now = shown(&ctx, Limits::from_environment()).await?;
                    serde_json::to_value(now).map_err(|_| AppError::internal("action.bad_output"))
                })
            },
        },
        ActionDef {
            name: "mail.again",
            permission: ADMIN,
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "Send a mail given up or held back again, its address allowed again",
            personal: ADDRESSED,
            handler: |ctx, input| {
                Box::pin(async move {
                    let at: AtVersion = crate::wire::read(input)?;
                    let mail = again(&ctx, &at.id, at.version).await?;
                    let mut answer = serde_json::to_value(mail)
                        .map_err(|_| AppError::internal("action.bad_output"))?;
                    answer["said"] = serde_json::json!({ "code": "mail.sent_again" });
                    Ok(answer)
                })
            },
        },
        ActionDef {
            name: "mail.correct",
            permission: ADMIN,
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "Correct a draft's address, subject or words before it goes",
            personal: ADDRESSED,
            handler: |ctx, input| {
                Box::pin(async move {
                    let input: Correcting = crate::wire::read(input)?;
                    let mail = correct(&ctx, input).await?;
                    let mut answer = serde_json::to_value(mail)
                        .map_err(|_| AppError::internal("action.bad_output"))?;
                    answer["said"] = serde_json::json!({ "code": "mail.corrected" });
                    Ok(answer)
                })
            },
        },
        ActionDef {
            name: "mail.send_draft",
            permission: ADMIN,
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "Send a draft as it is now",
            personal: ADDRESSED,
            handler: |ctx, input| {
                Box::pin(async move {
                    let at: AtVersion = crate::wire::read(input)?;
                    let mail = send_draft(&ctx, &at.id, at.version).await?;
                    let mut answer = serde_json::to_value(mail)
                        .map_err(|_| AppError::internal("action.bad_output"))?;
                    answer["said"] = serde_json::json!({ "code": "mail.queued" });
                    Ok(answer)
                })
            },
        },
        ActionDef {
            name: "mail.set_reply_to",
            permission: ADMIN,
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "Say where answers to the mail of the company you work in go, or that none do",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let given: ReplyTo = crate::wire::read(input)?;
                    let kept = set_reply_to(&ctx, given.address, given.company).await?;
                    Ok(serde_json::json!({
                        "address": kept,
                        "said": match &kept {
                            Some(address) => serde_json::json!({
                                "code": "mail.reply_to_set", "params": { "address": address },
                            }),
                            None => serde_json::json!({ "code": "mail.reply_to_cleared" }),
                        },
                    }))
                })
            },
        },
    ]
}
