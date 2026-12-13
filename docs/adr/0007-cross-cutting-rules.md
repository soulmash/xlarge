# 0007 — Cross-cutting rules

**Status:** accepted
**Date:** 2026-09-15

## Context

the private legacy gaps notes ends with five questions no amount of reading the old
code can answer, because the old code never decided them: what day it is, what
the ledger is for, what a currency is, whether the API speaks prose or codes,
and what separates the editions. Each one spreads into the schema, so none can
wait past the first migration.

Around those five sit a handful of rules that belong to no module and were
therefore enforced nowhere in the previous system, or enforced differently in
different files. The system rounded 2.005 two ways depending on which module
you were in. It cast timestamps to Istanbul time in 42 places and used the
server's clock in 16 others.

These are recorded together because they are one decision set, taken on one
day, and because every module must satisfy them.

## Decision

**Time.** Every instant is stored in UTC. A calendar day is a plain date with
no zone, and it means the tenant's local day. Each tenant carries a timezone,
defaulting to `Europe/Istanbul`. Scheduled work runs in the tenant's timezone,
and a daily job moves by one local calendar day, so a daylight-saving night
neither skips nor repeats a run.
Conversion happens in one place and is never written by hand in a query.

**Money and quantity.** Decimal throughout, never a floating-point number, and
decimal strings on the wire. Each tenant carries a base currency as an ISO 4217
code; the ledger is kept in it. Foreign currency lives on the document with its
rate; there is no multi-currency ledger, no revaluation. Rounding is a stated
policy per context, not an accident: tax rounds per line at two decimals,
analytical results keep full precision until the final value.

**Which way a document's money rounds** (spec 013, 2026-09-30). Half up, at two
places, per line: a line's amount is its quantity times its unit price less its
discount, rounded; its tax is that amount times the rate, rounded; a document's
totals are the sums of its rounded lines and are never rounded again. Half up
because it is what a calculator, a customer checking a quote by hand and the
Turkish e-invoice all do; the previous system used banker's rounding for VAT by
accident (`round_dp`, the private legacy gaps notes §2.3) and half away from zero
elsewhere, so the same amount could round two ways on two screens. A line's
unit price is net of tax, everywhere.

**The API speaks codes, not prose.** A refusal is `{code, params, field}`; a
server error says its code alone, and its detail stays in the log; a server
error's parameters name what failed (a code, a module, a kind, a record id),
never a stored or typed value. Messages are
translated by the client from a dictionary the module ships. A rule violated
inside the database raises the same shape, so there is no second translation
layer. This is what lets an English source-available core carry a Turkish product.

**Editions.** Community and enterprise are separated at compile time by folder
membership, and a per-tenant entitlement table decides what a hosted tenant may
use. No entitlement row means denied. Together with ADR 0005 this is the whole
mechanism; there is no runtime licence check inside the modules.

**Roles.** The five roles the previous system used are carried over unchanged:
owner, manager, operator, accountant, staff. A customer looking at their own
results is not a sixth role; the portal is a token-scoped session.

**The ledger.** It exists, and it is double-entry with balance enforced at
commit. Posting profiles, period close and reversal entries arrive with the
finance phase; invoices raised before that are posted in one backlog run.
Shipments and stock movements are not posted in year one.

**Costing.** A stock movement carries no unit cost. Valuation is derived at
read time from the movement ledger. Nothing that can be derived is stored, with
one exception the books need: `stock_cost` keeps the moving average every move
writes, so a sale is valued at the moment goods left
([ADR 0036](0036-the-moving-average-in-the-books.md)). The answer to a slow list
is paging and an index, never a cached total.

**Agents.** Three levels of data exposure per tenant: the model sees only the
intent and picks an action, the model sees masked data, or the model sees the
data. The third is for a local model, or for a cloud model with explicit
consent. Keys for external providers are held and used on the server; a browser
never talks to a model provider. A local model is the default, and the product
is complete with no agent running at all.

**How much of the registry one agent gets is decided in ADR 0013:** a named
subset of one person's rights, chosen by that person, with a rate ceiling. Never
more than the person, and from phase 6 usually less.

**A model never reaches for data; it is handed what a tool returns.** The three
levels above say how much a model may be *shown*. This says how it is shown:
never by reaching. A model has no database connection, no query language and no
file handle. It asks for a tool, and a tool is an action of the registry: it
runs as the person the agent acts for, is refused what that person is refused,
returns only what that person may read, and lands in the audit chain saying an
agent did it. The two rules meet at the tool: the level decides what the tool's
answer may carry, and the tool decides what can be asked at all.

This holds wherever the model runs — on the server, on a machine in the
building, or one day on the person's own phone or laptop, where the device gets
tools over the same wire and the rules stay on the server. What a model may do
is therefore a question with one answer in one place, and it is the same answer
whether the caller is a person, a script or a model. The tool layer for the
server side is rig-core in phase 6; the wire an outside agent already uses is
MCP, built in phase 1.

Two consequences, named because they will be argued about later. A model that
wants a thousand rows pages through an action like everybody else, so an agent
is as fast as the API and no faster. And the day somebody asks for a general
"run this query" tool to make reporting easy, that tool would undo this rule
whatever its permission check says: the answer is an action that returns a
report, not a tool that accepts a query.

**Customisation.** A ladder, climbed in order: settings, then custom fields and
forms, then rule tables, then formulas, then sandboxed scripts, then a module
written in Rust. Year one ships the first and the fourth rungs only.

**Identifiers.** Record identifiers are sortable and generated by the server, so
that ledgers stay append-only and a synchronising client remains possible later
without changing the schema.

## Consequences

- Every module inherits these; a module review checks them rather than
  re-arguing them.
- The error contract and the localisation seam are solved by the same decision,
  which is why both of the previous system's failures here disappear at once.
- Choosing derived valuation means the first tenant with two years of movements
  will find a list slow before it finds it wrong. Paging and indexing are part
  of the platform from the first phase for exactly this reason.
- A tenant who wants a cloud model to summarise real data must say so
  explicitly. The honest consequence is that a data-blind cloud assistant can
  start work but cannot explain data it never sees.
