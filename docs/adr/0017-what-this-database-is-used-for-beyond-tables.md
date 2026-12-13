# 0017 — What this database is used for beyond tables

**Status:** accepted
**Date:** 2026-09-17
**Relates to:** 0008 (the stack), 0007 (a tenant is a database), 0014 (how a
rule is kept in the database), 0015 (how an agent asks a question), 0016 (no
telemetry).

## Context

SurrealDB was chosen for reasons written in ADR 0008. It is also multi-model —
full-text search, vectors, graph edges, documents — and none of that has been
used. A database chosen partly for what it can do, used only as a table store,
is a risk taken without the payoff.

The opposite mistake is as bad: using a feature because it is there. A product
whose schema mixes edges, documents and tables for no stated reason is one
nobody can reason about.

So: measured, on SurrealDB 3.2.4, before deciding.

| | |
|---|---|
| `FULLTEXT ANALYZER … BM25`, matched with `@@`, `search::score`, `search::highlight` | works |
| `snowball(turkish)` | **accepted as syntax and does not stem** |
| `edgengram(2,15)` + `ascii` | works, and handles Turkish suffixes and a Turkish keyboard |
| HNSW vector index, `<\|k,COSINE\|>`, `vector::distance::knn()` | works |
| MTREE vector index | removed in 3.x |
| `RELATE` with fields on the edge, traversal in both directions, two hops | works |

The analyzer measurement is the one worth keeping. Asked for `çözelti`:

| | snowball(tr) | snowball(en) | edgengram |
|---|---|---|---|
| `çözelti` → "çözeltisi" | no | no | **yes** |
| `cozelti` (typed without Turkish letters) | no | no | **yes** |
| `pulla` → "pulları" | no | no | **yes** |
| `run` → "running" | no | yes | yes |

## Decision

Four uses, each because something in this product needs it, and nothing else.

**1. Full-text search, now.** `products.list` today runs
`string::lowercase(name) CONTAINS $query` — a table scan with no index, no
ranking and no morphology. Invariant 14 already asks for search by name or SKU
without regard to case, so this is a debt already owed and paid badly. The
analyzer is **edge n-grams with ascii folding, not a stemmer**: Turkish is
agglutinative, the snowball stemmer does nothing here, and prefix matching is
what a search box wants anyway. It also makes `cozelti` find `çözeltisi`, which
is the oldest complaint about Turkish software.

**2. Graph edges, in three places and no others.**
- **Lot genealogy.** *This finished lot came from which raw lots* and, the one
  that matters, the reverse: *this raw lot is bad — which lots, which customers,
  which invoices*. That is a recall, it is a legal requirement in the industries
  this product is for, and it is a graph. The edge is written at the moment a
  move consumes a lot; cheap then, awkward to reconstruct later.
- **Bills of materials**, when manufacturing opens.
- **The equipment and asset tree**, which the phase-2 spec already names.

Everywhere else a reference is a record link. `unit: record<uom>` is right;
`product->has_unit->uom` would be worse in every way.

**3. Vectors, inside this database.** Semantic search for the agent layer —
*that white powder we use to bring the pH down*. The decisive reason is not
convenience: **a separate vector store would be the one place where "a tenant is
a database" does not hold**, and what would be sitting in it is the customer's
own data, embedded. Keeping vectors in the workspace's own database keeps the
guarantee that the rest of the product is built on. The embedding is computed
locally, and the event outbox is how an embedding is brought back into step when
its row changes.

**4. Live queries**, already used for the notification bell, and available for a
figure that has to move on a screen without a reload.

## Consequences

**Each of these is a cost as well as a capability.** A search index is rebuilt
when a schema version moves. A traversal without a depth limit can walk a whole
workspace. An embedding is stale the moment its row changes, and keeping it in
step is a job that can fall behind.

**Arbitrary-depth traversal is not yet measured.** Two hops were. A recall wants
"all the way down", and the syntax for that has to be checked before lot
genealogy is designed, because if we are limited to a fixed depth the design
changes.

**`snowball(turkish)` must not be used.** It is accepted, it does nothing, and a
search index that looks configured and is not is worse than none — the failure is
silent and the results merely look thin.

**What is deliberately not used:** graph edges for ordinary references,
schemaless documents for business data, and vectors before there is a question
they answer.
