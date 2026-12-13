//! A link that opens one screen's file about one record, for a while, without
//! signing in (spec 076): a test report a laboratory mails its customer.
//!
//! The link carries what it opens — the workspace, the screen, the record,
//! the language and the last moment it works — and a tag over all of it,
//! keyed with a secret of this server that is in no database, no takeout and
//! no log (`Handle::link_tag`). Change one character and the tag no longer
//! fits; past its moment it opens nothing. It opens that one file and nothing
//! else: it is no session.
//!
//! The workspace keeps a digest of each link it handed out, and nothing it
//! could be opened with (`shared_link`, which no takeout carries): a link
//! opens only while its digest is there. So a link dies before its moment
//! when what it opens is withdrawn — a report revised or a result sent back
//! (`revoke`) — and when the person it was for is erased (in the erasure's own
//! statement, by `for_whom`).
//!
//! The server's secret is worked out from its database password, so a new
//! password ends every link handed out before it, as a key rotated should.

use base64::Engine;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::db::{Handle, TenantId};
use crate::error::{AppError, Result};

/// The key a link's row is kept under: a digest of the whole link.
fn kept_as(token: &str) -> String {
    use sha2::Digest;
    hex::encode(sha2::Sha256::digest(token.as_bytes()))
}

/// What a link opens.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Shared {
    /// The workspace, so a link from one never opens another's.
    #[serde(rename = "w")]
    pub tenant: String,
    /// The screen whose file it is: `invoice.sheet`.
    #[serde(rename = "s")]
    pub surface: String,
    /// The record the screen is about.
    #[serde(rename = "a")]
    pub about: String,
    /// The language its words are in.
    #[serde(rename = "l")]
    pub language: String,
    /// The last moment it opens, in seconds.
    #[serde(rename = "u")]
    pub until: i64,
}

impl Shared {
    pub fn new(
        tenant: &TenantId,
        surface: &str,
        about: &str,
        language: &str,
        until: DateTime<Utc>,
    ) -> Self {
        Self {
            tenant: tenant.as_str().to_string(),
            surface: surface.to_string(),
            about: about.to_string(),
            language: language.to_string(),
            until: until.timestamp(),
        }
    }

    /// The last moment it opens.
    pub fn until(&self) -> DateTime<Utc> {
        DateTime::from_timestamp(self.until, 0).unwrap_or_default()
    }
}

fn base64url() -> base64::engine::GeneralPurpose {
    base64::engine::general_purpose::URL_SAFE_NO_PAD
}

/// The link's token: what it opens, then its tag, each in base64url. Its
/// digest is kept, with the person it is for, as `table:id`, when there is
/// one.
pub async fn sign(handle: &Handle, shared: &Shared, for_whom: Option<&str>) -> Result<String> {
    let text = serde_json::to_string(shared).map_err(|_| AppError::internal("shared.not_built"))?;
    let body = base64url().encode(text.as_bytes());
    let tag = base64url().encode(handle.link_tag(&body));
    let token = format!("{body}.{tag}");
    handle
        .guarded(
            "CREATE type::record('shared_link', $kept) SET surface = $surface, about = $about,
                 until = <datetime>$until, for_whom = $for_whom ?? NONE;",
        )
        .bind("kept", kept_as(&token))
        .bind("surface", shared.surface.as_str())
        .bind("about", shared.about.as_str())
        .bind("until", shared.until())
        .bind("for_whom", for_whom.map(str::to_string))
        .run()
        .await?;
    Ok(token)
}

/// What a token opens, when it is one this server signed for this workspace,
/// its moment has not passed and it was not taken back. Every refusal is the
/// same one, so a person trying tokens learns nothing from which part was
/// wrong.
pub async fn open(
    handle: &Handle,
    tenant: &TenantId,
    token: &str,
    now: DateTime<Utc>,
) -> Result<Shared> {
    let refused = || AppError::not_found("shared.not_found");
    let (body, tag) = token.split_once('.').ok_or_else(refused)?;
    let tag = base64url().decode(tag).map_err(|_| refused())?;
    if !crate::egress::same(&tag, &handle.link_tag(body)) {
        return Err(refused());
    }
    let text = base64url().decode(body).map_err(|_| refused())?;
    let shared: Shared = serde_json::from_slice(&text).map_err(|_| refused())?;
    if shared.tenant != tenant.as_str() || shared.until() < now {
        return Err(refused());
    }
    let mut found = handle
        .conn()
        .query("SELECT VALUE record::id(id) FROM type::record('shared_link', $kept)")
        .bind(("kept", kept_as(token)))
        .await
        .map_err(AppError::from)?;
    let kept: Vec<String> = found.take(0).map_err(AppError::from)?;
    if kept.is_empty() {
        return Err(refused());
    }
    Ok(shared)
}

/// Take back every link to one screen's file about one record: what it opens
/// was withdrawn.
pub async fn revoke(handle: &Handle, surface: &str, about: &str) -> Result<()> {
    handle
        .guarded("DELETE shared_link WHERE surface = $surface AND about = $about;")
        .bind("surface", surface)
        .bind("about", about)
        .run()
        .await?;
    Ok(())
}

/// Forget the links past their moment: they open nothing anyway.
pub async fn sweep(handle: &Handle) -> Result<()> {
    handle
        .guarded("DELETE shared_link WHERE until < time::now();")
        .run()
        .await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn a_link_opens_what_it_names_until_its_moment_and_nothing_changed() {
        let db = crate::db::Db::in_memory().await.expect("a database");
        let acme = TenantId::parse("acme").expect("a key");
        let other = TenantId::parse("other").expect("a key");
        let handle = db.tenant(&acme).await.expect("its database");
        let now = Utc::now();
        let shared = Shared::new(
            &acme,
            "invoice.sheet",
            "s1",
            "tr",
            now + chrono::Duration::days(30),
        );
        crate::identity::migrate(&handle).await.expect("migrated");
        let token = sign(&handle, &shared, Some("partner:p1"))
            .await
            .expect("signed");
        assert_eq!(
            open(&handle, &acme, &token, now).await.expect("opens"),
            shared
        );
        assert!(
            open(&handle, &other, &token, now).await.is_err(),
            "another workspace"
        );
        assert!(
            open(&handle, &acme, &token, now + chrono::Duration::days(31))
                .await
                .is_err(),
            "past its moment"
        );

        // Another record, the tag left as it was.
        let (_, tag) = token.split_once('.').expect("two parts");
        let mut changed = shared.clone();
        changed.about = "s2".into();
        let body = base64url().encode(serde_json::to_string(&changed).expect("text"));
        assert!(
            open(&handle, &acme, &format!("{body}.{tag}"), now)
                .await
                .is_err()
        );
        for broken in ["", ".", "abc", "abc.def"] {
            let refused = open(&handle, &acme, broken, now).await.expect_err(broken);
            assert_eq!(refused.code, "shared.not_found");
        }

        // Taken back: what it opens was withdrawn.
        revoke(&handle, "invoice.sheet", "s1")
            .await
            .expect("taken back");
        assert!(open(&handle, &acme, &token, now).await.is_err());
    }
}
