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

## Fix tasks from the reports: rules

Each task of this part fixes one finding of the reading reports. `N.M` is finding M of `report.md` on the branch `report/modules-N`; its place in the code, its failing test and its fix size stand there. All the rules for every task hold.

- Read the finding, check it again on the newest `main`, and make its test part of the module's own tests in that module's style.
- The smallest fix that removes the cause. No refactoring, no new option, no second finding, unless the task names it. If it grows past about 80 changed lines outside tests, or needs a decision about how the product should behave, push nothing and tell me what the decision is.
- Look for the same defect in the callers and the sibling functions of the same module; name what you saw in the commit message, and do not fix it there.
- A text a person sees exists in every language of its catalogue.

## Task 5: fix/transfer-line-while-sending

Finding 2.3.

## Task 6: taken

Done elsewhere. Skip it.

## Task 7: taken

Done elsewhere. Skip it.

## Task 8: fix/final-invoice-keeps-advance

Finding 1.2. Refuse to remove such a line, or free the advance in the same transaction; pick the one that fits how a whole draft is thrown away.

## Task 9: fix/quote-order-keeps-loyalty

Finding 6.2.

## Task 10: fix/split-bill-keeps-discount

Finding 8.8.

## Task 11: fix/purchase-line-variant-price

Finding 7.3.

## Task 12: fix/payslip-bonus-with-overtime

Finding 7.23. If the code does not show what was meant, refuse with a clear message rather than drop the amount.

## Task 13: fix/budget-refusal-stops-posting

Finding 5.1. A database fault must still stop the run.

## Task 14: fix/budget-reversal-gives-back

Finding 5.7. If the event changes, follow the repository's rule for a schema version. Mention in the commit message what happens to entries already counted.

## Task 15: fix/planning-two-active-bills

Finding 5.28.

## Task 16: fix/reserve-twice-at-once

Finding 2.8.

## Task 17: fix/invoice-line-turns

Finding 1.6.

## Task 18: fix/waiting-list-cancel

Finding 3.21.

## Task 19: fix/document-publish-at-once

Finding 8.27. Documents already stuck: say in the commit message what they need; do not write a migration for them without saying so.

## Task 20: fix/partner-mail-log-answer

Finding 1.10.

## Task 21: fix/sms-setting-saved-alone

Finding 1.13.

## Task 22: fix/campaign-bounces-past-newest

Finding 4.4.

## Checking tasks: rules

These tasks change no product code. For `report/check-N`, take every finding of `report.md` on the branch `report/modules-N` and check it again on the newest `main`, as somebody who did not write it and wants to show it is wrong.

- Read the present code, its comments, the module's README, its help articles and its existing tests. Run the finding's test again where it has one; a test that no longer compiles is adapted, and that is said.
- Give each finding one verdict: STILL WRONG, FIXED ON MAIN, INTENDED, or UNCLEAR (somebody has to decide how the product should behave). Say what the verdict rests on in one or two sentences, with file and line.
- Correct what the report exaggerates: who can really reach it (a screen, an action, only a race), and what is lost.
- Give each a weight: money, stock or books wrong; data lost; work blocked; a wrong word or picture.
- Name findings that share one cause, and those already fixed by a `fix/` branch of this fork.
- If a finding would let somebody read or change what they have no right to, do not write it into the file. Tell me here instead, without details in any public place.
- The branch holds one file, `check.md`: first a table (finding, verdict, test run now, weight, place), sorted by weight, then the notes. One commit. The rules on author, pushing and pull requests hold.

## Task 23: report/check-1

The findings of `report/modules-1`.

## Task 24: report/check-2

The findings of `report/modules-2`.

## Task 25: report/check-3

The findings of `report/modules-3`.

## Task 26: report/check-4

The findings of `report/modules-4`.

## Task 27: report/check-5

The findings of `report/modules-5`.

## Task 28: report/check-6

The findings of `report/modules-6`.

## Task 29: report/check-7

The findings of `report/modules-7`.

## Task 30: report/check-8

The findings of `report/modules-8`.
