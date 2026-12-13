//! A rich-text field is stored clean and read clean (spec 178, spec 179).

use serde_json::{Value, json};
use xlarge_platform::context::Ctx;
use xlarge_platform::db::{Db, TenantId};
use xlarge_platform::error::Result;
use xlarge_platform::fields::{self, Kind, NewField};
use xlarge_platform::files::Store;
use xlarge_platform::identity;
use xlarge_platform::tenant::{self, NewTenant};

fn note_kinds() -> &'static [Kind] {
    &[Kind {
        kind: "note",
        module: "activities",
    }]
}

fn dirty() -> &'static str {
    concat!(
        r#"<p onclick="alert(1)">Hello</p>"#,
        "<script>alert(1)</script>",
        r#"<a href="javascript:alert(1)">go</a>"#,
    )
}

fn assert_clean(label: &str, text: &str) {
    let lower = text.to_lowercase();
    assert!(!lower.contains("<script"), "{label}: {text}");
    assert!(!lower.contains("onclick"), "{label}: {text}");
    assert!(!lower.contains("javascript:"), "{label}: {text}");
    assert!(text.contains("Hello"), "{label}: {text}");
}

async fn workspace() -> Result<Ctx> {
    let _ = fields::definitions(fields::Build { kinds: note_kinds });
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
    Ctx::system(&db, &Store::in_memory(), "acme").await
}

async fn stored_body(ctx: &Ctx) -> Result<String> {
    let mut response = ctx
        .handle()
        .conn()
        .query("SELECT values FROM custom_value WHERE kind = $kind AND record = $record")
        .bind(("kind", "note".to_string()))
        .bind(("record", "n1".to_string()))
        .await
        .map_err(xlarge_platform::error::AppError::from)?;
    let rows: Vec<Value> = response
        .take(0)
        .map_err(xlarge_platform::error::AppError::from)?;
    Ok(rows
        .first()
        .and_then(|row| row.get("values"))
        .and_then(|values| values.get("body"))
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string())
}

#[tokio::test]
async fn a_script_an_event_and_a_javascript_link_do_not_survive_a_save_and_a_read() -> Result<()> {
    let ctx = workspace().await?;
    fields::define(
        ctx.handle(),
        NewField {
            kind: "note".into(),
            key: "body".into(),
            label: "Body".into(),
            shape: "html".into(),
            choices: None,
            searched: false,
            personal: false,
            rule: None,
            position: None,
        },
    )
    .await?;
    // The value hangs off a record. One that is not there is refused.
    ctx.handle()
        .conn()
        .query("CREATE note:n1 SET title = 'one'")
        .await
        .and_then(|response| response.check())
        .map_err(xlarge_platform::error::AppError::from)?;

    let saved = fields::set(
        &ctx,
        json!({
            "id": "note:n1",
            "version": 0,
            "body": dirty(),
        }),
    )
    .await?;
    let saved = saved["body"].as_str().expect("the saved text");
    assert_clean("saved", saved);

    let kept = stored_body(&ctx).await?;
    assert_clean("stored", &kept);
    assert_eq!(kept, saved);

    let drawn = fields::shown(&ctx, "note", "n1").await?;
    let drawn = drawn["record"]["body"].as_str().expect("the drawn text");
    assert_clean("read", drawn);
    assert_eq!(drawn, saved);

    // A value written past the product is still cleaned before a screen sees it.
    ctx.handle()
        .guarded(
            "UPDATE custom_value SET values = $values, version = version + 1
             WHERE kind = $kind AND record = $record",
        )
        .bind("values", json!({ "body": dirty() }))
        .bind("kind", "note")
        .bind("record", "n1")
        .run()
        .await?;
    let poisoned = stored_body(&ctx).await?;
    assert!(
        poisoned.to_lowercase().contains("<script"),
        "the row was not poisoned: {poisoned}"
    );
    let drawn = fields::shown(&ctx, "note", "n1").await?;
    let drawn = drawn["record"]["body"]
        .as_str()
        .expect("drawn after a raw write");
    assert_clean("drawn", drawn);
    Ok(())
}

#[tokio::test]
async fn a_value_on_a_missing_record_is_refused_and_leaves_no_row() -> Result<()> {
    let ctx = workspace().await?;
    fields::define(
        ctx.handle(),
        NewField {
            kind: "note".into(),
            key: "body".into(),
            label: "Body".into(),
            shape: "text".into(),
            choices: None,
            searched: false,
            personal: false,
            rule: None,
            position: None,
        },
    )
    .await?;

    let err = fields::set(
        &ctx,
        json!({
            "id": "note:missing",
            "version": 0,
            "body": "hello",
        }),
    )
    .await
    .expect_err("a record that is not there");
    assert_eq!(err.code, "fields.no_such_record");

    let mut response = ctx
        .handle()
        .conn()
        .query("SELECT id FROM custom_value WHERE kind = 'note' AND record = 'missing'")
        .await
        .map_err(xlarge_platform::error::AppError::from)?;
    let rows: Vec<Value> = response
        .take(0)
        .map_err(xlarge_platform::error::AppError::from)?;
    assert!(rows.is_empty(), "an orphan was written: {rows:?}");
    Ok(())
}

#[test]
fn the_editor_draws_an_html_field_from_the_cleaned_value() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let web = root.join("../apps/web/src");
    let mut client = std::fs::read_to_string(web.join("renderer.tsx")).expect("client");
    // The components split out of it (spec 213, 1D) are the same drawing layer.
    for part in std::fs::read_dir(web.join("components")).expect("components") {
        client += &std::fs::read_to_string(part.expect("component").path()).expect("component");
    }
    assert!(client.contains("function HtmlBox"));
    assert!(client.contains("p().input === \"html\""));
    assert!(client.contains("shape.format === \"html\""));
    assert!(client.contains("the server stripped a script"));
}
