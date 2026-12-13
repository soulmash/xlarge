-- uom, schema version 4.
--
-- Version 4: the code and the factor are READONLY, the same way the kind
-- already was, so a statement outside the door cannot change what a later
-- conversion means. A name is at most 80 characters. The symbol pass keeps
-- its own row (`uom_symbol_pass`) and one row per code it has visited
-- (`uom_symbol_attempt`), because the schema version is stored before that
-- pass runs.
--
-- Units of measure: what a quantity is counted in, and how one unit turns into
-- another. The smallest module there is, opened first on purpose — everything
-- after it stores quantities, and a quantity with no unit is a number nobody
-- can act on.
--
-- Applied twice with no effect the second time: the server brings a tenant up
-- to date on its own and nobody runs a migration by hand.

DEFINE TABLE OVERWRITE uom SCHEMAFULL PERMISSIONS FOR select FULL;

-- What a person types and a document shows: KG, TON, PCS.
-- READONLY: quantities and the shop's per-kilogram price were written against
-- this code. The door never sends a new one; the database now refuses one too.
DEFINE FIELD OVERWRITE code ON uom TYPE string READONLY
    ASSERT string::len(string::trim($value)) > 0 AND string::len($value) <= 12;
-- Eighty characters, the length a name has everywhere else in the product.
-- Trimmed and not blank, as before.
DEFINE FIELD OVERWRITE name ON uom TYPE string
    ASSERT string::len(string::trim($value)) > 0 AND string::len($value) <= 80;

-- How a document writes it: µS/cm for US/CM, mg/L for MG/L (spec 010). The
-- code is what a person types and what is unique; the symbol is what a result
-- and a report print, and a unit without one prints its code. Optional, so a
-- unit made before it existed is still a unit.
DEFINE FIELD OVERWRITE symbol ON uom TYPE option<string>
    ASSERT $value = NONE
        OR (string::len(string::trim($value)) > 0 AND string::len($value) <= 16);

-- What kind of thing this measures. The list is the platform's `Category`,
-- repeated here because the database is where a rule is kept, not because the
-- two may drift: `a_unit_category_is_one_the_platform_knows` fails if they do.
--
-- It is the line no conversion crosses. Kilograms and grams are both mass and
-- convert; kilograms and litres do not, and no factor would make them.
--
-- READONLY: a unit is what it was made as. No action changes a kind, and the
-- database now says so too, because products follow it through a link — a
-- product's conversion must name a unit of *another* kind than its own, and a
-- unit whose kind could change underneath would turn that check stale for
-- every product that had passed it.
DEFINE FIELD OVERWRITE category ON uom TYPE string READONLY
    ASSERT $value IN ["count", "mass", "volume", "length", "area", "time", "temperature",
                      "acidity", "turbidity", "concentration", "conductivity", "ratio"];

-- How many of this category's base unit one of these is: KG is 1, TON is 1000,
-- G is 0.001. Two units of one category convert through their factors and
-- nothing else, which is why the conversion is a computation and never a stored
-- number (docs/invariants.md 205).
--
-- `decimal`, not a float, and positive: a factor of zero would make every
-- quantity in that unit zero, and a negative one would turn stock into debt.
-- READONLY, with the code: changing TON from 1000 to 1 would change every
-- later conversion and would not rewrite quantities already stored.
DEFINE FIELD OVERWRITE factor ON uom TYPE decimal READONLY
    ASSERT $value > 0dec;

DEFINE FIELD OVERWRITE created_at ON uom TYPE datetime DEFAULT time::now() READONLY;
DEFINE FIELD OVERWRITE updated_at ON uom TYPE datetime
    DEFAULT time::now()
    VALUE time::now();
DEFINE FIELD OVERWRITE version ON uom TYPE int DEFAULT 1;

-- Optimistic concurrency, kept by the database rather than by whichever code
-- path remembers.
DEFINE EVENT OVERWRITE uom_version_moves ON TABLE uom
    WHEN $event = "UPDATE" AND $after.version != $before.version + 1
    THEN { THROW '{"code":"uom.stale","field":"version"}' };

-- One code per tenant, whatever case it was typed in. The database is the
-- tenant, so this is simply unique: no composite key, no predicate to forget.
-- The previous system needed `(org_id, lower(code))` and got it right here and
-- wrong in twenty-six other places.
DEFINE INDEX OVERWRITE uom_code ON uom FIELDS code UNIQUE;

-- Exactly one base unit per category: the one everything else in that category
-- is measured against. SurrealDB has no partial index, but a unique index skips
-- NONE, so a computed key is one (ADR 0014, idiom 10). A category with two
-- bases would make "2 TON in KG" have two answers.
DEFINE FIELD OVERWRITE base_key ON uom
    VALUE IF factor = 1dec THEN category ELSE NONE END;
DEFINE INDEX OVERWRITE uom_one_base_per_category ON uom FIELDS base_key UNIQUE;

-- The symbol pass, apart from the schema version. `apply` stores that version
-- before the pass runs, so a pass that dies is still owed on the next boot,
-- and a code already visited is not filled again: somebody may have cleared
-- the symbol, and NONE would otherwise look like "never filled".
DEFINE TABLE OVERWRITE uom_symbol_pass SCHEMAFULL PERMISSIONS FOR select FULL;
DEFINE FIELD OVERWRITE state ON uom_symbol_pass TYPE string
    ASSERT $value IN ['owed', 'done'];

DEFINE TABLE OVERWRITE uom_symbol_attempt SCHEMAFULL PERMISSIONS FOR select FULL;
DEFINE FIELD OVERWRITE code ON uom_symbol_attempt TYPE string
    ASSERT string::len($value) > 0 AND string::len($value) <= 12;
DEFINE INDEX OVERWRITE uom_symbol_attempt_code ON uom_symbol_attempt FIELDS code UNIQUE;
