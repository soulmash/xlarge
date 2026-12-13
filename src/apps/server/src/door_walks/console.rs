//! The console at the company door: a conversation read and answered, the model's counts, the leak guard's incidents.
#![cfg(test)]

use crate::walk_helpers::*;

/// **Writing to the team, read and answered at the company door** (spec
/// 036): a person writes; the console, with its key, from its address and
/// naming its account, reads the conversation by the writer's name, role
/// and times and never their address, and answers it; the answer sent twice
/// with one retry key lands once, shows in the person's messages and rings
/// their bell; nobody else in the workspace can read the thread; the chain
/// names `console:<account>` and holds no message's words; and the door
/// turns away whatever lacks the key, the address or the account, the same
/// way every time.
#[tokio::test]
async fn the_console_reads_a_conversation_at_the_company_door_and_answers_it_once() {
    xlarge_door::helper::open(xlarge_door::helper::Helper { team: true });
    let server = ready().await;
    let staff = server.joins(Role::Staff).await;
    let owner = server.owner().await;
    let ask = |action: &str, context: serde_json::Value| serde_json::json!({ "surfaceId": "", "action": action, "context": context });
    let words = "The invoice will not print.";
    let (status, written) = server
        .post(
            ask(
                "support.write",
                serde_json::json!({ "text": words, "screen": "invoice.invoices" }),
            ),
            Some(&staff),
        )
        .await;
    assert_eq!(status, 200, "{written}");
    let thread = written["id"].as_str().expect("a conversation").to_string();

    let digest =
        std::env::temp_dir().join(format!("xlarge-company-door-{}.sha256", std::process::id()));
    std::fs::write(&digest, format!("{}\n", identity::digest_of(CONSOLE_KEY)))
        .expect("the digest, as the server keeps it");
    let door = xlarge_door::company::router(xlarge_door::company::Company {
        db: server.db.clone(),
        files: server.files.clone(),
        served: crate::workspaces::Served::One(server.tenant.clone()),
        key_digest_file: Some(digest),
        console: "127.0.0.1".into(),
        commit: Some("14237d5".into()),
    });
    let console = "127.0.0.1";

    // Turned away, the same way, whatever was missing.
    for (key, from, account) in [
        (None, console, Some(CONSOLE_ACCOUNT)),
        (Some("another key"), console, Some(CONSOLE_ACCOUNT)),
        (Some(CONSOLE_KEY), "10.0.0.9", Some(CONSOLE_ACCOUNT)),
        (Some(CONSOLE_KEY), console, None),
        (Some(CONSOLE_KEY), console, Some("12")),
        (
            Some(CONSOLE_KEY),
            console,
            Some("01m49s2ps95knxm04y0s5j8qfb"),
        ),
    ] {
        let (status, said) = knock(
            &door,
            "GET",
            "/company/v1/support",
            key,
            from,
            account,
            None,
            None,
        )
        .await;
        assert_eq!(
            (status, said),
            (403, serde_json::Value::Null),
            "{key:?} {from} {account:?}"
        );
    }

    let (status, summary) = knock(
        &door,
        "GET",
        "/company/v1/summary",
        Some(CONSOLE_KEY),
        console,
        None,
        None,
        None,
    )
    .await;
    assert_eq!(status, 200, "{summary}");
    assert_eq!(summary["support"]["unanswered"], 1, "{summary}");
    assert_eq!(summary["server"]["commit"], "14237d5");

    let (status, read) = knock(
        &door,
        "GET",
        "/company/v1/support?state=open",
        Some(CONSOLE_KEY),
        console,
        Some(CONSOLE_ACCOUNT),
        None,
        None,
    )
    .await;
    assert_eq!(status, 200, "{read}");
    let rows = read.as_array().expect("conversations");
    assert_eq!(rows.len(), 1, "{read}");
    assert_eq!(rows[0]["id"], format!("acme.{thread}"));
    assert_eq!(rows[0]["workspace"]["name"], "Acme");
    assert_eq!(
        (rows[0]["name"].as_str(), rows[0]["role"].as_str()),
        (Some("staff"), Some("staff"))
    );
    assert_eq!(rows[0]["screen"], "invoice.invoices");
    assert_eq!(rows[0]["messages"][0]["text"], words);
    assert!(
        !read.to_string().contains("@example.com"),
        "an address crossed: {read}"
    );
    // The door shows the conversation's own times, to the second.
    let (_, kept) = server
        .post(
            ask("support.thread", serde_json::json!({ "id": thread })),
            Some(&staff),
        )
        .await;
    let same_second = |shown: &serde_json::Value, kept_at: &serde_json::Value| {
        let text = kept_at.as_str().expect("the conversation keeps a time");
        let parsed = chrono::DateTime::parse_from_rfc3339(text).expect("a time");
        let expected = parsed.to_rfc3339_opts(chrono::SecondsFormat::Secs, true);
        assert_eq!(
            shown.as_str(),
            Some(expected.as_str()),
            "the door showed {shown}; the conversation keeps {text}"
        );
    };
    same_second(&rows[0]["createdAt"], &kept["created_at"]);
    same_second(&rows[0]["updatedAt"], &kept["updated_at"]);
    same_second(&rows[0]["messages"][0]["at"], &kept["messages"][0]["at"]);

    let path = format!("/company/v1/support/acme.{thread}/reply");
    let answer = serde_json::json!({ "text": "Choose a printer in the page settings." });
    let (status, refused) = knock(
        &door,
        "POST",
        &path,
        Some(CONSOLE_KEY),
        console,
        Some(CONSOLE_ACCOUNT),
        None,
        Some(answer.clone()),
    )
    .await;
    assert_eq!(
        (status, refused["code"].as_str()),
        (400, Some("company.retry_key_required"))
    );
    let (status, first) = knock(
        &door,
        "POST",
        &path,
        Some(CONSOLE_KEY),
        console,
        Some(CONSOLE_ACCOUNT),
        Some("r-1"),
        Some(answer.clone()),
    )
    .await;
    assert_eq!(status, 200, "{first}");
    assert_eq!(first["state"], "answered");
    let (status, again) = knock(
        &door,
        "POST",
        &path,
        Some(CONSOLE_KEY),
        console,
        Some(CONSOLE_ACCOUNT),
        Some("r-1"),
        Some(answer),
    )
    .await;
    assert_eq!(
        (status, again["repeated"].as_bool()),
        (200, Some(true)),
        "{again}"
    );

    let (_, mine) = server
        .post(
            ask("support.thread", serde_json::json!({ "id": thread })),
            Some(&staff),
        )
        .await;
    assert_eq!(mine["state"], "answered", "{mine}");
    let sides: Vec<&str> = mine["messages"]
        .as_array()
        .expect("messages")
        .iter()
        .filter_map(|m| m["side"].as_str())
        .collect();
    assert_eq!(sides, ["person", "team"], "the answer landed once");
    // Nobody else in the workspace reads the thread, the owner included.
    let (status, hidden) = server
        .post(
            ask("support.thread", serde_json::json!({ "id": thread })),
            Some(&owner),
        )
        .await;
    assert_eq!(
        (status, hidden["code"].as_str()),
        (404, Some("support.not_found")),
        "{hidden}"
    );
    assert!(!hidden.to_string().contains(words), "{hidden}");
    let (status, theirs) = server
        .post(ask("support.threads", serde_json::json!({})), Some(&owner))
        .await;
    assert_eq!(status, 200, "{theirs}");
    assert_eq!(theirs["rows"].as_array().map(Vec::len), Some(0), "{theirs}");
    assert!(!theirs.to_string().contains(words), "{theirs}");
    let (_, bell) = server
        .post(
            ask("notify.list", serde_json::json!({ "limit": 20 })),
            Some(&staff),
        )
        .await;
    assert!(bell.to_string().contains("support.replied"), "{bell}");
    let (_, summary) = knock(
        &door,
        "GET",
        "/company/v1/summary",
        Some(CONSOLE_KEY),
        console,
        None,
        None,
        None,
    )
    .await;
    assert_eq!(summary["support"]["unanswered"], 0);

    // Nobody in the workspace answers for the team, the owner included.
    let (status, posing) = server
        .post(
            ask(
                "support.reply",
                serde_json::json!({ "thread": thread, "text": "Fixed." }),
            ),
            Some(&owner),
        )
        .await;
    assert_eq!(
        (status, posing["code"].as_str()),
        (403, Some("support.team_only"))
    );

    // The chain: who wrote and who answered, about which conversation,
    // and never the words.
    let handle = server.db.tenant(&server.tenant).await.expect("a handle");
    let mut response = handle
        .conn()
        .query(
            "SELECT action, actor, kind, subject_id, input FROM audit
             WHERE action IN ['support.write', 'support.reply'] ORDER BY seq",
        )
        .await
        .expect("the chain");
    let entries: Vec<serde_json::Value> = response.take(0).expect("entries");
    assert_eq!(entries.len(), 2, "{entries:?}");
    assert_eq!(entries[1]["actor"], format!("console:{CONSOLE_ACCOUNT}"));
    assert_eq!(entries[1]["kind"], "console");
    for entry in &entries {
        assert_eq!(entry["subject_id"], thread.as_str(), "{entry}");
    }
    let chain = serde_json::Value::Array(entries).to_string();
    assert!(!chain.contains("print"), "words reached the chain: {chain}");
}

/// **The company model's counts at the company door** (spec 148): a
/// workspace's asks, tokens each way and refusals by a limit for one day,
/// shape only, and a day that is not a date refused.
#[tokio::test]
async fn the_console_reads_the_company_model_counts_at_the_door() {
    let server = ready().await;
    let handle = server.db.tenant(&server.tenant).await.expect("a handle");
    let day = "2026-10-24";
    for (person, asks, tokens_in, tokens_out, refusals) in
        [("a-digest", 2, 10, 20, 0), ("b-digest", 1, 5, 6, 1)]
    {
        handle
            .conn()
            .query(
                "CREATE company_model_usage SET day = $day, hour = $hour,
                     person = $person, asks = $asks, tokens_in = $tokens_in,
                     tokens_out = $tokens_out, refusals = $refusals",
            )
            .bind(("day", day.to_string()))
            .bind(("hour", format!("{day}T10")))
            .bind(("person", person.to_string()))
            .bind(("asks", asks))
            .bind(("tokens_in", tokens_in))
            .bind(("tokens_out", tokens_out))
            .bind(("refusals", refusals))
            .await
            .expect("counts")
            .check()
            .expect("counts");
    }

    let digest = std::env::temp_dir().join(format!(
        "xlarge-company-counts-{}.sha256",
        std::process::id()
    ));
    std::fs::write(&digest, format!("{}\n", identity::digest_of(CONSOLE_KEY)))
        .expect("the digest, as the server keeps it");
    let door = xlarge_door::company::router_with(
        xlarge_door::company::Company {
            db: server.db.clone(),
            files: server.files.clone(),
            served: crate::workspaces::Served::One(server.tenant.clone()),
            key_digest_file: Some(digest),
            console: "127.0.0.1".into(),
            commit: None,
        },
        crate::company::routes(),
    );
    let path = format!(
        "/company/v1/workspaces/{}/company-model?day={day}",
        server.tenant.as_str()
    );
    let (status, read) = knock(
        &door,
        "GET",
        &path,
        Some(CONSOLE_KEY),
        "127.0.0.1",
        Some(CONSOLE_ACCOUNT),
        None,
        None,
    )
    .await;
    assert_eq!(status, 200, "{read}");
    assert_eq!(read["counts"]["day"], day, "{read}");
    assert_eq!(read["counts"]["asks"], 3, "{read}");
    assert_eq!(read["counts"]["tokensIn"], 15, "{read}");
    assert_eq!(read["counts"]["tokensOut"], 26, "{read}");
    assert_eq!(read["counts"]["refusals"], 1, "{read}");
    assert_eq!(read["counts"]["people"], 2, "{read}");
    assert!(!read.to_string().contains("a-digest"), "{read}");

    let (status, refused) = knock(
        &door,
        "GET",
        &format!(
            "/company/v1/workspaces/{}/company-model?day=yesterday",
            server.tenant.as_str()
        ),
        Some(CONSOLE_KEY),
        "127.0.0.1",
        Some(CONSOLE_ACCOUNT),
        None,
        None,
    )
    .await;
    assert_eq!(
        (status, refused["code"].as_str()),
        (400, Some("company.bad_day"))
    );
}

/// **The leak guard's incidents at the company door** (spec 148, part H): a
/// workspace's refused calls for one day, by kind and by tool, shape only,
/// and a day that is not a date refused.
#[tokio::test]
async fn the_console_reads_the_leak_guard_incidents_at_the_door() {
    let server = ready().await;
    let handle = server.db.tenant(&server.tenant).await.expect("a handle");
    let day = "2026-10-24";
    for (kind, tool) in [
        ("tool_value", Some("partners.list")),
        ("tool_value", Some("partners.list")),
        ("name", None),
        ("pattern:email", None),
    ] {
        handle
            .conn()
            .query("CREATE agent_incident SET day = $day, kind = $kind, tool = $tool")
            .bind(("day", day.to_string()))
            .bind(("kind", kind.to_string()))
            .bind(("tool", tool.map(str::to_string)))
            .await
            .expect("an incident")
            .check()
            .expect("an incident");
    }

    let digest =
        std::env::temp_dir().join(format!("xlarge-leak-guard-{}.sha256", std::process::id()));
    std::fs::write(&digest, format!("{}\n", identity::digest_of(CONSOLE_KEY)))
        .expect("the digest, as the server keeps it");
    let door = xlarge_door::company::router_with(
        xlarge_door::company::Company {
            db: server.db.clone(),
            files: server.files.clone(),
            served: crate::workspaces::Served::One(server.tenant.clone()),
            key_digest_file: Some(digest),
            console: "127.0.0.1".into(),
            commit: None,
        },
        crate::company::routes(),
    );
    let path = format!(
        "/company/v1/workspaces/{}/leak-guard?day={day}",
        server.tenant.as_str()
    );
    let (status, read) = knock(
        &door,
        "GET",
        &path,
        Some(CONSOLE_KEY),
        "127.0.0.1",
        Some(CONSOLE_ACCOUNT),
        None,
        None,
    )
    .await;
    assert_eq!(status, 200, "{read}");
    assert_eq!(read["incidents"]["day"], day, "{read}");
    assert_eq!(read["incidents"]["total"], 4, "{read}");
    assert_eq!(read["incidents"]["byKind"]["tool_value"], 2, "{read}");
    assert_eq!(read["incidents"]["byKind"]["name"], 1, "{read}");
    assert_eq!(read["incidents"]["byKind"]["pattern:email"], 1, "{read}");
    assert_eq!(read["incidents"]["byTool"]["partners.list"], 2, "{read}");
    assert!(!read.to_string().contains("a-digest"), "{read}");

    let (status, refused) = knock(
        &door,
        "GET",
        &format!(
            "/company/v1/workspaces/{}/leak-guard?day=yesterday",
            server.tenant.as_str()
        ),
        Some(CONSOLE_KEY),
        "127.0.0.1",
        Some(CONSOLE_ACCOUNT),
        None,
        None,
    )
    .await;
    assert_eq!(
        (status, refused["code"].as_str()),
        (400, Some("company.bad_day"))
    );
}
