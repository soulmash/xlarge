//! What a rule may name, read, change and send (spec 178, spec 189): only the
//! tables a module opens to rules, only the records of its author's companies,
//! and a field only through the action that owns it.

use serde_json::{Value, json};
use xlarge_platform::activities;
use xlarge_platform::automation;
use xlarge_platform::clock::Clock;
use xlarge_platform::context::Ctx;
use xlarge_platform::db::{Db, TenantId};
use xlarge_platform::entitlement;
use xlarge_platform::error::Result;
use xlarge_platform::files::Store;
use xlarge_platform::identity::{self, NewUser, Role};
use xlarge_platform::manifest::AutomationDecl;
use xlarge_platform::registry::{ActionDef, ActionKind, ActionResult, Registry};
use xlarge_platform::tenant::{self, NewTenant};

/// The order's own action: the one way its note changes.
fn set_note(ctx: Ctx, input: Value) -> ActionResult {
    Box::pin(async move {
        ctx.handle()
            .conn()
            .query(
                "UPDATE type::record('sales_order', $id) SET
                     note = $note, by = $by, version = version + 1
                 WHERE version = $version",
            )
            .bind(("id", input["id"].as_str().unwrap_or_default().to_string()))
            .bind((
                "note",
                input["note"].as_str().unwrap_or_default().to_string(),
            ))
            .bind(("by", ctx.actor().to_string()))
            .bind(("version", input["version"].as_i64()))
            .await?
            .check()?;
        Ok(json!({ "id": input["id"] }))
    })
}

fn registry() -> Result<Registry> {
    let mut registry = Registry::new();
    registry.add(activities::definitions())?;
    registry.add(automation::definitions())?;
    registry.about(activities::SUBJECTS)?;
    registry.add([ActionDef {
        name: "sales.set_note",
        permission: "sales.write",
        kind: ActionKind::Write,
        confirm: false,
        script_safe: false,
        summary: "Write an order's note",
        personal: &[],
        handler: set_note,
    }])?;
    registry.open_to_rules("platform", &xlarge_platform::manifest()?.automation)?;
    let open = |table: &str, company: &str| AutomationDecl {
        table: table.into(),
        company: Some(company.into()),
        ..AutomationDecl::default()
    };
    registry.open_to_rules("crm", &[open("crm_lead", "company_ref")])?;
    registry.open_to_rules("invoice", &[open("invoice_payment", "invoice.company")])?;
    registry.open_to_rules(
        "sales",
        &[AutomationDecl {
            writes: [("note".to_string(), "sales.set_note".to_string())].into(),
            ..open("sales_order", "company")
        }],
    )?;
    Ok(registry)
}

/// Two companies, and a manager who is in the first one only.
async fn workspace() -> Result<(Db, Ctx, Ctx)> {
    let db = Db::in_memory()
        .await?
        .with_clock(Clock::fixed("2026-10-14T05:00:00Z").expect("a clock"));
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
    for module in ["sales", "invoice", "crm"] {
        entitlement::grant(&db, "acme", module, None, None).await?;
    }
    let system = Ctx::system(&db, &Store::in_memory(), "acme").await?;
    run(
        &system,
        "CREATE type::record('company', 'subsidiary') SET
             name = 'Subsidiary', tax_number = '1234567890',
             tax_office = 'Kadikoy', address = 'Istanbul'",
    )
    .await?;
    let maya = person(&system, "maya@example.com", Role::Manager).await?;
    identity::add_company_member(system.handle(), "the", &maya).await?;
    let grant = identity::sign_in(
        system.handle(),
        "maya@example.com",
        "a long enough password",
    )
    .await?;
    let manager = Ctx::open(&db, &Store::in_memory(), "acme", &grant.token).await?;
    Ok((db, system, manager))
}

async fn person(ctx: &Ctx, email: &str, role: Role) -> Result<String> {
    let user = identity::create_user(
        ctx.handle(),
        NewUser {
            email: email.into(),
            name: email.into(),
            role,
            password: Some("a long enough password".into()),
        },
    )
    .await?;
    Ok(user.id)
}

async fn run(ctx: &Ctx, query: &str) -> Result<()> {
    ctx.handle().conn().query(query).await?.check()?;
    Ok(())
}

async fn rows(ctx: &Ctx, query: &str) -> Result<Vec<Value>> {
    let mut response = ctx.handle().conn().query(query).await?;
    Ok(response.take(0)?)
}

/// A rule of `model` that runs on the day a record names.
fn dated(model: &str, action: Value) -> Value {
    json!({ "name": "On the day", "model": model, "when": "date", "field": "due_on",
            "actions": [action] })
}

fn mail() -> Value {
    json!({ "kind": "mail", "address": "ada@example.com", "subject": "{title}", "body": "{title}" })
}

async fn mailed(ctx: &Ctx) -> Result<Vec<String>> {
    Ok(
        rows(ctx, "SELECT subject FROM mail WHERE kind = 'automation'")
            .await?
            .into_iter()
            .filter_map(|row| row["subject"].as_str().map(str::to_string))
            .collect(),
    )
}

/// CRM keeps the legal company in `company_ref`; its `company` is text.
#[tokio::test]
async fn a_rule_sends_out_no_lead_of_another_company() -> Result<()> {
    let (_db, system, manager) = workspace().await?;
    run(
        &system,
        "DEFINE TABLE IF NOT EXISTS crm_lead SCHEMALESS;
         CREATE crm_lead:home SET title = 'Home', due_on = '2026-10-14', version = 1,
             company_ref = company:the;
         CREATE crm_lead:other SET title = 'Other', due_on = '2026-10-14', version = 1,
             company_ref = company:subsidiary;",
    )
    .await?;
    let registry = registry()?;
    registry
        .call(&manager, "automation.put", dated("crm_lead", mail()))
        .await?;
    registry.call(&system, "automation.due", json!({})).await?;
    assert_eq!(mailed(&system).await?, ["Home"]);
    Ok(())
}

/// A payment keeps no company of its own. Its invoice does.
#[tokio::test]
async fn a_rule_sends_out_no_payment_of_another_companys_invoice() -> Result<()> {
    let (_db, system, manager) = workspace().await?;
    run(
        &system,
        "DEFINE TABLE IF NOT EXISTS invoice SCHEMALESS;
         DEFINE TABLE IF NOT EXISTS invoice_payment SCHEMALESS;
         CREATE invoice:home SET company = company:the;
         CREATE invoice:other SET company = company:subsidiary;
         CREATE invoice_payment:home SET title = 'Home', due_on = '2026-10-14',
             version = 1, invoice = invoice:home;
         CREATE invoice_payment:other SET title = 'Other', due_on = '2026-10-14',
             version = 1, invoice = invoice:other;
         CREATE invoice_payment:orphan SET title = 'Orphan', due_on = '2026-10-14',
             version = 1, invoice = invoice:gone;",
    )
    .await?;
    let registry = registry()?;
    registry
        .call(&manager, "automation.put", dated("invoice_payment", mail()))
        .await?;
    registry.call(&system, "automation.due", json!({})).await?;
    assert_eq!(mailed(&system).await?, ["Home"]);
    Ok(())
}

/// An activity is of its record's company; a to-do about nothing is of its
/// person's.
#[tokio::test]
async fn a_rule_sends_out_no_activity_of_another_company() -> Result<()> {
    let (_db, system, manager) = workspace().await?;
    let sam = person(&system, "sam@example.com", Role::Operator).await?;
    identity::add_company_member(system.handle(), "subsidiary", &sam).await?;
    let maya = manager.principal().user.clone();
    run(
        &system,
        "DEFINE TABLE IF NOT EXISTS crm_lead SCHEMALESS;
         DEFINE TABLE IF NOT EXISTS ohs_health_card SCHEMALESS;
         CREATE crm_lead:home SET company_ref = company:the;
         CREATE crm_lead:other SET company_ref = company:subsidiary;
         CREATE ohs_health_card:one SET company = company:the;",
    )
    .await?;
    let registry = registry()?;
    registry
        .call(
            &manager,
            "automation.put",
            json!({ "name": "New", "model": "activity", "when": "created",
                    "actions": [{ "kind": "mail", "address": "ada@example.com",
                                  "subject": "{summary}", "body": "{summary}" }] }),
        )
        .await?;
    for (summary, table, id, who) in [
        ("home lead", Some("crm_lead"), Some("home"), &maya),
        ("other lead", Some("crm_lead"), Some("other"), &maya),
        ("health", Some("ohs_health_card"), Some("one"), &maya),
        ("hers", None, None, &maya),
        ("theirs", None, None, &sam),
    ] {
        registry
            .call(
                &system,
                "activities.schedule",
                json!({ "type": "todo", "summary": summary, "dueOn": "2026-10-20",
                        "assignee": who, "recordTable": table, "recordId": id }),
            )
            .await?;
    }
    let mut sent = mailed(&system).await?;
    sent.sort();
    assert_eq!(sent, ["hers", "home lead"]);
    Ok(())
}

/// A manager's rule names nothing a module did not open: no conversation, no
/// health record, no proposal and no setting that is the owner's.
#[tokio::test]
async fn a_rule_names_only_what_a_module_opened() -> Result<()> {
    let (_db, system, manager) = workspace().await?;
    let registry = registry()?;
    for model in [
        "agent_message",
        "ohs_health_card",
        "agent_proposal",
        "agent_provider",
        "connector",
        "mail_server",
        "sso_provider",
        "approval_request",
        "app_user",
        "session",
        "payroll_run",
        "no_such_table",
    ] {
        let refused = registry
            .call(&manager, "automation.put", dated(model, mail()))
            .await
            .expect_err(model);
        assert_eq!(refused.code, "automation.bad_name", "{model}");
        assert_eq!(refused.field.as_deref(), Some("model"), "{model}");
    }
    // A rule saved before this held does not run either.
    run(
        &system,
        "DEFINE TABLE IF NOT EXISTS agent_message SCHEMALESS;
         CREATE agent_message:one SET title = 'Private', due_on = '2026-10-14', version = 1;",
    )
    .await?;
    let saved = registry
        .call(&manager, "automation.put", dated("activity", mail()))
        .await?;
    system
        .handle()
        .conn()
        .query(
            "UPDATE type::record('automation_rule', $id) SET
                 model = 'agent_message', version += 1",
        )
        .bind(("id", saved["id"].as_str().expect("an id").to_string()))
        .await?
        .check()?;
    registry.call(&system, "automation.due", json!({})).await?;
    assert!(mailed(&system).await?.is_empty());
    Ok(())
}

async fn orders(ctx: &Ctx) -> Result<()> {
    run(
        ctx,
        "DEFINE TABLE IF NOT EXISTS sales_order SCHEMALESS;
         CREATE sales_order:home SET title = 'Home', due_on = '2026-10-14', note = '',
             state = 'draft', version = 1, company = company:the;
         CREATE sales_order:other SET title = 'Other', due_on = '2026-10-14', note = '',
             state = 'draft', version = 1, company = company:subsidiary;",
    )
    .await
}

fn writes(field: &str, value: &str) -> Value {
    json!({ "kind": "write", "field": field, "value": value })
}

/// A field no action owns is not written, whether the rule is new or was
/// saved before; one that has an action is written by it, as the author.
#[tokio::test]
async fn a_rule_changes_a_field_only_through_the_action_that_owns_it() -> Result<()> {
    let (_db, system, manager) = workspace().await?;
    orders(&system).await?;
    let registry = registry()?;
    let refused = registry
        .call(
            &manager,
            "automation.put",
            dated("sales_order", writes("state", "confirmed")),
        )
        .await
        .expect_err("no action owns the state");
    assert_eq!(refused.code, "automation.needs_field");
    registry
        .call(
            &manager,
            "automation.put",
            dated("sales_order", writes("note", "seen")),
        )
        .await?;
    registry.call(&system, "automation.due", json!({})).await?;
    let found = rows(
        &system,
        "SELECT title, note, by, state FROM sales_order ORDER BY title",
    )
    .await?;
    assert_eq!(found[0]["note"], "seen", "{found:?}");
    assert_eq!(found[0]["by"], manager.actor(), "{found:?}");
    assert_eq!(found[1]["note"], "", "{found:?}");

    run(
        &system,
        "UPDATE automation_action SET field = 'state', written = 'confirmed'",
    )
    .await?;
    run(&system, "DELETE automation_run").await?;
    registry.call(&system, "automation.due", json!({})).await?;
    let found = rows(&system, "SELECT VALUE state FROM sales_order").await?;
    assert_eq!(found, [json!("draft"), json!("draft")]);
    let ran = rows(&system, "SELECT outcome, detail FROM automation_run").await?;
    assert_eq!(ran.len(), 1, "{ran:?}");
    assert_eq!(ran[0]["outcome"], "refused", "{ran:?}");
    Ok(())
}

/// Where the owner put the action behind a second person's yes, a rule's
/// write waits for it as a person's would.
#[tokio::test]
async fn a_rules_write_waits_for_the_actions_own_approval() -> Result<()> {
    let (_db, system, manager) = workspace().await?;
    orders(&system).await?;
    let olive = person(&system, "olive@example.com", Role::Owner).await?;
    identity::add_company_member(system.handle(), "the", &olive).await?;
    run(
        &system,
        "CREATE approval_policy SET subject = 'action:sales.set_note', steps = ['owner']",
    )
    .await?;
    let registry = registry()?;
    registry
        .call(
            &manager,
            "automation.put",
            dated("sales_order", writes("note", "seen")),
        )
        .await?;
    registry.call(&system, "automation.due", json!({})).await?;
    let notes = rows(&system, "SELECT VALUE note FROM sales_order").await?;
    assert_eq!(notes, [json!(""), json!("")], "nobody said yes yet");
    let asked = rows(&system, "SELECT action, state FROM approval_request").await?;
    let ran = rows(&system, "SELECT outcome, detail FROM automation_run").await?;
    assert_eq!(asked.len(), 1, "{asked:?} {ran:?}");
    assert_eq!(asked[0]["action"], "sales.set_note");
    Ok(())
}

/// A rule reads what its author may read now: a module they were narrowed away
/// from since is closed to their rule too.
#[tokio::test]
async fn a_rule_reads_no_module_its_author_may_not_open() -> Result<()> {
    let (_db, system, manager) = workspace().await?;
    orders(&system).await?;
    let registry = registry()?;
    registry
        .call(&manager, "automation.put", dated("sales_order", mail()))
        .await?;
    run(
        &system,
        "UPDATE app_user SET role = 'operator', modules = ['invoice']",
    )
    .await?;
    registry.call(&system, "automation.due", json!({})).await?;
    assert!(mailed(&system).await?.is_empty());
    let ran = rows(&system, "SELECT VALUE outcome FROM automation_run").await?;
    assert_eq!(ran, [json!("refused")]);
    Ok(())
}

/// A declaration that does not say whose its records are, or that hands a rule
/// an action somebody has to be there for, stops the boot.
#[tokio::test]
async fn a_declaration_that_does_not_hold_stops_the_boot() -> Result<()> {
    let mut registry = registry()?;
    registry.add([ActionDef {
        name: "sales.confirm_it",
        permission: "sales.write",
        kind: ActionKind::Write,
        confirm: true,
        script_safe: false,
        summary: "Asks first",
        personal: &[],
        handler: set_note,
    }])?;
    let company = || AutomationDecl {
        table: "quote".into(),
        company: Some("company".into()),
        ..AutomationDecl::default()
    };
    let writing = |action: &str| AutomationDecl {
        writes: [("note".to_string(), action.to_string())].into(),
        ..company()
    };
    for (why, decl) in [
        (
            "no way to tell",
            AutomationDecl {
                company: None,
                ..company()
            },
        ),
        (
            "two ways",
            AutomationDecl {
                shared: Some("everybody's".into()),
                ..company()
            },
        ),
        (
            "not a path",
            AutomationDecl {
                company: Some("company) OR (true".into()),
                ..company()
            },
        ),
        (
            "opened twice",
            AutomationDecl {
                table: "sales_order".into(),
                ..company()
            },
        ),
        ("no such action", writing("sales.nothing")),
        ("another module's", writing("activities.reschedule")),
        ("a read", writing("activities.mine")),
        ("asks a person", writing("sales.confirm_it")),
    ] {
        let refused = registry.open_to_rules("sales", &[decl]).expect_err(why);
        assert_eq!(refused.code, "registry.bad_rule_table", "{why}");
    }
    Ok(())
}

/// Someone in `companies`, signed in.
async fn signed(db: &Db, system: &Ctx, email: &str, role: Role, companies: &[&str]) -> Result<Ctx> {
    let user = person(system, email, role).await?;
    for company in companies {
        identity::add_company_member(system.handle(), company, &user).await?;
    }
    let grant = identity::sign_in(system.handle(), email, "a long enough password").await?;
    Ctx::open(db, &Store::in_memory(), "acme", &grant.token).await
}

fn named(name: &str) -> Value {
    json!({ "name": name, "model": "activity", "when": "created",
            "actions": [{ "kind": "mail", "address": "ada@example.com",
                          "subject": "{summary}", "body": "{summary}" }] })
}

/// Five authors: Maya (a manager of the first company), a colleague of hers,
/// a manager of the subsidiary, a manager of both, and an owner of both. The
/// rule ids by name, and the people.
struct Authors {
    ids: std::collections::BTreeMap<String, String>,
    both: Ctx,
    owner: Ctx,
}

async fn authors(db: &Db, system: &Ctx, manager: &Ctx) -> Result<Authors> {
    let registry = registry()?;
    let colleague = signed(db, system, "ned@example.com", Role::Manager, &["the"]).await?;
    let subsidiary = signed(
        db,
        system,
        "sid@example.com",
        Role::Manager,
        &["subsidiary"],
    )
    .await?;
    let both = signed(
        db,
        system,
        "tia@example.com",
        Role::Manager,
        &["the", "subsidiary"],
    )
    .await?;
    let owner = signed(
        db,
        system,
        "olive@example.com",
        Role::Owner,
        &["the", "subsidiary"],
    )
    .await?;
    let mut ids = std::collections::BTreeMap::new();
    for (who, name) in [
        (manager, "Mine"),
        (&colleague, "Colleague"),
        (&subsidiary, "Subsidiary"),
        (&both, "Both companies"),
        (&owner, "Owner"),
    ] {
        let saved = registry.call(who, "automation.put", named(name)).await?;
        ids.insert(
            name.to_string(),
            saved["id"].as_str().expect("an id").to_string(),
        );
    }
    Ok(Authors { ids, both, owner })
}

async fn listed(ctx: &Ctx) -> Result<Vec<String>> {
    let page = registry()?
        .call(ctx, "automation.rules", json!({ "limit": 50 }))
        .await?;
    Ok(page["rows"]
        .as_array()
        .expect("rows")
        .iter()
        .filter_map(|row| row["name"].as_str().map(str::to_string))
        .collect())
}

async fn rule_state(ctx: &Ctx, id: &str) -> Result<Vec<Value>> {
    let mut response = ctx
        .handle()
        .conn()
        .query("SELECT enabled, version FROM type::record('automation_rule', $id)")
        .bind(("id", id.to_string()))
        .await?;
    Ok(response.take(0)?)
}

/// A manager of one company lists the rules of the people whose companies are
/// all hers; a rule of an owner is listed to an owner.
#[tokio::test]
async fn a_manager_lists_only_the_rules_of_her_companies() -> Result<()> {
    let (db, system, manager) = workspace().await?;
    let authors = authors(&db, &system, &manager).await?;
    assert_eq!(listed(&manager).await?, ["Colleague", "Mine"]);
    assert_eq!(
        listed(&authors.both).await?,
        ["Both companies", "Colleague", "Mine", "Subsidiary"]
    );
    assert_eq!(
        listed(&authors.owner).await?,
        ["Both companies", "Colleague", "Mine", "Owner", "Subsidiary"]
    );
    Ok(())
}

/// She turns off no rule of another company's, of both companies, or of the
/// owner; her colleague's she does.
#[tokio::test]
async fn a_manager_turns_off_no_rule_outside_her_companies() -> Result<()> {
    let (db, system, manager) = workspace().await?;
    let authors = authors(&db, &system, &manager).await?;
    let registry = registry()?;
    for name in ["Subsidiary", "Both companies", "Owner"] {
        let id = &authors.ids[name];
        let refused = registry
            .call(
                &manager,
                "automation.set",
                json!({ "id": id, "version": 1, "enabled": false }),
            )
            .await
            .expect_err(name);
        assert_eq!(refused.code, "automation.no_such_rule", "{name}");
        assert_eq!(
            rule_state(&system, id).await?,
            [json!({ "enabled": true, "version": 1 })],
            "{name}"
        );
    }
    let id = &authors.ids["Colleague"];
    registry
        .call(
            &manager,
            "automation.set",
            json!({ "id": id, "version": 1, "enabled": false }),
        )
        .await?;
    assert_eq!(
        rule_state(&system, id).await?,
        [json!({ "enabled": false, "version": 2 })]
    );
    Ok(())
}

/// She removes no rule outside her companies; her colleague's she does.
#[tokio::test]
async fn a_manager_removes_no_rule_outside_her_companies() -> Result<()> {
    let (db, system, manager) = workspace().await?;
    let authors = authors(&db, &system, &manager).await?;
    let registry = registry()?;
    for name in ["Subsidiary", "Both companies", "Owner"] {
        let id = &authors.ids[name];
        let refused = registry
            .call(
                &manager,
                "automation.remove",
                json!({ "id": id, "version": 1 }),
            )
            .await
            .expect_err(name);
        assert_eq!(refused.code, "automation.no_such_rule", "{name}");
        assert_eq!(rule_state(&system, id).await?.len(), 1, "{name}");
        let actions = rows(
            &system,
            &format!("SELECT id FROM automation_action WHERE rule = automation_rule:`{id}`"),
        )
        .await?;
        assert_eq!(actions.len(), 1, "{name}");
    }
    let id = &authors.ids["Colleague"];
    registry
        .call(
            &manager,
            "automation.remove",
            json!({ "id": id, "version": 1 }),
        )
        .await?;
    assert!(rule_state(&system, id).await?.is_empty());
    Ok(())
}

/// An owner's rule the owner turned off stays off when a manager asks for it:
/// on again, it would run as the owner.
#[tokio::test]
async fn a_manager_turns_on_no_rule_of_the_owner() -> Result<()> {
    let (db, system, manager) = workspace().await?;
    let owner = signed(
        &db,
        &system,
        "olive@example.com",
        Role::Owner,
        &["the", "subsidiary"],
    )
    .await?;
    run(
        &system,
        "DEFINE TABLE IF NOT EXISTS crm_lead SCHEMALESS;
         CREATE crm_lead:other SET title = 'Other', due_on = '2026-10-14', version = 1,
             company_ref = company:subsidiary;",
    )
    .await?;
    let registry = registry()?;
    let saved = registry
        .call(&owner, "automation.put", dated("crm_lead", mail()))
        .await?;
    let id = saved["id"].as_str().expect("an id");
    registry
        .call(
            &owner,
            "automation.set",
            json!({ "id": id, "version": 1, "enabled": false }),
        )
        .await?;
    let refused = registry
        .call(
            &manager,
            "automation.set",
            json!({ "id": id, "version": 2, "enabled": true }),
        )
        .await
        .expect_err("not hers to turn on");
    assert_eq!(refused.code, "automation.no_such_rule");
    registry.call(&system, "automation.due", json!({})).await?;
    assert!(mailed(&system).await?.is_empty());
    registry
        .call(
            &owner,
            "automation.set",
            json!({ "id": id, "version": 2, "enabled": true }),
        )
        .await?;
    registry.call(&system, "automation.due", json!({})).await?;
    assert_eq!(mailed(&system).await?, ["Other"]);
    Ok(())
}
