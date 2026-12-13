//! Banks and cheques as they cross the wire (spec 028).

use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use surrealdb::types::SurrealValue;

#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct Account {
    pub id: String,
    /// The company this account belongs to. `the` for a row written before
    /// the field (spec 189).
    pub company: String,
    pub name: String,
    pub bank: String,
    /// Without spaces, in capitals: `TR330006100519786457841326`.
    pub iban: String,
    pub currency: String,
    /// The ledger account its money sits in: `102.01`.
    pub ledger_account: String,
    pub prenumbered_cheques: bool,
    pub next_cheque_number: i64,
    pub cheque_date_top: i64,
    pub cheque_date_left: i64,
    pub cheque_payee_top: i64,
    pub cheque_payee_left: i64,
    pub cheque_amount_top: i64,
    pub cheque_amount_left: i64,
    pub cheque_words_top: i64,
    pub cheque_words_left: i64,
    pub cheque_memo_top: i64,
    pub cheque_memo_left: i64,
    pub cheque_print_stub: bool,
    pub archived: bool,
    pub version: i64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChequeSettingsChange {
    pub id: String,
    pub version: i64,
    pub prenumbered_cheques: bool,
    #[serde(deserialize_with = "xlarge_platform::wire::whole")]
    pub next_cheque_number: i64,
    #[serde(deserialize_with = "xlarge_platform::wire::whole")]
    pub cheque_date_top: i64,
    #[serde(deserialize_with = "xlarge_platform::wire::whole")]
    pub cheque_date_left: i64,
    #[serde(deserialize_with = "xlarge_platform::wire::whole")]
    pub cheque_payee_top: i64,
    #[serde(deserialize_with = "xlarge_platform::wire::whole")]
    pub cheque_payee_left: i64,
    #[serde(deserialize_with = "xlarge_platform::wire::whole")]
    pub cheque_amount_top: i64,
    #[serde(deserialize_with = "xlarge_platform::wire::whole")]
    pub cheque_amount_left: i64,
    #[serde(deserialize_with = "xlarge_platform::wire::whole")]
    pub cheque_words_top: i64,
    #[serde(deserialize_with = "xlarge_platform::wire::whole")]
    pub cheque_words_left: i64,
    #[serde(deserialize_with = "xlarge_platform::wire::whole")]
    pub cheque_memo_top: i64,
    #[serde(deserialize_with = "xlarge_platform::wire::whole")]
    pub cheque_memo_left: i64,
    pub cheque_print_stub: bool,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PrintPrenumbered {
    pub id: String,
    #[serde(default)]
    pub cheques: Vec<String>,
    #[serde(default)]
    pub first_number: Option<String>,
    #[serde(default)]
    pub language: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VoidLeaf {
    pub id: String,
    pub number: String,
    #[serde(default)]
    pub language: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewAccount {
    pub name: String,
    pub bank: String,
    pub iban: String,
    #[serde(default)]
    pub currency: Option<String>,
    pub ledger_account: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AccountChange {
    pub id: String,
    pub version: i64,
    pub name: String,
    pub bank: String,
    pub ledger_account: String,
    #[serde(default)]
    pub archived: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct Line {
    pub id: String,
    /// The account's company, copied onto the line (spec 189).
    pub company: String,
    /// The bank account, by its IBAN: what a statement file names it by.
    pub account: String,
    pub account_name: String,
    pub currency: String,
    pub bank_id: Option<String>,
    pub day: String,
    pub amount: Decimal,
    /// `in` or `out`.
    pub direction: String,
    pub description: String,
    pub counterparty: Option<String>,
    pub balance: Option<Decimal>,
    /// `open`, `matched` or `ignored`.
    pub state: String,
    pub invoice: Option<String>,
    pub payment: Option<String>,
    pub decided_by: Option<String>,
    pub version: i64,
    /// Open: it may be matched or set aside.
    pub open: bool,
    /// Set aside: it may be opened again.
    pub ignored: bool,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewLine {
    /// The bank account: its IBAN, its id, or its name when one account has
    /// it.
    pub account: String,
    /// The bank's own id for the line, when its statement gives one.
    #[serde(default)]
    pub bank_id: Option<String>,
    pub day: String,
    /// Money in is above nought, money out below — or above nought with
    /// `direction` saying which.
    pub amount: Decimal,
    #[serde(default)]
    pub direction: Option<String>,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub counterparty: Option<String>,
    /// The bank's running balance after the line, when its statement gives one.
    #[serde(default)]
    pub balance: Option<Decimal>,
}

/// An open invoice a line may pay, and how well it fits.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Suggestion {
    pub id: String,
    pub line: String,
    pub invoice: String,
    pub number: Option<String>,
    pub customer_name: String,
    /// The line's and the invoice's currency, which are the same.
    pub currency: String,
    pub open: Decimal,
    /// From 0 to 100: the amount is the same; the rest is how close the
    /// counterparty's name is to the customer's.
    pub score: i64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Matching {
    /// The line, by id.
    pub id: String,
    pub version: i64,
    /// The invoice it pays.
    pub invoice: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct At {
    pub id: String,
    pub version: i64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BulkMatching {
    /// The least score a suggestion needs to be confirmed, from 0 to 100.
    #[serde(deserialize_with = "xlarge_platform::wire::whole")]
    pub min_score: i64,
}

/// How many lines are which, worked out (docs/invariants.md 462).
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Summary {
    pub open: i64,
    pub matched: i64,
    pub ignored: i64,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LineFilter {
    #[serde(default)]
    pub state: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ById {
    pub id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct Cheque {
    pub id: String,
    /// The company this cheque belongs to (spec 189).
    pub company: String,
    /// `received` or `issued`.
    pub kind: String,
    pub partner: Option<String>,
    pub partner_name: Option<String>,
    pub bank: String,
    /// The bank account whose prenumbered book this cheque prints from.
    #[serde(default)]
    pub account: Option<String>,
    pub number: String,
    pub amount: Decimal,
    pub currency: String,
    pub due_on: String,
    pub state: String,
    pub note: Option<String>,
    pub version: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct ChequeLeaf {
    pub id: String,
    pub company: String,
    pub account: String,
    pub cheque: Option<String>,
    pub number: String,
    pub state: String,
    pub version: i64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewCheque {
    pub kind: String,
    #[serde(default)]
    pub partner: Option<String>,
    pub bank: String,
    /// The company's bank account when this cheque prints from its cheque book.
    #[serde(default)]
    pub account: Option<String>,
    /// Empty on an issued cheque: the next number of the workspace series.
    #[serde(default)]
    pub number: String,
    pub amount: Decimal,
    #[serde(default)]
    pub currency: Option<String>,
    pub due_on: String,
    #[serde(default)]
    pub note: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChequeMove {
    pub id: String,
    pub version: i64,
    /// The state the person saw it in; the one read now when not said, the
    /// version guarding it either way.
    #[serde(default)]
    pub from: Option<String>,
    pub to: String,
}

/// One state of the portfolio: how many cheques and what they come to,
/// worked out (docs/invariants.md 464).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChequeTotal {
    pub id: String,
    pub kind: String,
    pub state: String,
    pub currency: String,
    pub count: i64,
    pub total: Decimal,
}

/// One suggestion, as its own screen shows it: the line and the invoice.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Proposed {
    pub id: String,
    pub line: String,
    pub version: i64,
    pub day: String,
    pub amount: rust_decimal::Decimal,
    /// The statement line's currency, and the invoice's.
    pub currency: String,
    pub counterparty: Option<String>,
    pub invoice: String,
    pub number: Option<String>,
    pub customer_name: String,
    pub score: i64,
}

/// A reconciliation rule: description text, amount, or both, point at a
/// ledger account and a partner (spec 178).
#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct ReconcileRule {
    pub id: String,
    /// The company this rule belongs to (spec 189).
    pub company: String,
    pub name: String,
    pub text: Option<String>,
    pub amount: Option<Decimal>,
    pub direction: Option<String>,
    pub account: String,
    pub partner: Option<String>,
    pub partner_name: Option<String>,
    pub archived: bool,
    pub version: i64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewRule {
    pub name: String,
    #[serde(default)]
    pub text: Option<String>,
    #[serde(default)]
    pub amount: Option<Decimal>,
    #[serde(default)]
    pub direction: Option<String>,
    pub account: String,
    #[serde(default)]
    pub partner: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RuleChange {
    pub id: String,
    pub version: i64,
    pub name: String,
    #[serde(default)]
    pub text: Option<String>,
    #[serde(default)]
    pub amount: Option<Decimal>,
    #[serde(default)]
    pub direction: Option<String>,
    pub account: String,
    #[serde(default)]
    pub partner: Option<String>,
    #[serde(default)]
    pub archived: bool,
}

/// A rule an open line fits. The id is `line#rule`; confirming it records
/// the account and the partner.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RuleProposal {
    pub id: String,
    pub line: String,
    pub rule: String,
    pub name: String,
    pub account: String,
    pub partner: Option<String>,
    pub partner_name: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct Reconciliation {
    pub id: String,
    /// The line's company (spec 189).
    pub company: String,
    pub line: String,
    pub rule: String,
    pub account: String,
    pub partner: Option<String>,
    pub partner_name: Option<String>,
    pub confirmed_by: Option<String>,
    pub version: i64,
}

/// A statement file: `csv`, `camt.053` or `mt940`, and the account it loads onto.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StatementFile {
    pub account: String,
    pub format: String,
    pub text: String,
}

/// Pay another company's supplier invoice from this company's bank (spec 189).
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewIntercompanyPayment {
    /// The bank account the money leaves, by its id.
    pub account: String,
    /// The other company's supplier invoice.
    pub invoice: String,
    pub amount: Decimal,
    pub paid_on: String,
    #[serde(default)]
    pub reference: Option<String>,
}
