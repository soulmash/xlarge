//! The account an e-invoice tells the customer to pay.
//!
//! Peppol, XRechnung, CII and Factur-X name the seller's IBAN. It is the
//! company's own bank account, which only `bank.admin` adds, behind the money
//! gate, and it is copied onto the invoice when it is issued. A partner's
//! account, which any `partners.write` holder adds, is never the seller's.
#![cfg(test)]

use crate::gate_walks::{call, issued_invoice};
use crate::supplier_bank_walks::approve;
use crate::walk_helpers::*;

const SELLER_TAX: &str = "1234567890";
/// The company's account, added by the owner.
const COMPANY: &str = "TR330006100519786457841326";
/// An account typed on a partner. It sorts before the company's.
const PARTNER: &str = "DE89370400440532013000";
/// A partner account typed after the issue. It sorts first of all.
const FIRST: &str = "AL47212110090000000235698741";
/// A second account of the company, added after the invoice was issued.
const LATER: &str = "TR320010009999901234567890";

const FILES: [&str; 5] = [
    "invoice.peppol",
    "invoice.cii",
    "invoice.xrechnung_ubl",
    "invoice.xrechnung_cii",
    "invoice.facturx",
];

async fn files_of(fixture: &Fixture, token: &str, invoice: &serde_json::Value) -> Vec<String> {
    let mut written = Vec::new();
    for action in FILES {
        let file = call(
            fixture,
            token,
            action,
            serde_json::json!({ "id": invoice["id"] }),
        )
        .await;
        written.push(
            file["printed"]["xml"]
                .as_str()
                .unwrap_or_else(|| panic!("{action}: {file}"))
                .to_string(),
        );
    }
    written
}

/// Another invoice to a partner already written, issued.
async fn issued_to(
    fixture: &Fixture,
    owner: &str,
    partner: &serde_json::Value,
) -> serde_json::Value {
    let invoice = call(
        fixture,
        owner,
        "invoice.create",
        serde_json::json!({ "partner": partner }),
    )
    .await;
    call(
        fixture,
        owner,
        "invoice.add_line",
        serde_json::json!({ "id": invoice["id"], "description": "Analysis", "qty": "1",
                            "unitPrice": "100", "vatCode": "KDV20" }),
    )
    .await;
    let now = call(
        fixture,
        owner,
        "invoice.invoice",
        serde_json::json!({ "id": invoice["id"] }),
    )
    .await;
    call(
        fixture,
        owner,
        "invoice.issue",
        serde_json::json!({ "id": invoice["id"], "version": now["version"] }),
    )
    .await;
    invoice
}

/// The seller IBAN is the company account the owner added, and it is the one
/// the invoice printed when it was issued. An operator who types an account
/// onto a partner carrying the seller's tax number changes no file, before
/// the issue or after it; neither does a second company account added after
/// the issue.
#[tokio::test]
async fn an_issued_invoice_names_the_company_account_it_was_issued_with() {
    let fixture = ready().await;
    let owner = fixture.owner().await;
    let operator = fixture.joins(Role::Operator).await;
    // An operator records a partner under the seller's tax number, with an
    // account that sorts before the company's.
    let payee = call(
        &fixture,
        &operator,
        "partners.create",
        serde_json::json!({ "name": "ACME Payee", "kind": "supplier", "taxNumber": SELLER_TAX }),
    )
    .await;
    // It waits for a manager's yes; the owner gives it.
    let asked = call(
        &fixture,
        &operator,
        "partners.add_bank",
        serde_json::json!({ "partner": payee["id"], "iban": PARTNER, "bic": "COBADEFFXXX" }),
    )
    .await;
    approve(&fixture, &owner, &asked).await;
    call(
        &fixture,
        &owner,
        "invoice.set_identity",
        serde_json::json!({ "legalName": "ACME", "taxNumber": SELLER_TAX,
                            "address": "Ataturk Cad. 12", "city": "ANKARA" }),
    )
    .await;
    call(
        &fixture,
        &owner,
        "bank.add_account",
        serde_json::json!({ "name": "Main", "bank": "Ziraat",
                            "iban": "TR33 0006 1005 1978 6457 8413 26", "ledgerAccount": "102" }),
    )
    .await;
    let invoice = issued_invoice(&fixture, &owner).await;
    for xml in files_of(&fixture, &owner, &invoice).await {
        assert!(
            xml.contains(COMPANY),
            "the company account is not named: {xml}"
        );
        assert!(
            !xml.contains(PARTNER),
            "a partner account became the seller's: {xml}"
        );
        assert!(
            !xml.contains("COBADEFFXXX"),
            "a partner BIC became the seller's: {xml}"
        );
    }

    // After the issue, another partner account that sorts first.
    let asked = call(
        &fixture,
        &operator,
        "partners.add_bank",
        serde_json::json!({ "partner": payee["id"], "iban": FIRST }),
    )
    .await;
    approve(&fixture, &owner, &asked).await;
    for xml in files_of(&fixture, &operator, &invoice).await {
        assert!(
            xml.contains(COMPANY),
            "the company account was replaced: {xml}"
        );
        assert!(
            !xml.contains(FIRST),
            "a partner account became the seller's: {xml}"
        );
    }

    // A second company account after the issue: the issued invoice keeps the
    // account it printed. A new invoice does not guess between two.
    call(
        &fixture,
        &owner,
        "bank.add_account",
        serde_json::json!({ "name": "Second", "bank": "Ziraat", "iban": LATER, "ledgerAccount": "102" }),
    )
    .await;
    for xml in files_of(&fixture, &owner, &invoice).await {
        assert!(
            xml.contains(COMPANY),
            "an issued invoice changed its account: {xml}"
        );
        assert!(!xml.contains(LATER), "{xml}");
    }
    let first = call(
        &fixture,
        &owner,
        "invoice.invoice",
        serde_json::json!({ "id": invoice["id"] }),
    )
    .await;
    let next = issued_to(&fixture, &owner, &first["partner"]).await;
    for xml in files_of(&fixture, &owner, &next).await {
        assert!(!xml.contains(PARTNER) && !xml.contains(FIRST), "{xml}");
        assert!(
            !xml.contains(COMPANY) && !xml.contains(LATER),
            "two accounts, one guessed: {xml}"
        );
    }
}
