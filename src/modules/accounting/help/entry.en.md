+++
id = "accounting.entry"
module = "accounting"
lang = "en"
title = "Writing and reversing a journal entry"
screens = ["accounting.entries", "accounting.entry"]
asks = ["make a manual bookkeeping entry", "undo a wrong journal posting", "add an account to the chart of accounts", "adjust only TFRS IFRS or VUK"]
+++
Issued invoices, payments and returns reach the ledger by themselves. For anything else, such as opening cash or a correction, you write a journal entry by hand.

Every ordinary entry starts as a linked pair with the same lines in **VUK** and **TFRS/IFRS**. An accountant can also use the `accounting.adjust` action to write a balanced adjustment against the base entry in only one of those ledgers. The action requires the ledger, day, reason, a stable retry key and lines typed in whole minor currency units. Retrying the same key returns the same adjustment.

## How to do it
1. In the menu, under **Commercial**, open **Journal** and click **Write an entry**.
2. Enter the **Day** (left empty, it is today) and a **Description**.
3. Choose the **Account debited** and the **Account credited** from the chart, and type the **Amount**.
4. Click **Write an entry** again, then **Yes, go ahead**. The entry goes into the journal with a number like YEV-2026-000001.
5. To correct an entry, open it from the list and click **Reverse**. Give a **Day** and **Why** and confirm: a new entry mirrors every line of the old one.

## Good to know
- A written entry is never changed or deleted; its only correction is a reversal. An entry is reversed once.
- Reversing a base entry reverses its pair. Reversing a ledger adjustment instead creates its opposite entry only in that adjustment's ledger, and requires a reason.
- A ledger adjustment never edits its base or the other ledger. Its reason, author, day, lines and links are written to the audit chain.
- Nothing is written into a closed month; a reversal, too, goes into an open one.
- An entry's screen shows its lines with their debits and credits, who wrote it, and its reversal if it has one.
- The **From** column says whether an entry was written **By hand**, **Posted** from a document, is a **Ledger adjustment**, or is a **Reversal**.
- If the chart lacks an account, the owner or a manager adds it on **Chart of accounts** with **Add an account**, or loads every official account with **Load the uniform chart**. Loading adds only a code that is missing; a name already set stays. A code follows the uniform chart: three digits, then sub-accounts after dots. An account is archived, never deleted.
