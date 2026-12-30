# Work queue

Tasks for the fork soulmash/xlarge. A task is open while its branch does not exist on the fork; a pushed branch closes it. Do every open task in one run, side by side when you can; the order below is the priority.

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

## Task 3: fix/calibration-warnings-past-two-hundred

`src/modules/equipment/src/published.rs`, `coming_bookings`, ends with `ORDER BY starts_at LIMIT 200`. Its only caller outside tests, `due_in_bookings` in `src/modules/calibration/src/bookings.rs`, uses it as the whole list of the coming thirty days, so a warning about booking 201 is lost without a word. The same function takes one second off the end of a booking to find its last day; a booking that ends half a second past midnight is then judged a day short.

Wanted: every booking of the window is weighed, read in batches with a stable order (starts_at, then id), and the last day is that of the instant just before the end. Keep "ends exactly at midnight" as it is.

Tests: 200 harmless bookings and a later one that crosses its due day: it is reported. A booking ending 500 milliseconds past midnight is judged by the new day.

## Task 4: fix/reseller-list-past-five-hundred

`src/modules/dealers/src/directory.rs`, `list`, reads `LIMIT 500` and removes archived partners afterwards. A listed dealer past the first 500 never appears on the public page or in the action of `src/modules/dealers/src/actions.rs`, though its own page opens.

Wanted: every listed dealer in use can be reached. Look at how the public site and the action page other long lists, and choose the smallest way that fits; do not load a list without any bound into one public page. If this needs a decision about the page's look, stop and say so.

Tests: 501 listed dealers in one city, an early one archived: the last by name can be reached and the archived one never shows.

## Reading tasks: rules

Tasks 5 to 12 change no code. Each reads the modules it names in full, with their schema, surfaces, tests and callers, and looks for ordinary correctness bugs: a list that stops at a limit without a word, a second look-alike of a defect a recent commit fixed elsewhere, "today" from the server clock where the workspace's day is meant, rounding of money, tax or quantity, an error swallowed so that the person sees success, two people doing it at the same moment, a form that lacks a choice its action needs, help text that is wrong about the screen.

Try to refute every candidate and drop what the code does not show. If you can, prove it with a failing test and quote the test. Security weaknesses do not go into the file: tell me in the chat, because the fork is public.

The result is one new file, `report.md`, on the branch named, made from the branch `work-queue`, not from `main`. For each finding: title; file:line; what a user does and what goes wrong; the code (six lines at most); how you tried to refute it; size of the fix; the test that proves it; confidence. End with the dropped ones, one line each.

## Task 5: report/modules-1

Modules: _template, communication, country, equipment, erp_import, invoice, livechat, personnel, work_orders.

## Task 6: report/modules-2

Modules: bank, departments, helpdesk, lunch, meetings, project, stats, stock.

## Task 7: report/modules-3

Modules: company_events, emergency, inspection, products, subcontracting, teams, vehicles, website.

## Task 8: report/modules-4

Modules: campaigns, content_templates, crm, ohs, partners, quality, recall, workplace.

## Task 9: report/modules-5

Modules: accounting, calibration, currency, expense, manufacturing, qms, repair, uom.

## Task 10: report/modules-6

Modules: appointment, dealers, employees, esign, feedback, sales, trainings, weighbridge.

## Task 11: report/modules-7

Modules: attendance, customer_portal, edocument, okr, payroll, purchase, service, visitors.

## Task 12: report/modules-8

Modules: assets, documents, loyalty, payment, pos, procedures, recruitment, tax.
