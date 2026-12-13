# currency

The currencies a workspace may write a document in, and what one of them was
worth in the workspace's own on a day (spec 013). Every currency in ISO 4217 is
here; the lira, the dollar, the euro and the pound are offered from the first
day, and the workspace's own is always offered. A document keeps its currency
and the rate it was written at; there is no ledger in two currencies (ADR 0007).

| | |
|---|---|
| Edition | community |
| Group | master data |
| Depends on | nothing |
| Schema version | 3 |

## The rules the database keeps

- A currency is three capital letters, one row per code, with the places of
  decimals ISO 4217 gives it (0 to 4); neither changes (`READONLY`).
- A rate is more than nought and at most six decimal places, for a currency
  on the list and for a day written `2026-09-30`.
- One rate a currency and a day, even when the record id is not the code and
  the day. The action's id is still that pair, so a second rate typed for the
  same day is the same row written again (invariant 458).
- A change to a currency carries the version it read.

## And in Rust

- The list is `data/iso-4217.csv`, ISO 4217's list one as the maintenance
  agency published it (2026-09-17): 155 currencies, funds and codes with no
  places left out. The platform checks three letters and nothing more, on
  purpose; keeping the list current is this module's job.
- xlarge refuses a workspace whose own currency is not on the list
  (`currency.unknown`, at creation).
- The workspace's own currency is offered whether or not it is switched on, is
  never switched off, and has no rate: one of it is worth one of itself.
- A rate is typed only for a currency that is offered, with at most six places
  of decimals (invariant 403's six); the day is the workspace's today when left
  out.
- Choosing the currencies and typing a rate are the owner's and a manager's
  (`currency.admin`); everybody reads them.
- `published::rate_on` answers the rate on a day: that day's, or the last one
  before it. `published::offered` says whether a document may be written in a
  currency here.
- The Central Bank's daily rates are read from the address a workspace gives
  (`currency.fetch_rates`). A rate read that way keeps `source = 'tcmb'`.
