-- tax, schema version 1.
--
-- The tax rates a workspace prices with: VAT at 20, 10, 1 and 0 per cent, each
-- for selling and for buying. A rate is what a document line takes its per
-- cent from; the line keeps the per cent it was priced at, so a rate changed
-- or put away later changes no document already written.
--
-- Applied twice with no effect the second time: the server brings a tenant up
-- to date on its own and nobody runs a migration by hand.

DEFINE TABLE OVERWRITE tax SCHEMAFULL PERMISSIONS FOR select FULL;

-- What a document prints beside a line: KDV20. One per workspace, whatever
-- case it was typed in, and kept upper case.
DEFINE FIELD OVERWRITE code ON tax TYPE string
    ASSERT string::len(string::trim($value)) > 0 AND string::len($value) <= 16
        AND $value = string::uppercase($value);
-- At most 120 characters, the way a code is capped (schema version 4). A
-- name is what a document prints beside the code. Rows already stored are
-- left as they are; a later write has to fit.
DEFINE FIELD OVERWRITE name ON tax TYPE string
    ASSERT string::len(string::trim($value)) > 0 AND string::len($value) <= 120;

-- The per cent: 20 is twenty per cent. A decimal, never a float, and between
-- nought and a hundred.
--
-- READONLY, with `side`: a rate is what it was made as. When the law changes
-- a rate, the new one is a new row and the old one is put away, so KDV18 still
-- means eighteen on every quote written while it was the law, and nobody can
-- turn a sales rate into a purchase rate under the lines that use it.
DEFINE FIELD OVERWRITE rate ON tax TYPE decimal READONLY
    ASSERT $value >= 0dec AND $value <= 100dec;

-- Selling or buying. A quote's line takes a rate for selling, a purchase
-- order's a rate for buying, and the ledger (P6) posts the two to different
-- accounts.
DEFINE FIELD OVERWRITE side ON tax TYPE string READONLY
    ASSERT $value IN ["sale", "purchase"];

DEFINE FIELD OVERWRITE created_at ON tax TYPE datetime DEFAULT time::now() READONLY;
DEFINE FIELD OVERWRITE updated_at ON tax TYPE datetime
    DEFAULT time::now()
    VALUE time::now();
-- Put away rather than deleted: a document that used it still names it. There
-- is no delete action at all. A rate put away is not offered for a new line.
DEFINE FIELD OVERWRITE archived ON tax TYPE bool DEFAULT false;
DEFINE FIELD OVERWRITE version ON tax TYPE int DEFAULT 1;

-- Optimistic concurrency, kept by the database rather than by whichever code
-- path remembers.
DEFINE EVENT OVERWRITE tax_version_moves ON TABLE tax
    WHEN $event = "UPDATE" AND $after.version != $before.version + 1
    THEN { THROW '{"code":"tax.stale","field":"version"}' };

-- One code per workspace. The database is the tenant, so this is simply
-- unique; the previous system needed `(org_id, lower(code))`.
DEFINE INDEX OVERWRITE tax_code ON tax FIELDS code UNIQUE;

-- tax, schema version 2 (spec 178, A3): the declaration line a rate feeds.
--
-- A tag is a label a person chooses. It is not a KDV-1 box: those boxes are
-- enterprise filing (spec 186). A document line copies the tag when it is
-- written, so a later change here does not move a line already issued.
DEFINE FIELD OVERWRITE declaration_tag ON tax TYPE option<string>
    ASSERT $value = NONE OR (
        string::len(string::trim($value)) > 0 AND string::len($value) <= 40);

-- tax, schema version 3 (spec 178): a formula is the tax amount.
--
-- The platform formula engine reads it (ADR 0020). The names are base,
-- quantity, unit_price and rate. Empty is a per cent tax. READONLY, with
-- `rate`: a document line copies the text, and a new formula is a new rate.
DEFINE FIELD OVERWRITE formula ON tax TYPE option<string> READONLY
    ASSERT $value = NONE OR (
        string::len(string::trim($value)) > 0 AND string::len($value) <= 500);

-- tax, schema version 4: a rate is never deleted. Putting one away is
-- archive, so a document that still names the code can find the row.
DEFINE EVENT OVERWRITE tax_is_kept ON TABLE tax
    WHEN $event = "DELETE"
    THEN { THROW '{"code":"tax.kept"}' };
