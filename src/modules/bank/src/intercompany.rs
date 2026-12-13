//! Paying another company's supplier invoice from this company's bank
//! (spec 189). The account is this module's. The payment and the books pair
//! are purchase's: bank does not write a journal, and it does not match a
//! statement line across companies.

use xlarge_platform::context::Ctx;
use xlarge_platform::error::{AppError, Result};

use crate::banking;
use crate::model::NewIntercompanyPayment;

/// Company A's bank pays company B's supplier invoice. One intercompany pair.
pub async fn pay(
    ctx: &Ctx,
    input: NewIntercompanyPayment,
) -> Result<xlarge_module_purchase::published::IntercompanyPayment> {
    if !ctx.workspace_has("purchase") {
        return Err(AppError::new("bank.needs_purchase"));
    }
    let account = banking::account(ctx.handle(), &input.account).await?;
    if account.archived {
        return Err(AppError::new("bank.account_archived").on_field("account"));
    }
    xlarge_module_purchase::published::pay_intercompany(
        ctx,
        xlarge_module_purchase::published::IntercompanyPay {
            payer_company: account.company,
            bank_account: account.id,
            ledger_account: account.ledger_account,
            currency: account.currency,
            invoice: input.invoice,
            amount: input.amount,
            paid_on: input.paid_on,
            reference: input.reference,
        },
    )
    .await
}
