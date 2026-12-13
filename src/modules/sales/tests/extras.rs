//! Extra PDF pages on a printed quote (spec 178, A41): uploaded files are
//! appended in the order they were given, and a sent quote does not take more.

use rust_decimal::Decimal;
use xlarge_module_sales::actions;
use xlarge_module_sales::extras::{self, NewExtraPage, PageOrder};
use xlarge_module_sales::model::{At, NewLine, NewQuote, Quote};
use xlarge_platform::clock::Clock;
use xlarge_platform::context::Ctx;
use xlarge_platform::db::{Db, Handle, TenantId};
use xlarge_platform::error::Result;
use xlarge_platform::files::{self, Store};
use xlarge_platform::identity::{self, NewUser, Role};
use xlarge_platform::report::{self, Column, Paper, Table};
use xlarge_platform::tenant;

struct World {
    ctx: Ctx,
    handle: Handle,
    customer: String,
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
    xlarge_module_uom::migrate(&handle).await?;
    xlarge_module_uom::actions::seed(&handle).await?;
    xlarge_module_tax::migrate(&handle).await?;
    xlarge_module_tax::actions::seed(&handle).await?;
    xlarge_module_currency::migrate(&handle).await?;
    xlarge_module_currency::actions::seed(&handle).await?;
    xlarge_module_products::migrate(&handle).await?;
    xlarge_module_sales::migrate(&handle).await?;
    xlarge_module_sales::extend(&handle).await?;
    xlarge_module_sales::actions::seed(&handle).await?;
    identity::create_user(
        &handle,
        NewUser {
            email: "manager@example.com".into(),
            name: "Manager".into(),
            password: Some("a long enough password".into()),
            role: Role::Manager,
        },
    )
    .await?;
    let grant = identity::sign_in(&handle, "manager@example.com", "a long enough password").await?;
    let ctx = Ctx::open(&db, &Store::in_memory(), "acme", &grant.token).await?;
    let customer = xlarge_module_partners::actions::create(
        &handle,
        serde_json::from_value(serde_json::json!({ "name": "Deniz Su", "kind": "customer" }))
            .expect("a partner"),
    )
    .await?
    .id;
    Ok(World {
        ctx,
        handle,
        customer,
    })
}

fn at(quote: &Quote) -> At {
    At {
        id: quote.row.id.clone(),
        version: quote.row.version,
    }
}

fn one_page(title: &str, paper: Paper) -> Vec<u8> {
    report::to_pdf(
        &Table::new(
            title,
            vec![Column::new("name", "Name")],
            vec![serde_json::json!({ "name": title })],
        )
        .with_paper(paper),
    )
    .expect("a one-page pdf")
}

async fn attach(world: &World, quote: &str, name: &str, bytes: Vec<u8>) -> Result<String> {
    let file = files::attach(
        &world.handle,
        world.ctx.files(),
        world.ctx.tenant(),
        &world.ctx.principal().user,
        files::NewAttachment {
            name,
            content_type: "application/pdf",
            bytes,
            about: Some(format!("quote:{quote}")),
            retention: files::Retention::Ordinary,
        },
    )
    .await?;
    Ok(file.id)
}

/// Two uploaded PDFs are appended in the order they were given, and naming
/// them the other way round prints them the other way round.
#[tokio::test]
async fn extra_pages_are_appended_in_the_order_they_were_given() -> Result<()> {
    let world = ready().await?;
    let mut quote = actions::create(
        &world.ctx,
        NewQuote {
            partner: world.customer.clone(),
            currency: None,
            valid_until: None,
            note: None,
            prepayment_percent: None,
        },
    )
    .await?;
    actions::add_line(
        &world.ctx,
        NewLine {
            id: quote.row.id.clone(),
            version: None,
            panel: None,
            product: None,
            variant: None,
            description: Some("Sampling visit".into()),
            qty: Decimal::ONE,
            unit: None,
            unit_price: Some(Decimal::from(100)),
            discount: None,
            vat_code: Some("KDV20".into()),
        },
    )
    .await?;
    let wide = one_page("EXTRAALPHA", Paper::A4);
    let narrow = one_page("EXTRABETA", Paper::Roll);
    let alpha = attach(&world, &quote.row.id, "alpha.pdf", wide.clone()).await?;
    let beta = attach(&world, &quote.row.id, "beta.pdf", narrow.clone()).await?;
    quote = extras::add(
        &world.ctx,
        NewExtraPage {
            id: quote.row.id.clone(),
            version: quote.row.version,
            file: alpha.clone(),
            position: None,
        },
    )
    .await?;
    quote = extras::add(
        &world.ctx,
        NewExtraPage {
            id: quote.row.id.clone(),
            version: quote.row.version,
            file: beta.clone(),
            position: None,
        },
    )
    .await?;
    let sheet = actions::sheet(&world.ctx, &quote.row.id, None).await?;
    let listed = |sheet: &serde_json::Value| -> Vec<String> {
        sheet["printed"]["extraPages"]
            .as_array()
            .expect("extra pages")
            .iter()
            .map(|id| id.as_str().unwrap_or("").to_string())
            .collect()
    };
    assert_eq!(listed(&sheet), vec![alpha.clone(), beta.clone()]);

    let pages = report::pdf_page_count(&wide)? + report::pdf_page_count(&narrow)?;
    let printed = report::to_pdf(
        &Table::new("Quote", vec![Column::new("name", "Name")], vec![])
            .with_extra_pdfs(vec![wide.clone(), narrow.clone()]),
    )?;
    let alone = report::pdf_page_count(&report::to_pdf(&Table::new(
        "Quote",
        vec![Column::new("name", "Name")],
        vec![],
    ))?)?;
    assert_eq!(report::pdf_page_count(&printed)?, alone + pages);

    let swapped = extras::order(
        &world.ctx,
        PageOrder {
            id: quote.row.id.clone(),
            version: quote.row.version,
            pages: vec![beta.clone(), alpha.clone()],
        },
    )
    .await?;
    let sheet = actions::sheet(&world.ctx, &swapped.row.id, None).await?;
    assert_eq!(listed(&sheet), vec![beta.clone(), alpha.clone()]);
    let other = report::to_pdf(
        &Table::new("Quote", vec![Column::new("name", "Name")], vec![])
            .with_extra_pdfs(vec![narrow, wide]),
    )?;
    assert_ne!(printed, other, "swapping the pages did not change the pdf");

    let refused = extras::order(
        &world.ctx,
        PageOrder {
            id: swapped.row.id.clone(),
            version: swapped.row.version,
            pages: vec![alpha.clone()],
        },
    )
    .await
    .expect_err("a partial order");
    assert_eq!(refused.code, "sales.extra_page_set");

    let sent = actions::send(&world.ctx, at(&swapped)).await?;
    let late = extras::add(
        &world.ctx,
        NewExtraPage {
            id: sent.row.id.clone(),
            version: sent.row.version,
            file: alpha.clone(),
            position: None,
        },
    )
    .await
    .expect_err("a sent quote");
    assert_eq!(late.code, "sales.quote_not_draft");
    let still = actions::sheet(&world.ctx, &sent.row.id, None).await?;
    assert_eq!(listed(&still), vec![beta, alpha]);
    Ok(())
}

/// A file that is not a PDF, and a PDF that is encrypted, are not appended.
#[tokio::test]
async fn a_file_that_is_not_a_readable_pdf_is_refused() -> Result<()> {
    let world = ready().await?;
    let quote = actions::create(
        &world.ctx,
        NewQuote {
            partner: world.customer.clone(),
            currency: None,
            valid_until: None,
            note: None,
            prepayment_percent: None,
        },
    )
    .await?;
    let text = files::attach(
        &world.handle,
        world.ctx.files(),
        world.ctx.tenant(),
        &world.ctx.principal().user,
        files::NewAttachment {
            name: "note.txt",
            content_type: "text/plain",
            bytes: b"not a pdf".to_vec(),
            about: Some(format!("quote:{}", quote.row.id)),
            retention: files::Retention::Ordinary,
        },
    )
    .await?;
    let refused = extras::add(
        &world.ctx,
        NewExtraPage {
            id: quote.row.id.clone(),
            version: quote.row.version,
            file: text.id,
            position: None,
        },
    )
    .await
    .expect_err("not a pdf");
    assert_eq!(refused.code, "sales.extra_page_not_a_pdf");

    let locked = files::attach(
        &world.handle,
        world.ctx.files(),
        world.ctx.tenant(),
        &world.ctx.principal().user,
        files::NewAttachment {
            name: "locked.pdf",
            content_type: "application/pdf",
            bytes: b"%PDF-1.4\n/Encrypt 5 0 R\n<< /Type /Page >>".to_vec(),
            about: Some(format!("quote:{}", quote.row.id)),
            retention: files::Retention::Ordinary,
        },
    )
    .await?;
    let refused = extras::add(
        &world.ctx,
        NewExtraPage {
            id: quote.row.id,
            version: quote.row.version,
            file: locked.id,
            position: None,
        },
    )
    .await
    .expect_err("encrypted");
    assert_eq!(refused.code, "sales.extra_page_unreadable");
    Ok(())
}
