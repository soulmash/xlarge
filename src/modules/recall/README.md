# recall

A recall of a lot or a standard (spec 108): the results and certificates it
touched, frozen when the recall is opened, and one notice per customer. A
lot's traceability pack, a page and a zip of its story, kept behind one link
for seven days.

| | |
|---|---|
| Edition | community (the core's since spec 207 step 3.C) |
| Group | quality |
| Depends on | `partners`, `stock`, `purchase`, `manufacturing`, `sales` |
| Schema version | 2 |

It came from the old commercial tier with amendment 1 of spec 207 ("what two
or more verticals can use belongs to the core"): any business that keeps lots
recalls one.

## Where the evidence comes from

A lot's results, the samples they were drawn from and the certificates
issued for it belong to a vertical. Recall reads them through `evidence`, a
port the host wires once (`evidence::wire`, spec 207 step 3.3); it names no
vertical's crate. The community server wires none: a recall then freezes no
result and no certificate and tells nobody, and a pack holds the lot's
purchase, making and deliveries only.

The story is read through the other modules' published doors: the lot's
ledger is stock's `trace`, what is on order is purchase's, the confirmed
orders are sales', the bills are manufacturing's, a customer's address is
partners'. In the tier it paged through stock's action and delivery modules;
in the core a module reaches another only through `published` (contract rule
10). The tier's `recall.admin` went: no action asked for it.

## Tested

`tests/it.rs`, with no evidence wired: a lot's pack holds its purchase, its
making and its deliveries, its link opens for seven days and the job forgets
it after; a recall opens and freezes nothing. `tests/evidence.rs`, its own
process: a stand-in evidence's results and certificates are frozen, each
customer is told once, and the copy stays when the answer changes.
