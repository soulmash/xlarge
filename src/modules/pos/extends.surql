-- What this module adds to another module's tables.
--
-- The one way to put a field, an index or a rule on a table this module does
-- not own. Everything here is `OVERWRITE`, like `schema.surql`, and it is
-- applied after every module's own schema — so the owner's
-- `DEFINE TABLE OVERWRITE` has already run and cannot take these away.
-- `src/platform/tests/extension_points.rs` is the measurement that says so.
--
-- Two rules, both checked:
--   - every table named here is listed in `module.toml` under
--     `[extends] schema`, so a reader sees the reach without reading this file;
--   - none of them is a table this module owns. A module adding to its own
--     table writes in `schema.surql`, where the version that re-applies it is
--     the version of the thing it is part of.
--
-- The counter sale an invoice was written from, by its id (spec 088). None
-- on an ordinary invoice. A record link would make invoice depend on pos,
-- and pos already uses invoice, so the id is text. A unique index skips
-- none, so many invoices name no sale and one invoice names each sale
-- (ADR 0014).
DEFINE FIELD OVERWRITE pos_sale ON invoice TYPE option<string>
    ASSERT $value = NONE OR string::len(string::trim($value)) > 0;
DEFINE INDEX OVERWRITE pos_invoice_of_sale ON invoice FIELDS pos_sale UNIQUE;
