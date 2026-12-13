# uom

Units of measure: what a quantity is counted in, and how one unit becomes
another. The smallest module there is, and the first one opened — everything
after it stores quantities, and a quantity with no unit is a number nobody can
act on.

| | |
|---|---|
| Edition | community |
| Group | master data |
| Depends on | nothing |
| Schema version | 4 |

## What it holds

A unit has a code unique inside the tenant (`KG`, `TON`, `PCS`), a name of at
most 80 characters, the
**category** of thing it measures, and a **factor**: how many of that category's
base unit one of these is. `KG` is 1, `TON` is 1000, `G` is 0.001.

A base unit is simply the one whose factor is 1. There is exactly one per
category, and the database insists on it.

A unit may also have a **symbol**: how a document writes it, µS/cm for `US/CM`,
mg/L for `MG/L` (spec 010). The code is what a person types and what is
unique; the symbol is what a result and a report print, and a unit without one
prints its code. It is given when the unit is added (`uom.form`), changed or
taken away with `uom.update` at the version that was read, and the units
everybody knows get theirs once, on the way past schema version 3, where they
have none — so a workspace made before symbols existed does not print `US/CM`
for ever, and a symbol somebody chose is never written over. The schema version
is stored before that pass, so the pass keeps its own `owed` or `done` row and
remembers each code it has visited: a boot that dies in the middle finishes
next time, and a symbol somebody cleared is not put back. A method's unit
symbol is published and copied onto a booked test with its code.

## The rules the database keeps

- A code is unique per tenant, stored upper case, so `kg` and `KG` are the same
  unit however they were typed. A tenant is a database, so the index is simply
  unique — no composite key, no predicate to forget.
- A factor is a `decimal` and is greater than zero. Zero would make every
  quantity in that unit zero; a negative one would turn stock into debt.
- A category is one of the twelve the platform knows: count, mass, volume,
  length, area, time, temperature, acidity, turbidity, concentration,
  conductivity and ratio. The list is repeated in `schema.surql` because a
  rule is kept in the database, and
  `a_unit_category_is_one_the_platform_knows` is what says so if the two ever
  drift apart.
- **One base unit per category.** A computed key plus an ordinary unique index,
  because SurrealDB has no partial index but a unique one skips `NONE`
  (ADR 0014, idiom 10). Two bases would make "2 TON in KG" have two answers.
- **A unit's kind, its code and its factor are fixed** once it is made
  (`READONLY`). Products follow the kind through a link — a product's
  conversion must name a unit of another kind than its own — and a kind that
  could change underneath would make that check stale for every product that
  had passed it. The code and the factor are what a later conversion and the
  shop's per-kilogram price read; changing them would not rewrite quantities
  already stored.
- An update carries the version it read. Only the name and the symbol can
  change: the code, the kind and the factor are what quantities were written
  against.

## Converting

`uom.convert` takes an amount, a unit to read it in and a unit to answer in.
Both factors say how many base units one is, so the conversion goes through the
base and is arithmetic over two rows — never a stored number, which would go
stale the day somebody corrects a factor (`docs/invariants.md` 205).

The arithmetic is the formula engine's checked arithmetic (ADR 0020), and
`published::convert` is the one function that does it, for this door and for
every module that converts. An amount too large or too small for a decimal is
`formula.overflow` or `formula.too_small`; it used to be the plain operators,
which panic, and a panic drops the connection with no answer.

Two categories never convert, whatever their factors look like: a kilogram and a
litre both have factor 1, so the arithmetic would answer happily, and the refusal
is about kind rather than about numbers. Temperature and acidity are fixed kinds:
Celsius, Fahrenheit and pH have no conversion, even to the same unit, and return
`uom.not_convertible`.

`uom.convert` is the door for a person or an agent. Another module converts
through `published::convert`, the same arithmetic — a module never reads another
module's tables (contract rule 10). Stock turning two tonnes received into two
thousand kilograms on hand asks products, which asks this.

## The seed

Nine units arrive when the module is granted: `PCS`, `KG`, `G`, `TON`, `L`,
`ML`, `M`, `CM`, `H`. Exactly one base per category, which the schema insists
on — the first draft had `PCS` and `BOX` both at factor 1 in `count` and the
index refused it. Rightly: a box is not one piece, and how many it is depends on
the workspace, so a box is a unit somebody adds rather than one that arrives.

Granting twice adds nothing. A seed that only works the first time is one nobody
can repair.

## Its screen

A row of the list opens the unit (`uom.unit`, spec 009): its name and the
symbol a result prints beside a value are corrected by clicking them. What it
measures and its factor to the base unit are what every stored quantity was
converted by, and are only read. Its history is read back from the audit
chain.

## Not here

Conversions between categories, because there are none. Density would turn
litres into kilograms, and density is a property of a product rather than of a
unit; it belongs wherever products are, if it is ever wanted.

Which unit a product is stocked in, and the rule that freezes it once stock has
moved. That is stock's, because it reads the move ledger (phase 2's spec, 003).
