-- __KEY__, schema version 1.
-- Applying this twice must change nothing. Write every definition OVERWRITE, so
-- raising schema_version in module.toml changes a database that already has
-- the old one. Only a SEQUENCE is IF NOT EXISTS: redefining one restarts it.

DEFINE TABLE OVERWRITE __KEY__ SCHEMAFULL PERMISSIONS FOR select FULL;
DEFINE FIELD OVERWRITE name ON __KEY__ TYPE string
    ASSERT string::len(string::trim($value)) > 0;
DEFINE FIELD OVERWRITE created_at ON __KEY__ TYPE datetime DEFAULT time::now() READONLY;
DEFINE FIELD OVERWRITE updated_at ON __KEY__ TYPE datetime
    DEFAULT time::now()
    VALUE time::now();
-- Put away rather than deleted. Anything another module or a printed document
-- could already point at outlives the day somebody stops using it, and a
-- document with a hole in it is worse than a row nobody needs. Named after what
-- the action does — `__KEY__.archive` sets this true — so nobody inverts a flag
-- in their head at every query.
DEFINE FIELD OVERWRITE archived ON __KEY__ TYPE bool DEFAULT false;
DEFINE FIELD OVERWRITE version ON __KEY__ TYPE int DEFAULT 1;

-- Optimistic concurrency, kept by the database rather than by whichever code
-- path remembers. Delete this only if you can say why this table is different.
DEFINE EVENT OVERWRITE __KEY___version_moves ON TABLE __KEY__
    WHEN $event = "UPDATE" AND $after.version != $before.version + 1
    THEN { THROW '{"code":"__KEY__.stale","field":"version"}' };

-- Adding a field to this table once workspaces hold rows in it: give it a
-- DEFAULT, and the platform gives the rows written before it that default, once
-- (`docs/module-contract.md`, "A field added to a table that already has
-- rows"). A field with no DEFAULT whose type refuses NONE needs its backfill
-- below the marker. If an event here keeps old rows as they were, let the
-- default through it (`$before.field ?? <default>`) or read the field with
-- `?? <default>` everywhere and name it in KEPT in
-- `src/apps/server/src/main_walks/old_rows.rs`, whose walk fails until one of
-- the two is written.

-- Everything above this line is a definition, and is applied to every
-- workspace: a new one, and one coming forward from an older build. Below it
-- goes what an *existing* workspace has to do about rows written under a rule
-- this file has just replaced — a fold that moved, a column whose VALUE
-- expression changed. Redefining such a column moves nothing already stored,
-- so without this the old rows quietly keep the old rule. Uncomment the marker
-- when you need it; `src/modules/products/schema.surql` is the worked example.
--
-- -- recompute
-- UPDATE __KEY__ SET version = version + 1 WHERE code_key != fn::fold_key(code);
