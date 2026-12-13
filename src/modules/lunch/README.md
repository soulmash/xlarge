# Lunch

The lunch order (spec 178, C49).

- A supplier, a menu a day and a price for each dish, in whole kuruş.
- One order a person a day, written before the workspace's cut-off.
- A balance kept as a ledger: top-ups in, orders out, a cancellation back.
- The day's placed orders sent to the supplier, once, after the cut-off.

Money is TRY whole kuruş everywhere: two decimal places, integer minor units,
and no floats. Items, orders, line snapshots and credits store `TRY`; balances
and money views expose the same currency. Another currency or a fractional
kuruş is refused. Schema 3 labels existing rows TRY once without changing an
amount. Nothing derived is stored: an order's total is the sum of its lines
and a balance is the sum of its credits.
