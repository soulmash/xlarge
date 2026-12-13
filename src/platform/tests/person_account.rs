//! One person's Google or Microsoft grant. A refresh writes the seal back
//! only while it is still the seal the refresh opened. Its own test binary,
//! because the sealing key is one per process.

use std::sync::{Arc, LazyLock};

use futures::future::BoxFuture;
use xlarge_platform::db::{Db, Handle, TenantId};
use xlarge_platform::egress::{self, Answer, Egress, Outgoing as Call};
use xlarge_platform::error::{AppError, Result};
use xlarge_platform::identity::{self, NewUser, Role};
use xlarge_platform::person_account::{self, Connect};
use xlarge_platform::second_step::{self, Key};
use xlarge_platform::tenant::{self, NewTenant};

type Future<T> = BoxFuture<'static, Result<T>>;

static KEY: LazyLock<Key> = LazyLock::new(Key::generate);

async fn ready() -> Result<Handle> {
    second_step::serve(second_step::Served {
        key: || Some(&*KEY),
        everybody: || false,
        issuer: || "XL".to_string(),
    });
    let db = Db::in_memory().await?;
    tenant::create(
        &db,
        NewTenant {
            key: "acme".into(),
            name: "Acme".into(),
            timezone: None,
            base_currency: None,
            state: None,
        },
    )
    .await?;
    let handle = db.tenant(&TenantId::parse("acme")?).await?;
    identity::migrate(&handle).await?;
    Ok(handle)
}

/// A refresh saves only while the sealed row is still the one it opened.
/// Another worker that stored a grant in between keeps that seal.
#[tokio::test]
async fn a_refresh_does_not_overwrite_a_seal_that_moved() -> Result<()> {
    let handle = ready().await?;
    let person = identity::create_user(
        &handle,
        NewUser {
            email: "ada@acme.com".into(),
            name: "Ada".into(),
            role: Role::Staff,
            password: Some("a long enough password".into()),
        },
    )
    .await?;
    person_account::connect(
        &handle,
        &person.id,
        Connect {
            provider: "gmail".into(),
            client_id: "client.ada".into(),
            client_secret: "secret-ada".into(),
            refresh_token: "refresh-person-ada".into(),
            account: "ada@acme.com".into(),
        },
    )
    .await?;

    let writing = handle.clone();
    let person_id = person.id.clone();
    let resolve: egress::Resolve = Arc::new(|_host: String| -> Future<Vec<std::net::IpAddr>> {
        Box::pin(async { Ok(vec!["93.184.216.34".parse().expect("an address")]) })
    });
    let send: egress::Deliver = Arc::new(move |_outgoing: Call| -> Future<Answer> {
        let writing = writing.clone();
        let person_id = person_id.clone();
        Box::pin(async move {
            writing
                .conn()
                .query("UPDATE type::record('person_oauth', $id) SET sealed = 'other-worker'")
                .bind(("id", person_id))
                .await
                .map_err(AppError::from)?
                .check()
                .map_err(AppError::from)?;
            Ok(Answer {
                status: 200,
                body: br#"{"access_token":"token-late","expires_in":3600,"refresh_token":"refresh-late","token_type":"Bearer"}"#
                    .to_vec(),
            })
        })
    });
    let egress = Egress::stand_in(resolve, send);
    let (_provider, token) =
        person_account::access(&handle, &egress, &person.id, chrono::Utc::now()).await?;
    assert_eq!(token, "token-late");

    let sealed: Option<String> = handle
        .conn()
        .query("SELECT VALUE sealed FROM ONLY type::record('person_oauth', $id)")
        .bind(("id", person.id))
        .await
        .map_err(AppError::from)?
        .take(0)
        .map_err(AppError::from)?;
    assert_eq!(
        sealed.as_deref(),
        Some("other-worker"),
        "the grant saved while this refresh was out stays"
    );
    Ok(())
}
