//! Whose a custom domain is (spec 179): the server decides, never the caller.

use std::collections::HashSet;
use std::sync::{Arc, LazyLock, Mutex};

use serde_json::json;
use xlarge_module_website::actions;
use xlarge_module_website::model::{Site, SiteChange};
use xlarge_platform::db::{Db, Handle, TenantId};
use xlarge_platform::error::Result;
use xlarge_platform::site_host;

/// What this binary's DNS carries: a record's name and its value.
static PUBLISHED: LazyLock<Mutex<HashSet<(String, String)>>> = LazyLock::new(Mutex::default);

/// No test asks a real resolver. Each uses a host of its own.
pub(crate) fn dns() {
    xlarge_platform::dns_txt::stand_in_for_this_process(Arc::new(|name, value| {
        Box::pin(async move {
            PUBLISHED
                .lock()
                .expect("the records")
                .contains(&(name, value))
        })
    }));
}

/// Publish the record a save answered with.
pub(crate) fn publish(site: &Site) {
    let record = site.domain_record.clone().expect("a record to publish");
    let mut published = PUBLISHED.lock().expect("the records");
    published.insert((record.name, record.value));
}

async fn ready() -> Result<Db> {
    dns();
    let db = Db::in_memory().await?;
    xlarge_platform::tenant::migrate(&db).await?;
    Ok(db)
}

async fn workspace(db: &Db, key: &str) -> Result<(TenantId, Handle)> {
    let tenant = TenantId::parse(key)?;
    let handle = db.tenant(&tenant).await?;
    xlarge_platform::identity::migrate(&handle).await?;
    xlarge_module_website::migrate(&handle).await?;
    Ok((tenant, handle))
}

/// A save as it crosses the wire, a caller's own `domainVerified` included.
async fn save(
    db: &Db,
    (tenant, handle): &(TenantId, Handle),
    domain: Option<&str>,
    version: Option<i64>,
) -> Result<Site> {
    let change: SiteChange = serde_json::from_value(json!({
        "title": "A shop",
        "domain": domain,
        "domainVerified": true,
        "version": version,
    }))
    .expect("a save");
    actions::save_site(&site_host::Hosts::on(db, tenant).await?, handle, change).await
}

async fn held_by(db: &Db, host: &str) -> Option<String> {
    site_host::workspace_of(db, host)
        .await
        .map(|tenant| tenant.as_str().to_string())
}

#[tokio::test]
async fn a_callers_word_is_not_the_proof() -> Result<()> {
    let db = ready().await?;
    let acme = workspace(&db, "acme").await?;
    let saved = save(&db, &acme, Some("word.customer.test"), None).await?;
    assert!(!saved.domain_verified);
    assert_eq!(held_by(&db, "word.customer.test").await, None);
    Ok(())
}

#[tokio::test]
async fn a_host_another_workspace_holds_is_refused() -> Result<()> {
    let db = ready().await?;
    let globex = workspace(&db, "globex").await?;
    site_host::claim(&db, "held.customer.test", &TenantId::parse("acme")?).await?;
    let refused = save(&db, &globex, Some("held.customer.test"), None).await;
    assert_eq!(
        held_by(&db, "held.customer.test").await.as_deref(),
        Some("acme")
    );
    assert_eq!(refused.expect_err("held").code, "site_host.taken");
    Ok(())
}

#[tokio::test]
async fn clearing_a_domain_leaves_another_workspaces_host() -> Result<()> {
    let db = ready().await?;
    let globex = workspace(&db, "globex").await?;
    let saved = save(&db, &globex, Some("kept.customer.test"), None).await?;
    site_host::claim(&db, "kept.customer.test", &TenantId::parse("acme")?).await?;
    save(&db, &globex, None, Some(saved.version)).await?;
    assert_eq!(
        held_by(&db, "kept.customer.test").await.as_deref(),
        Some("acme")
    );
    Ok(())
}

#[tokio::test]
async fn two_presses_at_once_for_one_host_leave_one_holder() -> Result<()> {
    let db = ready().await?;
    let acme = workspace(&db, "acme").await?;
    let globex = workspace(&db, "globex").await?;
    let host = "race.customer.test";
    publish(&save(&db, &acme, Some(host), None).await?);
    publish(&save(&db, &globex, Some(host), None).await?);
    let (one, two) = tokio::join!(
        save(&db, &acme, Some(host), Some(1)),
        save(&db, &globex, Some(host), Some(1)),
    );
    let holder = held_by(&db, host).await.expect("one holder");
    let (won, lost) = match holder.as_str() {
        "acme" => (one, two),
        _ => (two, one),
    };
    assert!(won?.domain_verified);
    assert_eq!(lost.expect_err("the other").code, "site_host.taken");

    // Both past every check, with only the database between them.
    let (one, two) = tokio::join!(
        site_host::claim(&db, "both.customer.test", &acme.0),
        site_host::claim(&db, "both.customer.test", &globex.0),
    );
    assert!(one.is_ok() != two.is_ok(), "{one:?} {two:?}");
    let lost = one.and(two).expect_err("the other");
    assert_eq!(lost.code, "site_host.taken");
    Ok(())
}

/// The record in DNS proves the host, for the workspace it was made for.
#[tokio::test]
async fn the_published_record_is_the_proof_and_only_for_its_workspace() -> Result<()> {
    let db = ready().await?;
    let acme = workspace(&db, "acme").await?;
    let globex = workspace(&db, "globex").await?;
    let host = "proof.customer.test";
    let mine = save(&db, &acme, Some(host), None).await?;
    let theirs = save(&db, &globex, Some(host), None).await?;
    publish(&mine);

    let theirs = save(&db, &globex, Some(host), Some(theirs.version)).await?;
    assert!(!theirs.domain_verified, "another workspace's record");
    let mine = save(&db, &acme, Some(host), Some(mine.version)).await?;
    assert!(mine.domain_verified);
    assert!(mine.domain_record.is_none(), "nothing left to publish");
    assert_eq!(held_by(&db, host).await.as_deref(), Some("acme"));
    Ok(())
}

/// A row from when the caller's word was enough: no site, holds nothing, and
/// its domain works again once it is proved.
#[tokio::test]
async fn a_domain_from_before_the_proof_waits_for_it() -> Result<()> {
    let db = ready().await?;
    let acme = workspace(&db, "acme").await?;
    let host = "before.customer.test";
    let saved = save(&db, &acme, Some(host), None).await?;
    db.platform()
        .await?
        .conn()
        .query("CREATE type::record('site_host', $host) SET tenant = 'globex', verified = true")
        .bind(("host", host))
        .await?
        .check()?;
    acme.1
        .conn()
        .query("UPDATE site SET domain_verified = true, version += 1")
        .await?
        .check()?;
    assert_eq!(held_by(&db, host).await, None);
    let hosts = site_host::Hosts::on(&db, &acme.0).await?;
    let read = actions::site(&hosts, &acme.1).await?.expect("a site");
    assert!(!read.domain_verified);

    publish(&saved);
    let saved = save(&db, &acme, Some(host), Some(read.version)).await?;
    assert!(saved.domain_verified);
    assert_eq!(held_by(&db, host).await.as_deref(), Some("acme"));
    Ok(())
}

/// A deleted workspace lets go of its domain, and nobody inherits it.
#[tokio::test]
async fn a_deleted_workspace_holds_no_domain() -> Result<()> {
    let db = ready().await?;
    let new =
        serde_json::from_value(json!({ "key": "gone", "name": "Gone" })).expect("a workspace");
    xlarge_platform::tenant::create(&db, new).await?;
    let host = "gone.customer.test";
    site_host::claim(&db, host, &TenantId::parse("gone")?).await?;
    xlarge_platform::tenant::delete(&db, &xlarge_platform::files::Store::in_memory(), "gone")
        .await?;
    assert_eq!(held_by(&db, host).await, None);
    site_host::claim(&db, host, &TenantId::parse("acme")?).await
}
