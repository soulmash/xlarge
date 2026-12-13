-- hello, schema version 1. The table this module owns.
--
-- Applying it twice changes nothing: every definition is OVERWRITE, and raising
-- schema_version in module.toml is what tells a database to read it again.

DEFINE TABLE OVERWRITE greeting SCHEMAFULL PERMISSIONS FOR select FULL;

DEFINE FIELD OVERWRITE words ON greeting TYPE string
    ASSERT string::len(string::trim($value)) > 0 AND string::len($value) <= 120;

DEFINE FIELD OVERWRITE archived ON greeting TYPE bool DEFAULT false;
DEFINE FIELD OVERWRITE created_at ON greeting TYPE datetime DEFAULT time::now() READONLY;
DEFINE FIELD OVERWRITE version ON greeting TYPE int DEFAULT 1;

DEFINE EVENT OVERWRITE greeting_version_moves ON TABLE greeting
    WHEN $event = "UPDATE" AND $after.version != $before.version + 1
    THEN { THROW '{"code":"hello.stale","field":"version"}' };

-- A schema file may end with a `-- recompute` line. Everything below it runs
-- only on a workspace that already carried this module, after every definition
-- above it, as the server — it is where a module says what to do about rows
-- written under a rule this file has just replaced (a `VALUE` column is
-- computed on write, so redefining it moves nothing already stored). This
-- module has no derived column, so it has nothing to recompute;
-- `src/modules/products/schema.surql` is the worked example, and
-- `docs/module-contract.md` says when you need one.
