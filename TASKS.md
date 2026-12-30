# Work queue

Tasks for the fork soulmash/xlarge. A task is open while its branch does not exist on the fork; a pushed branch closes it.

## Rules for every task

- Start from the newest `main` of https://github.com/yerly-tech/xlarge. Read AGENTS.md and CONTRIBUTING.md first.
- One task, one commit, one new branch with exactly the name given, pushed to https://github.com/soulmash/xlarge.
- Author and committer: `soulmash <349776026+soulmash@users.noreply.github.com>`. No other name, no e-mail address, no Co-Authored-By line.
- Do not open a pull request, comment, or write anything to yerly-tech. Do not push to `main`, force push, or delete a branch.
- Check the premise in the code first. If it is wrong, push nothing and say why.
- Do not edit CHANGELOG.md. Add `changes/fixed-<short-name>.md`: one line starting with `- `, in the tone of its neighbours.
- A new test must fail without the fix; check that by taking the fix out once. Run the tests of the crates you touched, `cargo clippy -p <crate> --all-targets -- -D warnings` and `cargo fmt --check`. Use `RUST_MIN_STACK=16777216`. Do not run the whole workspace.
- Write in the commit message body what was run and what was not run.

## Task 1: fix/invoice-orders-past-five-hundred

`src/modules/sales/src/published.rs`, `confirmed_orders_named`, ends with `ORDER BY id DESC LIMIT 500`. `src/modules/invoice/src/invoices/orders.rs`, `orders_to_invoice`, removes the invoiced orders and applies the search after that limit, and returns `next_cursor: None`. An order stays `confirmed` after it is invoiced, so with more than 500 confirmed orders the "Invoice a sales order" picker misses orders and can become empty.

Wanted: the picker finds every confirmed order that has no invoice, by search and by paging, the way sibling pickers in this repository page and search. Keep the company filter. Do not change `src/modules/recall` (another branch is working there) and leave `confirmed_orders_named` as it is for that caller.

Tests: more than 500 confirmed orders, the newest 500 invoiced: the older one is offered and found by its number; paging shows each eligible order once.

## Task 2: fix/portal-lists-past-two-hundred

`src/modules/sales/src/published/quotes.rs`, `quotes_for_customer`, and `src/modules/invoice/src/invoices/reading.rs`, `for_customer`, both end with `ORDER BY created_at DESC LIMIT 200`. The customer portal (`src/modules/customer_portal/src/quotes.rs` and `invoices.rs`) shows them with `next_cursor: None`, so a customer cannot reach an older open quote or unpaid invoice.

Wanted: both portal lists turn the page with a stable order (created_at, then id), the way sibling lists here do. Check every other caller of the two functions first and keep its result the same. Check that the portal screens can really ask for the next page; if the web client needs a change for that, say so in the commit message.

Tests: 201 sent quotes and 201 issued invoices of one customer, the oldest still open: walking the pages gives each exactly once; another customer's records never appear.
