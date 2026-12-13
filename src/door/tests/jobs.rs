//! A product that mounts modules runs their work (spec 166): a due job and an
//! outbox event both happen on one pass, started by the product and not by
//! `install`.

use xlarge_platform::db::{Db, TenantId};
use xlarge_platform::files::Store;
use xlarge_platform::tenant::{self, NewTenant};

mod support;
use support::{Books, fake};

#[tokio::test]
async fn a_mounted_set_runs_a_due_job_and_drains_the_outbox() {
    let mount = xlarge_door::mount![fake]
        .expect("a set with every dependency")
        .with_gate("books.see");
    xlarge_door::install(Books { mount });

    let db = Db::in_memory().await.expect("a database");
    let store = Store::in_memory();
    tenant::create(
        &db,
        NewTenant {
            key: "books".into(),
            name: "The books".into(),
            timezone: None,
            base_currency: None,
            state: None,
        },
    )
    .await
    .expect("a workspace");
    xlarge_platform::entitlement::grant(&db, "books", "fake", None, None)
        .await
        .expect("the fake");
    let tenant = TenantId::parse("books").expect("a key");
    let handle = db.tenant(&tenant).await.expect("a handle");
    xlarge_platform::identity::migrate(&handle)
        .await
        .expect("the platform's tables");
    handle
        .conn()
        .query("DEFINE TABLE fake_job SCHEMALESS; DEFINE TABLE fake_seen SCHEMALESS;")
        .await
        .expect("the fake's tables")
        .check()
        .expect("the fake's tables");

    // The mounted module declares its own job in `seed()`; the door declares
    // the outbox drain when the product starts the loop.
    let mount = xlarge_door::product().mount().expect("the product's mount");
    mount.seed(&handle).await.expect("the module's work");
    xlarge_platform::event::publish(&handle, "fake.happened", serde_json::json!({}))
        .await
        .expect("an event waiting");

    let registry = xlarge_door::registry().expect("the product's registry");
    // `start_jobs` is the product's one call in `main`; a test declares the
    // same work and runs one pass rather than waiting for the beat.
    xlarge_door::jobs::declare(&db, &tenant)
        .await
        .expect("the loop's declaration");
    // A test does not wait fifteen seconds for the beat.
    handle
        .conn()
        .query(
            "UPDATE job SET next_run_at = time::now() - 1s,
                 next_run_ns = time::nano(time::now()) - 1_000_000_000",
        )
        .await
        .expect("the jobs are due")
        .check()
        .expect("the jobs are due");
    let pass = xlarge_door::jobs::one_pass(&db, &store, &tenant, &registry)
        .await
        .expect("a pass");
    assert!(pass.ran >= 2, "{pass:?}");

    let mut answer = handle
        .conn()
        .query("SELECT * FROM fake_job; SELECT * FROM fake_seen;")
        .await
        .expect("the work's rows");
    let jobs: Vec<serde_json::Value> = answer.take(0).expect("jobs");
    let seen: Vec<serde_json::Value> = answer.take(1).expect("events");
    assert_eq!(jobs.len(), 1, "the due job ran once");
    assert_eq!(seen.len(), 1, "the waiting event was delivered once");
}
