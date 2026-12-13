//! Nine extension points, each asked to take effect.
//!
//! The contract says a module may add to another module without editing it, and
//! names nine ways. Six of them were typed on the manifest and dispatched by
//! nothing for a phase and a half, which nobody noticed because nothing asked.
//! This file asks. One test per point, each doing the thing rather than
//! checking that it is declared: a declaration is what went stale last time.
//!
//! It is also the other half of the promise. Nothing depends on this crate, so
//! none of what it declares is in the server — `absent without the fixture` is
//! the reason it lives under `docs/` and not under `src/modules/`.

use xlarge_platform::context::Ctx;
use xlarge_platform::db::{Db, Handle, TenantId};
use xlarge_platform::error::{AppError, Result};
use xlarge_platform::event::{self, SubscriberDef};
use xlarge_platform::files::Store;
use xlarge_platform::identity::{self, NewUser, Role};
use xlarge_platform::page::Page;
use xlarge_platform::registry::{Registry, When};
use xlarge_platform::tenant::{self, NewTenant};
use xlarge_platform::{entitlement, schema};

use xlarge_module_hello as hello;

/// A workspace with partners and hello in it, both granted, and somebody signed
/// in who may use them. The two modules together, because six of the nine
/// points are about one module reaching the other.
async fn ready() -> Result<(Db, Handle, Ctx)> {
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

    // Every module's own schema first, then what each adds to the others'. The
    // order is the whole reason there are two passes.
    xlarge_module_partners::actions::migrate(&handle).await?;
    hello::migrate(&handle).await?;
    hello::extend(&handle).await?;
    hello::seed(&handle).await?;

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
    for module in ["partners", "hello"] {
        entitlement::grant(&db, "acme", module, None, None).await?;
    }
    let grant = identity::sign_in(&handle, "owner@example.com", "a long enough password").await?;
    let ctx = Ctx::open(&db, &Store::in_memory(), "acme", &grant.token).await?;
    Ok((db, handle, ctx))
}

/// Both modules' actions, then this module's hooks — hooks last, because a hook
/// names the action it runs around and the registry refuses one that names
/// nothing.
fn registry() -> Result<Registry> {
    let mut registry = Registry::new();
    registry.add(xlarge_platform::actions::definitions())?;
    registry.add(xlarge_module_partners::actions::definitions())?;
    registry.add(hello::actions::definitions())?;
    // The approval primitive, because one of this module's hooks reaches into
    // a decision. A hook on an action the registry does not have is refused at
    // boot, which is the point of adding it here rather than hoping.
    registry.add(xlarge_platform::approval::definitions(&[]))?;
    registry.add_hooks(hello::hooks::definitions())?;
    Ok(registry)
}

fn new_partner(name: &str) -> serde_json::Value {
    serde_json::json!({ "name": name, "kind": "customer" })
}

/// A partner with a code of the caller's own, which the hook reads.
fn coded_partner(code: &str) -> serde_json::Value {
    serde_json::json!({ "name": "Acme Kimya", "kind": "customer", "code": code })
}

// 1. schema — a field on another module's table.
#[tokio::test]
async fn the_field_this_module_adds_to_another_module_s_table_is_there() -> Result<()> {
    let (_db, handle, _ctx) = ready().await?;

    let mut info = handle
        .conn()
        .query("INFO FOR TABLE partner")
        .await
        .map_err(AppError::from)?;
    let table: Vec<serde_json::Value> = info.take(0).map_err(AppError::from)?;
    assert!(
        table[0]["fields"].get("hello_greeted_at").is_some(),
        "extends.surql never reached the partners table"
    );

    // And the owner reapplying its own schema does not take it away, which is
    // the thing the second pass exists to make true.
    schema::apply(
        &handle,
        "partners__again",
        1,
        xlarge_module_partners::SCHEMA,
    )
    .await?;
    let mut info = handle
        .conn()
        .query("INFO FOR TABLE partner")
        .await
        .map_err(AppError::from)?;
    let table: Vec<serde_json::Value> = info.take(0).map_err(AppError::from)?;
    assert!(
        table[0]["fields"].get("hello_greeted_at").is_some(),
        "the owner's DEFINE TABLE OVERWRITE dropped a neighbour's field"
    );
    Ok(())
}

// 2. actions — what this module publishes, called through the registry.
#[tokio::test]
async fn the_actions_this_module_publishes_can_be_called() -> Result<()> {
    let (_db, _handle, ctx) = ready().await?;
    let registry = registry()?;

    let made = registry
        .call(
            &ctx,
            "hello.create",
            serde_json::json!({ "words": "Good day" }),
        )
        .await?;
    assert_eq!(made["words"], "Good day");

    let listed = registry
        .call(&ctx, "hello.list", serde_json::json!({}))
        .await?;
    assert_eq!(
        listed["rows"].as_array().map(Vec::len),
        Some(2),
        "the seed and the one just made"
    );

    // Every action the manifest declares is one the registry has, and the other
    // way round. The manifest is a promise to a reader; this is what keeps it.
    let published: Vec<&str> = registry
        .iter()
        .filter(|def| def.name.starts_with("hello."))
        .map(|def| def.name)
        .collect();
    let declared = hello::manifest()?.extends.actions;
    assert_eq!(published.len(), declared.len());
    for name in &declared {
        assert!(
            published.contains(&name.as_str()),
            "{name} is not published"
        );
    }
    Ok(())
}

// 3. hooks — refusing another module's write.
#[tokio::test]
async fn the_hook_this_module_declares_refuses_another_module_s_write() -> Result<()> {
    let (_db, handle, ctx) = ready().await?;
    let registry = registry()?;

    let err = registry
        .call(&ctx, "partners.create", coded_partner("ACME 01"))
        .await
        .expect_err("the hook must refuse a code with a space");
    assert_eq!(err.code, "hello.no_space_in_code");
    assert_eq!(
        err.params.get("hook").map(String::as_str),
        Some("hello.no_spaces_in_partner_codes"),
        "a refusal must say which module said no"
    );

    // Refused before anything happened, not rolled back afterwards.
    let rows: Vec<serde_json::Value> = handle
        .conn()
        .query("SELECT name FROM partner")
        .await
        .map_err(AppError::from)?
        .take(0)
        .map_err(AppError::from)?;
    assert!(
        rows.is_empty(),
        "the write happened although the hook refused"
    );

    // And a code with no space goes through, so the hook is a rule and not
    // a wall.
    registry
        .call(&ctx, "partners.create", coded_partner("ACME-01"))
        .await?;
    Ok(())
}

// 4. events — hearing about something from the outbox, afterwards.
#[tokio::test]
async fn the_subscriber_this_module_declares_hears_what_another_module_published() -> Result<()> {
    let (_db, handle, ctx) = ready().await?;
    let registry = registry()?;

    let partner = registry
        .call(&ctx, "partners.create", new_partner("Acme Kimya"))
        .await?;
    let id = partner["id"].as_str().expect("an id").to_string();

    // Partners does not publish this yet, so the fixture publishes it: what is
    // being demonstrated is that a subscriber hears an event and acts on it,
    // not which module raises it.
    event::publish(
        &handle,
        "partners.created",
        serde_json::json!({ "id": id.clone() }),
    )
    .await?;

    let subscribers: Vec<SubscriberDef> = hello::events::definitions();
    let pass = event::drain(&ctx, &handle, &subscribers, "test").await?;
    assert_eq!(pass.delivered, 1, "the subscriber did not hear it");

    let rows: Vec<serde_json::Value> = handle
        .conn()
        .query("SELECT hello_greeted_at FROM type::record('partner', $id)")
        .bind(("id", id))
        .await
        .map_err(AppError::from)?
        .take(0)
        .map_err(AppError::from)?;
    assert!(
        !rows[0]["hello_greeted_at"].is_null(),
        "the subscriber ran but changed nothing"
    );
    Ok(())
}

// 5. surfaces — a screen this module ships.
#[test]
fn the_screen_this_module_ships_is_drawable() {
    for (name, text) in hello::SURFACES {
        let def = xlarge_catalog::SurfaceDef::parse(text).expect("parses");
        assert_eq!(def.surface, name);
        def.validate().unwrap_or_else(|err| panic!("{name}: {err}"));
    }
    let declared = hello::manifest().expect("module.toml").extends.surfaces;
    assert_eq!(declared.len(), hello::SURFACES.len());
}

// 6. nav — an entry in the menu.
#[test]
fn the_nav_entry_this_module_adds_names_a_screen_it_ships() {
    let manifest = hello::manifest().expect("module.toml");
    let entry = manifest
        .extends
        .nav
        .first()
        .expect("the fixture adds one nav entry");
    assert!(
        hello::SURFACES
            .iter()
            .any(|(name, _)| *name == entry.surface),
        "the nav entry points at a screen this module does not ship"
    );
    // The group already has words from the shell, so this module needs none of
    // its own — which is the half of rule 8 that is easy to get wrong.
    assert_eq!(entry.group, "system");
    // And the entry has an icon, which the menu draws in front of it.
    assert_eq!(entry.icon.as_deref(), Some("star"));
}

// 7. seeds — starting data, once ever.
#[tokio::test]
async fn the_seed_this_module_brings_arrives_once_and_only_once() -> Result<()> {
    let (_db, handle, _ctx) = ready().await?;

    let listing = hello::actions::list(&handle, Page::default(), false).await?;
    assert_eq!(listing.rows.len(), 1, "the seed did not arrive");
    assert_eq!(listing.rows[0].words, "Hello");

    // Somebody removes it on purpose, and a second grant does not argue.
    handle
        .conn()
        .query("DELETE greeting")
        .await
        .map_err(AppError::from)?
        .check()
        .map_err(AppError::from)?;
    assert!(
        hello::seed(&handle).await?.is_none(),
        "the seed was sown a second time"
    );
    assert!(
        hello::actions::list(&handle, Page::default(), false)
            .await?
            .rows
            .is_empty(),
        "a greeting somebody deleted came back"
    );
    Ok(())
}

// 8. i18n — words for everything it can show or say.
#[test]
fn every_word_this_module_can_show_or_say_is_in_both_languages() {
    let en: toml::Value = toml::from_str(hello::EN).expect("en.toml");
    let tr: toml::Value = toml::from_str(hello::TR).expect("tr.toml");
    let en = en.as_table().expect("a table");
    let tr = tr.as_table().expect("a table");
    assert!(!en.is_empty(), "no words at all, so this checks nothing");

    for key in en.keys() {
        assert!(tr.contains_key(key), "{key} has no Turkish");
    }
    for key in tr.keys() {
        assert!(en.contains_key(key), "{key} has no English");
    }
    // The codes this module can refuse with, not only the labels a screen
    // shows. A code with no words reaches somebody on their worst day.
    for code in [
        "hello.no_space_in_code",
        "hello.nothing_to_say",
        "hello.stale",
    ] {
        assert!(en.contains_key(code), "{code} has no words");
    }
}

// 9. permissions — what a role must hold, matching what the actions ask.
#[test]
fn the_permissions_this_module_declares_are_the_ones_its_actions_ask_for() {
    let declared: std::collections::BTreeSet<String> = hello::manifest()
        .expect("module.toml")
        .extends
        .permissions
        .into_iter()
        .collect();
    let asked: std::collections::BTreeSet<String> = hello::actions::definitions()
        .iter()
        .map(|def| def.permission.to_string())
        .collect();
    assert_eq!(declared, asked);
}

/// And the other half of the promise: none of this is in the product.
///
/// A fixture that quietly ended up in a build would be the worst of both — an
/// example nobody can change without changing the server. Nothing depends on
/// this crate, and the server's own test that opening a module costs two lines
/// is what keeps it that way; this side of it reads the manifests the server
/// ships and looks for itself in them.
#[test]
fn nothing_the_fixture_declares_is_in_the_product() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let server = std::fs::read_to_string(root.join("src/apps/server/Cargo.toml"))
        .expect("the server manifest");
    assert!(
        !server.contains("xlarge-module-hello"),
        "the fixture is a dependency of the server"
    );
    let wiring =
        std::fs::read_to_string(root.join("src/apps/server/src/modules.rs")).expect("the wiring");
    assert!(
        !wiring.contains("xlarge_module_hello"),
        "the fixture is in modules_in_this_build!"
    );
}

/// A hook and a subscriber say opposite things about the same moment, so the
/// difference is worth one test of its own rather than a sentence.
#[tokio::test]
async fn a_hook_can_refuse_and_a_subscriber_cannot() -> Result<()> {
    let (_db, handle, ctx) = ready().await?;
    let registry = registry()?;

    // The hook refuses, and the caller is told.
    assert!(
        registry
            .call(&ctx, "partners.create", coded_partner("ACME 02"))
            .await
            .is_err()
    );

    // A subscriber that fails changes nothing about the write that happened,
    // and the event waits with its reason on it.
    event::publish(&handle, "partners.created", serde_json::json!({})).await?;
    let pass = event::drain(&ctx, &handle, &hello::events::definitions(), "test").await?;
    assert_eq!(
        pass.delivered, 1,
        "a payload the subscriber cannot read is done, not stuck"
    );
    assert!(hello::hooks::definitions()[0].when == When::Before);
    Ok(())
}

/// The picker's rows are there before the screen is.
///
/// A dropdown filled after the screen arrives is a dropdown that is empty when
/// somebody opens it, so the server runs the action `from` names and puts the
/// rows under that action's own name. The catalog owns that rule, in one place,
/// so the server and the renderer cannot disagree about where to look.
///
/// Under the *action*, not under its module: two pickers on one screen over two
/// lists of the same module used to ask for the same place, and the second one
/// silently showed the first one's rows.
#[tokio::test]
async fn a_record_picker_finds_its_rows_where_the_owning_module_would_put_them() -> Result<()> {
    let def = xlarge_catalog::SurfaceDef::parse(
        hello::SURFACES
            .iter()
            .find(|(name, _)| *name == "hello.form")
            .expect("the form")
            .1,
    )
    .expect("parses");
    def.validate().expect("a valid screen");

    let pickers = def.pickers();
    assert_eq!(pickers.len(), 1, "the form has one picker");
    assert_eq!(pickers[0].from, "partners.list");
    assert_eq!(
        pickers[0].key, "partners.list",
        "the picker's rows land under the whole action it names, so two pickers over \
         two lists of one module cannot end up sharing a dropdown"
    );

    // And the action it names is real: a picker over a module nobody built is
    // an empty dropdown rather than a failing test, which is the whole reason
    // `from` is checked like every other action a screen names.
    assert!(
        def.references().contains(&"partners.list".to_string()),
        "the picker's list action is not among the screen's references"
    );
    let published: Vec<&str> = xlarge_module_partners::actions::definitions()
        .iter()
        .map(|def| def.name)
        .collect();
    assert!(
        published.contains(&"partners.list"),
        "the picker names an action partners does not publish"
    );
    Ok(())
}

// 10. A hook on an approval step — the primitive belongs to the platform, and a
// module reaches into a decision from outside.
#[tokio::test]
async fn module_hello_attaches_a_hook_to_an_approval_step_from_outside() -> Result<()> {
    let (db, handle, _was) = ready().await?;
    let registry = registry()?;
    entitlement::grant(&db, "acme", "approvals", None, None).await?;
    // The context was opened before the grant, so it carries the old list.
    let ctx = {
        let grant =
            identity::sign_in(&handle, "owner@example.com", "a long enough password").await?;
        Ctx::open(&db, &Store::in_memory(), "acme", &grant.token).await?
    };

    // A greeting waiting to be welcomed, and an ordinary request beside it, so
    // that the hook is shown to be about one and not about decisions in
    // general.
    handle
        .conn()
        .query(
            "CREATE approval_policy SET subject = 'hello.greeting', from_amount = 0dec,
                 steps = ['owner'];
             CREATE approval_policy SET subject = 'partners.change', from_amount = 0dec,
                 steps = ['owner'];",
        )
        .await
        .map_err(AppError::from)?
        .check()
        .map_err(AppError::from)?;

    // Somebody other than the decider has to ask, or the primitive's own rule
    // refuses the decision before this module's hook is reached.
    let asker = {
        identity::create_user(
            &handle,
            identity::NewUser {
                email: "asker@example.com".into(),
                name: "Asker".into(),
                role: identity::Role::Operator,
                password: Some("a long enough password".into()),
            },
        )
        .await?;
        let grant =
            identity::sign_in(&handle, "asker@example.com", "a long enough password").await?;
        Ctx::open(&db, &Store::in_memory(), "acme", &grant.token).await?
    };

    let step_of = async |subject: &'static str| -> Result<String> {
        let request = xlarge_platform::approval::ask(
            &asker,
            xlarge_platform::approval::Asking {
                subject,
                transition: None,
                about: Some("about:one"),
                amount: None,
                // A request asks for its own module's work — the subject and
                // the action start with the same key — so the ordinary request
                // below names partners' work, not this module's.
                action: if subject.starts_with("hello.") {
                    "hello.greet"
                } else {
                    "partners.update"
                },
                input: serde_json::json!({}),
            },
        )
        .await?;
        let rows: Vec<serde_json::Value> = handle
            .conn()
            .query(
                "SELECT record::id(id) AS id FROM approval_step
                 WHERE request = type::record('approval_request', $r)",
            )
            .bind(("r", request))
            .await
            .map_err(AppError::from)?
            .take(0)
            .map_err(AppError::from)?;
        Ok(rows[0]["id"].as_str().expect("a step").to_string())
    };

    let greeting = step_of("hello.greeting").await?;
    let ordinary = step_of("partners.change").await?;

    // This module's rule, on another module's action.
    let refused = registry
        .call(
            &ctx,
            "approvals.decide",
            serde_json::json!({ "step": greeting, "decision": "rejected" }),
        )
        .await
        .expect_err("a greeting is never rejected");
    assert_eq!(refused.code, "hello.never_rejected");
    assert_eq!(
        refused.params.get("hook").map(String::as_str),
        Some("hello.a_greeting_is_never_rejected"),
        "a refusal must say which module said no"
    );

    // And it is about greetings, not about decisions: anything else is rejected
    // the way it always was.
    registry
        .call(
            &ctx,
            "approvals.decide",
            serde_json::json!({ "step": ordinary, "decision": "rejected" }),
        )
        .await?;
    Ok(())
}

// 11. A slot — a mark on another module's screen, from outside (ADR 0025).
#[test]
fn module_hello_hangs_a_mark_on_the_partner_card_from_outside() {
    let find = |shipped: &[(&str, &str)], name: &str| {
        let text = shipped
            .iter()
            .find(|(surface, _)| *surface == name)
            .map(|(_, text)| *text)
            .expect("the screen");
        xlarge_catalog::SurfaceDef::parse(text).expect("a screen")
    };
    let card = find(&xlarge_module_partners::SURFACES, "partners.partner");
    let mark = find(&hello::SURFACES, "hello.partner_mark");
    let has_the_mark = |def: &xlarge_catalog::SurfaceDef| {
        def.components.iter().any(|component| {
            component
                .properties
                .get("code")
                .and_then(|code| code.as_str())
                == Some("hello.mark")
        })
    };

    // The partner card alone does not know this module exists.
    assert!(!has_the_mark(&card));
    // With the mark hung in its slot it does, and it is still one screen.
    let filled = card.with_fill(&mark).expect("the mark fits the card");
    filled
        .validate()
        .expect("a screen with one root and every parent there");
    assert!(has_the_mark(&filled));

    // And the manifest says so: the tenth list, naming the fill.
    let manifest = hello::manifest().expect("module.toml");
    assert_eq!(
        manifest.extends.slots,
        vec!["hello.partner_mark".to_string()]
    );
}
