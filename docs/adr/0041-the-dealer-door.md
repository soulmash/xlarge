---
status: accepted
date: 2026-10-13
---

# 0041 — The dealer door

## Context

The company made dealers XL's first sector after the laboratory, and
its plan for the connection says how: Yerly's server calls XL for a dealer's Yerly
business; a key per dealership, an invitation code good once, a draft sales
order in XL. XL calls nobody (ADRs 0016 and 0018). Spec 086 builds XL's side.
The company approved the boundary on 2026-10-13.

## Decision

**A module, `dealers`, and a door, `/dealer/v1/`, on the workspace's own
address.** The workspace is read from the host, as every route reads it (ADR
0026), so a request answers the same whichever road it took — the public
address, or the edge's network with a `Host` header; which one Yerly's
server takes is settled with Yerly on the day the door opens.

**What crosses.** From XL: the workspace's name, the text it writes for its
dealers, its currency, the catalog at this dealer's prices (the catalog price
less its tier's discount, at the currency's places) with each product's VAT
rate, and the link's own orders with the sales order each became. From plus:
at the claim, the Yerly business's id and name; with an order, its lines as
product codes and quantities, a note and a reference. Never a person's account
or name, a consumer's data, the dealer's menu or customers, or another link's
anything.

**The invitation and the key.** An invitation is a code of ten Crockford
base-32 characters (fifty bits), good once for 72 hours, shown once beside the
workspace's address. `POST /dealer/v1/claim` with the code and the business
answers the link's key once, `xld_` and 256 random bits in hex. Neither is
kept: each is the id of a row of its own, its SHA-256, so a code is claimed
once and a key names one link by its id alone, however many ask at once. A
wrong code counts against the caller, ten an hour at one workspace; it names
no link, so it cannot count against one. A pending link has no key; ending
the link takes it away, and archiving the dealer makes it name nobody.

**An order is priced here.** A line with a price is refused
(`dealers.price_is_ours`). The order is held against the dealer's credit
limit before its sales order is made: what the dealer owes is its open
invoices plus its orders held, and an order that would pass the limit is
refused with what is left. Every order writes the dealer's turn row first, in
the transaction that counts what is held, so two at once are counted one
after the other. The sales order is then made through the registry as the
machine acting for `dealer:<link>` (`sales.create_order`, `add_order_line`),
undone if any of it is refused; a held order is released when its sales order
is invoiced or cancelled, and fails when no sales order came of it in ten
minutes. An `Idempotency-Key` is required; the same key again answers the same
order (`once::call`).

**Off until it is opened.** `XLARGE_DEALER_DOOR=on` opens the claim and the
door; off, every route answers as an address nobody serves. Opening it on a
server is a decision of its own: Yerly's B2 side ready, the privacy page's
line published, and the maintainer's word.

## Consequences

A business sets dealers, prices and tiers up from its screens before any door
is open. Measured on surrealdb 3.3.0 with surrealkv over two servers (`just
rehearse dealers`): eight claims of one code give one key; eight orders at
once never pass the limit, round after round; eight sends of one retry key
make one order. The sales order says it came from Yerly in its note; sales
itself is unchanged, and the dealer's screen lists its orders through the
link.

## What was considered

**A signed request instead of a key.** Each call signed by Yerly's server
with a key the business holds. It moves the secret from a header to a
signature without changing who holds it, and adds clocks to agree on. The key
is per dealership and revoked by the business at once.

**Writing the sales order in the dealers module's own transaction**, so the
limit and the order are one commit. A module writes only its own tables
(contract rule 10); the hold in its own table, under the turn, gives the same
guarantee for the limit.
