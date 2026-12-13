//! Two-way calendar sync (spec 178, B44): the mail server's sealed grant,
//! a move on either side lands once, and the next read is only the changes.
//! Its own test binary, because the sealing key is one per process and no
//! mail server may be named in this one's environment.

use std::collections::VecDeque;
use std::sync::{Arc, LazyLock, Mutex};

use chrono::{DateTime, TimeDelta, Utc};
use futures::future::BoxFuture;
use xlarge_platform::calendar_sync;
use xlarge_platform::db::{Db, Handle, TenantId};
use xlarge_platform::egress::{self, Answer, Egress, Outgoing as Call};
use xlarge_platform::error::{AppError, Result};
use xlarge_platform::identity;
use xlarge_platform::mail_server::{self, Setting};
use xlarge_platform::second_step::{self, Key};
use xlarge_platform::tenant::{self, NewTenant};

type Future<T> = BoxFuture<'static, Result<T>>;

static KEY: LazyLock<Key> = LazyLock::new(Key::generate);

const GRANT: &str = "refresh-calendar-token";
const CLIENT_SECRET: &str = "client-secret-calendar";

struct Seen {
    method: String,
    url: String,
    body: String,
    auth: String,
}

struct Script {
    seen: Mutex<Vec<Seen>>,
    answers: Mutex<VecDeque<(u16, String)>>,
}

impl Script {
    fn new(answers: Vec<(u16, String)>) -> Arc<Self> {
        Arc::new(Self {
            seen: Mutex::new(Vec::new()),
            answers: Mutex::new(answers.into()),
        })
    }

    fn egress(self: &Arc<Self>) -> Egress {
        let script = Arc::clone(self);
        let resolve: egress::Resolve = Arc::new(|_host: String| -> Future<Vec<std::net::IpAddr>> {
            Box::pin(async { Ok(vec!["93.184.216.34".parse().expect("an address")]) })
        });
        let send: egress::Deliver = Arc::new(move |outgoing: Call| -> Future<Answer> {
            let script = Arc::clone(&script);
            Box::pin(async move {
                let auth = outgoing
                    .headers
                    .iter()
                    .find(|(name, _)| name.eq_ignore_ascii_case("authorization"))
                    .map(|(_, value)| value.clone())
                    .unwrap_or_default();
                script.seen.lock().expect("seen").push(Seen {
                    method: outgoing.method.to_string(),
                    url: outgoing.url,
                    body: String::from_utf8_lossy(&outgoing.body).into_owned(),
                    auth,
                });
                let next = script.answers.lock().expect("answers").pop_front();
                let (status, body) = next.expect("a scripted answer");
                Ok(Answer {
                    status,
                    body: body.into_bytes(),
                })
            })
        });
        Egress::stand_in(resolve, send)
    }

    fn push(&self, answer: (u16, String)) {
        self.answers.lock().expect("answers").push_back(answer);
    }

    fn seen(&self) -> Vec<(String, String, String, String)> {
        self.seen
            .lock()
            .expect("seen")
            .iter()
            .map(|call| {
                (
                    call.method.clone(),
                    call.url.clone(),
                    call.body.clone(),
                    call.auth.clone(),
                )
            })
            .collect()
    }
}

fn token_json(access: &str) -> (u16, String) {
    (
        200,
        format!("{{\"access_token\":\"{access}\",\"expires_in\":7200,\"token_type\":\"Bearer\"}}"),
    )
}

fn at(seconds: i64) -> DateTime<Utc> {
    DateTime::parse_from_rfc3339("2026-11-13T08:00:00Z")
        .expect("a time")
        .with_timezone(&Utc)
        + TimeDelta::seconds(seconds)
}

fn stamp(at: DateTime<Utc>) -> String {
    at.to_rfc3339_opts(chrono::SecondsFormat::Secs, true)
}

fn google_list(items: &str, cursor: &str) -> (u16, String) {
    (
        200,
        format!(r#"{{"items":[{items}],"nextSyncToken":"{cursor}"}}"#),
    )
}

fn google_item(
    id: &str,
    title: &str,
    start: DateTime<Utc>,
    end: DateTime<Utc>,
    updated: DateTime<Utc>,
) -> String {
    format!(
        r#"{{"id":"{id}","summary":"{title}","status":"confirmed","updated":"{updated}","start":{{"dateTime":"{start}"}},"end":{{"dateTime":"{end}"}}}}"#,
        updated = stamp(updated),
        start = stamp(start),
        end = stamp(end),
    )
}

fn google_wrote(id: &str, updated: DateTime<Utc>) -> (u16, String) {
    (
        200,
        format!(r#"{{"id":"{id}","updated":"{}"}}"#, stamp(updated)),
    )
}

fn graph_list(items: &str, token: &str) -> (u16, String) {
    (
        200,
        format!(
            r#"{{"value":[{items}],"@odata.deltaLink":"https://graph.microsoft.com/v1.0/me/events/delta?$deltatoken={token}"}}"#
        ),
    )
}

fn graph_item(
    id: &str,
    title: &str,
    start: DateTime<Utc>,
    end: DateTime<Utc>,
    updated: DateTime<Utc>,
) -> String {
    format!(
        r#"{{"id":"{id}","subject":"{title}","lastModifiedDateTime":"{updated}","start":{{"dateTime":"{start}","timeZone":"UTC"}},"end":{{"dateTime":"{end}","timeZone":"UTC"}}}}"#,
        updated = stamp(updated),
        start = stamp(start),
        end = stamp(end),
    )
}

fn graph_wrote(id: &str, updated: DateTime<Utc>) -> (u16, String) {
    (
        200,
        format!(
            r#"{{"id":"{id}","lastModifiedDateTime":"{}"}}"#,
            stamp(updated)
        ),
    )
}

fn code_of(err: &AppError) -> &str {
    &err.code
}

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
            name: "Acme Laboratory".into(),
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

async fn connect(handle: &Handle, provider: &str) -> Result<()> {
    let asked: Setting = serde_json::from_value(serde_json::json!({
        "host": "127.0.0.1",
        "port": 2525,
        "security": "none",
        "auth": "xoauth2",
        "provider": provider,
        "clientId": "client.id.calendar",
        "clientSecret": CLIENT_SECRET,
        "refreshToken": GRANT,
        "account": "lab@acme.com",
        "from": "lab@acme.com",
    }))
    .expect("the form");
    mail_server::set(handle, asked).await?;
    Ok(())
}

fn calendar(seen: &[(String, String, String, String)]) -> Vec<&(String, String, String, String)> {
    seen.iter()
        .filter(|(_, url, _, _)| {
            url.contains("www.googleapis.com/calendar") || url.contains("graph.microsoft.com")
        })
        .collect()
}

fn count(calls: &[&(String, String, String, String)], method: &str) -> usize {
    calls.iter().filter(|(got, _, _, _)| got == method).count()
}

/// A local event is created once, a local move is sent once, a remote move
/// is taken once, and every later read carries the cursor and changes nothing.
#[tokio::test]
async fn a_gmail_event_moves_once_on_either_side_and_the_next_read_is_the_changes() -> Result<()> {
    let handle = ready().await?;
    connect(&handle, "gmail").await?;
    let script = Script::new(vec![]);
    let egress = script.egress();
    let start = at(10 * 3600);
    let end = at(11 * 3600);
    let made = calendar_sync::add(&handle, "Standup", start, end, at(0)).await?;

    script.push(token_json("access-a"));
    script.push(google_list("", "cursor-1"));
    script.push(google_wrote("remote-1", at(0)));
    let pass = calendar_sync::sync(&handle, &egress, at(0)).await?;
    assert_eq!(pass.pulled, 0, "{pass:?}");
    assert_eq!(pass.pushed, 1, "{pass:?}");
    assert_eq!(pass.cursor, "cursor-1");

    script.push(google_list("", "cursor-2"));
    let pass = calendar_sync::sync(&handle, &egress, at(500)).await?;
    assert_eq!(pass.pushed, 0, "{pass:?}");
    assert_eq!(pass.pulled, 0);
    assert_eq!(pass.cursor, "cursor-2");

    let moved_start = at(12 * 3600);
    let moved_end = at(13 * 3600);
    calendar_sync::move_to(&handle, &made.id, moved_start, moved_end, at(1000)).await?;
    script.push(google_list("", "cursor-3"));
    script.push(google_wrote("remote-1", at(1000)));
    let pass = calendar_sync::sync(&handle, &egress, at(1000)).await?;
    assert_eq!(pass.pushed, 1, "{pass:?}");
    assert_eq!(pass.pulled, 0);

    script.push(google_list("", "cursor-4"));
    let pass = calendar_sync::sync(&handle, &egress, at(1500)).await?;
    assert_eq!(pass.pushed, 0, "{pass:?}");
    assert_eq!(pass.pulled, 0);

    let remote_start = at(15 * 3600);
    let remote_end = at(16 * 3600);
    let remote = google_item("remote-1", "Standup", remote_start, remote_end, at(2000));
    script.push(google_list(&remote, "cursor-5"));
    let pass = calendar_sync::sync(&handle, &egress, at(2000)).await?;
    assert_eq!(pass.pulled, 1, "{pass:?}");
    assert_eq!(pass.pushed, 0);
    let local = calendar_sync::get(&handle, &made.id).await?;
    assert_eq!(local.starts_at, remote_start);
    assert_eq!(local.ends_at, remote_end);

    script.push(google_list(&remote, "cursor-6"));
    let pass = calendar_sync::sync(&handle, &egress, at(2500)).await?;
    assert_eq!(pass.pulled, 0, "{pass:?}");
    assert_eq!(pass.pushed, 0);
    let again = calendar_sync::get(&handle, &made.id).await?;
    assert_eq!(again.starts_at, remote_start);

    let seen = script.seen();
    let calls = calendar(&seen);
    assert_eq!(count(&calls, "POST"), 1, "{seen:?}");
    assert_eq!(count(&calls, "PATCH"), 1, "{seen:?}");
    let gets: Vec<&str> = calls
        .iter()
        .filter(|(method, _, _, _)| method == "GET")
        .map(|(_, url, _, _)| url.as_str())
        .collect();
    assert!(gets.len() >= 2, "{gets:?}");
    assert!(!gets[0].contains("syncToken"), "{gets:?}");
    assert!(gets[1].contains("syncToken=cursor-1"), "{gets:?}");
    assert!(
        gets.iter().any(|url| url.contains("syncToken=cursor-5")),
        "{gets:?}"
    );
    let patch = calls
        .iter()
        .find(|(method, _, _, _)| method == "PATCH")
        .expect("the one patch");
    assert!(patch.1.contains("/events/remote-1"), "{}", patch.1);
    assert!(patch.2.contains(&stamp(moved_start)), "{}", patch.2);
    assert!(patch.3 == "Bearer access-a", "{}", patch.3);
    for (_, url, body, _) in &calls {
        assert!(!url.contains(GRANT), "{url}");
        assert!(!body.contains(GRANT), "{body}");
        assert!(!body.contains(CLIENT_SECRET), "{body}");
    }
    assert_eq!(
        seen.iter()
            .filter(|(_, url, _, _)| url.contains("oauth2.googleapis.com"))
            .count(),
        1,
        "{seen:?}"
    );
    Ok(())
}

/// The same once-each rule over Microsoft Graph, starting from a remote event,
/// and the second read uses the delta link rather than the whole calendar.
#[tokio::test]
async fn an_outlook_event_moves_once_on_either_side_and_the_next_read_is_the_changes() -> Result<()>
{
    let handle = ready().await?;
    connect(&handle, "outlook").await?;
    let script = Script::new(vec![]);
    let egress = script.egress();
    let start = at(10 * 3600);
    let end = at(11 * 3600);
    let remote = graph_item("remote-9", "Planning", start, end, at(0));

    script.push(token_json("access-o"));
    script.push(graph_list(&remote, "aaa"));
    let pass = calendar_sync::sync(&handle, &egress, at(0)).await?;
    assert_eq!(pass.pulled, 1, "{pass:?}");
    assert_eq!(pass.pushed, 0);
    assert!(pass.cursor.contains("deltatoken=aaa"), "{}", pass.cursor);

    script.push(graph_list("", "bbb"));
    let pass = calendar_sync::sync(&handle, &egress, at(500)).await?;
    assert_eq!(pass.pulled, 0, "{pass:?}");
    assert_eq!(pass.pushed, 0);
    assert!(pass.cursor.contains("deltatoken=bbb"), "{}", pass.cursor);

    let remote_start = at(14 * 3600);
    let remote_end = at(15 * 3600);
    let moved = graph_item("remote-9", "Planning", remote_start, remote_end, at(1000));
    script.push(graph_list(&moved, "ccc"));
    let pass = calendar_sync::sync(&handle, &egress, at(1000)).await?;
    assert_eq!(pass.pulled, 1, "{pass:?}");
    assert_eq!(pass.pushed, 0);

    script.push(graph_list(&moved, "ddd"));
    let pass = calendar_sync::sync(&handle, &egress, at(1500)).await?;
    assert_eq!(pass.pulled, 0, "{pass:?}");
    assert_eq!(pass.pushed, 0);

    let items = items(&handle).await?;
    assert_eq!(items.len(), 1, "{items:?}");
    assert_eq!(items[0].1, remote_start);
    calendar_sync::move_to(&handle, &items[0].0, start, end, at(2000)).await?;
    script.push(graph_list("", "eee"));
    script.push(graph_wrote("remote-9", at(2000)));
    let pass = calendar_sync::sync(&handle, &egress, at(2000)).await?;
    assert_eq!(pass.pushed, 1, "{pass:?}");
    assert_eq!(pass.pulled, 0);

    script.push(graph_list("", "fff"));
    let pass = calendar_sync::sync(&handle, &egress, at(2500)).await?;
    assert_eq!(pass.pushed, 0, "{pass:?}");
    assert_eq!(pass.pulled, 0);
    let kept = calendar_sync::get(&handle, &items[0].0).await?;
    assert_eq!(kept.starts_at, start);

    let seen = script.seen();
    let calls = calendar(&seen);
    assert_eq!(count(&calls, "POST"), 0, "{seen:?}");
    assert_eq!(count(&calls, "PATCH"), 1, "{seen:?}");
    let gets: Vec<&str> = calls
        .iter()
        .filter(|(method, _, _, _)| method == "GET")
        .map(|(_, url, _, _)| url.as_str())
        .collect();
    assert!(gets[0].ends_with("/me/events/delta"), "{gets:?}");
    assert!(gets[1].contains("deltatoken=aaa"), "{gets:?}");
    let patch = calls
        .iter()
        .find(|(method, _, _, _)| method == "PATCH")
        .expect("the one patch");
    assert!(patch.1.contains("/me/events/remote-9"), "{}", patch.1);
    assert!(patch.2.contains(&stamp(start)), "{}", patch.2);
    assert_eq!(patch.3, "Bearer access-o");
    for (_, url, body, _) in &calls {
        assert!(
            !body.contains(GRANT) && !url.contains(GRANT),
            "{url} {body}"
        );
    }
    assert_eq!(
        seen.iter()
            .filter(|(_, url, _, _)| url.contains("login.microsoftonline.com"))
            .count(),
        1,
        "{seen:?}"
    );
    Ok(())
}

/// A revoked grant is the mail error, and the calendar is not called.
#[tokio::test]
async fn a_revoked_grant_is_a_clear_error_and_the_calendar_is_not_called() -> Result<()> {
    let handle = ready().await?;
    connect(&handle, "gmail").await?;
    let script = Script::new(vec![(
        400,
        r#"{"error":"invalid_grant","error_description":"revoked"}"#.to_string(),
    )]);
    let err = calendar_sync::sync(&handle, &script.egress(), at(0))
        .await
        .expect_err("the grant is gone");
    assert_eq!(code_of(&err), "mail.oauth_revoked");
    let seen = script.seen();
    assert_eq!(seen.len(), 1, "{seen:?}");
    assert!(
        seen[0].1.contains("oauth2.googleapis.com/token"),
        "{}",
        seen[0].1
    );
    assert!(calendar(&seen).is_empty(), "{seen:?}");
    Ok(())
}

/// One person's grant syncs their calendar and not the workspace's, and
/// closing the account takes the grant.
#[tokio::test]
async fn a_persons_grant_syncs_their_calendar_and_goes_when_they_leave() -> Result<()> {
    let handle = ready().await?;
    connect(&handle, "gmail").await?;
    let person = identity::create_user(
        &handle,
        identity::NewUser {
            email: "ada@acme.com".into(),
            name: "Ada".into(),
            role: identity::Role::Staff,
            password: Some("a long enough password".into()),
        },
    )
    .await?;
    xlarge_platform::person_account::connect(
        &handle,
        &person.id,
        xlarge_platform::person_account::Connect {
            provider: "gmail".into(),
            client_id: "client.ada".into(),
            client_secret: "secret-ada".into(),
            refresh_token: "refresh-person-ada".into(),
            account: "ada@acme.com".into(),
        },
    )
    .await?;
    let start = at(10 * 3600);
    let end = at(11 * 3600);
    calendar_sync::add(&handle, "Lab standup", start, end, at(0)).await?;
    calendar_sync::add_for(&handle, &person.id, "Ada local", start, end, at(0)).await?;

    let script = Script::new(vec![token_json("ada-access")]);
    script.push(google_list(
        &google_item("ada-remote", "Ada remote", start, end, at(0)),
        "ada-cursor",
    ));
    script.push(google_wrote("ada-local", at(0)));
    let egress = script.egress();
    let pass = calendar_sync::sync_person(&handle, &egress, &person.id, at(0)).await?;
    assert_eq!(pass.pulled, 1, "{pass:?}");
    assert_eq!(pass.pushed, 1, "{pass:?}");

    script.push(google_list("", "ada-cursor-2"));
    let pass = calendar_sync::sync_person(&handle, &egress, &person.id, at(10)).await?;
    assert_eq!(pass.pushed, 0, "{pass:?}");
    assert_eq!(pass.pulled, 0);

    script.push(token_json("workspace-access"));
    script.push(google_list("", "lab-cursor"));
    script.push(google_wrote("lab-remote", at(0)));
    let pass = calendar_sync::sync(&handle, &egress, at(0)).await?;
    assert_eq!(pass.pushed, 1, "{pass:?}");
    assert_eq!(pass.pulled, 0);

    let seen = script.seen();
    let tokens: Vec<_> = seen
        .iter()
        .filter(|(_, url, _, _)| url.contains("oauth2.googleapis.com/token"))
        .collect();
    assert_eq!(tokens.len(), 2, "{seen:?}");
    assert!(
        tokens[0].2.contains("refresh-person-ada"),
        "{}",
        tokens[0].2
    );
    assert!(
        tokens[1].2.contains("refresh-calendar-token"),
        "{}",
        tokens[1].2
    );
    let posted: Vec<_> = calendar(&seen)
        .into_iter()
        .filter(|(method, _, _, _)| method == "POST")
        .collect();
    assert_eq!(posted.len(), 2, "{posted:?}");
    assert!(posted[0].2.contains("Ada local"), "{}", posted[0].2);
    assert!(posted[1].2.contains("Lab standup"), "{}", posted[1].2);

    let mut rows = handle
        .conn()
        .query("SELECT title, owner_key FROM calendar_item")
        .await
        .map_err(AppError::from)?;
    let rows: Vec<serde_json::Value> = rows.take(0).map_err(AppError::from)?;
    let workspace: Vec<_> = rows
        .iter()
        .filter(|row| row["owner_key"].as_str() == Some(""))
        .map(|row| row["title"].as_str().unwrap_or(""))
        .collect();
    assert_eq!(workspace, vec!["Lab standup"]);
    assert!(rows.iter().any(|row| row["title"] == "Ada remote"));

    let mut sealed = handle
        .conn()
        .query("SELECT sealed FROM person_oauth")
        .await
        .map_err(AppError::from)?;
    let sealed: Vec<serde_json::Value> = sealed.take(0).map_err(AppError::from)?;
    let blob = sealed[0]["sealed"].as_str().unwrap_or("");
    assert!(!blob.is_empty());
    assert!(!blob.contains("refresh-person-ada"), "{blob}");

    identity::set_state(&handle, "ada@acme.com", identity::UserState::Disabled).await?;
    let mut gone = handle
        .conn()
        .query("SELECT sealed FROM person_oauth")
        .await
        .map_err(AppError::from)?;
    let gone: Vec<serde_json::Value> = gone.take(0).map_err(AppError::from)?;
    assert!(gone.is_empty(), "{gone:?}");
    let mut kept = handle
        .conn()
        .query("SELECT sealed FROM mail_oauth")
        .await
        .map_err(AppError::from)?;
    let kept: Vec<serde_json::Value> = kept.take(0).map_err(AppError::from)?;
    assert_eq!(kept.len(), 1, "{kept:?}");
    let err = calendar_sync::sync_person(&handle, &egress, &person.id, at(20))
        .await
        .expect_err("the person left");
    assert_eq!(code_of(&err), "mail.oauth_needs_grant");
    Ok(())
}

async fn items(handle: &Handle) -> Result<Vec<(String, DateTime<Utc>)>> {
    let mut found = handle
        .conn()
        .query(
            "SELECT record::id(id) AS id, title, starts_at, ends_at, updated_at
             FROM calendar_item",
        )
        .await
        .map_err(AppError::from)?;
    let rows: Vec<calendar_sync::Appointment> = found.take(0).map_err(AppError::from)?;
    Ok(rows
        .into_iter()
        .map(|row| (row.id, row.starts_at))
        .collect())
}
