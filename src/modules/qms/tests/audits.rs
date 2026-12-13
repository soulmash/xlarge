//! An audit from the question bank, two findings, and one CAPA opened once
//! (spec 101, decisions 1 and 2).

use serde_json::json;
use xlarge_module_qms::audits::{
    self, BANK, NewAnswer, NewAudit, NewFinding, NewQuestion, QuestionChange,
};
use xlarge_module_qms::capa;
use xlarge_module_qms::model::At;
use xlarge_module_qms::{actions, seed};
use xlarge_platform::clock::Clock;
use xlarge_platform::context::Ctx;
use xlarge_platform::db::{Db, Handle, TenantId};
use xlarge_platform::error::{AppError, Result};
use xlarge_platform::files::Store;
use xlarge_platform::identity::{self, NewUser, Role};
use xlarge_platform::tenant;

struct World {
    handle: Handle,
    owner: Ctx,
}

async fn ready() -> Result<World> {
    let db = Db::in_memory()
        .await?
        .with_clock(Clock::fixed("2026-09-30T09:00:00Z").expect("an instant"));
    tenant::create(
        &db,
        tenant::NewTenant {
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
    xlarge_module_partners::migrate(&handle).await?;
    xlarge_module_quality::migrate(&handle).await?;
    xlarge_module_qms::migrate(&handle).await?;
    identity::create_user(
        &handle,
        NewUser {
            email: "owner@example.com".into(),
            name: "Owner".into(),
            role: Role::Owner,
            password: Some("a long enough password".into()),
        },
    )
    .await?;
    let store = Store::in_memory();
    let grant = identity::sign_in(&handle, "owner@example.com", "a long enough password").await?;
    let owner = Ctx::open(&db, &store, "acme", &grant.token).await?;
    Ok(World { handle, owner })
}

fn code(err: AppError) -> String {
    err.code
}

async fn ask(ctx: &Ctx, name: &str, input: serde_json::Value) -> Result<serde_json::Value> {
    let action = actions::definitions()
        .into_iter()
        .find(|action| action.name == name)
        .expect(name);
    (action.handler)(ctx.clone(), input).await
}

fn clause<'a>(bank: &'a audits::Bank, name: &str) -> &'a audits::QuestionRow {
    bank.questions
        .iter()
        .find(|question| question.clause == name)
        .unwrap_or_else(|| panic!("clause {name}"))
}

/// The ISO 9001 headings are sown once. A title the workspace changes stays
/// changed, and a clause, of another standard too, can be added once.
#[tokio::test]
async fn the_bank_is_sown_once_and_the_workspace_may_change_it() -> Result<()> {
    let world = ready().await?;
    let sown = seed(&world.handle).await?;
    assert_eq!(sown, Some(BANK.len()));
    let bank = audits::questions(&world.owner).await?;
    assert_eq!(bank.questions.len(), BANK.len());
    assert_eq!(
        clause(&bank, "4.1").title,
        "Understanding the organization and its context"
    );
    assert_eq!(
        clause(&bank, "8.7").title,
        "Control of nonconforming outputs"
    );
    assert_eq!(clause(&bank, "9.2").title, "Internal audit");
    assert_eq!(clause(&bank, "9.3").title, "Management review");
    assert_eq!(
        clause(&bank, "10.2").title,
        "Nonconformity and corrective action"
    );
    // A picker's search: any case, a clause or a title, and nothing for what
    // no question holds.
    let typed = audits::questions_matching(&world.owner, Some("INTERNAL AUD")).await?;
    assert_eq!(
        typed
            .questions
            .iter()
            .map(|question| question.clause.as_str())
            .collect::<Vec<_>>(),
        vec!["9.2"]
    );
    let none = audits::questions_matching(&world.owner, Some("no row holds this")).await?;
    assert!(none.questions.is_empty());

    let changed = audits::change_question(
        &world.owner,
        QuestionChange {
            id: clause(&bank, "4.1").id.clone(),
            title: "Our context, as we read it".into(),
        },
    )
    .await?;
    assert_eq!(changed.clause, "4.1");
    assert_eq!(changed.title, "Our context, as we read it");
    assert_eq!(audits::sow_bank(&world.handle).await?, 0);
    let kept = audits::questions(&world.owner).await?;
    assert_eq!(clause(&kept, "4.1").title, "Our context, as we read it");

    let added = audits::add_question(
        &world.owner,
        NewQuestion {
            clause: "OWN-1".into(),
            title: "House rule".into(),
        },
    )
    .await?;
    assert_eq!(added.clause, "OWN-1");
    assert_eq!(
        code(
            audits::add_question(
                &world.owner,
                NewQuestion {
                    clause: "OWN-1".into(),
                    title: "Again".into(),
                },
            )
            .await
            .unwrap_err()
        ),
        "qms.clause_kept"
    );
    assert_eq!(
        code(
            audits::add_question(
                &world.owner,
                NewQuestion {
                    clause: "not a clause".into(),
                    title: "No".into(),
                },
            )
            .await
            .unwrap_err()
        ),
        "qms.bad_clause"
    );
    assert_eq!(
        audits::questions(&world.owner).await?.questions.len(),
        BANK.len() + 1
    );
    assert_eq!(seed(&world.handle).await?, None);
    Ok(())
}

/// Two findings on one audit. One of them opens a CAPA, and the second open
/// is that same CAPA. The finding still walks open, resolved, verified, closed.
#[tokio::test]
async fn an_audit_from_the_bank_records_two_findings_and_one_opens_a_capa_once() -> Result<()> {
    let world = ready().await?;
    seed(&world.handle).await?;
    let bank = audits::questions(&world.owner).await?;
    let context = clause(&bank, "4.1").id.clone();
    let audits_clause = clause(&bank, "9.2").id.clone();

    let planned = audits::plan(
        &world.owner,
        NewAudit {
            title: "Yearly internal audit".into(),
            planned_on: "2026-10-15".into(),
        },
    )
    .await?;
    assert_eq!(planned.row.number, "AUD-2026-0001");
    assert_eq!(planned.row.state, "planned");
    assert!(planned.can_start);
    assert_eq!(
        code(
            audits::close(
                &world.owner,
                At {
                    id: planned.row.id.clone(),
                    version: planned.row.version,
                },
            )
            .await
            .unwrap_err()
        ),
        "qms.cannot_move"
    );
    assert_eq!(
        code(
            audits::add_finding(
                &world.owner,
                NewFinding {
                    id: planned.row.id.clone(),
                    version: planned.row.version,
                    title: "Too soon".into(),
                    question: None,
                },
            )
            .await
            .unwrap_err()
        ),
        "qms.cannot_move"
    );

    let started = audits::start(
        &world.owner,
        At {
            id: planned.row.id.clone(),
            version: planned.row.version,
        },
    )
    .await?;
    assert_eq!(started.row.state, "in_progress");
    assert!(!started.can_start);

    let once = audits::answer(
        &world.owner,
        NewAnswer {
            id: started.row.id.clone(),
            version: started.row.version,
            question: context.clone(),
            result: "conforming".into(),
            note: None,
        },
    )
    .await?;
    let twice = audits::answer(
        &world.owner,
        NewAnswer {
            id: started.row.id.clone(),
            version: once.row.version,
            question: audits_clause.clone(),
            result: "nonconforming".into(),
            note: Some("The programme was late".into()),
        },
    )
    .await?;
    let revised = audits::answer(
        &world.owner,
        NewAnswer {
            id: started.row.id.clone(),
            version: twice.row.version,
            question: audits_clause,
            result: "nonconforming".into(),
            note: Some("Still late".into()),
        },
    )
    .await?;
    assert_eq!(revised.answers.len(), 2);
    let programme = revised
        .answers
        .iter()
        .find(|answer| answer.clause == "9.2")
        .expect("9.2");
    assert_eq!(programme.result, "nonconforming");
    assert_eq!(programme.note.as_deref(), Some("Still late"));

    let first = audits::add_finding(
        &world.owner,
        NewFinding {
            id: started.row.id.clone(),
            version: revised.row.version,
            title: "No record of the context review".into(),
            question: Some(context),
        },
    )
    .await?;
    assert_eq!(first.row.state, "open");
    assert!(first.can_resolve);
    assert_eq!(first.row.clause.as_deref(), Some("4.1"));
    let after_first = audits::get(&world.owner, &started.row.id).await?;
    let second = audits::add_finding(
        &world.owner,
        NewFinding {
            id: started.row.id.clone(),
            version: after_first.row.version,
            title: "The audit programme has a gap".into(),
            question: None,
        },
    )
    .await?;
    assert_eq!(second.row.state, "open");
    assert_eq!(
        audits::get(&world.owner, &started.row.id)
            .await?
            .findings
            .len(),
        2
    );

    let opened = ask(
        &world.owner,
        "qms.open",
        json!({ "kind": "audit_finding", "id": first.row.id }),
    )
    .await?;
    assert_eq!(opened["already"], false);
    assert_eq!(opened["number"], "CAPA-2026-0001");
    assert_eq!(opened["capa"]["title"], "No record of the context review");
    assert_eq!(opened["capa"]["sourceKind"], "audit_finding");
    let again = ask(
        &world.owner,
        "qms.open",
        json!({ "kind": "audit_finding", "id": first.row.id }),
    )
    .await?;
    assert_eq!(again["already"], true);
    assert_eq!(again["id"], opened["id"]);
    assert_eq!(again["number"], "CAPA-2026-0001");
    assert_eq!(again["said"]["code"], "qms.already_open");
    let absent = capa::for_source(&world.owner, "audit_finding", &second.row.id).await?;
    assert!(absent.absent);
    assert!(!absent.present);

    assert_eq!(
        code(
            audits::close_finding(
                &world.owner,
                At {
                    id: second.row.id.clone(),
                    version: second.row.version,
                },
            )
            .await
            .unwrap_err()
        ),
        "qms.cannot_move"
    );
    let resolved = audits::resolve(
        &world.owner,
        At {
            id: second.row.id.clone(),
            version: second.row.version,
        },
    )
    .await?;
    assert_eq!(resolved.row.state, "resolved");
    assert!(resolved.can_verify);
    assert!(resolved.row.resolved_at.is_some());
    assert_eq!(
        code(
            audits::close_finding(
                &world.owner,
                At {
                    id: resolved.row.id.clone(),
                    version: resolved.row.version,
                },
            )
            .await
            .unwrap_err()
        ),
        "qms.cannot_move"
    );
    let verified = audits::verify(
        &world.owner,
        At {
            id: resolved.row.id.clone(),
            version: resolved.row.version,
        },
    )
    .await?;
    assert_eq!(verified.row.state, "verified");
    assert!(verified.can_close);
    let closed_finding = audits::close_finding(
        &world.owner,
        At {
            id: verified.row.id.clone(),
            version: verified.row.version,
        },
    )
    .await?;
    assert_eq!(closed_finding.row.state, "closed");
    assert!(closed_finding.row.closed_at.is_some());
    assert_eq!(
        code(
            audits::resolve(
                &world.owner,
                At {
                    id: closed_finding.row.id.clone(),
                    version: closed_finding.row.version,
                },
            )
            .await
            .unwrap_err()
        ),
        "qms.finding_closed"
    );

    let current = audits::get(&world.owner, &started.row.id).await?;
    let closed = audits::close(
        &world.owner,
        At {
            id: current.row.id.clone(),
            version: current.row.version,
        },
    )
    .await?;
    assert_eq!(closed.row.state, "closed");
    assert!(!closed.open);
    assert_eq!(
        code(
            audits::add_finding(
                &world.owner,
                NewFinding {
                    id: closed.row.id.clone(),
                    version: closed.row.version,
                    title: "After the close".into(),
                    question: None,
                },
            )
            .await
            .unwrap_err()
        ),
        "qms.audit_closed"
    );
    Ok(())
}
