//! Stages, tags, one level of subtask, and several assignees (spec 183).

use xlarge_module_project::model::{NewProject, NewTask};
use xlarge_module_project::plan::{self, MoveTask, NewStage, NewTag, SetAssignees, TagOnTask};
use xlarge_module_project::work;
use xlarge_platform::clock::Clock;
use xlarge_platform::context::Ctx;
use xlarge_platform::db::{Db, Handle, TenantId};
use xlarge_platform::error::Result;
use xlarge_platform::files::Store;
use xlarge_platform::identity::{self, NewUser, Role};
use xlarge_platform::page::Page;
use xlarge_platform::tenant;

async fn ready() -> Result<(Handle, Ctx, Ctx)> {
    let db = Db::in_memory()
        .await?
        .with_clock(Clock::fixed("2026-10-13T09:00:00Z").expect("an instant"));
    tenant::create(
        &db,
        tenant::NewTenant {
            key: "acme".into(),
            name: "acme".into(),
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
    identity::create_user(
        &handle,
        NewUser {
            email: "owner@example.com".into(),
            name: "owner@example.com".into(),
            role: Role::Owner,
            password: Some("a long enough password".into()),
        },
    )
    .await?;
    identity::create_user(
        &handle,
        NewUser {
            email: "clerk@example.com".into(),
            name: "clerk@example.com".into(),
            role: Role::Operator,
            password: Some("a long enough password".into()),
        },
    )
    .await?;
    let owner_grant =
        identity::sign_in(&handle, "owner@example.com", "a long enough password").await?;
    let clerk_grant =
        identity::sign_in(&handle, "clerk@example.com", "a long enough password").await?;
    let owner = Ctx::open(&db, &Store::in_memory(), "acme", &owner_grant.token).await?;
    let clerk = Ctx::open(&db, &Store::in_memory(), "acme", &clerk_grant.token).await?;
    Ok((handle, owner, clerk))
}

fn page() -> Page {
    Page {
        cursor: None,
        limit: None,
        query: None,
    }
}

fn refused(found: Result<impl std::fmt::Debug>, code: &str) {
    match found {
        Err(err) => assert_eq!(err.code, code, "{err:?}"),
        Ok(answer) => panic!("expected {code}, got {answer:?}"),
    }
}

#[tokio::test]
async fn a_task_sits_on_a_stage_under_one_parent_with_tags_and_several_people() -> Result<()> {
    let (handle, owner, _clerk) = ready().await?;
    let project = work::create(
        &owner,
        NewProject {
            name: "Website".into(),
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
    let columns = plan::stages(&handle, &page(), Some(&project.id)).await?;
    assert_eq!(
        columns
            .rows
            .iter()
            .map(|stage| stage.fold.as_str())
            .collect::<Vec<_>>(),
        ["todo", "doing", "done"]
    );
    refused(
        plan::add_stage(
            &handle,
            NewStage {
                project: project.id.clone(),
                name: " to do ".into(),
                fold: "todo".into(),
            },
        )
        .await,
        "project.stage_taken",
    );
    let review = plan::add_stage(
        &handle,
        NewStage {
            project: project.id.clone(),
            name: "Review".into(),
            fold: "doing".into(),
        },
    )
    .await?;

    let task = work::add_task(
        &owner,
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
    assert_eq!(task.state, "todo");
    assert_eq!(task.stage.as_deref(), Some(columns.rows[0].id.as_str()));
    assert!(task.parent.is_none());

    let moved = plan::move_task(
        &owner,
        MoveTask {
            id: task.id.clone(),
            version: task.version,
            stage: review.id.clone(),
        },
    )
    .await?;
    assert_eq!(moved.state, "doing");
    assert_eq!(moved.stage.as_deref(), Some(review.id.as_str()));
    let done = work::update_task(
        &owner,
        serde_json::from_value(serde_json::json!({
            "id": task.id, "version": moved.version, "state": "done"
        }))
        .expect("a change"),
    )
    .await?;
    assert_eq!(done.state, "done");
    assert_eq!(done.stage.as_deref(), Some(columns.rows[2].id.as_str()));

    let label = plan::add_tag(&handle, NewTag { name: "Lab".into() }).await?;
    refused(
        plan::add_tag(
            &handle,
            NewTag {
                name: " lab ".into(),
            },
        )
        .await,
        "project.tag_taken",
    );
    let urgent = plan::add_tag(
        &handle,
        NewTag {
            name: "Urgent".into(),
        },
    )
    .await?;
    plan::tag_task(
        &handle,
        TagOnTask {
            task: task.id.clone(),
            tag: label.id.clone(),
        },
    )
    .await?;
    plan::tag_task(
        &handle,
        TagOnTask {
            task: task.id.clone(),
            tag: urgent.id.clone(),
        },
    )
    .await?;
    refused(
        plan::tag_task(
            &handle,
            TagOnTask {
                task: task.id.clone(),
                tag: label.id.clone(),
            },
        )
        .await,
        "project.tag_already",
    );
    plan::untag_task(
        &handle,
        TagOnTask {
            task: task.id.clone(),
            tag: urgent.id.clone(),
        },
    )
    .await?;
    let carried = plan::tags_of(&handle, &task.id).await?;
    assert_eq!(carried.len(), 1);
    assert_eq!(carried[0].id, label.id);

    let child = work::add_task(
        &owner,
        NewTask {
            id: project.id.clone(),
            name: "Copy".into(),
            assignee: None,
            parent: Some(task.id.clone()),
            priority: None,
            planned_hours: None,
            deadline: None,
            note: None,
        },
    )
    .await?;
    assert_eq!(child.parent.as_deref(), Some(task.id.as_str()));
    refused(
        work::add_task(
            &owner,
            NewTask {
                id: project.id.clone(),
                name: "Nested".into(),
                assignee: None,
                parent: Some(child.id.clone()),
                priority: None,
                planned_hours: None,
                deadline: None,
                note: None,
            },
        )
        .await,
        "project.bad_parent",
    );
    let other = work::create(
        &owner,
        NewProject {
            name: "Other".into(),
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
    let away = work::add_task(
        &owner,
        NewTask {
            id: other.id.clone(),
            name: "Away".into(),
            assignee: None,
            parent: None,
            priority: None,
            planned_hours: None,
            deadline: None,
            note: None,
        },
    )
    .await?;
    refused(
        work::add_task(
            &owner,
            NewTask {
                id: project.id.clone(),
                name: "Foreign".into(),
                assignee: None,
                parent: Some(away.id.clone()),
                priority: None,
                planned_hours: None,
                deadline: None,
                note: None,
            },
        )
        .await,
        "project.bad_parent",
    );
    refused(
        handle
            .guarded(
                "CREATE type::record('project_task', 'deep') SET
                     project = type::record('project', $project),
                     name = 'Deep',
                     parent = type::record('project_task', $parent)",
            )
            .bind("project", &project.id)
            .bind("parent", &child.id)
            .run()
            .await
            .map(|_| ()),
        "project.bad_parent",
    );

    let given = plan::set_assignees(
        &owner,
        SetAssignees {
            id: task.id.clone(),
            version: done.version,
            assignees: vec!["owner@example.com".into(), "clerk@example.com".into()],
        },
    )
    .await?;
    assert_eq!(given.assignee.as_deref(), Some("owner@example.com"));
    assert_eq!(
        plan::assignees_of(&handle, &task.id).await?,
        ["owner@example.com", "clerk@example.com"]
    );
    assert!(plan::assignees_of(&handle, &away.id).await?.is_empty());
    Ok(())
}
