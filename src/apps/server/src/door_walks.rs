//! The walks of signing in, sessions, tokens, the bell and its ticket, the proxy's header and port, the rate, the health check, the console at the company door (they lived in `http.rs` until spec 087).
#![cfg(test)]

use crate::walk_helpers::*;

mod caller;
mod console;
mod public;
mod sign_in;

#[tokio::test]
async fn nothing_but_signing_in_works_without_a_session() {
    let server = ready().await;

    for action in ["partners.list", "partners.create", "identity.list"] {
        let (status, body) = server.post(server.action(action), None).await;
        assert_eq!(status, 401, "{action}: {body}");
        assert_eq!(body["code"], "identity.no_session", "{action}");
    }

    let (status, _) = server.get("/api/v1/surface/partners.list", None).await;
    assert_eq!(status, 401, "a screen that reads rows");

    // And with a session, the same call is served.
    let token = server.owner().await;
    let (status, body) = server
        .post(server.action("partners.list"), Some(&token))
        .await;
    assert_eq!(status, 200, "{body}");
    assert!(body["rows"].is_array(), "{body}");
}

#[tokio::test]
async fn the_door_screen_is_drawn_for_a_stranger_and_the_others_are_not() {
    let server = ready().await;

    let (status, body) = server
        .post(server.action("screen:auth.sign-in"), None)
        .await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(
        body[0]["createSurface"]["surfaceId"], "auth.sign-in",
        "{body}"
    );

    let (status, body) = server
        .post(server.action("screen:partners.list"), None)
        .await;
    assert_eq!(status, 401, "{body}");
    assert_eq!(body["code"], "identity.no_session");
}

#[tokio::test]
async fn a_permission_is_checked_whichever_door_the_call_arrives_at() {
    let server = ready().await;
    let staff = server.joins(Role::Staff).await;

    // Through the action endpoint.
    let (status, body) = server
        .post(
            serde_json::json!({
                "surfaceId": "",
                "action": "partners.create",
                "context": { "name": "Someone" }
            }),
            Some(&staff),
        )
        .await;
    assert_eq!(status, 403, "{body}");
    assert_eq!(body["code"], "action.not_allowed");
    assert_eq!(body["params"]["permission"], "partners.write");

    // Through a screen, whose query is an action like any other.
    let (status, body) = server
        .post(server.action("screen:identity.people"), Some(&staff))
        .await;
    assert_eq!(status, 403, "{body}");
    assert_eq!(body["code"], "action.not_allowed");
    assert_eq!(body["params"]["permission"], "identity.read");

    // And through the screen endpoint, which is the same check again.
    let (status, body) = server
        .get("/api/v1/surface/identity.people", Some(&staff))
        .await;
    assert_eq!(status, 403, "{body}");

    // What they may do, they may do, at every one of those doors.
    let (status, _) = server
        .post(server.action("partners.list"), Some(&staff))
        .await;
    assert_eq!(status, 200);
    let (status, _) = server
        .post(server.action("screen:partners.list"), Some(&staff))
        .await;
    assert_eq!(status, 200);
}

/// **YerlyBot's help, as far as each person may read it** (spec 036):
/// with the bubble on, the shell offers it; an owner is shown the article
/// about the people screen while on it, finds it by words typed without
/// Turkish letters and reads it as blocks; somebody on the staff, who may
/// not open that screen, is shown none of it, and asking for it by name is
/// answered as asking for one that does not exist.
#[tokio::test]
async fn help_is_offered_as_far_as_each_person_may_read_it() {
    // Every test of this process that opens the bubble opens it the same
    // way: whether it is on is the process's.
    xlarge_door::helper::open(xlarge_door::helper::Helper { team: true });
    let server = ready().await;
    let owner = server.owner().await;
    let staff = server.joins(Role::Staff).await;
    let ask = |action: &str, context: serde_json::Value| serde_json::json!({ "surfaceId": "", "action": action, "context": context });

    let (status, shell) = server
        .post(ask("shell.describe", serde_json::json!({})), Some(&owner))
        .await;
    assert_eq!(status, 200, "{shell}");
    assert_eq!(shell["helper"], serde_json::json!({ "team": true }));

    // turkish-on-purpose: the article's Turkish title and a query typed in Turkish are what is checked
    let (status, home) = server
        .post(
            ask(
                "help.home",
                serde_json::json!({ "screen": "identity.people", "lang": "tr" }),
            ),
            Some(&owner),
        )
        .await;
    assert_eq!(status, 200, "{home}");
    assert_eq!(home["forScreen"][0]["id"], "identity.people", "{home}");
    assert_eq!(home["level"], "blind", "{home}");
    assert_eq!(home["company"], false, "{home}");
    assert_eq!(home["ask"], false, "{home}");
    assert_eq!(home["drafts"], serde_json::json!([]), "{home}");
    let (_, found) = server
        .post(
            ask(
                "help.search",
                serde_json::json!({ "query": "kisi davet", "lang": "tr" }),
            ),
            Some(&owner),
        )
        .await;
    assert_eq!(found["rows"][0]["id"], "identity.people", "{found}");
    let (status, article) = server
        .post(
            ask(
                "help.article",
                serde_json::json!({ "id": "identity.people", "lang": "tr" }),
            ),
            Some(&owner),
        )
        .await;
    assert_eq!(status, 200, "{article}");
    assert_eq!(article["title"], "Kişileri davet etmek ve roller");
    assert_eq!(article["blocks"][1]["kind"], "heading", "{article}");

    // With a model of the workspace's own, the status call says its level and
    // whether the company's model answers, and an empty bubble offers the
    // questions of the page and the demo's kind (spec 148, part B).
    let (status, set) = server
        .post(
            ask(
                "agents.set_model",
                serde_json::json!({
                    "place": "local",
                    "endpoint": "in-the-building",
                    "model": "qwen",
                }),
            ),
            Some(&owner),
        )
        .await;
    assert_eq!(status, 200, "{set}");
    let (status, home) = server
        .post(
            ask(
                "help.home",
                serde_json::json!({ "screen": "sales.quotes", "lang": "tr" }),
            ),
            Some(&owner),
        )
        .await;
    assert_eq!(status, 200, "{home}");
    assert_eq!(home["ask"], true, "{home}");
    assert_eq!(home["level"], "blind", "{home}");
    assert_eq!(home["company"], false, "{home}");
    let drafts = home["drafts"].as_array().cloned().unwrap_or_default();
    assert!((4..=6).contains(&drafts.len()), "{home}");
    // A workspace of no kind is offered the general questions (spec 148).
    assert_eq!(drafts[0]["id"], "quote_general", "{home}");
    // turkish-on-purpose: the question a Turkish general demo offers is what is checked.
    assert!(
        drafts
            .iter()
            .any(|draft| draft["text"] == "Yıldız Ticaret A.Ş. için 3 defter teklifi hazırla"),
        "{home}"
    );
    let (status, blind) = server
        .post(
            ask(
                "help.article",
                serde_json::json!({ "id": "agents.blind", "lang": "tr" }),
            ),
            Some(&owner),
        )
        .await;
    assert_eq!(status, 200, "{blind}");
    // turkish-on-purpose: the Turkish title of the blind-mode article is what is checked.
    assert_eq!(blind["title"], "Gizli mod: model ne görür, ne görmez?");

    // turkish-on-purpose: the article's Turkish title and a query typed in Turkish are what is checked
    let (_, home) = server
        .post(
            ask("help.home", serde_json::json!({ "lang": "tr" })),
            Some(&staff),
        )
        .await;
    let everything = home["topics"].to_string();
    assert!(!everything.contains("identity.people"), "{everything}");
    assert!(everything.contains("platform.start"), "{everything}");
    let (_, found) = server
        .post(
            ask(
                "help.search",
                serde_json::json!({ "query": "kişi davet", "lang": "tr" }),
            ),
            Some(&staff),
        )
        .await;
    assert!(
        !found["rows"].to_string().contains("identity.people"),
        "{found}"
    );
    let (status, refused) = server
        .post(
            ask(
                "help.article",
                serde_json::json!({ "id": "identity.people", "lang": "tr" }),
            ),
            Some(&staff),
        )
        .await;
    assert_eq!(status, 404, "{refused}");
    assert_eq!(refused["code"], "help.not_found");
}

/// A stream is authorised once, on the way in, and then lives for as long
/// as somebody leaves a tab open. Every other request reads the session
/// again, so a dismissal takes effect on the next click — but the bell went
/// on ringing for a dismissed manager, carrying everything their old role is
/// told, until they chose to stop listening.
#[tokio::test]
async fn a_stream_ends_when_the_authority_that_opened_it_does() {
    use futures::StreamExt;

    let server = ready().await;
    let manager = server.joins(Role::Manager).await;

    // What the web client does: a ticket with the session, then the stream
    // with the ticket in the address and no header at all.
    let (status, issued) = server
        .post(server.action("notify.ticket"), Some(&manager))
        .await;
    assert_eq!(status, 200, "{issued}");
    let ticket = issued["ticket"].as_str().expect("a ticket").to_string();
    let response = server
        .router
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!("/api/v1/events?ticket={ticket}"))
                .body(Body::empty())
                .expect("a request"),
        )
        .await
        .expect("a response");
    assert_eq!(response.status().as_u16(), 200);
    let mut body = response.into_body().into_data_stream();

    // The owner dismisses them. Every session they hold ends in that call,
    // and what was opened with one has to end with it.
    let handle = server.db.tenant(&server.tenant).await.expect("a handle");
    identity::set_state(
        &handle,
        "manager@example.com",
        identity::UserState::Disabled,
    )
    .await
    .expect("dismissed");

    let ended = tokio::time::timeout(xlarge_platform::db::TEST_BUDGET, async {
        while let Some(chunk) = body.next().await {
            let _ = chunk;
        }
    })
    .await;
    assert!(
        ended.is_ok(),
        "the bell was still open after the account it belongs to was closed"
    );
}

/// A stream ends with the very session that opened it,
/// not with the last session its person holds anywhere: signing
/// one tab out ends what that tab opened while another tab stays signed in,
/// and a workspace that comes to require the second step ends a stream whose
/// session never took it, as its next request would be refused.
#[tokio::test]
async fn a_stream_ends_with_the_session_that_opened_it() {
    use futures::StreamExt;

    let server = ready().await;
    let handle = server.db.tenant(&server.tenant).await.expect("a handle");
    let owner = identity::get_user(&handle, "owner@example.com")
        .await
        .expect("the owner");
    // Another tab, signed in all along.
    let _elsewhere = server.owner().await;

    let by_ticket = |token: String| {
        let server = &server;
        async move {
            let (status, issued) = server
                .post(server.action("notify.ticket"), Some(&token))
                .await;
            assert_eq!(status, 200, "{issued}");
            let ticket = issued["ticket"].as_str().expect("a ticket").to_string();
            Request::builder()
                .uri(format!("/api/v1/events?ticket={ticket}"))
                .body(Body::empty())
                .expect("a request")
        }
    };
    let by_header = |token: String| async move {
        Request::builder()
            .uri("/api/v1/events")
            .header("authorization", format!("Bearer {token}"))
            .body(Body::empty())
            .expect("a request")
    };
    let ends = |response: axum::response::Response| async move {
        let mut body = response.into_body().into_data_stream();
        tokio::time::timeout(xlarge_platform::db::TEST_BUDGET, async {
            while let Some(chunk) = body.next().await {
                let _ = chunk;
            }
        })
        .await
        .is_ok()
    };

    for through_a_ticket in [true, false] {
        let token = server.owner().await;
        let session = identity::authenticate(&handle, &token)
            .await
            .expect("the session")
            .session
            .expect("a session id");
        let request = if through_a_ticket {
            by_ticket(token.clone()).await
        } else {
            by_header(token.clone()).await
        };
        let response = server
            .router
            .clone()
            .oneshot(request)
            .await
            .expect("a response");
        assert_eq!(response.status().as_u16(), 200);
        identity::end_own_session(&handle, &owner.id, &session)
            .await
            .expect("signed out");
        assert!(
            ends(response).await,
            "the stream outlived the session that opened it (ticket: {through_a_ticket})"
        );
    }

    // The workspace now requires the second step, which this session never
    // took: its next request is refused, and so is its stream.
    for through_a_ticket in [true, false] {
        let token = server.owner().await;
        let request = if through_a_ticket {
            by_ticket(token.clone()).await
        } else {
            by_header(token.clone()).await
        };
        let response = server
            .router
            .clone()
            .oneshot(request)
            .await
            .expect("a response");
        assert_eq!(response.status().as_u16(), 200);
        handle
            .conn()
            .query(
                "UPSERT type::record('second_step_setting', 'the') SET
                     required = true, by = 'a test', at = time::now(), version = 1",
            )
            .await
            .expect("required")
            .check()
            .expect("required");
        assert!(
            ends(response).await,
            "the stream outlived the second step becoming required (ticket: {through_a_ticket})"
        );
        handle
            .conn()
            .query("DELETE type::record('second_step_setting', 'the')")
            .await
            .expect("taken off")
            .check()
            .expect("taken off");
    }
}

#[tokio::test]
async fn the_bell_is_a_stream_and_a_stranger_gets_none_of_it() {
    use futures::StreamExt;

    let server = ready().await;
    let token = server.owner().await;

    let response = server
        .router
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/events")
                .header("authorization", format!("Bearer {token}"))
                .body(Body::empty())
                .expect("a request"),
        )
        .await
        .expect("a response");
    assert_eq!(response.status().as_u16(), 200);
    assert_eq!(
        response
            .headers()
            .get("content-type")
            .and_then(|value| value.to_str().ok()),
        Some("text/event-stream")
    );

    // Something happens, and it arrives without anybody asking again.
    let handle = server.db.tenant(&server.tenant).await.expect("a handle");
    let owner = identity::get_user(&handle, "owner@example.com")
        .await
        .expect("the owner");
    let mut body = response.into_body().into_data_stream();
    xlarge_platform::notify::raise(
        &handle,
        xlarge_platform::notify::Message::to(
            xlarge_platform::notify::To::Person(owner.id.clone()),
            "partners.assigned",
        ),
    )
    .await
    .expect("raised");

    let chunk = tokio::time::timeout(xlarge_platform::db::TEST_BUDGET, body.next())
        .await
        .expect("the stream says something")
        .expect("a chunk")
        .expect("bytes");
    let text = String::from_utf8_lossy(&chunk).to_string();
    assert!(text.contains("partners.assigned"), "{text}");

    // And without a session there is no stream at all.
    let response = server
        .router
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/events")
                .body(Body::empty())
                .expect("a request"),
        )
        .await
        .expect("a response");
    assert_eq!(response.status().as_u16(), 401);
}

#[tokio::test]
async fn a_browser_opens_the_bell_with_a_ticket_that_works_once() {
    use futures::StreamExt;

    let server = ready().await;
    let token = server.owner().await;

    // What the web client does: ask for a ticket with its session, then open
    // the stream with the ticket in the address and no header at all, which
    // is the only thing a browser's event stream can do.
    let (status, issued) = server
        .post(server.action("notify.ticket"), Some(&token))
        .await;
    assert_eq!(status, 200, "{issued}");
    let ticket = issued["ticket"].as_str().expect("a ticket").to_string();
    assert_ne!(ticket, token, "a ticket is not the session");

    let open = |ticket: String| {
        let router = server.router.clone();
        async move {
            router
                .oneshot(
                    Request::builder()
                        .uri(format!("/api/v1/events?ticket={ticket}"))
                        .body(Body::empty())
                        .expect("a request"),
                )
                .await
                .expect("a response")
        }
    };

    let response = open(ticket.clone()).await;
    assert_eq!(
        response.status().as_u16(),
        200,
        "the ticket opens the stream"
    );

    let handle = server.db.tenant(&server.tenant).await.expect("a handle");
    let owner = identity::get_user(&handle, "owner@example.com")
        .await
        .expect("the owner");
    let mut body = response.into_body().into_data_stream();
    xlarge_platform::notify::raise(
        &handle,
        xlarge_platform::notify::Message::to(
            xlarge_platform::notify::To::Person(owner.id.clone()),
            "partners.assigned",
        ),
    )
    .await
    .expect("raised");
    let chunk = tokio::time::timeout(xlarge_platform::db::TEST_BUDGET, body.next())
        .await
        .expect("the stream says something")
        .expect("a chunk")
        .expect("bytes");
    assert!(String::from_utf8_lossy(&chunk).contains("partners.assigned"));

    // Spent. The same ticket read out of a log a second later opens nothing.
    let again = open(ticket.clone()).await;
    assert_eq!(again.status().as_u16(), 401, "a ticket works once");

    // A session token in the address is not a ticket, and is refused rather
    // than accepted, so nobody is tempted to put one there.
    let session_in_address = open(token.clone()).await;
    assert_eq!(session_in_address.status().as_u16(), 401);

    // And a ticket is good for nothing but listening.
    let (status, issued) = server
        .post(server.action("notify.ticket"), Some(&token))
        .await;
    assert_eq!(status, 200);
    let fresh = issued["ticket"].as_str().expect("a ticket").to_string();
    let (status, body) = server
        .post(server.action("partners.list"), Some(&fresh))
        .await;
    assert_eq!(status, 403, "{body}");
    assert_eq!(body["code"], "identity.not_a_session");
}

#[tokio::test]
async fn a_body_that_is_not_an_action_is_refused_in_the_products_own_words() {
    let server = ready().await;
    let token = server.owner().await;

    for (body, content_type, code) in [
        ("not json at all", "application/json", "action.bad_input"),
        ("{\"context\": {}}", "application/json", "action.bad_input"),
        (
            "{\"action\": \"partners.list\"}",
            "text/plain",
            "action.not_json",
        ),
    ] {
        let (status, answer) = server
            .send_json(
                Request::builder()
                    .method("POST")
                    .uri("/api/v1/action")
                    .header("content-type", content_type)
                    .header("authorization", format!("Bearer {token}"))
                    .body(Body::from(body))
                    .expect("a request"),
            )
            .await;
        assert!((400..500).contains(&status), "{body}: {status}");
        assert_eq!(answer["code"], code, "{body}: {answer}");
    }

    // And what the API document says is enough, is enough: no screen id.
    let (status, answer) = server
        .post(
            serde_json::json!({ "action": "partners.list" }),
            Some(&token),
        )
        .await;
    assert_eq!(status, 200, "{answer}");

    // A2UI names the body application/a2ui+json. The door reads that,
    // and still reads application/json, which is what a script sends.
    // A surface id is any string, including none at all. The version is
    // the one the renderers send.
    let (status, answer) = server
        .send_json(
            Request::builder()
                .method("POST")
                .uri("/api/v1/action")
                .header("content-type", "application/a2ui+json")
                .header("authorization", format!("Bearer {token}"))
                .body(Body::from(
                    r#"{"version":"1.0","action":{"name":"partners.list","surfaceId":"a/b café","context":{}}}"#,
                ))
                .expect("a request"),
        )
        .await;
    assert_eq!(status, 200, "{answer}");
}

/// A server whose database went away after boot is not healthy, though it
/// still listens (spec 023).
#[tokio::test]
async fn the_health_check_asks_the_database() {
    let tenant = TenantId::parse("acme").expect("a key");
    let app = router(Api {
        db: Db::nowhere(),
        files: xlarge_platform::files::Store::in_memory(),
        registry: modules::registry().expect("a registry"),
        served: crate::workspaces::Served::One(tenant),
        turns: crate::workspaces::Turns::default(),
        demo: None,
        sign_up: None,
        client_header: None,
        legal: None,
        site_domain: None,
    });
    let response = app
        .oneshot(
            Request::builder()
                .uri("/health")
                .body(Body::empty())
                .expect("a request"),
        )
        .await
        .expect("a response");
    assert_eq!(response.status().as_u16(), 503);
    let server = ready().await;
    let response = server
        .router
        .clone()
        .oneshot(
            Request::builder()
                .uri("/health")
                .body(Body::empty())
                .expect("a request"),
        )
        .await
        .expect("a response");
    assert_eq!(response.status().as_u16(), 200);
}

/// The many-tenants rehearsal reads allocator_held, pooled() and COUNTED
/// at after-idle through this local path (spec 151).
#[tokio::test]
async fn the_idle_memory_read_is_local_and_names_allocator_held_pooled_and_counted() {
    let server = ready().await;
    let ask = |peer: Option<SocketAddr>| {
        let app = server.router.clone();
        async move {
            let mut request = Request::builder().uri("/debug/memory");
            if let Some(peer) = peer {
                request = request.extension(ConnectInfo(peer));
            }
            let response = app
                .oneshot(request.body(Body::empty()).expect("a request"))
                .await
                .expect("a response");
            let status = response.status().as_u16();
            let body = axum::body::to_bytes(response.into_body(), 1 << 20)
                .await
                .expect("a body");
            (status, String::from_utf8_lossy(&body).to_string())
        }
    };

    let (status, _) = ask(None).await;
    assert_eq!(status, 404, "a missing peer is not local");

    let (status, body) = ask(Some("127.0.0.1:9".parse().expect("loopback"))).await;
    assert_eq!(status, 200, "{body}");
    let value: serde_json::Value = serde_json::from_str(&body).expect("json");
    assert!(value["allocator_held"]["size_in_use"].is_number(), "{body}");
    assert!(
        value["allocator_held"]["size_allocated"].is_number(),
        "{body}"
    );
    assert!(value["pooled"].is_number(), "{body}");
    assert!(value["counted"].is_number(), "{body}");

    let (status, _) = ask(Some("192.0.2.1:9".parse().expect("documentation"))).await;
    assert_eq!(status, 404, "an off-box peer is not local");
}

#[tokio::test]
async fn the_server_serves_its_client_and_the_api_is_still_the_api() {
    let server = ready().await;
    let folder =
        std::env::temp_dir().join(format!("xlarge-web-{}", xlarge_platform::ids::new_id()));
    std::fs::create_dir_all(folder.join("assets")).expect("a folder");
    std::fs::write(folder.join("index.html"), "<div id=root></div>").expect("a page");
    std::fs::write(folder.join("assets/app.js"), "console.log(1)").expect("a script");
    let app = with_client(server.router.clone(), &folder);
    let fetch = |uri: &'static str| {
        let app = app.clone();
        async move {
            let response = app
                .oneshot(
                    Request::builder()
                        .uri(uri)
                        .body(Body::empty())
                        .expect("a request"),
                )
                .await
                .expect("a response");
            let status = response.status().as_u16();
            let body = axum::body::to_bytes(response.into_body(), 1 << 20)
                .await
                .expect("a body");
            (status, String::from_utf8_lossy(&body).to_string())
        }
    };

    assert_eq!(fetch("/").await, (200, "<div id=root></div>".to_string()));
    assert_eq!(
        fetch("/assets/app.js").await,
        (200, "console.log(1)".to_string())
    );
    // A link to somewhere in the client opens the client.
    assert_eq!(fetch("/partners/01M2K").await.1, "<div id=root></div>");
    // And the API answers as the API, not with a page.
    assert_eq!(fetch("/health").await, (200, "ok".to_string()));
    let (status, body) = fetch("/api/v1/i18n/tr").await;
    assert_eq!(status, 200);
    assert!(body.starts_with('{'), "{body}");
    // The language registry, to anybody (spec 210).
    let (status, body) = fetch("/api/v1/languages").await;
    assert_eq!(status, 200);
    assert!(body.contains(r#""tag":"de""#), "{body}");
    std::fs::remove_dir_all(&folder).ok();
}

#[tokio::test]
async fn the_dictionary_is_open_because_a_refusal_has_to_be_readable() {
    // A person who cannot sign in still sees the sign-in screen, and the
    // screen needs words. The dictionary carries no tenant data.
    let server = ready().await;
    let (status, _) = server.get("/api/v1/i18n/tr", None).await;
    assert_eq!(status, 200);
}

/// A screen asks for its words, and gets the shell plus its own module: not
/// every module's labels. A name this build does not serve answers the whole
/// dictionary, so a product built on this one never loses a word (spec 170).
#[tokio::test]
async fn one_screen_answers_its_own_words_and_an_unknown_one_the_whole() {
    let server = ready().await;
    let (status, screen) = server
        .get("/api/v1/i18n/tr?screen=partners.list", None)
        .await;
    assert_eq!(status, 200, "{screen}");
    assert_eq!(screen["partners.title.list"], "Cariler");
    assert!(
        screen.get("payroll.title.runs").is_none(),
        "another screen's words came along: {screen}"
    );
    assert!(screen.get("shell.sign_out").is_some(), "the shell travels");

    // The same answer by the path, for a caller that names the screen there.
    let (status, by_path) = server.get("/api/v1/i18n/tr/payroll.runs", None).await;
    assert_eq!(status, 200, "{by_path}");
    assert_eq!(by_path["payroll.title.runs"], "Bordro");
    assert!(by_path.get("partners.title.list").is_none());

    let (_, whole) = server.get("/api/v1/i18n/tr", None).await;
    let (status, unknown) = server
        .get("/api/v1/i18n/tr?screen=yerly_plus.unknown", None)
        .await;
    assert_eq!(status, 200);
    assert_eq!(unknown, whole, "an unknown screen must not lose a word");
}
