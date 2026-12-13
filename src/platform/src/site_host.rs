//! Which public host names a workspace's site (spec 179).
//!
//! A subdomain of the configured site base is decided from the host alone.
//! A custom domain cannot be, because the site row lives in the workspace
//! the host is asking us to find. This table is that index. A row with no
//! `proved_at` is not a site host: it is from before this server read the
//! proof itself, and it holds nothing. A query that fails is not one either,
//! so the signed-in app still answers.

use crate::context::Ctx;
use crate::db::{Db, Handle, TenantId};
use crate::error::{AppError, Result};

/// Whose a host is, as one workspace may be told: its own, another's (never
/// which one), or nobody's.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Held {
    Here,
    Elsewhere,
    Free,
}

/// One workspace's hosts: what a module is given in place of the server's
/// database, which would open every workspace (ADR 0010, amended
/// 2026-12-09). It claims and forgets for its own workspace only, and of a
/// host another workspace holds it tells only that it is taken.
pub struct Hosts {
    platform: Handle,
    tenant: TenantId,
}

impl Hosts {
    /// The hosts of the workspace a context is in. A module's way in.
    pub async fn of(ctx: &Ctx) -> Result<Self> {
        Ok(Self {
            platform: ctx.platform().await?,
            tenant: ctx.tenant().clone(),
        })
    }

    /// The hosts of a workspace the caller names: the server's way in, and
    /// a test's. A module holds no `Db` to call it with.
    pub async fn on(db: &Db, tenant: &TenantId) -> Result<Self> {
        Ok(Self {
            platform: db.platform().await?,
            tenant: tenant.clone(),
        })
    }

    pub fn tenant(&self) -> &TenantId {
        &self.tenant
    }

    /// Whether a proved host is this workspace's, another's, or nobody's.
    pub async fn held(&self, host: &str) -> Result<Held> {
        Ok(match holder_on(&self.platform, host).await? {
            Some(holder) if holder == self.tenant => Held::Here,
            Some(_) => Held::Elsewhere,
            None => Held::Free,
        })
    }

    /// `claim`, for this workspace.
    pub async fn claim(&self, host: &str) -> Result<()> {
        claim_on(&self.platform, host, &self.tenant).await
    }

    /// `forget`, for this workspace.
    pub async fn forget(&self, host: &str) -> Result<()> {
        forget_on(&self.platform, host, &self.tenant).await
    }
}

/// Keep a host as a workspace's, once this server has seen its proof. A host
/// another workspace holds is refused (`site_host.taken`) by the database, so
/// two presses at once leave one holder. The host is bound, never written
/// into the query.
pub async fn claim(db: &Db, host: &str, tenant: &TenantId) -> Result<()> {
    claim_on(&db.platform().await?, host, tenant).await
}

async fn claim_on(platform: &Handle, host: &str, tenant: &TenantId) -> Result<()> {
    platform
        .guarded(
            "UPSERT type::record('site_host', $host)
             SET tenant = $tenant, verified = true, proved_at = time::now();",
        )
        .bind("host", host)
        .bind("tenant", tenant.as_str())
        .run()
        .await?;
    Ok(())
}

/// Forget a workspace's host. Another workspace's stays.
pub async fn forget(db: &Db, host: &str, tenant: &TenantId) -> Result<()> {
    forget_on(&db.platform().await?, host, tenant).await
}

async fn forget_on(platform: &Handle, host: &str, tenant: &TenantId) -> Result<()> {
    platform
        .guarded("DELETE type::record('site_host', $host) WHERE tenant = $tenant;")
        .bind("host", host)
        .bind("tenant", tenant.as_str())
        .run()
        .await?;
    Ok(())
}

/// Forget every host of a workspace that is being deleted, so the domain's
/// owner can prove it for another one.
pub(crate) async fn forget_all(db: &Db, tenant: &str) -> Result<()> {
    db.platform()
        .await?
        .guarded("DELETE site_host WHERE tenant = $tenant;")
        .bind("tenant", tenant)
        .run()
        .await?;
    Ok(())
}

/// The workspace that proved a host, when one did.
pub async fn holder(db: &Db, host: &str) -> Result<Option<TenantId>> {
    holder_on(&db.platform().await?, host).await
}

async fn holder_on(platform: &Handle, host: &str) -> Result<Option<TenantId>> {
    let mut response = platform
        .conn()
        .query(
            "SELECT VALUE tenant FROM type::record('site_host', $host)
             WHERE proved_at != NONE",
        )
        .bind(("host", host.to_string()))
        .await
        .map_err(AppError::from)?;
    let tenant: Option<String> = response.take(0).map_err(AppError::from)?;
    tenant.map(TenantId::parse).transpose()
}

/// The workspace a proved custom domain names. Missing, unproved, or a
/// database that cannot answer: none, so the caller keeps the request on
/// the signed-in app.
pub async fn workspace_of(db: &Db, host: &str) -> Option<TenantId> {
    holder(db, host).await.ok().flatten()
}
