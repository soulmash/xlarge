+++
id = "pos.about"
module = "pos"
lang = "en"
title = "Selling over the counter"
screens = ["pos.sales", "pos.sale", "pos.tills"]
asks = ["sell at the till", "take cash and card", "a sale was wrong, undo it", "how much did we take today"]
+++
A counter sale is sold in one step: you add what the customer buys, take the payment, and the goods leave the till's shelf while the books are told the revenue, the VAT, the cash and the card.

## How to do it
1. Once, a manager adds a till under **Commercial**, **Tills**: its name and the shelf it sells from.
2. In **Counter sales**, click **Start a sale** and choose the till; choose a customer only if the sale is for one.
3. Type or scan each product's code, its quantity, and click **Add**. The price is the product's list price.
4. Click **Take payment**, type what was paid in **Cash**, by **Card**, or both, and confirm. The sale is numbered and the change, if any, is shown.
5. From the sale, **Print the 80 mm receipt** or **Print on A4**. The page carries the sale's number, its lines, the VAT by rate and the payments. It is not a fiscal receipt.
6. Where invoicing is on and the sale names a customer, **Make an invoice** writes an e-Archive draft with the sale's lines, already paid by the sale. A customer abroad or an e-invoice user is refused: write that invoice from the invoice screen. One invoice per sale.

## Good to know
- A product with no list price or VAT rate cannot be sold here; set them on the product first.
- Only a manager or the owner sells at another price than the list's.
- If the shelf does not have a line's quantity, the sale is not completed and nothing leaves the shelf.
- A completed sale is never changed. A manager or the owner reverses it with a reason: the goods go back on the shelf and the money comes out of the books.

- A till is open only in a session: the cash counted in, the sales, then the cash counted out. One session per till, and a closed session's Z report never changes.
- Cash, card and transfer may share the payment; they must add up to the total, and the change comes out of the cash.
- A line or the whole receipt may take a discount up to the till's cashier limit; above it a manager is asked.
- A cashier with a PIN signs in to the till with it, and the receipt prints the cashier's name. Five wrong tries lock the PIN for fifteen minutes.
- A till's quick keys are the products it keeps as buttons.
- The receipt prints in the workspace's language: Turkish, English or German.
- A counter kiosk is the menu with no table. The guest chooses eat in or take away, pays by the pay-link code or at the counter, and is given an order number. The order waits for staff. The screen returns to idle after ninety seconds.
- While a sale's pay link is open, or has expired without being cancelled, the sale is held: no line is added or taken off, no discount or tip is given, and the bill is not split. The guest is paying the amount the link shows. Once the link is cancelled, the sale can be changed again.
