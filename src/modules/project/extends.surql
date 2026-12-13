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
-- Empty is the usual answer. A module that needs nothing from anybody else is
-- the easiest kind to move.
--
-- DEFINE FIELD OVERWRITE project_note ON partner TYPE option<string>;

-- A service line of a draft order can be marked to open a project. Confirming
-- the order writes the project and the task back onto the line (spec 178, A38).
-- The ids are strings: this module uses sales, it does not depend on it.
DEFINE FIELD OVERWRITE project_opens ON sales_order_line TYPE bool DEFAULT false;
DEFINE FIELD OVERWRITE project_id ON sales_order_line TYPE option<string>;
DEFINE FIELD OVERWRITE project_task ON sales_order_line TYPE option<string>;
