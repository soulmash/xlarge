//! Spec 189, round 3. The cost of a per-person record session against today's
//! editor handle, measured on the embedded engine (surrealdb 3.3.5).
//!
//! The session is `DEFINE ACCESS … ON DATABASE TYPE RECORD`. A token is issued
//! once, at sign-in. Each measured request authenticates with that token and
//! then reads or writes; it does not run the password `SIGNIN` again. The
//! editor handle is the pooled `ROLES EDITOR` user a request runs as today.
//! One thousand reads and one thousand writes use one invoice-sized row. Fifty
//! requests of each kind run at once. The added cost is the record session's
//! p95 minus the editor's.

use std::time::Instant;

use surrealdb::Surreal;
use surrealdb::engine::any::Any;
use xlarge_platform::db::{Credentials, Db, Handle, Level, TenantId};
use xlarge_platform::error::{AppError, Result};

const NS: &str = "yerly";
const DB_NAME: &str = "t_probe";
const EDITOR_PASS: &str = "editor-pass";
const READS: usize = 1000;
const WRITES: usize = 1000;
const CONCURRENT: usize = 50;
const WARMUP: usize = 32;

const SCHEMA: &str = "\
DEFINE TABLE company SCHEMALESS PERMISSIONS FOR select FULL;
DEFINE TABLE person SCHEMALESS PERMISSIONS FOR select WHERE id = $auth;
DEFINE TABLE invoice SCHEMALESS
    PERMISSIONS FOR select, create, update, delete WHERE company IN $auth.companies;
DEFINE ACCESS person_session ON DATABASE TYPE RECORD
    SIGNIN ( SELECT * FROM person WHERE code = $code )
    DURATION FOR TOKEN 1h, FOR SESSION 12h;
DEFINE USER request ON DATABASE PASSWORD 'editor-pass' ROLES EDITOR;
CREATE company:north SET name = 'North';
CREATE company:south SET name = 'South';
CREATE person:ada SET code = 'ada', companies = [company:north];
CREATE invoice:one CONTENT {
    company: company:north,
    number: 'EAR2026000000001',
    profile: 'efatura',
    registered_export: false,
    state: 'issued',
    brought: false,
    partner: partner:acme,
    sales_order: sales_order:so1,
    sales_order_code: 'SO-1',
    currency: 'TRY',
    base_currency: 'TRY',
    places: 2,
    salesperson: 'ada@north.example',
    rate: 1,
    rate_kind: 'buying',
    rate_day: '2026-11-15',
    written_on: '2026-11-15',
    issued_on: '2026-11-15',
    payment_days: 30,
    due_on: '2026-12-15',
    payment_term: 'net30',
    payment_term_name: 'Net 30',
    payment_discount_percent: 0,
    payment_discount_days: 0,
    note: 'measured',
    rounding: 0,
    rounding_account: '689',
    incoterm: 'EXW',
    customer_name: 'North Mill',
    customer_tax_number: '1234567890',
    customer_tax_office: 'Ankara',
    customer_address: 'Ataturk Bulvari 1',
    customer_city: 'Ankara',
    customer_country: 'TR',
    customer_e_invoice: true,
    kind: 'sale',
    version: 1
};
CREATE invoice:other CONTENT {
    company: company:south,
    number: 'EAR2026000000002',
    profile: 'efatura',
    registered_export: false,
    state: 'issued',
    brought: false,
    partner: partner:other,
    sales_order: NONE,
    sales_order_code: NONE,
    currency: 'TRY',
    base_currency: 'TRY',
    places: 2,
    salesperson: 'boa@south.example',
    rate: 1,
    rate_kind: 'buying',
    rate_day: '2026-11-15',
    written_on: '2026-11-15',
    issued_on: '2026-11-15',
    payment_days: 30,
    due_on: '2026-12-15',
    payment_term: 'net30',
    payment_term_name: 'Net 30',
    payment_discount_percent: 0,
    payment_discount_days: 0,
    note: 'other',
    rounding: 0,
    rounding_account: '689',
    incoterm: 'EXW',
    customer_name: 'South Mill',
    customer_tax_number: '0987654321',
    customer_tax_office: 'Izmir',
    customer_address: 'Kordon 2',
    customer_city: 'Izmir',
    customer_country: 'TR',
    customer_e_invoice: false,
    kind: 'sale',
    version: 1
};";

const READ_SQL: &str = "SELECT * FROM invoice:one";

/// A write of the same width as the row. `$note` and `$version` change, so a
/// refused write cannot pass by returning the previous row.
const WRITE_SQL: &str = "UPDATE invoice:one SET \
    company = company:north, number = 'EAR2026000000001', profile = 'efatura', \
    registered_export = false, state = 'issued', brought = false, \
    partner = partner:acme, sales_order = sales_order:so1, sales_order_code = 'SO-1', \
    currency = 'TRY', base_currency = 'TRY', places = 2, \
    salesperson = 'ada@north.example', rate = 1, rate_kind = 'buying', \
    rate_day = '2026-11-15', written_on = '2026-11-15', issued_on = '2026-11-15', \
    payment_days = 30, due_on = '2026-12-15', payment_term = 'net30', \
    payment_term_name = 'Net 30', payment_discount_percent = 0, \
    payment_discount_days = 0, note = $note, rounding = 0, rounding_account = '689', \
    incoterm = 'EXW', customer_name = 'North Mill', customer_tax_number = '1234567890', \
    customer_tax_office = 'Ankara', customer_address = 'Ataturk Bulvari 1', \
    customer_city = 'Ankara', customer_country = 'TR', customer_e_invoice = true, \
    kind = 'sale', version = $version";

fn root_credentials() -> Credentials {
    Credentials {
        username: "root".into(),
        password: "root".into(),
        level: Level::Root,
    }
}

async fn workspace() -> Result<Handle> {
    let db = Db::connect_as("mem://", NS, Some(root_credentials())).await?;
    db.tenant_as_server(&TenantId::parse("probe")?).await
}

async fn run(handle: &Handle, sql: &str) -> std::result::Result<Vec<serde_json::Value>, String> {
    let response = handle
        .conn()
        .query(sql)
        .await
        .map_err(|err| err.to_string())?;
    let mut response = response.check().map_err(|err| err.to_string())?;
    response.take(0).map_err(|err| err.to_string())
}

fn text(rows: &[serde_json::Value]) -> String {
    serde_json::to_string(rows).unwrap_or_default()
}

struct Sample {
    p50: f64,
    p95: f64,
}

fn sample(samples: &mut [f64]) -> Sample {
    assert!(!samples.is_empty(), "a measurement needs a sample");
    samples.sort_by(|left, right| left.partial_cmp(right).expect("finite"));
    let at = |quantile: f64| {
        let index = ((samples.len() - 1) as f64 * quantile).round() as usize;
        samples[index]
    };
    Sample {
        p50: at(0.50),
        p95: at(0.95),
    }
}

fn ms(started: Instant) -> f64 {
    started.elapsed().as_secs_f64() * 1000.0
}

async fn read_once(conn: &Surreal<Any>) -> std::result::Result<f64, String> {
    let started = Instant::now();
    let response = conn.query(READ_SQL).await.map_err(|err| err.to_string())?;
    let mut response = response.check().map_err(|err| err.to_string())?;
    let rows: Vec<serde_json::Value> = response.take(0).map_err(|err| err.to_string())?;
    let elapsed = ms(started);
    let seen = text(&rows);
    if !seen.contains("North Mill") || seen.contains("South Mill") {
        return Err(format!("a read must return the one invoice; saw {seen}"));
    }
    Ok(elapsed)
}

async fn write_once(conn: &Surreal<Any>, n: i64) -> std::result::Result<f64, String> {
    let note = format!("measured-{n}");
    let started = Instant::now();
    let response = conn
        .query(WRITE_SQL)
        .bind(("note", note.clone()))
        .bind(("version", n))
        .await
        .map_err(|err| err.to_string())?;
    let mut response = response.check().map_err(|err| err.to_string())?;
    let rows: Vec<serde_json::Value> = response.take(0).map_err(|err| err.to_string())?;
    let elapsed = ms(started);
    let seen = text(&rows);
    if !seen.contains(&note) {
        return Err(format!("a write must store the invoice; saw {seen}"));
    }
    Ok(elapsed)
}

async fn many_reads(conn: &Surreal<Any>, count: usize) -> std::result::Result<Vec<f64>, String> {
    let mut samples = Vec::with_capacity(count);
    for _ in 0..WARMUP {
        read_once(conn).await?;
    }
    for _ in 0..count {
        samples.push(read_once(conn).await?);
    }
    Ok(samples)
}

async fn many_writes(conn: &Surreal<Any>, count: usize) -> std::result::Result<Vec<f64>, String> {
    let mut samples = Vec::with_capacity(count);
    for n in 0..WARMUP {
        write_once(conn, n as i64).await?;
    }
    for n in 0..count {
        samples.push(write_once(conn, (WARMUP + n) as i64).await?);
    }
    Ok(samples)
}

async fn concurrent_reads(handle: &Handle) -> std::result::Result<Vec<f64>, String> {
    let mut joins = Vec::with_capacity(CONCURRENT);
    for _ in 0..CONCURRENT {
        let handle = handle.clone();
        joins.push(tokio::spawn(async move { read_once(handle.conn()).await }));
    }
    let mut samples = Vec::with_capacity(CONCURRENT);
    for join in joins {
        samples.push(join.await.map_err(|err| err.to_string())??);
    }
    Ok(samples)
}

fn line(kind: &str, reads: &Sample, writes: &Sample, concurrent: &Sample) {
    println!(
        "company-record-session {kind} read_p50={:.3} read_p95={:.3} write_p50={:.3} write_p95={:.3} concurrent_p50={:.3} concurrent_p95={:.3}",
        reads.p50, reads.p95, writes.p50, writes.p95, concurrent.p50, concurrent.p95
    );
}

/// The record session, entered with the token from sign-in, against the
/// editor handle. Prints p50 and p95 in milliseconds. The numbers decide
/// whether the company rule moves into the database; the test itself records
/// that the rule holds and that both paths finish.
#[tokio::test]
async fn a_record_session_costs_what_it_costs_against_the_editor() -> Result<()> {
    let root = workspace().await?;
    root.conn()
        .query(SCHEMA)
        .await
        .map_err(AppError::from)?
        .check()
        .map_err(AppError::from)?;

    let editor = root.own_session().await?;
    editor
        .conn()
        .signin(surrealdb::opt::auth::Database {
            namespace: NS.into(),
            database: DB_NAME.into(),
            username: "request".into(),
            password: EDITOR_PASS.into(),
        })
        .await
        .map_err(AppError::from)?;
    editor
        .conn()
        .use_ns(NS)
        .use_db(DB_NAME)
        .await
        .map_err(AppError::from)?;

    let issuer = root.own_session().await?;
    let issued = issuer
        .conn()
        .signin(surrealdb::opt::auth::Record {
            namespace: NS.into(),
            database: DB_NAME.into(),
            access: "person_session".into(),
            params: serde_json::json!({ "code": "ada" }),
        })
        .await
        .map_err(AppError::from)?;
    let token = issued.access.into_insecure_token();

    let record = root.own_session().await?;
    record
        .conn()
        .authenticate(token)
        .await
        .map_err(AppError::from)?;
    record
        .conn()
        .use_ns(NS)
        .use_db(DB_NAME)
        .await
        .map_err(AppError::from)?;

    let who = run(&record, "RETURN <string>$auth").await;
    assert!(
        matches!(who, Ok(ref rows) if text(rows).contains("person")),
        "the session must be the person record; saw {who:?}"
    );
    let companies = run(&record, "RETURN $auth.companies").await;
    let companies_text = companies
        .as_ref()
        .map(|rows| text(rows))
        .unwrap_or_default();
    assert!(
        companies_text.contains("north"),
        "the record's companies must be visible as $auth.companies; saw {companies:?}"
    );

    let mine = run(&record, "SELECT * FROM invoice").await;
    let mine_text = mine.as_ref().map(|rows| text(rows)).unwrap_or_default();
    assert!(
        mine_text.contains("North Mill") && !mine_text.contains("South Mill"),
        "without an application filter the session still returns no other company; saw {mine:?}"
    );
    let as_editor = run(&editor, "SELECT * FROM invoice").await;
    let editor_text = as_editor
        .as_ref()
        .map(|rows| text(rows))
        .unwrap_or_default();
    assert!(
        editor_text.contains("North Mill") && editor_text.contains("South Mill"),
        "the editor handle must still see both companies, or the comparison is not against today's bypass; saw {as_editor:?}"
    );

    let mut editor_reads = many_reads(editor.conn(), READS)
        .await
        .expect("editor reads");
    let mut editor_writes = many_writes(editor.conn(), WRITES)
        .await
        .expect("editor writes");
    let mut record_reads = many_reads(record.conn(), READS)
        .await
        .expect("record reads");
    let mut record_writes = many_writes(record.conn(), WRITES)
        .await
        .expect("record writes");
    let mut editor_concurrent = concurrent_reads(&editor).await.expect("editor concurrency");
    let mut record_concurrent = concurrent_reads(&record).await.expect("record concurrency");

    let editor_read = sample(&mut editor_reads);
    let editor_write = sample(&mut editor_writes);
    let editor_at_once = sample(&mut editor_concurrent);
    let record_read = sample(&mut record_reads);
    let record_write = sample(&mut record_writes);
    let record_at_once = sample(&mut record_concurrent);
    line("editor", &editor_read, &editor_write, &editor_at_once);
    line("record", &record_read, &record_write, &record_at_once);
    let added_read = record_read.p95 - editor_read.p95;
    let added_write = record_write.p95 - editor_write.p95;
    let added_concurrent = record_at_once.p95 - editor_at_once.p95;
    println!(
        "company-record-session added read_p95={added_read:.3} write_p95={added_write:.3} concurrent_p95={added_concurrent:.3}"
    );
    Ok(())
}
