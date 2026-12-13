+++
id = "fields.about"
module = "fields"
lang = "en"
title = "Fields of your own on a record"
screens = ["fields.list", "fields.one"]
asks = ["add a sector to partners", "a field only we use on a product", "search partners by our own field", "mark a custom field as personal"]
+++
A **field of your own** is a label the owner adds to a kind of record — a partner, a product, a sample — as **text**, a **number**, a **day** or a **choice**. It is shown on that record's screen, corrected by clicking it, and found by the list's search when you tick that.

## How to do it
1. Open **Own fields** in the **System** group and press **New field**.
2. Choose **On** which kind of record, give it a **Label** and a **Key**, and pick its **Type**. For a choice, write the **Choices** separated by commas.
3. Tick **Found by the list's search** when the list should find records by this field, and **Personal data** when erasure must clear its values with the person.
4. On a record of that kind, the values sit under **Your own fields**; click one to correct it.

## Good to know
- The key is a plain word the product keeps; the label is what people see.
- A field answered by a **rule table** is filled by that table, not typed.
- Personal values leave with the person's erasure and stay out of the audit chain's plain text.
