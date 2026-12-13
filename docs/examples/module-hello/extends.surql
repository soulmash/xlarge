-- What this module adds to another module's table.
--
-- `partner` belongs to the partners module. This puts a field on it without
-- editing that module, which is the whole of the schema extension point. It is
-- applied in a second pass, after every module's own schema, so the owner's
-- `DEFINE TABLE OVERWRITE partner` has already run and cannot take it away.
--
-- The table is named in module.toml under `[extends] schema`, so a reader sees
-- the reach without opening this file, and it is not a table this module owns —
-- both are checked.

DEFINE FIELD OVERWRITE hello_greeted_at ON partner TYPE option<datetime>;
