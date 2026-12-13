//! The console's books process (spec 166): it ticks `accounting.post` and
//! `accounting.check` and drains `books.entry_due`. An approved expense
//! reaches the ledger, and the posting run a second time posts nothing new.

use serde_json::{Value, json};
use xlarge_platform::context::Ctx;
use xlarge_platform::db::{Db, TenantId};
use xlarge_platform::files::Store;
use xlarge_platform::identity::{self, NewUser, Role};
use xlarge_platform::registry::Registry;
use xlarge_platform::tenant::{self, NewTenant};

// The shared file also describes the fake module the other door tests mount.
// This binary never calls it, and a warning there fails the build.
#[allow(dead_code)]
mod support;
use support::Books;

#[tokio::test]
async fn the_books_process_posts_an_approved_expense_once() {
    let mount = xlarge_door::mount![
        xlarge_module_expense,
        xlarge_module_partners,
        xlarge_module_currency,
        xlarge_module_tax,
        xlarge_module_accounting,
        xlarge_module_bank ;
        xlarge_module_invoice,
        xlarge_module_products,
        xlarge_module_sales,
        xlarge_module_uom
    ]
    .expect("the books set and its carried dependencies")
    .with_gate("books.see")
    .with_group_as("Muhasebe");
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
    let tenant = TenantId::parse("books").expect("a key");
    let handle = db.tenant(&tenant).await.expect("a handle");
    identity::migrate(&handle)
        .await
        .expect("the platform's tables");
    for module in [
        "expense",
        "partners",
        "currency",
        "tax",
        "accounting",
        "bank",
    ] {
        xlarge_platform::entitlement::grant(&db, "books", module, None, None)
            .await
            .expect(module);
    }
    let mount = xlarge_door::product().mount().expect("the product's mount");
    mount.migrate_all(&handle).await.expect("the books' tables");

    let owner = person(&db, "owner@example.com", Role::Owner).await;
    let registry = xlarge_door::registry().expect("the product's registry");
    identity::create_user(
        &handle,
        NewUser {
            email: "manager@example.com".into(),
            name: "manager@example.com".into(),
            role: Role::Manager,
            password: Some("a long enough password".into()),
        },
    )
    .await
    .expect("the manager");
    let manager_id = identity::get_user(&handle, "manager@example.com")
        .await
        .expect("the manager")
        .id;
    registry
        .call(
            &owner,
            "identity.give",
            json!({ "id": manager_id, "permission": "books.see" }),
        )
        .await
        .expect("the owner gives the manager the books");
    // Signed in after the give, so the session carries `books.see`.
    let grant = identity::sign_in(&handle, "manager@example.com", "a long enough password")
        .await
        .expect("the manager signs in");
    let manager = Ctx::open(&db, &store, "books", &grant.token)
        .await
        .expect("the manager's context");

    let day = manager.today().date.format("%Y-%m-%d").to_string();
    let claim = call(
        &registry,
        &manager,
        "expense.create",
        json!({ "title": "The train" }),
    )
    .await;
    let id = claim["id"].as_str().expect("the claim's id").to_string();
    let claim = call(
        &registry,
        &manager,
        "expense.add_line",
        json!({
            "id": id,
            "day": day,
            "category": "travel",
            "gross": "1200",
            "vatCode": "KDV20A"
        }),
    )
    .await;
    let claim = call(
        &registry,
        &manager,
        "expense.submit",
        json!({ "id": id, "version": claim["version"] }),
    )
    .await;
    assert_eq!(claim["state"], "submitted", "{claim}");
    // Four eyes: the owner, not the person who wrote it.
    let claim = call(
        &registry,
        &owner,
        "expense.approve",
        json!({ "id": id, "version": claim["version"] }),
    )
    .await;
    assert_eq!(claim["state"], "approved", "{claim}");

    let posted_before = documents(&handle).await;
    assert!(
        posted_before.is_empty(),
        "approval writes the outbox, not the journal: {posted_before:?}"
    );

    // What the product calls once in `main`: the drain, then one pass. The
    // drain is due first, so the intake is kept before the posting run reads it.
    xlarge_door::jobs::declare(&db, &tenant)
        .await
        .expect("the loop's declaration");
    make_due(
        &handle,
        &["events.drain", "accounting.post", "accounting.check"],
    )
    .await;
    let pass = xlarge_door::jobs::one_pass(&db, &store, &tenant, &registry)
        .await
        .expect("a pass");
    assert_eq!(pass.failed, 0, "{pass:?}");
    assert_eq!(pass.ran, 3, "drain, post and check: {pass:?}");
    assert_jobs_clean(&handle, 1).await;

    // A drain that every subscriber finished sets `delivered_at` and leaves
    // `delivered` empty. The names are written only when one of them failed,
    // so the rest are not asked again. The ledger below is what shows the
    // subscriber kept the entry.
    let due = entry_due(&handle).await;
    assert!(due["delivered_at"].is_string(), "not drained: {due}");
    assert!(due["last_error"].is_null(), "{due}");
    assert_eq!(due["attempts"].as_i64(), Some(0), "{due}");

    let posted = documents(&handle).await;
    assert_eq!(
        posted,
        vec![format!("expense:{id}:travel")],
        "the approved expense is the one entry"
    );
    let trial = call(
        &registry,
        &Ctx::system(&db, &store, "books")
            .await
            .expect("the machine"),
        "accounting.trial_balance",
        json!({}),
    )
    .await;
    // 1200 at 20 per cent is 1000 and 200.
    assert_eq!(balance_of(&trial, "770"), "1000", "{trial}");
    assert_eq!(balance_of(&trial, "191"), "200", "{trial}");
    assert_eq!(balance_of(&trial, "335"), "-1200", "{trial}");

    make_due(&handle, &["accounting.post"]).await;
    let again = xlarge_door::jobs::one_pass(&db, &store, &tenant, &registry)
        .await
        .expect("the posting run again");
    assert_eq!(again.failed, 0, "{again:?}");
    assert_eq!(again.ran, 1, "only the posting run was due: {again:?}");
    assert_eq!(
        documents(&handle).await,
        posted,
        "running the posting run twice posts nothing new"
    );
}

async fn person(db: &Db, email: &str, role: Role) -> Ctx {
    let handle = db
        .tenant(&TenantId::parse("books").expect("a key"))
        .await
        .expect("a handle");
    identity::create_user(
        &handle,
        NewUser {
            email: email.into(),
            name: email.into(),
            role,
            password: Some("a long enough password".into()),
        },
    )
    .await
    .expect("a person");
    let grant = identity::sign_in(&handle, email, "a long enough password")
        .await
        .expect("signed in");
    Ctx::open(db, &Store::in_memory(), "books", &grant.token)
        .await
        .expect("a context")
}

async fn call(registry: &Registry, ctx: &Ctx, action: &str, input: Value) -> Value {
    registry
        .call(ctx, action, input)
        .await
        .unwrap_or_else(|err| panic!("{action}: {err}"))
}

/// Put these jobs in the past, earliest first, and every other job a day
/// ahead. The pass then runs this list and nothing the books set also
/// declared, such as the morning's cheques.
async fn make_due(handle: &xlarge_platform::db::Handle, keys: &[&str]) {
    let mut query =
        String::from("UPDATE job SET next_run_at = time::now() + 1d WHERE key NOT IN $keys;");
    for (at, key) in keys.iter().enumerate() {
        let seconds = keys.len() - at;
        query.push_str(&format!(
            "UPDATE job SET next_run_at = time::now() - {seconds}s WHERE key = '{key}';"
        ));
    }
    handle
        .conn()
        .query(query)
        .bind(("keys", keys.to_vec()))
        .await
        .expect("the jobs are due")
        .check()
        .expect("the jobs are due");
}

async fn documents(handle: &xlarge_platform::db::Handle) -> Vec<String> {
    let mut answer = handle
        .conn()
        .query("SELECT VALUE document FROM journal_entry WHERE (ledger ?? 'VUK') = 'VUK' ORDER BY document")
        .await
        .expect("the journal");
    answer.take(0).expect("the journal")
}

async fn entry_due(handle: &xlarge_platform::db::Handle) -> Value {
    let mut answer = handle
        .conn()
        .query(
            "SELECT name, attempts, last_error, <string> delivered_at AS delivered_at
             FROM _outbox WHERE name = 'books.entry_due'",
        )
        .await
        .expect("the outbox");
    let rows: Vec<Value> = answer.take(0).expect("the outbox");
    assert_eq!(rows.len(), 1, "one books.entry_due: {rows:?}");
    rows.into_iter().next().expect("the row")
}

async fn assert_jobs_clean(handle: &xlarge_platform::db::Handle, runs: i64) {
    let mut answer = handle
        .conn()
        .query(
            "SELECT key, runs, failures, last_error FROM job
             WHERE key IN ['events.drain', 'accounting.post', 'accounting.check']
             ORDER BY key",
        )
        .await
        .expect("the jobs");
    let jobs: Vec<Value> = answer.take(0).expect("the jobs");
    assert_eq!(jobs.len(), 3, "{jobs:?}");
    for job in &jobs {
        assert_eq!(job["runs"].as_i64(), Some(runs), "{job}");
        assert_eq!(job["failures"].as_i64(), Some(0), "{job}");
        assert!(job["last_error"].is_null(), "{job}");
    }
}

/// What the trial balance says an account holds, debit less credit.
fn balance_of(trial: &Value, code: &str) -> String {
    trial["rows"]
        .as_array()
        .expect("rows")
        .iter()
        .find(|row| row["code"] == code)
        .map(|row| amount(&row["balance"]))
        .unwrap_or_else(|| "0".into())
}

/// An amount as written, without the zeros after its point.
fn amount(value: &Value) -> String {
    let text = value
        .as_str()
        .map(str::to_string)
        .unwrap_or_else(|| value.to_string());
    if text.contains('.') {
        text.trim_end_matches('0').trim_end_matches('.').to_string()
    } else {
        text
    }
}
