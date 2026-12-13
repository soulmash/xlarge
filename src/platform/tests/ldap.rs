//! Directory sign-in (spec 178, B53): a search then a bind, or a bind as the
//! person's own name. The directory in these tests is in this process. Nothing
//! is stored of a person but their distinguished name, and the service
//! password is sealed and left out of a takeout.

use std::sync::{LazyLock, Mutex};
use std::time::Duration;

use xlarge_platform::db::{Db, Handle, TenantId};
use xlarge_platform::error::{AppError, Result};
use xlarge_platform::files::Store;
use xlarge_platform::identity::{self, NewUser, Opened, Role};
use xlarge_platform::ldap::{self, Directory, Found, GroupSetting, LinkSetting, Setting};
use xlarge_platform::second_step::{self, Key};
use xlarge_platform::tenant::{self, NewTenant};

static KEY: LazyLock<Key> = LazyLock::new(Key::generate);

const SERVICE: &str = "cn=xl,ou=services,dc=acme,dc=example";
const SERVICE_PASSWORD: &str = "kept-secret";
const PERSON_PASSWORD: &str = "person-secret";
const BASE: &str = "ou=people,dc=acme,dc=example";
const GROUP_BASE: &str = "ou=groups,dc=acme,dc=example";
const STAFF: &str = "cn=staff,ou=groups,dc=acme,dc=example";
const MANAGERS: &str = "cn=managers,ou=groups,dc=acme,dc=example";
const OWNERS: &str = "cn=owners,ou=groups,dc=acme,dc=example";
const URL: &str = "ldaps://directory.acme.example";

struct Asked {
    dn: String,
    base: String,
    filter: String,
}

struct Book {
    service_password: String,
    people: Mutex<Vec<Found>>,
    own_groups: Mutex<Vec<String>>,
    named_groups: Mutex<Vec<String>>,
    down: Mutex<bool>,
    binds: Mutex<Vec<(String, String)>>,
    searches: Mutex<Vec<Asked>>,
}

impl Book {
    fn new(service_password: &str) -> Self {
        Self {
            service_password: service_password.to_string(),
            people: Mutex::new(Vec::new()),
            own_groups: Mutex::new(Vec::new()),
            named_groups: Mutex::new(Vec::new()),
            down: Mutex::new(false),
            binds: Mutex::new(Vec::new()),
            searches: Mutex::new(Vec::new()),
        }
    }

    fn accepts(&self, dn: &str, password: &str) -> bool {
        (dn == SERVICE && password == self.service_password) || password == PERSON_PASSWORD
    }

    fn answer(&self, base: &str, filter: &str) -> Vec<Found> {
        if filter.contains("objectClass=*") {
            // The person's own entry, with the lasting id the directory keeps
            // for whoever holds that name now.
            let id = self
                .people
                .lock()
                .expect("people")
                .iter()
                .find(|person| person.dn == base)
                .and_then(|person| person.id.clone());
            return vec![Found {
                dn: base.to_string(),
                groups: self.own_groups.lock().expect("groups").clone(),
                id,
            }];
        }
        if filter.starts_with("(|(member=") {
            return self
                .named_groups
                .lock()
                .expect("named")
                .iter()
                .map(|dn| Found {
                    dn: dn.clone(),
                    groups: Vec::new(),
                    id: None,
                })
                .collect();
        }
        self.people.lock().expect("people").clone()
    }
}

impl Directory for Book {
    async fn bind(&self, dn: &str, password: &str) -> Result<bool> {
        self.binds
            .lock()
            .expect("binds")
            .push((dn.to_string(), password.to_string()));
        if *self.down.lock().expect("down") {
            return Err(AppError::new("auth.ldap_unavailable"));
        }
        Ok(self.accepts(dn, password))
    }

    async fn search(
        &self,
        dn: &str,
        password: &str,
        base: &str,
        filter: &str,
    ) -> Result<Vec<Found>> {
        self.searches.lock().expect("searches").push(Asked {
            dn: dn.to_string(),
            base: base.to_string(),
            filter: filter.to_string(),
        });
        if *self.down.lock().expect("down") {
            return Err(AppError::new("auth.ldap_unavailable"));
        }
        if dn == SERVICE && password != self.service_password {
            return Err(AppError::new("auth.ldap_refused"));
        }
        if !self.accepts(dn, password) {
            return Err(AppError::new("auth.ldap_unavailable"));
        }
        Ok(self.answer(base, filter))
    }
}

struct Silent;

impl Directory for Silent {
    async fn bind(&self, _dn: &str, _password: &str) -> Result<bool> {
        std::future::pending().await
    }

    async fn search(
        &self,
        _dn: &str,
        _password: &str,
        _base: &str,
        _filter: &str,
    ) -> Result<Vec<Found>> {
        std::future::pending().await
    }
}

async fn ready() -> Result<(Db, Handle)> {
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
            name: "Acme Laboratory".into(),
            timezone: None,
            base_currency: None,
            state: None,
        },
    )
    .await?;
    let handle = db.tenant(&TenantId::parse("acme")?).await?;
    identity::migrate(&handle).await?;
    Ok((db, handle))
}

fn search_setting(password: Option<&str>, version: Option<i64>) -> Setting {
    Setting {
        url: URL.into(),
        starttls: false,
        mode: "search".into(),
        base: Some(BASE.into()),
        filter: Some("(mail={email})".into()),
        bind_dn: Some(SERVICE.into()),
        user_dn: None,
        password: password.map(str::to_string),
        version,
    }
}

fn dn_setting(url: &str, starttls: bool, version: Option<i64>) -> Setting {
    serde_json::from_value(serde_json::json!({
        "url": url,
        "mode": "dn",
        "userDn": "uid={email},ou=people,dc=acme,dc=example",
        "starttls": starttls,
        "version": version,
    }))
    .expect("a directory setting")
}

#[tokio::test]
async fn a_directory_uses_ldaps_or_starttls() -> Result<()> {
    let (_db, handle) = ready().await?;
    let cleartext = ldap::set(
        &handle,
        dn_setting("ldap://directory.acme.example", false, None),
    )
    .await
    .expect_err("cleartext LDAP carries passwords without encryption");
    assert_eq!(cleartext.code, "auth.ldap_bad_url");

    let starttls = ldap::set(
        &handle,
        dn_setting("ldap://directory.acme.example", true, None),
    )
    .await?;
    assert_eq!(starttls["server"]["starttls"], true);

    let ldaps = ldap::set(&handle, dn_setting(URL, false, Some(1))).await?;
    assert_eq!(ldaps["server"]["url"], URL);
    assert_eq!(ldaps["server"]["starttls"], false);
    Ok(())
}

fn code_of(err: &AppError) -> &str {
    &err.code
}

async fn users_named(handle: &Handle, email: &str) -> Result<Vec<identity::User>> {
    let users = identity::list_users(handle).await?;
    Ok(users
        .into_iter()
        .filter(|user| user.email == email)
        .collect())
}

async fn password_of(handle: &Handle, email: &str) -> Result<serde_json::Value> {
    let mut response = handle
        .conn()
        .query("SELECT password_hash FROM app_user WHERE email = $email")
        .bind(("email", email.to_string()))
        .await
        .map_err(AppError::from)?;
    let rows: Vec<serde_json::Value> = response.take(0).map_err(AppError::from)?;
    Ok(rows.into_iter().next().unwrap_or(serde_json::Value::Null))
}

async fn remembered(handle: &Handle) -> Result<Vec<serde_json::Value>> {
    let mut response = handle
        .conn()
        .query("SELECT * FROM ldap_person")
        .await
        .map_err(AppError::from)?;
    response.take(0).map_err(AppError::from)
}

fn session(opened: Option<Opened>) -> identity::Grant {
    match opened {
        Some(Opened::Session(grant)) => grant,
        other => panic!("expected a session, got {other:?}"),
    }
}

#[tokio::test]
async fn a_search_then_bind_opens_one_account_and_stores_only_the_dn() -> Result<()> {
    let (_db, handle) = ready().await?;
    let none = ldap::try_sign_in(&handle, "ada@acme.example", PERSON_PASSWORD).await?;
    assert!(
        none.is_none(),
        "no directory is connected, so nothing is asked"
    );

    ldap::set(&handle, search_setting(Some(SERVICE_PASSWORD), None)).await?;
    ldap::set_group(
        &handle,
        GroupSetting {
            dn: STAFF.into(),
            role: "staff".into(),
        },
    )
    .await?;
    ldap::set_group(
        &handle,
        GroupSetting {
            dn: MANAGERS.into(),
            role: "manager".into(),
        },
    )
    .await?;
    let book = Book::new(SERVICE_PASSWORD);
    book.people.lock().expect("people").push(Found {
        dn: "uid=ada,ou=people,dc=acme,dc=example".into(),
        groups: vec![STAFF.into()],
        id: None,
    });
    *book.own_groups.lock().expect("groups") = vec![STAFF.into()];
    *book.named_groups.lock().expect("named") = vec![MANAGERS.into()];

    let grant =
        session(ldap::sign_in_with(&handle, &book, "Ada@Acme.example", PERSON_PASSWORD).await?);
    assert_eq!(grant.user.email, "ada@acme.example");
    assert_eq!(grant.user.role, "manager", "the higher group wins");
    assert_eq!(
        identity::get_user(&handle, "ada@acme.example").await?.state,
        "active"
    );
    assert!(!grant.token.is_empty());
    assert_eq!(users_named(&handle, "ada@acme.example").await?.len(), 1);
    let stored = password_of(&handle, "ada@acme.example").await?;
    assert!(stored["password_hash"].is_null(), "{stored}");
    let people = remembered(&handle).await?;
    assert_eq!(people.len(), 1, "{people:?}");
    let text = serde_json::to_string(&people).expect("text");
    assert!(
        text.contains("uid=ada,ou=people,dc=acme,dc=example"),
        "{text}"
    );
    assert!(!text.contains(PERSON_PASSWORD), "{text}");
    assert!(!text.contains(SERVICE_PASSWORD), "{text}");
    assert!(
        !text.contains("manager") && !text.contains("staff"),
        "a group is not stored of the person: {text}"
    );
    assert_eq!(
        identity::sessions_of(&handle, &grant.user.id).await?.len(),
        1
    );

    *book.named_groups.lock().expect("named") = vec![OWNERS.into()];
    ldap::set_group(
        &handle,
        GroupSetting {
            dn: OWNERS.into(),
            role: "owner".into(),
        },
    )
    .await?;
    let again =
        session(ldap::sign_in_with(&handle, &book, "ada@acme.example", PERSON_PASSWORD).await?);
    assert_eq!(again.user.id, grant.user.id, "the same account");
    assert_eq!(again.user.role, "owner");
    assert_eq!(users_named(&handle, "ada@acme.example").await?.len(), 1);
    assert_eq!(remembered(&handle).await?.len(), 1);
    Ok(())
}

#[tokio::test]
async fn a_wrong_password_and_an_unknown_person_open_nothing() -> Result<()> {
    let (_db, handle) = ready().await?;
    ldap::set(&handle, search_setting(Some(SERVICE_PASSWORD), None)).await?;
    let book = Book::new(SERVICE_PASSWORD);

    let missed = ldap::sign_in_with(&handle, &book, "a*b@acme.example", PERSON_PASSWORD).await?;
    assert!(missed.is_none());
    let filter = ldap::person_filter("(mail={email})", "a*b@acme.example");
    {
        let asked = book.searches.lock().expect("searches");
        assert_eq!(asked[0].dn, SERVICE);
        assert_eq!(asked[0].base, BASE);
        assert_eq!(asked[0].filter, filter, "{}", asked[0].filter);
        assert!(asked[0].filter.contains("\\2a"), "{}", asked[0].filter);
        assert!(!asked[0].filter.contains("a*b"), "{}", asked[0].filter);
    }
    assert!(users_named(&handle, "a*b@acme.example").await?.is_empty());

    book.people.lock().expect("people").extend([
        Found {
            dn: "uid=one,ou=people,dc=acme,dc=example".into(),
            groups: Vec::new(),
            id: None,
        },
        Found {
            dn: "uid=two,ou=people,dc=acme,dc=example".into(),
            groups: Vec::new(),
            id: None,
        },
    ]);
    let ambiguous = ldap::sign_in_with(&handle, &book, "ada@acme.example", PERSON_PASSWORD).await?;
    assert!(
        ambiguous.is_none(),
        "two people for one address is not a guess"
    );
    assert!(users_named(&handle, "ada@acme.example").await?.is_empty());

    *book.people.lock().expect("people") = vec![Found {
        dn: "uid=ada,ou=people,dc=acme,dc=example".into(),
        groups: Vec::new(),
        id: None,
    }];
    let wrong = ldap::sign_in_with(&handle, &book, "ada@acme.example", "nope").await?;
    assert!(
        wrong.is_none(),
        "a password the directory refuses falls through"
    );
    assert!(users_named(&handle, "ada@acme.example").await?.is_empty());
    assert!(remembered(&handle).await?.is_empty());
    Ok(())
}

#[tokio::test]
async fn a_dn_bind_uses_the_persons_name_and_the_higher_group_wins() -> Result<()> {
    let (_db, handle) = ready().await?;
    ldap::set(
        &handle,
        Setting {
            url: URL.into(),
            starttls: false,
            mode: "dn".into(),
            base: Some(GROUP_BASE.into()),
            filter: None,
            bind_dn: None,
            user_dn: Some("uid={email},ou=people,dc=acme,dc=example".into()),
            password: None,
            version: None,
        },
    )
    .await?;
    let book = Book::new(SERVICE_PASSWORD);
    let email = "a+b@acme.example";
    let name = ldap::person_dn("uid={email},ou=people,dc=acme,dc=example", email);
    assert!(name.contains("\\2b"), "{name}");
    assert!(!name.contains("a+b"), "{name}");

    let first = session(ldap::sign_in_with(&handle, &book, email, PERSON_PASSWORD).await?);
    assert_eq!(first.user.role, "staff", "no group maps to staff");
    let bound = book.binds.lock().expect("binds")[0].0.clone();
    assert_eq!(bound, name, "{bound}");
    drop(bound);

    ldap::set_group(
        &handle,
        GroupSetting {
            dn: STAFF.into(),
            role: "staff".into(),
        },
    )
    .await?;
    ldap::set_group(
        &handle,
        GroupSetting {
            dn: OWNERS.into(),
            role: "owner".into(),
        },
    )
    .await?;
    *book.own_groups.lock().expect("groups") = vec![STAFF.into()];
    *book.named_groups.lock().expect("named") = vec![OWNERS.into()];
    let higher = session(ldap::sign_in_with(&handle, &book, email, PERSON_PASSWORD).await?);
    assert_eq!(higher.user.id, first.user.id);
    assert_eq!(higher.user.role, "owner", "the higher group wins");
    let people = remembered(&handle).await?;
    assert_eq!(people[0]["dn"].as_str(), Some(name.as_str()), "{people:?}");
    let text = serde_json::to_string(&people).expect("text");
    assert!(!text.contains(PERSON_PASSWORD), "{text}");
    let mut secrets = handle
        .conn()
        .query("SELECT * FROM ldap_secret")
        .await
        .map_err(AppError::from)?;
    let secrets: Vec<serde_json::Value> = secrets.take(0).map_err(AppError::from)?;
    assert!(
        secrets.is_empty(),
        "a name template keeps no service password"
    );
    Ok(())
}

#[tokio::test]
async fn the_service_password_is_sealed_and_left_out_of_a_takeout() -> Result<()> {
    let (db, handle) = ready().await?;
    let shown = ldap::set(&handle, search_setting(Some(SERVICE_PASSWORD), None)).await?;
    let text = shown.to_string();
    assert!(!text.contains(SERVICE_PASSWORD), "{text}");
    assert_eq!(shown["passwordKept"], true, "{shown}");
    assert_eq!(shown["canKeepAPassword"], true, "{shown}");
    assert_eq!(shown["server"]["url"], URL, "{shown}");
    assert_eq!(shown["server"]["mode"], "search");
    assert_eq!(shown["server"]["base"], BASE);
    assert_eq!(shown["server"]["filter"], "(mail={email})");
    assert_eq!(shown["server"]["bindDn"], SERVICE);
    assert!(shown["server"]["password"].is_null(), "{shown}");
    let version = shown["server"]["version"].as_i64().expect("a version");

    let mut rows = handle
        .conn()
        .query("SELECT sealed, key_id FROM ldap_secret")
        .await
        .map_err(AppError::from)?;
    let rows: Vec<serde_json::Value> = rows.take(0).map_err(AppError::from)?;
    assert_eq!(rows.len(), 1, "{rows:?}");
    let sealed = rows[0]["sealed"].as_str().expect("sealed").to_string();
    assert!(!sealed.contains(SERVICE_PASSWORD), "{sealed}");
    assert_eq!(rows[0]["key_id"].as_str().expect("key").len(), 16);

    let kept = ldap::set(&handle, search_setting(None, Some(version))).await?;
    assert!(!kept.to_string().contains(SERVICE_PASSWORD));
    let mut again = handle
        .conn()
        .query("SELECT sealed FROM ldap_secret")
        .await
        .map_err(AppError::from)?;
    let again: Vec<serde_json::Value> = again.take(0).map_err(AppError::from)?;
    assert_eq!(again[0]["sealed"].as_str(), Some(sealed.as_str()));

    let takeout = tenant::export(&db, &Store::in_memory(), "acme").await?;
    assert!(takeout.contains(URL), "{takeout}");
    assert!(!takeout.contains(SERVICE_PASSWORD));
    assert!(!takeout.contains("ldap_secret:"), "{takeout}");
    Ok(())
}

#[tokio::test]
async fn the_last_owner_is_not_demoted() -> Result<()> {
    let (_db, handle) = ready().await?;
    identity::create_user(
        &handle,
        NewUser {
            email: "owner@acme.example".into(),
            name: "Owner".into(),
            role: Role::Owner,
            password: Some("local-password".into()),
        },
    )
    .await?;
    ldap::set(&handle, search_setting(Some(SERVICE_PASSWORD), None)).await?;
    ldap::set_group(
        &handle,
        GroupSetting {
            dn: STAFF.into(),
            role: "staff".into(),
        },
    )
    .await?;
    let book = Book::new(SERVICE_PASSWORD);
    book.people.lock().expect("people").push(Found {
        dn: "uid=owner,ou=people,dc=acme,dc=example".into(),
        groups: vec![STAFF.into()],
        id: None,
    });
    *book.own_groups.lock().expect("groups") = vec![STAFF.into()];
    // An owner's account is linked to the directory on an owner's word.
    ldap::link(&handle, link_to("owner@acme.example", None)).await?;
    let grant =
        session(ldap::sign_in_with(&handle, &book, "owner@acme.example", PERSON_PASSWORD).await?);
    assert_eq!(grant.user.role, "owner");
    assert_eq!(
        identity::get_user(&handle, "owner@acme.example")
            .await?
            .role,
        "owner"
    );
    assert!(!grant.token.is_empty());
    Ok(())
}

#[tokio::test]
async fn a_directory_that_is_down_is_a_clear_error() -> Result<()> {
    let (_db, handle) = ready().await?;
    ldap::set(&handle, search_setting(Some(SERVICE_PASSWORD), None)).await?;
    let book = Book::new("other-secret");
    *book.down.lock().expect("down") = true;
    book.people.lock().expect("people").push(Found {
        dn: "uid=ada,ou=people,dc=acme,dc=example".into(),
        groups: Vec::new(),
        id: None,
    });
    let down = ldap::sign_in_with(&handle, &book, "ada@acme.example", PERSON_PASSWORD)
        .await
        .expect_err("a directory that is down");
    assert_eq!(code_of(&down), "auth.ldap_unavailable");

    *book.down.lock().expect("down") = false;
    let refused = ldap::sign_in_with(&handle, &book, "ada@acme.example", PERSON_PASSWORD)
        .await
        .expect_err("the service account was refused");
    assert_eq!(code_of(&refused), "auth.ldap_refused");
    assert!(users_named(&handle, "ada@acme.example").await?.is_empty());
    Ok(())
}

#[tokio::test]
async fn a_directory_that_never_answers_does_not_hold_sign_in_open() -> Result<()> {
    let (_db, handle) = ready().await?;
    ldap::set(
        &handle,
        Setting {
            url: URL.into(),
            starttls: false,
            mode: "dn".into(),
            base: None,
            filter: None,
            bind_dn: None,
            user_dn: Some("uid={email},ou=people,dc=acme,dc=example".into()),
            password: None,
            version: None,
        },
    )
    .await?;

    let answer = tokio::time::timeout(
        Duration::from_secs(12),
        ldap::sign_in_with(&handle, &Silent, "ada@acme.example", PERSON_PASSWORD),
    )
    .await
    .expect("the directory call has its own deadline");
    let err = answer.expect_err("a silent directory is unavailable");
    assert_eq!(code_of(&err), "auth.ldap_unavailable");
    Ok(())
}

fn link_to(account: &str, address: Option<&str>) -> LinkSetting {
    LinkSetting {
        account: account.into(),
        address: address.map(str::to_string),
    }
}

fn person(dn: &str, id: Option<&str>) -> Found {
    Found {
        dn: dn.into(),
        groups: Vec::new(),
        id: id.map(str::to_string),
    }
}

fn refused(answer: Result<Option<Opened>>) -> AppError {
    match answer {
        Err(err) => err,
        Ok(other) => panic!("expected a refusal, got {other:?}"),
    }
}

async fn user_of_dn(handle: &Handle, dn: &str) -> Result<Option<String>> {
    let mut response = handle
        .conn()
        .query("SELECT VALUE record::id(user) FROM ldap_person WHERE dn = $dn")
        .bind(("dn", dn.to_string()))
        .await
        .map_err(AppError::from)?;
    let users: Vec<String> = response.take(0).map_err(AppError::from)?;
    Ok(users.into_iter().next())
}

const ADA: &str = "uid=ada,ou=people,dc=acme,dc=example";
const BOB: &str = "uid=bob,ou=people,dc=acme,dc=example";
const ADA_ID: &str = "0b9a3a5e-8a43-4f3e-9c1d-6f1f0d0a0001";
const BOB_ID: &str = "0b9a3a5e-8a43-4f3e-9c1d-6f1f0d0a0002";

/// The risk: Ada's address moved to Bob in the directory. Bob's
/// password and Bob's entry must not open Ada's account; Ada, at her new
/// address, still opens hers, because the directory's lasting id is hers.
#[tokio::test]
async fn an_address_that_moved_to_another_person_does_not_open_the_first_ones_account() -> Result<()>
{
    let (_db, handle) = ready().await?;
    ldap::set(&handle, search_setting(Some(SERVICE_PASSWORD), None)).await?;
    let book = Book::new(SERVICE_PASSWORD);
    *book.people.lock().expect("people") = vec![person(ADA, Some(ADA_ID))];
    let ada =
        session(ldap::sign_in_with(&handle, &book, "ada@acme.example", PERSON_PASSWORD).await?);

    // The directory gives Ada a new address, and her old one to Bob.
    *book.people.lock().expect("people") = vec![person(BOB, Some(BOB_ID))];
    let err =
        refused(ldap::sign_in_with(&handle, &book, "ada@acme.example", PERSON_PASSWORD).await);
    assert_eq!(code_of(&err), "auth.ldap_taken");
    assert_eq!(
        user_of_dn(&handle, ADA).await?.as_deref(),
        Some(ada.user.id.as_str()),
        "Ada's account stays Ada's"
    );
    assert_eq!(
        user_of_dn(&handle, BOB).await?,
        None,
        "Bob is linked to nothing"
    );
    assert_eq!(identity::sessions_of(&handle, &ada.user.id).await?.len(), 1);

    *book.people.lock().expect("people") = vec![person(ADA, Some(ADA_ID))];
    let again = session(
        ldap::sign_in_with(&handle, &book, "ada.lovelace@acme.example", PERSON_PASSWORD).await?,
    );
    assert_eq!(
        again.user.id, ada.user.id,
        "her lasting id opens her account"
    );
    assert!(
        users_named(&handle, "ada.lovelace@acme.example")
            .await?
            .is_empty()
    );

    // Renamed in the directory, she is still herself: the id, not the name.
    let renamed = "uid=ada.lovelace,ou=people,dc=acme,dc=example";
    *book.people.lock().expect("people") = vec![person(renamed, Some(ADA_ID))];
    let renamed_in = session(
        ldap::sign_in_with(&handle, &book, "ada.lovelace@acme.example", PERSON_PASSWORD).await?,
    );
    assert_eq!(renamed_in.user.id, ada.user.id);
    assert_eq!(
        user_of_dn(&handle, renamed).await?.as_deref(),
        Some(ada.user.id.as_str())
    );
    assert_eq!(remembered(&handle).await?.len(), 1);
    Ok(())
}

/// In the name mode the name is written from the address, so the name moves
/// with the address: the id the directory gives tells the two people apart.
#[tokio::test]
async fn a_name_written_from_a_moved_address_does_not_open_the_first_ones_account() -> Result<()> {
    let (_db, handle) = ready().await?;
    ldap::set(&handle, dn_setting(URL, false, None)).await?;
    let email = "ada@acme.example";
    let name = ldap::person_dn("uid={email},ou=people,dc=acme,dc=example", email);
    let book = Book::new(SERVICE_PASSWORD);
    *book.people.lock().expect("people") = vec![person(&name, Some(ADA_ID))];
    let ada = session(ldap::sign_in_with(&handle, &book, email, PERSON_PASSWORD).await?);

    *book.people.lock().expect("people") = vec![person(&name, Some(BOB_ID))];
    let err = refused(ldap::sign_in_with(&handle, &book, email, PERSON_PASSWORD).await);
    assert_eq!(code_of(&err), "auth.ldap_taken");
    assert_eq!(identity::sessions_of(&handle, &ada.user.id).await?.len(), 1);
    Ok(())
}

/// The owner acts on the refusal: link the account to the new person by
/// hand, or make a new account and link the address to that one.
#[tokio::test]
async fn an_owner_links_a_taken_address_by_hand_or_to_a_new_account() -> Result<()> {
    let (_db, handle) = ready().await?;
    ldap::set(&handle, search_setting(Some(SERVICE_PASSWORD), None)).await?;
    let book = Book::new(SERVICE_PASSWORD);
    *book.people.lock().expect("people") = vec![person(ADA, Some(ADA_ID))];
    let ada =
        session(ldap::sign_in_with(&handle, &book, "ada@acme.example", PERSON_PASSWORD).await?);

    // A new account for Bob, and the address he signs in with linked to it.
    identity::create_user(
        &handle,
        NewUser {
            email: "bob@acme.example".into(),
            name: "Bob".into(),
            role: Role::Staff,
            password: None,
        },
    )
    .await?;
    ldap::link(
        &handle,
        link_to("bob@acme.example", Some("Ada@Acme.example")),
    )
    .await?;
    *book.people.lock().expect("people") = vec![person(BOB, Some(BOB_ID))];
    let bob =
        session(ldap::sign_in_with(&handle, &book, "ada@acme.example", PERSON_PASSWORD).await?);
    assert_eq!(bob.user.email, "bob@acme.example");
    assert_ne!(bob.user.id, ada.user.id);
    let back =
        session(ldap::sign_in_with(&handle, &book, "ada@acme.example", PERSON_PASSWORD).await?);
    assert_eq!(back.user.id, bob.user.id, "linked once, then by his id");

    // Or the first account itself, linked by hand to whoever signs in with
    // its address next. The person it was linked to no longer opens it.
    ldap::link(&handle, link_to("ada@acme.example", None)).await?;
    let cara = "uid=cara,ou=people,dc=acme,dc=example";
    *book.people.lock().expect("people") = vec![person(cara, Some("cara-id"))];
    let cara_in =
        session(ldap::sign_in_with(&handle, &book, "ada@acme.example", PERSON_PASSWORD).await?);
    assert_eq!(cara_in.user.id, ada.user.id);
    *book.people.lock().expect("people") = vec![person(ADA, Some(ADA_ID))];
    let ada_again = session(
        ldap::sign_in_with(&handle, &book, "ada.lovelace@acme.example", PERSON_PASSWORD).await?,
    );
    assert_ne!(
        ada_again.user.id, ada.user.id,
        "Ada now has an account of her own"
    );
    assert_eq!(ada_again.user.email, "ada.lovelace@acme.example");

    let unknown = ldap::link(&handle, link_to("nobody@acme.example", None))
        .await
        .expect_err("no such account");
    assert_eq!(code_of(&unknown), "identity.user_not_found");
    Ok(())
}

/// An owner's account that never signed in through the directory is not
/// taken by whoever the directory says has its address.
#[tokio::test]
async fn an_owners_account_is_linked_to_the_directory_only_on_an_owners_word() -> Result<()> {
    let (_db, handle) = ready().await?;
    identity::create_user(
        &handle,
        NewUser {
            email: "owner@acme.example".into(),
            name: "Owner".into(),
            role: Role::Owner,
            password: Some("local-password".into()),
        },
    )
    .await?;
    identity::create_user(
        &handle,
        NewUser {
            email: "clerk@acme.example".into(),
            name: "Clerk".into(),
            role: Role::Staff,
            password: Some("local-password".into()),
        },
    )
    .await?;
    ldap::set(&handle, search_setting(Some(SERVICE_PASSWORD), None)).await?;
    let book = Book::new(SERVICE_PASSWORD);
    *book.people.lock().expect("people") = vec![person(
        "uid=owner,ou=people,dc=acme,dc=example",
        Some("owner-id"),
    )];
    let err =
        refused(ldap::sign_in_with(&handle, &book, "owner@acme.example", PERSON_PASSWORD).await);
    assert_eq!(code_of(&err), "auth.ldap_owner_unlinked");
    assert!(remembered(&handle).await?.is_empty());

    // Another account that never used the directory is linked once, as before.
    *book.people.lock().expect("people") = vec![person(
        "uid=clerk,ou=people,dc=acme,dc=example",
        Some("clerk-id"),
    )];
    let clerk =
        session(ldap::sign_in_with(&handle, &book, "clerk@acme.example", PERSON_PASSWORD).await?);
    assert_eq!(clerk.user.email, "clerk@acme.example");

    ldap::link(&handle, link_to("owner@acme.example", None)).await?;
    *book.people.lock().expect("people") = vec![person(
        "uid=owner,ou=people,dc=acme,dc=example",
        Some("owner-id"),
    )];
    let owner =
        session(ldap::sign_in_with(&handle, &book, "owner@acme.example", PERSON_PASSWORD).await?);
    assert_eq!(owner.user.role, "owner");
    assert_eq!(remembered(&handle).await?.len(), 2);
    Ok(())
}

/// A directory that gives no lasting id is known by the person's name, as
/// before; a person linked so is kept when the directory starts giving one.
#[tokio::test]
async fn without_an_id_the_name_is_the_person_and_an_id_given_later_is_kept() -> Result<()> {
    let (_db, handle) = ready().await?;
    ldap::set(&handle, search_setting(Some(SERVICE_PASSWORD), None)).await?;
    let book = Book::new(SERVICE_PASSWORD);
    *book.people.lock().expect("people") = vec![person(ADA, None)];
    let ada =
        session(ldap::sign_in_with(&handle, &book, "ada@acme.example", PERSON_PASSWORD).await?);
    *book.people.lock().expect("people") = vec![person(BOB, None)];
    let bob =
        session(ldap::sign_in_with(&handle, &book, "bob@acme.example", PERSON_PASSWORD).await?);
    assert_ne!(ada.user.id, bob.user.id);
    assert_eq!(
        remembered(&handle).await?.len(),
        2,
        "two people without an id"
    );

    // Another name with Ada's address is not Ada.
    *book.people.lock().expect("people") =
        vec![person("uid=eve,ou=people,dc=acme,dc=example", None)];
    let err =
        refused(ldap::sign_in_with(&handle, &book, "ada@acme.example", PERSON_PASSWORD).await);
    assert_eq!(code_of(&err), "auth.ldap_taken");

    // The directory now gives ids: Ada's name opens her account and her id
    // is kept, so a name given to somebody else later does not.
    *book.people.lock().expect("people") = vec![person(ADA, Some(ADA_ID))];
    let with_id =
        session(ldap::sign_in_with(&handle, &book, "ada@acme.example", PERSON_PASSWORD).await?);
    assert_eq!(with_id.user.id, ada.user.id);
    let kept = remembered(&handle).await?;
    assert!(
        kept.iter().any(|row| row["uid"].as_str() == Some(ADA_ID)),
        "{kept:?}"
    );
    *book.people.lock().expect("people") = vec![person(ADA, Some(BOB_ID))];
    let err =
        refused(ldap::sign_in_with(&handle, &book, "ada@acme.example", PERSON_PASSWORD).await);
    assert_eq!(code_of(&err), "auth.ldap_taken");
    Ok(())
}
