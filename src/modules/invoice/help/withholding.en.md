+++
id = "invoice.withholding"
module = "invoice"
lang = "en"
title = "Withholding on an invoice line"
screens = ["invoice.invoice", "invoice.withholding"]
asks = ["withholding on an invoice", "how much the customer withholds", "tevkifat code"]
+++
A line can name a withholding code. The customer then owes the invoice total less the VAT that code withholds.

## How to do it
1. Open **Withholding codes** under **System**. The table lists the codes this workspace has. It ships empty.
2. A code is added only from a dated list, with the page and the day it was copied. There is no box for typing a code from memory.
3. This build does not put a withholding box on **Add a line**. The table is empty, and a code is not typed from memory. A draft line can name a code only after a dated list has been copied into the table. Until then a line withholds nothing.
4. The invoice shows **Withheld** and **Open**. Open is the total less what was withheld, less what was paid and what came back. A payment above open is refused.

## Good to know
- The withheld amount is that fraction of the line's VAT, rounded the same way as the VAT: half up, at the currency's places.
- An export line keeps exemption 301 and cannot also carry withholding.
- The UBL file of a withheld invoice is type TEVKIFAT and carries WithholdingTaxTotal from the line's code. The amount payable is the total less what was withheld.
- Posting waits until the posting profile's withheld line names an account. This build names none.
