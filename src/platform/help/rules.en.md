+++
id = "rules.about"
module = "rules"
lang = "en"
title = "Rule tables that answer a value"
screens = ["rules.list", "rules.one"]
asks = ["who approves by amount", "a discount from customer group and amount", "try a rule table before using it", "first approval step from a table"]
+++
A **rule table** answers a value from the inputs you name — equal, in a list, or between two numbers. The first matching row wins; when none holds, the table's default answers. Approval tiers and fields of your own can read a table.

## How to do it
1. Open **Rule tables** in the **System** group and press **New rule table**.
2. Give it a **Name** and a **Key**, list its **Inputs** separated by commas, and optionally **When no row holds**.
3. On the table, **Add the row**: write **When** as people say it (`amount between 0 and 999.99`, `group = gold`, one condition to a line) and the **Answer**.
4. **Try the table** with sample inputs before an approval tier or a field uses it. On **Approval tiers**, set **Or first decides as the rule table answers** to the table's key when the amount (or other inputs) should name who decides first.

## Good to know
- Rows are asked in the order shown; the first whose conditions all hold answers.
- A table still in use by a tier or a field cannot be removed until it is taken off them.
- The table names a role or other answer; it does not set the amount threshold by itself — the tier still has its own from-amount when both apply.
