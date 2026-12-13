//! A project shared with its customer is read on the portal, and nothing else
//! of it is (spec 178, C54). No rate, no hours, no bill.

use xlarge_module_customer_portal::actions;
use xlarge_module_project::model::{NewProject, NewTask, TaskChange};
use xlarge_module_project::work;
use xlarge_platform::context::Ctx;
use xlarge_platform::db::{Db, Handle, TenantId};
use xlarge_platform::entitlement;
use xlarge_platform::error::{AppError, Result};
use xlarge_platform::files::Store;
use xlarge_platform::identity::{self, NewUser, Role};
use xlarge_platform::registry::Registry;
use xlarge_platform::tenant::{self, NewTenant};

struct World {
    db: Db,
    handle: Handle,
    owner: Ctx,
    customer: String,
    other: String,
}

async fn ready() -> Result<World> {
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
    xlarge_module_partners::migrate(&handle).await?;
    xlarge_module_uom::migrate(&handle).await?;
    xlarge_module_uom::actions::seed(&handle).await?;
    xlarge_module_products::migrate(&handle).await?;
    xlarge_module_project::migrate(&handle).await?;
    xlarge_module_customer_portal::migrate(&handle).await?;
    for module in ["partners", "project", "customer_portal"] {
        entitlement::grant(&db, "acme", module, None, None).await?;
    }
    identity::create_user(
        &handle,
        NewUser {
            email: "owner@example.com".into(),
            name: "The owner".into(),
            role: Role::Owner,
            password: Some("a long enough password".into()),
        },
    )
    .await?;
    let grant = identity::sign_in(&handle, "owner@example.com", "a long enough password").await?;
    let owner = Ctx::open(&db, &Store::in_memory(), "acme", &grant.token).await?;
    let customer = xlarge_module_partners::actions::create(
        &handle,
        serde_json::from_value(serde_json::json!({ "name": "Acme Kimya" })).expect("a partner"),
    )
    .await?;
    let other = xlarge_module_partners::actions::create(
        &handle,
        serde_json::from_value(serde_json::json!({ "name": "Globex Gıda" })).expect("a partner"),
    )
    .await?;
    Ok(World {
        db,
        handle,
        owner,
        customer: customer.id,
        other: other.id,
    })
}

fn registry() -> Result<Registry> {
    let mut registry = Registry::new();
    registry.add(xlarge_platform::actions::definitions())?;
    registry.add(xlarge_module_partners::actions::definitions())?;
    registry.add(xlarge_module_project::actions::definitions())?;
    registry.add(xlarge_module_customer_portal::actions::definitions())?;
    Ok(registry)
}

async fn following(world: &World, partner: &str) -> Result<Ctx> {
    let issued = actions::issue(
        &world.owner,
        serde_json::from_value(serde_json::json!({ "partner": partner })).expect("a partner"),
    )
    .await?;
    let opened = actions::open(
        &world.handle,
        serde_json::from_value(serde_json::json!({ "link": issued.secret_link })).expect("a link"),
    )
    .await?;
    let token = opened.session["token"]
        .as_str()
        .expect("a session")
        .to_string();
    Ctx::open(&world.db, &Store::in_memory(), "acme", &token).await
}

fn code_of(err: &AppError) -> &str {
    &err.code
}

#[tokio::test]
async fn a_customer_reads_a_shared_project_and_nothing_priced() -> Result<()> {
    let world = ready().await?;
    let registry = registry()?;
    let share_table = xlarge_module_project::SCHEMA
        .split("DEFINE TABLE OVERWRITE project_share")
        .nth(1)
        .expect("the share table");
    let share_table = share_table
        .split("DEFINE TABLE")
        .next()
        .unwrap_or(share_table);
    assert!(
        !share_table.contains("decimal")
            && !share_table.contains("amount")
            && !share_table.contains("rate"),
        "a share stores no money"
    );

    let bare = work::create(
        &world.owner,
        NewProject {
            name: "Internal".into(),
            partner: None,
            manager: None,
            starts_on: None,
            deadline: None,
            note: None,
            rate: None,
            service: None,
        },
    )
    .await?;
    let refused = registry
        .call(
            &world.owner,
            "project.share",
            serde_json::json!({ "project": bare.id }),
        )
        .await
        .expect_err("no customer");
    assert_eq!(code_of(&refused), "project.share_needs_customer");

    let project = work::create(
        &world.owner,
        NewProject {
            name: "Website".into(),
            partner: Some(world.customer.clone()),
            manager: None,
            starts_on: None,
            deadline: None,
            note: None,
            rate: Some("150".parse().expect("a rate")),
            service: None,
        },
    )
    .await?;
    let open = work::add_task(
        &world.owner,
        NewTask {
            id: project.id.clone(),
            name: "Home page".into(),
            assignee: None,
            parent: None,
            priority: None,
            planned_hours: None,
            deadline: None,
            note: None,
        },
    )
    .await?;
    let done = work::add_task(
        &world.owner,
        NewTask {
            id: project.id.clone(),
            name: "About page".into(),
            assignee: None,
            parent: None,
            priority: None,
            planned_hours: None,
            deadline: None,
            note: Some("internal note".into()),
        },
    )
    .await?;
    work::update_task(
        &world.owner,
        TaskChange {
            id: done.id.clone(),
            version: done.version,
            name: None,
            assignee: None,
            state: Some("done".into()),
            priority: None,
            planned_hours: None,
            deadline: None,
            note: None,
        },
    )
    .await?;

    let customer = following(&world, &world.customer).await?;
    let hidden = registry
        .call(&customer, "customer_portal.projects", serde_json::json!({}))
        .await?;
    assert!(hidden["rows"].as_array().expect("rows").is_empty());
    let missing = registry
        .call(
            &customer,
            "customer_portal.project_tasks",
            serde_json::json!({ "project": project.id }),
        )
        .await
        .expect_err("not shared");
    assert_eq!(code_of(&missing), "customer_portal.no_such_project");

    let shared = registry
        .call(
            &world.owner,
            "project.share",
            serde_json::json!({ "project": project.id }),
        )
        .await?;
    let again = registry
        .call(
            &world.owner,
            "project.share",
            serde_json::json!({ "project": project.id }),
        )
        .await?;
    assert_eq!(shared["id"], again["id"], "sharing twice keeps one row");

    let listed = registry
        .call(&customer, "customer_portal.projects", serde_json::json!({}))
        .await?;
    let rows = listed["rows"].as_array().expect("rows");
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0]["name"], "Website");
    assert_eq!(rows[0]["progress"], "1 / 2");
    assert_eq!(rows[0]["tasks"], 2);
    assert_eq!(rows[0]["done"], 1);
    assert!(rows[0].get("rate").is_none());
    assert!(rows[0].get("hours").is_none());
    let tasks = registry
        .call(
            &customer,
            "customer_portal.project_tasks",
            serde_json::json!({ "project": project.id }),
        )
        .await?;
    let tasks = tasks["rows"].as_array().expect("tasks");
    assert_eq!(tasks.len(), 2);
    assert_eq!(tasks[0]["name"], "About page");
    assert_eq!(tasks[0]["state"], "done");
    assert_eq!(tasks[1]["name"], "Home page");
    assert_eq!(tasks[1]["state"], "todo");
    assert!(
        tasks[0].get("note").is_none(),
        "an internal note stays off the portal"
    );
    assert!(tasks[0].get("plannedHours").is_none());
    assert!(tasks[0].get("assignee").is_none());
    let _ = open;

    let stranger = following(&world, &world.other).await?;
    let theirs = registry
        .call(&stranger, "customer_portal.projects", serde_json::json!({}))
        .await?;
    assert!(theirs["rows"].as_array().expect("rows").is_empty());
    let refused = registry
        .call(
            &stranger,
            "customer_portal.project_tasks",
            serde_json::json!({ "project": project.id }),
        )
        .await
        .expect_err("another customer");
    assert_eq!(code_of(&refused), "customer_portal.no_such_project");

    registry
        .call(
            &world.owner,
            "project.unshare",
            serde_json::json!({ "project": project.id }),
        )
        .await?;
    let gone = registry
        .call(&customer, "customer_portal.projects", serde_json::json!({}))
        .await?;
    assert!(gone["rows"].as_array().expect("rows").is_empty());

    assert_eq!(
        code_of(
            &registry
                .call(
                    &world.owner,
                    "customer_portal.projects",
                    serde_json::json!({})
                )
                .await
                .expect_err("staff")
        ),
        "portal.only_for_a_customer"
    );
    assert_eq!(
        code_of(
            &registry
                .call(
                    &customer,
                    "project.share",
                    serde_json::json!({ "project": project.id }),
                )
                .await
                .expect_err("a customer does not share")
        ),
        "portal.not_allowed"
    );
    Ok(())
}
