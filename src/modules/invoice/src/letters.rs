//! A letter a product sends when an invoice names it (spec 178, A29).
//!
//! The words are the workspace's. `{number}` becomes the invoice number and
//! `{product}` the product's code. Issuing queues the letter once for each
//! such product on that invoice. A second pass finds the mark and queues
//! nothing. A customer with no e-mail, or a product with no letter, changes
//! nothing about the issue.

use serde::{Deserialize, Serialize};
use surrealdb::types::SurrealValue;
use xlarge_platform::context::Ctx;
use xlarge_platform::db::Handle;
use xlarge_platform::error::{AppError, Result};
use xlarge_platform::outgoing::{self, Outgoing};
use xlarge_platform::registry::{ActionDef, ActionKind};

use crate::model::Invoice;

/// A product letter's kind in the outbox.
pub const KIND: &str = "invoice.product_letter";

const FIELDS: &str = "subject, body, record::id(product) AS product";

/// The letter saved on one product.
#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct ProductLetter {
    pub product: String,
    pub subject: String,
    pub body: String,
}

/// What a caller saves. `product` is the code or the id.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct LetterDraft {
    pub product: String,
    pub subject: String,
    pub body: String,
}

/// Which product's letter to read.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct LetterAsk {
    product: String,
}

#[derive(Debug, Deserialize, SurrealValue)]
struct Mark {
    id: String,
}

fn words(text: &str, limit: usize, code: &str, field: &str) -> Result<String> {
    let text = text.trim();
    if text.is_empty() || text.chars().count() > limit {
        Err(AppError::new(code).on_field(field))
    } else {
        Ok(text.to_string())
    }
}

async fn product_id(handle: &Handle, named: &str) -> Result<String> {
    let named = named.trim();
    if let Some(found) = xlarge_module_products::published::by_sku(handle, named).await? {
        return Ok(found.id);
    }
    if let Some(found) = xlarge_module_products::published::by_id(handle, named).await? {
        return Ok(found.id);
    }
    Err(AppError::not_found("invoice.no_such_product").on_field("product"))
}

/// The letter on a product, if one was saved.
pub async fn get(handle: &Handle, product: &str) -> Result<Option<ProductLetter>> {
    let id = product_id(handle, product).await?;
    let mut response = handle
        .conn()
        .query(format!(
            "SELECT {FIELDS} FROM invoice_product_letter
             WHERE product = type::record('product', $id) LIMIT 1"
        ))
        .bind(("id", id))
        .await
        .map_err(AppError::from)?;
    let rows: Vec<ProductLetter> = response.take(0).map_err(AppError::from)?;
    Ok(rows.into_iter().next())
}

/// Save the letter, replacing the one the product had.
pub async fn set(handle: &Handle, draft: LetterDraft) -> Result<ProductLetter> {
    let id = product_id(handle, &draft.product).await?;
    let subject = words(&draft.subject, 200, "invoice.letter_subject", "subject")?;
    let body = words(&draft.body, 4000, "invoice.letter_body", "body")?;
    handle
        .guarded(
            "DELETE invoice_product_letter WHERE product = type::record('product', $id);
             CREATE type::record('invoice_product_letter', $id) SET
                 product = type::record('product', $id),
                 subject = $subject, body = $body;",
        )
        .bind("id", id.clone())
        .bind("subject", subject)
        .bind("body", body)
        .run()
        .await?;
    get(handle, &id)
        .await?
        .ok_or_else(|| AppError::internal("invoice.letter_not_marked"))
}

fn fill(text: &str, number: &str, sku: &str) -> String {
    text.replace("{number}", number).replace("{product}", sku)
}

async fn marked(handle: &Handle, invoice: &str, product: &str) -> Result<bool> {
    let mut response = handle
        .conn()
        .query(
            "SELECT record::id(id) AS id FROM invoice_product_sent
             WHERE invoice = type::record('invoice', $invoice)
               AND product = type::record('product', $product)
             LIMIT 1",
        )
        .bind(("invoice", invoice.to_string()))
        .bind(("product", product.to_string()))
        .await
        .map_err(AppError::from)?;
    let rows: Vec<Mark> = response.take(0).map_err(AppError::from)?;
    Ok(!rows.is_empty())
}

async fn write_mark(
    handle: &Handle,
    invoice: &str,
    product: &str,
    partner: &str,
    address: &str,
    mail: &str,
) -> Result<()> {
    let id = xlarge_platform::ids::new_id();
    handle
        .guarded(
            "CREATE type::record('invoice_product_sent', $id) SET
                 invoice = type::record('invoice', $invoice),
                 product = type::record('product', $product),
                 partner = type::record('partner', $partner),
                 address = $address, mail = $mail;",
        )
        .bind("id", id)
        .bind("invoice", invoice.to_string())
        .bind("product", product.to_string())
        .bind("partner", partner.to_string())
        .bind("address", address.to_string())
        .bind("mail", mail.to_string())
        .run()
        .await?;
    Ok(())
}

/// Queue each product's letter once for this issued invoice.
pub async fn on_issued(ctx: &Ctx, invoice: &Invoice) -> Result<()> {
    let Some(number) = invoice.row.number.as_deref() else {
        return Ok(());
    };
    let handle = ctx.handle();
    let mut skus = Vec::new();
    for line in &invoice.lines {
        if let Some(sku) = line.row.product.clone()
            && !skus.iter().any(|kept| kept == &sku)
        {
            skus.push(sku);
        }
    }
    if skus.is_empty() {
        return Ok(());
    }
    let fiscal = xlarge_module_partners::published::fiscal_of(handle, &invoice.row.partner).await?;
    let address = fiscal
        .as_ref()
        .and_then(|row| row.email.as_deref())
        .map(str::trim)
        .filter(|email| !email.is_empty())
        .map(str::to_string);
    let Some(address) = address else {
        return Ok(());
    };
    for sku in skus {
        let Some(product) = xlarge_module_products::published::by_sku(handle, &sku).await? else {
            continue;
        };
        let Some(letter) = get(handle, &product.id).await? else {
            continue;
        };
        if marked(handle, &invoice.row.id, &product.id).await? {
            continue;
        }
        let about = format!("invoice:{}:product:{}", invoice.row.id, product.id);
        let queued = outgoing::queue(
            ctx,
            Outgoing {
                kind: KIND.into(),
                about: about.clone(),
                address: address.clone(),
                subject: fill(&letter.subject, number, &sku),
                body: fill(&letter.body, number, &sku),
                files: Vec::new(),
                draft: false,
                for_whom: Some(format!("partner:{}", invoice.row.partner)),
            },
        )
        .await?;
        let mail = match queued {
            Some(mail) => mail.id,
            None => {
                if marked(handle, &invoice.row.id, &product.id).await? {
                    continue;
                }
                let listing =
                    outgoing::page(handle, &xlarge_platform::page::Page::default()).await?;
                listing
                    .rows
                    .into_iter()
                    .find(|mail| mail.kind == KIND && mail.about == about)
                    .map(|mail| mail.id)
                    .ok_or_else(|| AppError::internal("invoice.letter_not_marked"))?
            }
        };
        write_mark(
            handle,
            &invoice.row.id,
            &product.id,
            &invoice.row.partner,
            &address,
            &mail,
        )
        .await?;
    }
    Ok(())
}

pub fn definitions() -> Vec<ActionDef> {
    vec![
        ActionDef {
            name: "invoice.product_letter",
            permission: "invoice.read",
            kind: ActionKind::Read,
            confirm: false,
            script_safe: true,
            summary: "The letter saved on a product",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let ask: LetterAsk = xlarge_platform::wire::read(input)?;
                    let letter = get(ctx.handle(), &ask.product).await?;
                    serde_json::to_value(letter)
                        .map_err(|_| AppError::internal("action.bad_output"))
                })
            },
        },
        ActionDef {
            name: "invoice.set_product_letter",
            permission: "invoice.write",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "Save the letter a product sends when an invoice names it",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let draft: LetterDraft = xlarge_platform::wire::read(input)?;
                    let letter = set(ctx.handle(), draft).await?;
                    serde_json::to_value(letter)
                        .map_err(|_| AppError::internal("action.bad_output"))
                })
            },
        },
    ]
}
