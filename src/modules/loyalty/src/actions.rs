//! The loyalty programs, their cards and codes, and the two ways a customer
//! meets them: a document is discounted, or a card earns points.

use rust_decimal::Decimal;
use xlarge_platform::error::{AppError, Result};

use xlarge_module_sales::published::minor_of;

pub const PROGRAM_FIELDS: &str = "record::id(id) AS id, \
     record::id(company ?? type::record('company', 'the')) AS company, code, name, kind, active, \
     points_per_kurus, percent, buy_qty, get_qty, \
     IF product = NONE THEN NONE ELSE record::id(product) END AS product, version";

const RULE_FIELDS: &str = "record::id(id) AS id, record::id(program) AS program, \
     program.name AS program_name, name, kind, min_spend_kurus, points, percent, active, version";

const REWARD_FIELDS: &str = "record::id(id) AS id, record::id(program) AS program, \
     program.name AS program_name, name, kind, points_cost, percent, amount_kurus, \
     IF product = NONE THEN NONE ELSE record::id(product) END AS product, active, version";

const CARD_FIELDS: &str = "record::id(id) AS id, \
     record::id(company ?? type::record('company', 'the')) AS company, code, record::id(program) AS program, \
     program.name AS program_name, \
     IF partner = NONE THEN NONE ELSE record::id(partner) END AS partner, \
     IF partner = NONE THEN NONE ELSE partner.name END AS partner_name, \
     kind, active, points, balance_kurus, version";

const CODE_FIELDS: &str = "record::id(id) AS id, \
     record::id(company ?? type::record('company', 'the')) AS company, code, record::id(program) AS program, \
     program.name AS program_name, \
     IF partner = NONE THEN NONE ELSE record::id(partner) END AS partner, \
     IF partner = NONE THEN NONE ELSE partner.name END AS partner_name, \
     percent, single_use, used_on, active, version";

const HISTORY_FIELDS: &str = "record::id(id) AS id, record::id(program) AS program, \
     program.name AS program_name, \
     IF card = NONE THEN NONE ELSE record::id(card) END AS card, \
     IF card = NONE THEN NONE ELSE card.code END AS card_code, \
     IF code = NONE THEN NONE ELSE record::id(code) END AS code, \
     IF code = NONE THEN NONE ELSE code.code END AS code_text, \
     kind, points, amount_kurus, document_kind, document, at, \
     IF by = NONE THEN NONE ELSE record::id(by) END AS by";

const GIFT_CARD: &str = "gift_card";
const EWALLET: &str = "ewallet";
const POINTS: &str = "points";

fn stale(id: &str) -> AppError {
    AppError::new("loyalty.stale")
        .with("id", id)
        .on_field("version")
}

/// A percent of a whole-minor-unit amount, half up, as whole minor units.
fn percent_of_minor(minor: i64, percent: Decimal) -> Result<i64> {
    let raw = Decimal::from(minor)
        .checked_mul(percent)
        .and_then(|amount| amount.checked_div(Decimal::ONE_HUNDRED))
        .ok_or_else(|| AppError::new("sales.amount_too_large"))?;
    minor_of(raw, 0)
}

fn bare(id: &str) -> &str {
    id.rsplit(':').next().unwrap_or(id)
}

fn kind_ok(kind: &str) -> bool {
    ["points", "buy_x_get_y", "discount", GIFT_CARD, EWALLET].contains(&kind)
}

mod cards;
mod document;
mod doors;
mod programs;

pub use cards::{
    card, card_by_code, cards, code, code_by_text, codes, history, issue_card, issue_code, top_up,
};
pub(crate) use document::document_company;
pub use document::{apply, earn, redeem_reward, reward};
pub use doors::{SUBJECTS, definitions, seed};
pub use programs::{
    add_program, add_reward, add_rule, change_program, program, programs, rewards, rules,
};
