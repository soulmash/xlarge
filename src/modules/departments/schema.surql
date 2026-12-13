-- departments, schema version 3.
--
-- The parts a workspace is divided into: Quality, Production, Laboratory. An
-- employee belongs to one, a document is owned by one, an announcement is
-- addressed to one. Nothing here is computed and nothing here is a number.
--
-- Applied twice with no effect the second time: the server brings a tenant up
-- to date on its own and nobody runs a migration by hand.

DEFINE TABLE OVERWRITE departments SCHEMAFULL PERMISSIONS FOR select FULL;

-- What a person types and a document shows: QA, PROD, LAB.
--
-- Trimmed and upper-cased here rather than in the action, because `qa` and `QA`
-- are the same department to everybody who types either, and the unique index
-- below is what has to believe it. A second write path arriving later — an
-- import, a seed, another module — cannot fold the case differently, and the
-- rule does not depend on whichever code path remembers.
--
-- READONLY: a code is what other modules and printed documents point at, so
-- changing it would silently change what they mean. A department whose code was
-- wrong is archived and a new one is made, which leaves the old documents
-- saying what they always said.
DEFINE FIELD OVERWRITE code ON departments TYPE string READONLY
    VALUE string::uppercase(string::trim($value))
    ASSERT string::len($value) > 0 AND string::len($value) <= 24;

-- As with the code, every write path gets the same trimmed name. These bounds
-- keep one row and its screen bounded; they are storage rules, not owner-tunable
-- safety limits, and have no override.
DEFINE FIELD OVERWRITE name ON departments TYPE string
    VALUE string::trim($value)
    ASSERT string::len($value) > 0 AND string::len($value) <= 200;

-- Optional, and optional in the strong sense: a caller who does not mention it
-- leaves it alone, and only a caller who says `null` clears it
-- (docs/invariants.md 505, which this module refutes).
DEFINE FIELD OVERWRITE description ON departments TYPE option<string>
    ASSERT $value = NONE OR string::len($value) <= 2000;

-- Archived rather than deleted. A department that closes is still on last
-- year's employee records, so the row stays; it drops out of the list unless
-- the caller asks for it (docs/invariants.md 557).
--
-- Named after what the action does. `departments.archive` sets `archived` to
-- true, so nobody has to invert a flag in their head at every query.
DEFINE FIELD OVERWRITE archived ON departments TYPE bool DEFAULT false;

DEFINE FIELD OVERWRITE created_at ON departments TYPE datetime DEFAULT time::now() READONLY;
DEFINE FIELD OVERWRITE updated_at ON departments TYPE datetime
    DEFAULT time::now()
    VALUE time::now();
DEFINE FIELD OVERWRITE version ON departments TYPE int DEFAULT 1;

-- Optimistic concurrency, kept by the database rather than by whichever code
-- path remembers.
DEFINE EVENT OVERWRITE departments_version_moves ON TABLE departments
    WHEN $event = "UPDATE" AND $after.version != $before.version + 1
    THEN { THROW '{"code":"departments.stale","field":"version"}' };

-- No action deletes a department, and since version 2 no statement may either.
-- An employee's card links here with `record::exists`, and a department that
-- vanished between that check and the card's commit would leave the card
-- pointing at nothing (ADR 0014, idiom 11).
DEFINE EVENT OVERWRITE departments_are_never_deleted ON TABLE departments
    WHEN $event = "DELETE"
    THEN { THROW '{"code":"departments.never_deleted"}' };

-- One code per workspace, whatever case it was typed in — the field above
-- stores it folded, so the index does not have to fold anything. A tenant is a
-- database (ADR 0007), so this is simply unique: no composite key and no
-- org predicate to forget, which is where the previous system lost it.
--
-- Archived rows are in the index too. A code that has been used stays used:
-- reissuing QA to a different department would make two different things read
-- the same on every document that already names it.
DEFINE INDEX OVERWRITE departments_code ON departments FIELDS code UNIQUE;

-- recompute
-- Bring rows written before version 3 inside the new rules without deleting
-- one. Only excess characters are cut; a second apply matches no row and moves
-- no version. The single UPDATE also satisfies the optimistic-concurrency event.
UPDATE departments SET
    name = string::slice(string::trim(name), 0, 200),
    description = IF description = NONE THEN NONE ELSE string::slice(description, 0, 2000) END,
    version = version + 1
WHERE name != string::slice(string::trim(name), 0, 200)
   OR (description != NONE AND description != string::slice(description, 0, 2000));
