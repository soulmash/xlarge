-- teams, schema version 2 (spec 111): a name, a lead and its members, all of
-- them people who sign in; a job, an event or a shift may be for a team.
-- Version 2 stores the compared name with fn::fold_key, the fold the search
-- already used, so ISIK and ısık are one team. Rows written before that are
-- brought forward below `-- recompute`, and a row that already matches is
-- left as it is.
--
-- Applying this twice must change nothing. Every definition is OVERWRITE.

DEFINE TABLE OVERWRITE team SCHEMAFULL PERMISSIONS FOR select FULL;
DEFINE FIELD OVERWRITE name ON team TYPE string
    VALUE string::trim($value)
    ASSERT string::len($value) > 0 AND string::len($value) <= 120;
-- The name as compared: one team of a name, whatever its case and whichever
-- Turkish i was typed. The same fold the list searches with, so a name the
-- search treats as one cannot be stored as two.
DEFINE FIELD OVERWRITE name_key ON team VALUE fn::fold_key(name);
DEFINE INDEX OVERWRITE team_name ON team FIELDS name_key UNIQUE;
DEFINE FIELD OVERWRITE lead ON team TYPE option<record<app_user>>;
-- Its members, each once (1030); how many is read, never kept (904).
DEFINE FIELD OVERWRITE members ON team TYPE array<record<app_user>> DEFAULT []
    ASSERT array::len($value) <= 200 AND array::len(array::distinct($value)) = array::len($value);
DEFINE FIELD OVERWRITE active ON team TYPE bool DEFAULT true;
DEFINE FIELD OVERWRITE created_at ON team TYPE datetime DEFAULT time::now() READONLY;
DEFINE FIELD OVERWRITE version ON team TYPE int DEFAULT 1;
DEFINE EVENT OVERWRITE team_version_moves ON TABLE team
    WHEN $event = "UPDATE" AND $after.version != $before.version + 1
    THEN { THROW '{"code":"teams.stale","field":"version"}' };
DEFINE EVENT OVERWRITE team_is_kept ON TABLE team
    WHEN $event = "DELETE"
    THEN { THROW '{"code":"teams.kept"}' };

-- recompute
--
-- `name_key` moved from `string::lowercase(name)` to `fn::fold_key(name)`.
-- A VALUE field is stored when the row is written, so redefining it changes
-- the next write and nothing already there, and the unique index then
-- believes the old key. A write recomputes every VALUE field, and
-- `team_version_moves` refuses a write that does not move `version` by one.
-- The WHERE leaves a row whose key already matches, so a second apply writes
-- nothing. If two stored names fold together, the unique index refuses this
-- statement and the file is not recorded as applied.
UPDATE team SET version = version + 1 WHERE name_key != fn::fold_key(name);
