//! IYS consent evidence (spec 201, round 4). The module owns the registry
//! port; a host may wire a live adapter later. The fake opens no socket.
//! Evidence is current only while its registry validity lasts. The legacy SMS
//! boolean is a cache and is never an input to this evidence.

use std::collections::{HashMap, VecDeque};
use std::future::Future;
use std::pin::Pin;
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use surrealdb::types::SurrealValue;
use xlarge_platform::company::{self, READ_IN};
use xlarge_platform::context::Ctx;
use xlarge_platform::error::{AppError, Result};

const ATTEMPTS: u32 = 3;
const CALL_TIMEOUT: Duration = Duration::from_secs(10);
pub(crate) const FIELDS: &str = "record::id(id) AS id, record::id(company ?? type::record('company', 'the')) AS company, phone, phone_hash, registry_ref, status, checked_at, valid_until, withdrawn_at";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Permission {
    Approved,
    Refused,
    Withdrawn,
}

impl Permission {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Approved => "approved",
            Self::Refused => "refused",
            Self::Withdrawn => "withdrawn",
        }
    }

    fn parse(value: &str) -> Result<Self> {
        match value.trim() {
            "approved" => Ok(Self::Approved),
            "refused" => Ok(Self::Refused),
            "withdrawn" => Ok(Self::Withdrawn),
            _ => Err(AppError::new("campaigns.iys_bad_status").on_field("status")),
        }
    }
}

/// Evidence answered or accepted by the registry, not a caller-written flag.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Proof {
    pub reference: String,
    pub status: Permission,
    pub checked_at: DateTime<Utc>,
    pub valid_until: Option<DateTime<Utc>>,
}

impl Proof {
    pub fn checked(
        reference: &str,
        status: Permission,
        checked_at: DateTime<Utc>,
        valid_until: Option<DateTime<Utc>>,
        now: DateTime<Utc>,
    ) -> Result<Self> {
        let reference = reference.trim();
        if reference.is_empty() || reference.chars().count() > 200 {
            return Err(AppError::new("campaigns.iys_bad_reference").on_field("registryRef"));
        }
        if checked_at > now {
            return Err(AppError::new("campaigns.iys_future_check").on_field("checkedAt"));
        }
        if status == Permission::Approved && valid_until.is_none() {
            return Err(AppError::new("campaigns.iys_validity_required").on_field("validUntil"));
        }
        if valid_until.is_some_and(|until| until < checked_at) {
            return Err(AppError::new("campaigns.iys_bad_validity").on_field("validUntil"));
        }
        Ok(Self {
            reference: reference.to_string(),
            status,
            checked_at,
            valid_until,
        })
    }
}

#[derive(Debug, Clone)]
pub struct Check {
    pub phone: String,
    pub at: DateTime<Utc>,
}

#[derive(Debug, Clone)]
pub struct Import {
    pub phone: String,
    pub proof: Proof,
    /// Stable for the same company, number, registry reference and check time.
    pub key: String,
}

#[derive(Debug, Clone)]
pub enum Reply {
    Evidence(Proof),
    Unavailable,
    MissingKey,
}

pub trait Registry: Send + Sync {
    fn check<'a>(&'a self, asked: &'a Check) -> Pin<Box<dyn Future<Output = Reply> + Send + 'a>>;
    fn import<'a>(&'a self, asked: &'a Import) -> Pin<Box<dyn Future<Output = Reply> + Send + 'a>>;
}

static PORT: OnceLock<&'static dyn Registry> = OnceLock::new();

/// Wire the process's one registry. The first host wiring wins.
pub fn wire(registry: &'static dyn Registry) -> bool {
    PORT.set(registry).is_ok()
}

pub fn wired() -> Option<&'static dyn Registry> {
    PORT.get().copied()
}

fn retry_delay(key: &str, attempt: u32) -> Duration {
    let digest = xlarge_platform::identity::digest_of(key);
    let jitter = u64::from(digest.as_bytes().first().copied().unwrap_or(0) % 25);
    Duration::from_millis(u64::from(attempt) * 50 + jitter)
}

#[derive(Clone, Copy)]
enum Operation<'a> {
    Check(&'a Check),
    Import(&'a Import),
}

async fn dispatch(registry: &dyn Registry, operation: Operation<'_>, key: &str) -> Result<Proof> {
    for attempt in 0..ATTEMPTS {
        let call = match operation {
            Operation::Check(asked) => registry.check(asked),
            Operation::Import(asked) => registry.import(asked),
        };
        let reply = match tokio::time::timeout(CALL_TIMEOUT, call).await {
            Ok(reply) => reply,
            Err(_) => Reply::Unavailable,
        };
        match reply {
            Reply::Evidence(proof) => return Ok(proof),
            Reply::MissingKey => return Err(AppError::new("campaigns.iys_missing_key")),
            Reply::Unavailable if attempt + 1 < ATTEMPTS => {
                tokio::time::sleep(retry_delay(key, attempt + 1)).await;
            }
            Reply::Unavailable => return Err(AppError::new("campaigns.iys_unavailable")),
        }
    }
    Err(AppError::new("campaigns.iys_unavailable"))
}

pub async fn check_with(registry: &dyn Registry, phone: &str, now: DateTime<Utc>) -> Result<Proof> {
    let asked = Check {
        phone: phone.to_string(),
        at: now,
    };
    let key = xlarge_platform::identity::digest_of(&format!("iys check:{phone}"));
    let proof = dispatch(registry, Operation::Check(&asked), &key).await?;
    Proof::checked(
        &proof.reference,
        proof.status,
        proof.checked_at,
        proof.valid_until,
        now,
    )
}

pub async fn import_with(
    registry: &dyn Registry,
    asked: &Import,
    now: DateTime<Utc>,
) -> Result<Proof> {
    let proof = dispatch(registry, Operation::Import(asked), &asked.key).await?;
    Proof::checked(
        &proof.reference,
        proof.status,
        proof.checked_at,
        proof.valid_until,
        now,
    )
}

#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct Evidence {
    #[serde(skip_serializing)]
    pub id: String,
    #[serde(skip_serializing)]
    pub company: String,
    pub phone: Option<String>,
    #[serde(skip_serializing)]
    pub phone_hash: String,
    pub registry_ref: String,
    pub status: String,
    pub checked_at: DateTime<Utc>,
    pub valid_until: Option<DateTime<Utc>>,
    pub withdrawn_at: Option<DateTime<Utc>>,
}

impl Evidence {
    /// Why this evidence refuses a send now. Approval with no validity, a
    /// future check, or an elapsed validity is stale rather than permission.
    pub fn refusal(&self, now: DateTime<Utc>) -> Option<&'static str> {
        match Permission::parse(&self.status) {
            Ok(Permission::Approved)
                if self.checked_at <= now && self.valid_until.is_some_and(|until| until > now) =>
            {
                None
            }
            Ok(Permission::Approved) => Some("stale_evidence"),
            Ok(Permission::Refused) => Some("refused"),
            Ok(Permission::Withdrawn) => Some("withdrawn"),
            Err(_) => Some("no_evidence"),
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Checking {
    pub phone: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Importing {
    pub phone: String,
    pub registry_ref: String,
    pub status: String,
    pub checked_at: String,
    pub valid_until: Option<String>,
}

fn phone(raw: &str) -> Result<String> {
    xlarge_platform::phone::kept(Some(raw.to_string()))?
        .ok_or_else(|| AppError::new("communication.sms_not_a_number").on_field("phone"))
}

async fn by_id(ctx: &Ctx, id: &str) -> Result<Evidence> {
    let (open, companies) = company::bound(ctx.handle());
    let mut found = ctx
        .handle()
        .conn()
        .query(format!(
            "SELECT {FIELDS} FROM type::record('iys_evidence', $id) WHERE {READ_IN}"
        ))
        .bind(("id", id.to_string()))
        .bind(("xl_open", open))
        .bind(("xl_companies", companies))
        .await
        .map_err(AppError::from)?;
    let row: Option<Evidence> = found.take(0).map_err(AppError::from)?;
    row.ok_or_else(|| AppError::not_found("campaigns.iys_no_evidence"))
}

async fn record(ctx: &Ctx, number: &str, proof: Proof) -> Result<Evidence> {
    let company_id = company::write_company(ctx.handle(), None)?;
    let phone_hash = xlarge_platform::identity::digest_of(number);
    let id = xlarge_platform::identity::digest_of(&format!("{company_id}:{phone_hash}"));
    let withdrawn_at = (proof.status == Permission::Withdrawn).then(|| ctx.now().to_rfc3339());
    // The deterministic row makes equal retries and concurrent checks one
    // write. An older answer cannot replace newer registry evidence.
    ctx.handle()
        .guarded(
            "LET $current = (SELECT checked_at FROM type::record('iys_evidence', $id));
             IF array::len($current) = 0 {
                 CREATE type::record('iys_evidence', $id) SET
                     company = type::record('company', $company), phone = $phone,
                     phone_hash = $phone_hash, registry_ref = $reference,
                     status = $status, checked_at = type::datetime($checked_at),
                     valid_until = IF ($valid_until ?? NONE) = NONE THEN NONE ELSE type::datetime($valid_until) END,
                     withdrawn_at = IF ($withdrawn_at ?? NONE) = NONE THEN NONE ELSE type::datetime($withdrawn_at) END;
             } ELSE IF $current[0].checked_at <= type::datetime($checked_at) {
                 UPDATE type::record('iys_evidence', $id) SET
                     phone = $phone, registry_ref = $reference, status = $status,
                     checked_at = type::datetime($checked_at),
                     valid_until = IF ($valid_until ?? NONE) = NONE THEN NONE ELSE type::datetime($valid_until) END,
                     withdrawn_at = IF ($withdrawn_at ?? NONE) = NONE THEN NONE ELSE type::datetime($withdrawn_at) END;
             };",
        )
        .bind("id", &id)
        .bind("company", &company_id)
        .bind("phone", number)
        .bind("phone_hash", phone_hash)
        .bind("reference", proof.reference)
        .bind("status", proof.status.as_str())
        .bind("checked_at", proof.checked_at.to_rfc3339())
        .bind("valid_until", proof.valid_until.map(|at| at.to_rfc3339()))
        .bind("withdrawn_at", withdrawn_at)
        .run()
        .await?;
    by_id(ctx, &id).await
}

pub async fn evidence(ctx: &Ctx) -> Result<Vec<Evidence>> {
    let (open, companies) = company::bound(ctx.handle());
    let mut found = ctx
        .handle()
        .conn()
        .query(format!(
            "SELECT {FIELDS} FROM iys_evidence WHERE {READ_IN}
             ORDER BY checked_at DESC LIMIT 200"
        ))
        .bind(("xl_open", open))
        .bind(("xl_companies", companies))
        .await
        .map_err(AppError::from)?;
    found.take(0).map_err(AppError::from)
}

pub async fn check(ctx: &Ctx, input: Checking) -> Result<Evidence> {
    let registry = wired().ok_or_else(|| AppError::new("campaigns.iys_not_configured"))?;
    check_using(ctx, input, registry).await
}

pub async fn check_using(ctx: &Ctx, input: Checking, registry: &dyn Registry) -> Result<Evidence> {
    let number = phone(&input.phone)?;
    let proof = check_with(registry, &number, ctx.now()).await?;
    record(ctx, &number, proof).await
}

pub async fn import(ctx: &Ctx, input: Importing) -> Result<Evidence> {
    let registry = wired().ok_or_else(|| AppError::new("campaigns.iys_not_configured"))?;
    import_using(ctx, input, registry).await
}

pub async fn import_using(
    ctx: &Ctx,
    input: Importing,
    registry: &dyn Registry,
) -> Result<Evidence> {
    let number = phone(&input.phone)?;
    let checked_at = xlarge_platform::clock::instant(&input.checked_at, ctx.timezone())
        .ok_or_else(|| AppError::new("campaigns.iys_bad_check_time").on_field("checkedAt"))?;
    let valid_until = input
        .valid_until
        .as_deref()
        .map(str::trim)
        .filter(|at| !at.is_empty())
        .map(|at| {
            xlarge_platform::clock::instant(at, ctx.timezone())
                .ok_or_else(|| AppError::new("campaigns.iys_bad_validity").on_field("validUntil"))
        })
        .transpose()?;
    let proof = Proof::checked(
        &input.registry_ref,
        Permission::parse(&input.status)?,
        checked_at,
        valid_until,
        ctx.now(),
    )?;
    let company_id = company::write_company(ctx.handle(), None)?;
    let key = xlarge_platform::identity::digest_of(&format!(
        "iys import:{company_id}:{}:{}:{}",
        xlarge_platform::identity::digest_of(&number),
        proof.reference,
        proof.checked_at.to_rfc3339()
    ));
    let asked = Import {
        phone: number.clone(),
        proof,
        key,
    };
    let proof = import_with(registry, &asked, ctx.now()).await?;
    record(ctx, &number, proof).await
}

/// The no-socket adapter used by tests and browser walks. Empty scripts answer
/// a successful deterministic check and accept an import unchanged.
#[derive(Debug, Default)]
pub struct Fake {
    inner: Mutex<FakeInner>,
}

#[derive(Debug, Default)]
struct FakeInner {
    checks: VecDeque<Reply>,
    imports: VecDeque<Reply>,
    asked: Vec<Asked>,
    completed: HashMap<String, Proof>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Asked {
    Check { phone: String },
    Import { phone: String, key: String },
}

impl Fake {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn script_checks(&self, replies: impl IntoIterator<Item = Reply>) {
        self.lock().checks.extend(replies);
    }

    pub fn script_imports(&self, replies: impl IntoIterator<Item = Reply>) {
        self.lock().imports.extend(replies);
    }

    pub fn asked(&self) -> Vec<Asked> {
        self.lock().asked.clone()
    }

    pub fn imported(&self) -> usize {
        self.lock().completed.len()
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, FakeInner> {
        self.inner
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
    }
}

impl Registry for Fake {
    fn check<'a>(&'a self, asked: &'a Check) -> Pin<Box<dyn Future<Output = Reply> + Send + 'a>> {
        let mut inner = self.lock();
        inner.asked.push(Asked::Check {
            phone: asked.phone.clone(),
        });
        let reply = inner.checks.pop_front().unwrap_or_else(|| {
            Reply::Evidence(Proof {
                reference: format!(
                    "FAKE-{}",
                    &xlarge_platform::identity::digest_of(&asked.phone)[..12]
                ),
                status: Permission::Approved,
                checked_at: asked.at,
                valid_until: asked.at.checked_add_signed(chrono::Duration::hours(24)),
            })
        });
        drop(inner);
        Box::pin(async move { reply })
    }

    fn import<'a>(&'a self, asked: &'a Import) -> Pin<Box<dyn Future<Output = Reply> + Send + 'a>> {
        let mut inner = self.lock();
        inner.asked.push(Asked::Import {
            phone: asked.phone.clone(),
            key: asked.key.clone(),
        });
        if let Some(proof) = inner.completed.get(&asked.key) {
            let reply = Reply::Evidence(proof.clone());
            drop(inner);
            return Box::pin(async move { reply });
        }
        let reply = inner
            .imports
            .pop_front()
            .unwrap_or_else(|| Reply::Evidence(asked.proof.clone()));
        if let Reply::Evidence(proof) = &reply {
            inner.completed.insert(asked.key.clone(), proof.clone());
        }
        drop(inner);
        Box::pin(async move { reply })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(text: &str) -> DateTime<Utc> {
        DateTime::parse_from_rfc3339(text)
            .expect("a test instant")
            .with_timezone(&Utc)
    }

    fn proof(status: Permission) -> Proof {
        Proof {
            reference: "IYS-1".into(),
            status,
            checked_at: at("2026-11-21T09:00:00Z"),
            valid_until: (status == Permission::Approved).then(|| at("2026-11-22T09:00:00Z")),
        }
    }

    #[test]
    fn only_current_approved_evidence_allows_a_send() {
        let mut evidence = Evidence {
            id: "one".into(),
            company: "the".into(),
            phone: Some("+905551112233".into()),
            phone_hash: "hash".into(),
            registry_ref: "IYS-1".into(),
            status: "approved".into(),
            checked_at: at("2026-11-21T09:00:00Z"),
            valid_until: Some(at("2026-11-22T09:00:00Z")),
            withdrawn_at: None,
        };
        assert_eq!(evidence.refusal(at("2026-11-21T10:00:00Z")), None);
        assert_eq!(
            evidence.refusal(at("2026-11-22T09:00:00Z")),
            Some("stale_evidence")
        );
        evidence.status = "refused".into();
        assert_eq!(
            evidence.refusal(at("2026-11-21T10:00:00Z")),
            Some("refused")
        );
        evidence.status = "withdrawn".into();
        assert_eq!(
            evidence.refusal(at("2026-11-21T10:00:00Z")),
            Some("withdrawn")
        );
    }

    #[tokio::test]
    async fn a_temporary_registry_failure_is_retried_and_a_missing_key_is_not() {
        let fake = Fake::new();
        fake.script_checks([
            Reply::Unavailable,
            Reply::Evidence(proof(Permission::Approved)),
        ]);
        let checked = check_with(&fake, "+905551112233", at("2026-11-21T10:00:00Z"))
            .await
            .expect("the second answer succeeds");
        assert_eq!(checked.reference, "IYS-1");
        assert_eq!(fake.asked().len(), 2);

        let missing = Fake::new();
        missing.script_checks([Reply::MissingKey]);
        let refused = check_with(&missing, "+905551112233", at("2026-11-21T10:00:00Z")).await;
        assert_eq!(
            refused.expect_err("missing key").code,
            "campaigns.iys_missing_key"
        );
        assert_eq!(missing.asked().len(), 1);
    }

    #[tokio::test]
    async fn an_import_retry_carries_one_key_and_completes_once() {
        let fake = Fake::new();
        fake.script_imports([Reply::Unavailable]);
        let asked = Import {
            phone: "+905551112233".into(),
            proof: proof(Permission::Approved),
            key: "stable-import-key".into(),
        };
        let now = at("2026-11-21T10:00:00Z");
        let (left, right) = tokio::join!(
            import_with(&fake, &asked, now),
            import_with(&fake, &asked, now)
        );
        assert!(left.is_ok() && right.is_ok());
        assert_eq!(fake.imported(), 1);
        let keys: Vec<String> = fake
            .asked()
            .into_iter()
            .filter_map(|one| match one {
                Asked::Import { key, .. } => Some(key),
                Asked::Check { .. } => None,
            })
            .collect();
        assert_eq!(keys.len(), 3);
        assert!(keys.iter().all(|key| key == "stable-import-key"));
    }
}
