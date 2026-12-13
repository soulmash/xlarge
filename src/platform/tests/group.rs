//! A group of workspaces (spec 083): joined only by the member's own owner,
//! one group a workspace however many ask at once, and the one door from a
//! workspace into another, opened only to an owner of both.

use xlarge_platform::context::Ctx;
use xlarge_platform::db::{Db, TenantId};
use xlarge_platform::error::Result;
use xlarge_platform::files::Store;
use xlarge_platform::group;
use xlarge_platform::identity::{self, NewUser, Role};
use xlarge_platform::tenant::{self, NewTenant};

/// A workspace with one owner who has a password, and that owner signed in.
async fn workspace(db: &Db, key: &str, owner: &str) -> Result<Ctx> {
    tenant::create(
        db,
        NewTenant {
            key: key.into(),
            name: key.into(),
            timezone: None,
            base_currency: None,
            state: None,
        },
    )
    .await?;
    let handle = db.tenant(&TenantId::parse(key)?).await?;
    identity::migrate(&handle).await?;
    identity::create_user(
        &handle,
        NewUser {
            email: owner.into(),
            name: "Owner".into(),
            role: Role::Owner,
            password: Some("a long enough password".into()),
        },
    )
    .await?;
    let grant = identity::sign_in(&handle, owner, "a long enough password").await?;
    Ctx::open(db, &Store::in_memory(), key, &grant.token).await
}

#[tokio::test]
async fn a_workspace_joins_by_its_own_owners_word_and_only_an_owner_of_both_reads_across()
-> Result<()> {
    let db = Db::in_memory().await?;
    tenant::migrate(&db).await?;
    let head = workspace(&db, "holding", "boss@example.com").await?;
    workspace(&db, "daughter", "boss@example.com").await?;
    let stranger = workspace(&db, "other", "someone@example.com").await?;
    let platform = db.platform().await?;
    let now = db.clock().now();
    let code = |result: Result<()>| result.expect_err("refused").code;

    group::form(&platform, "holding", "Holding", now).await?;
    assert_eq!(
        code(group::form(&platform, "holding", "Again", now).await),
        "group.already_in_one"
    );
    // Asked, and not yet a member: nobody reads across.
    group::ask(&platform, "holding", "daughter", now).await?;
    assert!(!group::together(&platform, "holding", "daughter").await?);
    assert_eq!(
        head.in_a_member("daughter")
            .await
            .expect_err("only asked")
            .code,
        "group.not_yours"
    );
    // Only the head asks, a workspace that is there, and not one asked twice.
    assert_eq!(
        code(group::ask(&platform, "other", "daughter", now).await),
        "group.not_the_head"
    );
    assert_eq!(
        code(group::ask(&platform, "holding", "nowhere", now).await),
        "group.no_such_workspace"
    );
    assert_eq!(
        code(group::ask(&platform, "holding", "daughter", now).await),
        "group.taken"
    );

    // The member's own owner agrees, from inside it.
    group::agree(&platform, "daughter", now).await?;
    assert!(group::together(&platform, "holding", "daughter").await?);
    let found = group::of(&platform, "daughter").await?.expect("a group");
    assert_eq!(found.head, "holding");
    assert_eq!(found.name, "Holding");
    assert_eq!(found.members.len(), 2);
    let across = head.in_a_member("daughter").await?;
    assert_eq!(across.tenant().as_str(), "daughter");

    // A stranger's workspace, asked and agreeing, is a member; its owner is
    // not the head's, so the head's owner does not read it.
    group::ask(&platform, "holding", "other", now).await?;
    group::agree(&platform, "other", now).await?;
    assert_eq!(
        head.in_a_member("other")
            .await
            .expect_err("not theirs")
            .code,
        "group.not_yours"
    );
    // Nor does its owner read the head.
    assert_eq!(
        stranger
            .in_a_member("holding")
            .await
            .expect_err("not theirs")
            .code,
        "group.not_yours"
    );

    // A member leaves by its own word; the head only by ending the group.
    group::leave(&platform, "other").await?;
    assert!(group::of(&platform, "other").await?.is_none());
    assert_eq!(
        code(group::leave(&platform, "holding").await),
        "group.not_in_one"
    );
    group::end(&platform, "holding").await?;
    assert!(group::of(&platform, "daughter").await?.is_none());
    assert!(!group::together(&platform, "holding", "daughter").await?);
    Ok(())
}

/// The owner of a workspace in no group asks for another by name: the
/// handler's one door refuses. The server, holding the database, opens any
/// workspace by key (`Ctx::system`): that is the allowed path for scheduled
/// work and sign-up, and module code is kept off it by
/// `module_boundary::a_module_opens_no_other_workspace_and_holds_no_server_database`.
#[tokio::test]
async fn a_handler_opens_another_workspace_only_through_its_group_and_the_server_by_key()
-> Result<()> {
    let db = Db::in_memory().await?;
    tenant::migrate(&db).await?;
    workspace(&db, "holding", "boss@example.com").await?;
    let stranger = workspace(&db, "other", "someone@example.com").await?;
    assert_eq!(
        stranger
            .in_a_member("holding")
            .await
            .expect_err("no group")
            .code,
        "group.not_yours"
    );
    let server = Ctx::system(&db, &Store::in_memory(), "holding").await?;
    assert_eq!(server.tenant().as_str(), "holding");
    assert_eq!(server.principal().kind, "system");
    Ok(())
}

/// Eight heads ask one workspace at once: it is asked by one group, and the
/// unique index on the workspace is what keeps it so.
#[tokio::test(flavor = "multi_thread", worker_threads = 8)]
async fn eight_groups_asking_one_workspace_at_once_leave_it_in_one() -> Result<()> {
    const HEADS: usize = 8;
    let db = Db::in_memory().await?;
    tenant::migrate(&db).await?;
    workspace(&db, "wanted", "boss@example.com").await?;
    let platform = db.platform().await?;
    let now = db.clock().now();
    for n in 0..HEADS {
        let key = format!("head{n}");
        workspace(&db, &key, "boss@example.com").await?;
        group::form(&platform, &key, "Group", now).await?;
    }
    let mut sessions = Vec::new();
    for _ in 0..HEADS {
        sessions.push(platform.own_session().await?);
    }
    let start = std::sync::Arc::new(tokio::sync::Barrier::new(HEADS));
    let mut asking = Vec::new();
    for (n, platform) in sessions.into_iter().enumerate() {
        let start = start.clone();
        asking.push(tokio::spawn(async move {
            start.wait().await;
            group::ask(&platform, &format!("head{n}"), "wanted", now).await
        }));
    }
    let mut asked = 0;
    for one in asking {
        match one.await.expect("an ask") {
            Ok(()) => asked += 1,
            Err(err) => assert_eq!(err.code, "group.taken", "{err:?}"),
        }
    }
    assert_eq!(asked, 1);
    let mut response = platform
        .conn()
        .query("RETURN array::len(SELECT VALUE id FROM group_member WHERE tenant = 'wanted')")
        .await
        .map_err(xlarge_platform::error::AppError::from)?;
    let rows: Option<i64> = response
        .take(0)
        .map_err(xlarge_platform::error::AppError::from)?;
    assert_eq!(rows, Some(1));
    Ok(())
}
