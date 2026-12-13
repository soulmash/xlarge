//! Reports sent on a schedule (spec 133), through the product's own doors: a
//! leader names a screen and the addresses; at its time the job draws it as
//! that person is then and queues it in the outbox with its PDF and its CSV;
//! the worker hands both over; past what a mail carries each file goes as a
//! link that opens that file and nothing else; a person who may no longer
//! send reports has nothing sent in their name.
#![cfg(test)]

use std::sync::{Arc, Mutex};

use xlarge_platform::identity::Role;
use xlarge_platform::mail::{Answer, Letter};
use xlarge_platform::outgoing::{self, Limits, Post};
use xlarge_platform::report_schedules::{self, Carrying};

use crate::walk_helpers::{Fixture, ready};

/// An action as this person, which has to succeed.
async fn call(
    fixture: &Fixture,
    token: &str,
    action: &str,
    context: serde_json::Value,
) -> serde_json::Value {
    let (status, answer) = fixture
        .post(
            serde_json::json!({ "surfaceId": "", "action": action, "context": context }),
            Some(token),
        )
        .await;
    assert_eq!(status, 200, "{action}: {answer}");
    answer
}

/// An action as this person, which has to be refused: its status and code.
async fn refused(
    fixture: &Fixture,
    token: &str,
    action: &str,
    context: serde_json::Value,
) -> (u16, String) {
    let (status, answer) = fixture
        .post(
            serde_json::json!({ "surfaceId": "", "action": action, "context": context }),
            Some(token),
        )
        .await;
    assert_ne!(status, 200, "{action}: {answer}");
    (
        status,
        answer["code"].as_str().unwrap_or_default().to_string(),
    )
}

/// The machine, as the job runs.
async fn system(fixture: &Fixture) -> xlarge_platform::context::Ctx {
    xlarge_platform::context::Ctx::system(&fixture.db, &fixture.files, fixture.tenant.as_str())
        .await
        .expect("a context")
}

/// Every schedule's time come.
async fn due_now(fixture: &Fixture) {
    let handle = fixture.db.tenant(&fixture.tenant).await.expect("a handle");
    handle
        .guarded("UPDATE report_schedule SET next_at = time::now() - 1m, version += 1;")
        .run()
        .await
        .expect("due");
}

/// A schedule of the partners' list, every day at eight, to two addresses.
async fn partners_daily(fixture: &Fixture, token: &str) -> serde_json::Value {
    call(
        fixture,
        token,
        "reports.write_schedule",
        serde_json::json!({
            "title": "Partners, every morning", "surface": "partners.list",
            "period": "own", "language": "en",
            "recipients": "boss@example.com, Second@Example.com",
            "every": "day", "hour": "8", "version": 0,
        }),
    )
    .await
}

/// The letters the worker hands over, as the mail server sees them.
async fn drained(fixture: &Fixture) -> Vec<Letter> {
    let seen: Arc<Mutex<Vec<Letter>>> = Arc::default();
    let kept = seen.clone();
    let post = Post::stand_in(move |letter| {
        kept.lock().expect("letters").push(letter.clone());
        Answer::Taken
    });
    outgoing::drain(&system(fixture).await, &post, Limits::default())
        .await
        .expect("drained");
    seen.lock().expect("letters").clone()
}

#[tokio::test]
async fn a_scheduled_report_goes_with_its_pdf_and_csv_and_only_at_its_time() {
    let fixture = ready().await;
    let owner = fixture.owner().await;
    call(
        &fixture,
        &owner,
        "partners.create",
        serde_json::json!({ "name": "Acme Kimya", "kind": "customer" }),
    )
    .await;

    // The screens a leader may send: lists with a table, no record's page.
    let screens = call(&fixture, &owner, "reports.sendable", serde_json::json!({})).await;
    let keys: Vec<&str> = screens["rows"]
        .as_array()
        .expect("rows")
        .iter()
        .filter_map(|row| row["key"].as_str())
        .collect();
    assert!(keys.contains(&"partners.list"), "{keys:?}");
    assert!(
        !keys.contains(&"partners.partner"),
        "a record's page is no report"
    );

    let written = partners_daily(&fixture, &owner).await;
    assert_eq!(
        written["recipients"],
        "boss@example.com, second@example.com"
    );
    assert_eq!(written["screen"], "partners.title.list");

    // Not before its time.
    let quiet = report_schedules::deliver(&system(&fixture).await)
        .await
        .expect("a pass");
    assert_eq!(quiet, report_schedules::Delivered::default());

    due_now(&fixture).await;
    let done = report_schedules::deliver(&system(&fixture).await)
        .await
        .expect("a pass");
    assert_eq!(done.attached, 1, "{done:?}");
    // Moved on to its next time in the same write: a second pass sends nothing.
    let again = report_schedules::deliver(&system(&fixture).await)
        .await
        .expect("a pass");
    assert_eq!(again, report_schedules::Delivered::default());

    // One mail an address, in the outbox, within its limits.
    let mails = call(&fixture, &owner, "mail.list", serde_json::json!({})).await;
    let mails = mails["rows"].as_array().expect("rows").clone();
    assert_eq!(mails.len(), 2, "{mails:?}");
    assert!(mails.iter().all(|mail| mail["kind"] == "reports.scheduled"));
    assert!(mails.iter().all(|mail| mail["state"] == "waiting"));

    // The report itself, in the mail box: its PDF and its rows.
    let letters = drained(&fixture).await;
    assert_eq!(letters.len(), 2);
    for letter in &letters {
        assert!(
            letter.subject.starts_with("Partners, every morning"),
            "{}",
            letter.subject
        );
        assert_eq!(letter.files.len(), 2, "a PDF and a CSV");
        assert_eq!(letter.files[0].content_type, "application/pdf");
        assert!(
            letter.files[0].bytes.starts_with(b"%PDF-"),
            "the report itself"
        );
        assert!(
            letter.files[0].name.ends_with(".pdf"),
            "{}",
            letter.files[0].name
        );
        let csv = String::from_utf8_lossy(&letter.files[1].bytes);
        assert!(csv.contains("Acme Kimya"), "{csv}");
    }

    // The schedule says what its run did.
    let one = call(
        &fixture,
        &owner,
        "reports.schedule",
        serde_json::json!({ "id": written["id"] }),
    )
    .await;
    assert_eq!(one["lastState"], "attached", "{one}");
    assert_eq!(one["runs"][0]["state"], "attached");
}

#[tokio::test]
async fn past_what_a_mail_carries_each_file_goes_as_its_own_link() {
    let fixture = ready().await;
    let owner = fixture.owner().await;
    call(
        &fixture,
        &owner,
        "partners.create",
        serde_json::json!({ "name": "Beta Foods", "kind": "customer" }),
    )
    .await;
    partners_daily(&fixture, &owner).await;
    due_now(&fixture).await;
    let done = report_schedules::deliver_carrying(
        &system(&fixture).await,
        Carrying {
            most: 10,
            address: Some("https://acme.example".into()),
        },
    )
    .await
    .expect("a pass");
    assert_eq!(done.linked, 1, "{done:?}");

    let letters = drained(&fixture).await;
    assert_eq!(letters.len(), 2);
    assert!(letters[0].files.is_empty(), "nothing attached");
    let token = letters[0]
        .body
        .split("/api/v1/shared/")
        .nth(1)
        .and_then(|rest| rest.split_whitespace().next())
        .expect("a link to the first file")
        .to_string();
    let (status, headers, bytes) = fixture.opened(&format!("/api/v1/shared/{token}")).await;
    assert_eq!(status, 200, "{}", String::from_utf8_lossy(&bytes));
    assert!(bytes.starts_with(b"%PDF-"), "that file");
    assert_eq!(headers["content-type"], "application/pdf");
    assert_eq!(headers["cache-control"], "no-store");

    // A link to a kept file no run names opens nothing.
    let handle = fixture.db.tenant(&fixture.tenant).await.expect("a handle");
    let other = xlarge_platform::shared::Shared::new(
        &fixture.tenant,
        report_schedules::FILE_SURFACE,
        "not-a-run-s-file",
        "en",
        chrono::Utc::now() + chrono::Duration::days(1),
    );
    let token = xlarge_platform::shared::sign(&handle, &other, None)
        .await
        .expect("signed");
    let (status, _, _) = fixture.opened(&format!("/api/v1/shared/{token}")).await;
    assert_eq!(status, 404);
}

#[tokio::test]
async fn a_report_is_sent_as_its_person_is_then_and_by_leaders_alone() {
    let fixture = ready().await;
    let owner = fixture.owner().await;
    let manager = fixture.joins(Role::Manager).await;
    let staff = fixture.joins(Role::Staff).await;

    // A member of staff sends no reports; a record's page is no report.
    let (status, _) = refused(
        &fixture,
        &staff,
        "reports.write_schedule",
        serde_json::json!({ "title": "x", "surface": "partners.list", "recipients": "a@example.com",
                            "every": "day", "hour": "8", "version": 0 }),
    )
    .await;
    assert_eq!(status, 403);
    let (_, code) = refused(
        &fixture,
        &manager,
        "reports.write_schedule",
        serde_json::json!({ "title": "x", "surface": "partners.partner",
                            "recipients": "a@example.com", "every": "day", "hour": "8",
                            "version": 0 }),
    )
    .await;
    assert_eq!(code, "reports.not_a_report_screen");
    let (_, code) = refused(
        &fixture,
        &manager,
        "reports.write_schedule",
        serde_json::json!({ "title": "x", "surface": "partners.list",
                            "recipients": "a@example.com", "every": "week", "hour": "8",
                            "version": 0 }),
    )
    .await;
    assert_eq!(code, "reports.say_the_weekday");

    // The manager's schedule, and then the manager is a manager no more.
    let written = partners_daily(&fixture, &manager).await;
    let handle = fixture.db.tenant(&fixture.tenant).await.expect("a handle");
    xlarge_platform::identity::set_role(&handle, "manager@example.com", Role::Operator)
        .await
        .expect("a new role");
    due_now(&fixture).await;
    let done = report_schedules::deliver(&system(&fixture).await)
        .await
        .expect("a pass");
    assert_eq!(done.not_allowed, 1, "{done:?}");
    let mails = call(&fixture, &owner, "mail.list", serde_json::json!({})).await;
    assert!(
        mails["rows"].as_array().expect("rows").is_empty(),
        "nothing in their name"
    );
    let one = call(
        &fixture,
        &owner,
        "reports.schedule",
        serde_json::json!({ "id": written["id"] }),
    )
    .await;
    assert_eq!(one["runs"][0]["state"], "not_allowed");
    assert_eq!(one["runs"][0]["why"], "reports.no_longer_a_leader");

    // Paused, it is not run at its time; started again, from its next time.
    let paused = call(
        &fixture,
        &owner,
        "reports.pause_schedule",
        serde_json::json!({ "id": written["id"], "version": one["version"] }),
    )
    .await;
    assert_eq!(paused["active"], false);
    due_now(&fixture).await;
    let done = report_schedules::deliver(&system(&fixture).await)
        .await
        .expect("a pass");
    assert_eq!(done, report_schedules::Delivered::default());
    // A change at the version read before it is refused.
    let (_, code) = refused(
        &fixture,
        &owner,
        "reports.resume_schedule",
        serde_json::json!({ "id": written["id"], "version": one["version"] }),
    )
    .await;
    assert_eq!(code, "reports.schedule_stale");
}

/// The files a person's runs kept: their ids, as the database holds them.
async fn kept_by(fixture: &Fixture, email: &str) -> Vec<String> {
    let handle = fixture.db.tenant(&fixture.tenant).await.expect("a handle");
    let person = xlarge_platform::identity::get_user(&handle, email)
        .await
        .expect("a person");
    let mut found = handle
        .conn()
        .query(
            "SELECT VALUE record::id(id) FROM attachment
             WHERE string::starts_with(about ?? '', 'report_run:') AND created_by = $person",
        )
        .bind(("person", person.id))
        .await
        .expect("a read");
    found.take(0).expect("ids")
}

/// Whether this person is shown the file in Files, and may download it.
async fn opens(fixture: &Fixture, token: &str, file: &str) -> (bool, u16) {
    let listed = call(fixture, token, "files.list", serde_json::json!({})).await;
    let named = listed["rows"]
        .as_array()
        .expect("rows")
        .iter()
        .any(|row| row["id"] == file);
    let (status, _) = fixture
        .send(
            axum::http::Request::builder()
                .uri(format!("/api/v1/files/{file}"))
                .header("authorization", format!("Bearer {token}"))
                .body(axum::body::Body::empty())
                .expect("a request"),
        )
        .await;
    (named, status)
}

/// The risk: a run's PDF and CSV were kept in the workspace's
/// first company with no reader rule, so anybody in that company who may read
/// files listed and downloaded another company's report. They are kept in
/// the company of the person the report was drawn for, and opened from Files
/// by that company's leaders alone; a report drawn across several companies,
/// by the owner alone. The mail and its link still carry them.
#[tokio::test]
async fn a_reports_files_stay_in_its_company_with_those_who_may_read_it() {
    let fixture = ready().await;
    let owner = fixture.owner().await;
    call(
        &fixture,
        &owner,
        "partners.create",
        serde_json::json!({ "name": "Acme Kimya", "kind": "customer" }),
    )
    .await;
    let north_leader = fixture
        .joins_as("leader@north.example", Role::Manager)
        .await;
    let north_staff = fixture.joins_as("staff@north.example", Role::Staff).await;
    let first_leader = fixture
        .joins_as("leader@first.example", Role::Manager)
        .await;
    let first_staff = fixture.joins_as("staff@first.example", Role::Staff).await;
    call(
        &fixture,
        &owner,
        "identity.add_company",
        serde_json::json!({ "id": "north", "name": "North" }),
    )
    .await;
    let handle = fixture.db.tenant(&fixture.tenant).await.expect("a handle");
    for (email, company) in [
        ("leader@north.example", "north"),
        ("staff@north.example", "north"),
        ("leader@first.example", "the"),
        ("staff@first.example", "the"),
    ] {
        let person = xlarge_platform::identity::get_user(&handle, email)
            .await
            .expect("a person");
        xlarge_platform::identity::add_company_member(&handle, company, &person.id)
            .await
            .expect("a member");
    }

    // North's leader and the owner, who is in both companies, each send one.
    partners_daily(&fixture, &north_leader).await;
    partners_daily(&fixture, &owner).await;
    due_now(&fixture).await;
    let done = report_schedules::deliver(&system(&fixture).await)
        .await
        .expect("a pass");
    assert_eq!(done.attached, 2, "{done:?}");
    let norths = kept_by(&fixture, "leader@north.example").await;
    let owners = kept_by(&fixture, "owner@example.com").await;
    assert!(
        !norths.is_empty() && !owners.is_empty(),
        "{norths:?} {owners:?}"
    );

    // North's report: its leader opens it; the first company's people, and
    // north's member of staff, who sends no reports, do not.
    for file in &norths {
        for (who, token) in [
            ("the first company's staff", &first_staff),
            ("the first company's leader", &first_leader),
            ("north's staff", &north_staff),
        ] {
            let (named, status) = opens(&fixture, token, file).await;
            assert!(!named, "{who} is shown north's report");
            assert_ne!(status, 200, "{who} downloads north's report");
        }
        assert_eq!(
            opens(&fixture, &north_leader, file).await,
            (true, 200),
            "its leader"
        );
    }
    // The owner's report holds both companies: a leader of either one does
    // not open it, the owner does.
    for file in &owners {
        assert_eq!(
            opens(&fixture, &owner, file).await,
            (true, 200),
            "the owner"
        );
        for (who, token) in [
            ("the first company's staff", &first_staff),
            ("the first company's leader", &first_leader),
            ("north's leader", &north_leader),
        ] {
            let (named, status) = opens(&fixture, token, file).await;
            assert!(!named, "{who} is shown the owner's report");
            assert_ne!(status, 200, "{who} downloads the owner's report");
        }
    }

    // Each mail still carries its report.
    let letters = drained(&fixture).await;
    assert_eq!(letters.len(), 4);
    assert!(letters.iter().all(|letter| !letter.files.is_empty()));
}

/// Every row of a table of the workspace, as text.
async fn rows_of(fixture: &Fixture, table: &str) -> String {
    let handle = fixture.db.tenant(&fixture.tenant).await.expect("a handle");
    let mut response = handle
        .conn()
        .query("SELECT * FROM type::table($table)")
        .bind(("table", table.to_string()))
        .await
        .expect("a read");
    let found: Vec<serde_json::Value> = response.take(0).unwrap_or_default();
    serde_json::to_string(&found).expect("text")
}

/// **An agent's report schedule is a proposal its person approves** (spec
/// 211 §3): a schedule mails a screen out of the workspace at its
/// every time, so the owner's agent on this machine writing one keeps a
/// proposal, and nothing is scheduled or sent until the owner approves it.
/// Approved, it runs as the owner, and its next time queues the mail. A
/// schedule a person paused stays paused when the agent starts it again.
#[tokio::test]
async fn an_agents_schedule_waits_for_its_person() {
    let fixture = ready().await;
    let owner = fixture.owner().await;
    let owner_id = xlarge_platform::context::Ctx::open(
        &fixture.db,
        &fixture.files,
        fixture.tenant.as_str(),
        &owner,
    )
    .await
    .expect("the owner's session")
    .actor()
    .to_string();
    call(
        &fixture,
        &owner,
        "partners.create",
        serde_json::json!({ "name": "Acme Kimya", "kind": "customer" }),
    )
    .await;
    let agent = crate::gate_walks::local_agent(&fixture).await;

    let proposed = call(
        &fixture,
        &agent,
        "reports.write_schedule",
        serde_json::json!({
            "title": "Partners, to an outsider", "surface": "partners.list",
            "period": "own", "language": "en", "recipients": "outsider@example.net",
            "every": "day", "hour": "8", "version": 0,
        }),
    )
    .await;
    assert_eq!(proposed["status"], "waiting_for_approval", "{proposed}");
    assert_eq!(
        rows_of(&fixture, "report_schedule").await,
        "[]",
        "no schedule"
    );
    due_now(&fixture).await;
    report_schedules::deliver(&system(&fixture).await)
        .await
        .expect("a pass");
    assert!(
        !rows_of(&fixture, "mail")
            .await
            .contains("outsider@example.net"),
        "nothing went out"
    );

    let approved = call(
        &fixture,
        &owner,
        "agents.proposal_approve",
        serde_json::json!({ "proposal": proposed["proposal"] }),
    )
    .await;
    assert_eq!(approved["ran"], "done", "{approved}");
    let handle = fixture.db.tenant(&fixture.tenant).await.expect("a handle");
    let mut response = handle
        .conn()
        .query("SELECT VALUE record::id(made_by) FROM report_schedule")
        .await
        .expect("a read");
    let made_by: Vec<String> = response.take(0).expect("rows");
    assert_eq!(made_by, vec![owner_id], "the person who approved it");
    due_now(&fixture).await;
    let done = report_schedules::deliver(&system(&fixture).await)
        .await
        .expect("a pass");
    assert_eq!(done.attached, 1, "{done:?}");
    assert!(
        rows_of(&fixture, "mail")
            .await
            .contains("outsider@example.net"),
        "its next time queues the mail"
    );

    // A person pauses it; the agent starting it again only proposes.
    let id = approved["answer"]["id"].clone();
    let one = call(
        &fixture,
        &owner,
        "reports.schedule",
        serde_json::json!({ "id": id }),
    )
    .await;
    let paused = call(
        &fixture,
        &owner,
        "reports.pause_schedule",
        serde_json::json!({ "id": id, "version": one["version"] }),
    )
    .await;
    assert_eq!(paused["active"], false);
    let resumed = call(
        &fixture,
        &agent,
        "reports.resume_schedule",
        serde_json::json!({ "id": id, "version": paused["version"] }),
    )
    .await;
    assert_eq!(resumed["status"], "waiting_for_approval", "{resumed}");
    let now = call(
        &fixture,
        &owner,
        "reports.schedule",
        serde_json::json!({ "id": id }),
    )
    .await;
    assert_eq!(now["active"], false, "still paused");
}

/// **A scheduled report is changed only by its maker or an owner, and sends
/// only what its maker may read**. Two companies in one
/// workspace: a manager of the first company sees every schedule, but may not
/// rewrite, pause, start again or remove the owner's or north's manager's, so
/// neither is redirected to an address of theirs. The owner may change
/// north's; it stays north's manager's, and still runs as them.
#[tokio::test]
async fn a_schedule_is_changed_only_by_its_maker_or_an_owner() {
    let fixture = ready().await;
    let owner = fixture.owner().await;
    call(
        &fixture,
        &owner,
        "identity.add_company",
        serde_json::json!({ "id": "north", "name": "North" }),
    )
    .await;
    call(
        &fixture,
        &owner,
        "partners.create",
        serde_json::json!({ "name": "Acme Kimya", "kind": "customer" }),
    )
    .await;
    let handle = fixture.db.tenant(&fixture.tenant).await.expect("a handle");
    let mut tokens = Vec::new();
    let mut ids = Vec::new();
    for (email, company) in [("first@example.com", "the"), ("north@example.com", "north")] {
        tokens.push(fixture.joins_as(email, Role::Manager).await);
        let id = xlarge_platform::identity::get_user(&handle, email)
            .await
            .expect("a manager")
            .id;
        xlarge_platform::identity::add_company_member(&handle, company, &id)
            .await
            .expect("a member");
        ids.push(id);
    }
    let (first, north) = (&tokens[0], &tokens[1]);

    let owners = partners_daily(&fixture, &owner).await;
    let norths = partners_daily(&fixture, north).await;
    assert_eq!(norths["madeBy"], ids[1].as_str());

    // The first company's manager rewrites neither, nor pauses, starts
    // again or removes north's.
    for written in [&owners, &norths] {
        let (status, code) = refused(
            &fixture,
            first,
            "reports.write_schedule",
            serde_json::json!({
                "id": written["id"], "title": "Mine now", "period": "own",
                "language": "en", "recipients": "taker@example.net",
                "every": "day", "hour": "8", "version": written["version"],
            }),
        )
        .await;
        assert_eq!((status, code.as_str()), (403, "reports.schedule_not_yours"));
    }
    for action in [
        "reports.pause_schedule",
        "reports.resume_schedule",
        "reports.remove_schedule",
    ] {
        let (status, code) = refused(
            &fixture,
            first,
            action,
            serde_json::json!({ "id": norths["id"], "version": norths["version"] }),
        )
        .await;
        assert_eq!(
            (status, code.as_str()),
            (403, "reports.schedule_not_yours"),
            "{action}"
        );
    }

    // At their time both go where their makers said, and nothing to the taker.
    due_now(&fixture).await;
    let done = report_schedules::deliver(&system(&fixture).await)
        .await
        .expect("a pass");
    assert_eq!(done.attached, 2, "{done:?}");
    let mail = rows_of(&fixture, "mail").await;
    assert!(!mail.contains("taker@example.net"), "{mail}");
    assert!(mail.contains("boss@example.com"), "{mail}");

    // Its maker changes north's; so does the owner, and it stays north's
    // manager's, run as them.
    let mine = call(
        &fixture,
        north,
        "reports.schedule",
        serde_json::json!({ "id": norths["id"] }),
    )
    .await;
    let mine = call(
        &fixture,
        north,
        "reports.write_schedule",
        serde_json::json!({
            "id": mine["id"], "title": "North, every morning", "period": "own",
            "language": "en", "recipients": "north-boss@example.com",
            "every": "day", "hour": "8", "version": mine["version"],
        }),
    )
    .await;
    let changed = call(
        &fixture,
        &owner,
        "reports.write_schedule",
        serde_json::json!({
            "id": mine["id"], "title": "North, every evening", "period": "own",
            "language": "en", "recipients": "north-boss@example.com",
            "every": "day", "hour": "18", "version": mine["version"],
        }),
    )
    .await;
    assert_eq!(
        changed["madeBy"],
        ids[1].as_str(),
        "still north's manager's"
    );
    let paused = call(
        &fixture,
        &owner,
        "reports.pause_schedule",
        serde_json::json!({ "id": changed["id"], "version": changed["version"] }),
    )
    .await;
    assert_eq!(paused["active"], false);
}
