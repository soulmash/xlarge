+++
id = "expense.about"
module = "expense"
lang = "en"
title = "Expenses: claims with their receipts, approved by another and paid"
screens = ["expense.list", "expense.review", "expense.claim", "expense.line", "expense.categories", "expense.category"]
asks = ["claim my taxi and hotel", "why can't I approve my own claim", "read a receipt for me", "where does an expense post"]
+++
An **expense claim** is what you paid for the business out of your own pocket in one month, asked back: each expense a day, a category, the amount paid with its VAT, a note and the receipt. Each company numbers its own, like MSR-2026-0001, and a claim goes from draft to waiting for approval, then approved, then paid.

## How to do it
1. Open **My expenses** in the **Account** group and press **New claim**. Say **What for** and the **Month**, and press **New claim**.
2. On the claim's screen press **Add an expense**: the **Day**, the **Category**, the **Amount paid** with VAT inside, the **VAT** rate, a **Note** and the **Receipt**'s photo or PDF. Add as many as there are.
3. Where the workspace has an assistant, **Read a receipt** takes the receipt's photo and writes the expense for you: the day, the amount and the VAT it found, marked **Read from the receipt**. Open it and check them; changing anything takes the mark off.
4. Press **Submit**. From then on its expenses no longer change, and the managers are told.
5. A manager or the owner opens **Expense claims** in the **Commercial** group, opens the claim and presses **Approve**, or **Send back** with a **Reason**. A claim sent back is a draft again: put it right and submit it again.
6. Once the money is paid, they press **Record as paid** and give the account it was paid from: 100 for the cash, 102 for the bank.

## Good to know
- Nobody approves their own claim, a manager's or the owner's included: somebody else does.
- Approved, each category's expenses go to its own account (770 unless the owner says otherwise in **Expense categories**), the VAT to 191, and what is owed to you to 335. Paid, 335 is cleared against the account it was paid from. The entries reach the journal with the night's posting run.
- Nothing is paid from here: **Record as paid** says the business paid, by the bank or in cash.
- A claim is never deleted, and a paid one is kept as it is. A note on an expense is yours, and goes with your account if it is erased.
- A manager re-invoices an approved or paid claim to a customer. Each expense becomes a line on that customer's open sales order (confirmed, and not yet invoiced). Several open orders ask which one. When there is no open order, the lines go on a new draft invoice. The line's amount is the expense without VAT, and its VAT is the category's re-invoice product. Set **Re-invoice product** on the category first. The VAT can still be changed on the sales line. A second click writes nothing more.
