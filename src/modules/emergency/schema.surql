-- emergency, schema version 1 (spec 126): emergency plans by hazard with
-- their procedure, assembly point and who leads them; the drills held, never
-- changed; the contact book; the crisis centre's thresholds and its board.
--
-- Applying this twice must change nothing. Every definition is OVERWRITE.

-- ───────────────────────────── plans ─────────────────────────────
DEFINE TABLE OVERWRITE emergency_plan SCHEMAFULL PERMISSIONS FOR select FULL;
DEFINE FIELD OVERWRITE hazard ON emergency_plan TYPE string
    ASSERT $value IN ['fire', 'earthquake', 'flood', 'chemical_spill', 'gas_leak', 'power_cut', 'other'];
DEFINE FIELD OVERWRITE title ON emergency_plan TYPE string
    VALUE string::trim($value)
    ASSERT string::len($value) > 0 AND string::len($value) <= 200;
DEFINE FIELD OVERWRITE steps ON emergency_plan TYPE option<string>
    ASSERT $value = NONE OR string::len($value) <= 20000;
DEFINE FIELD OVERWRITE assembly_point ON emergency_plan TYPE option<string>
    ASSERT $value = NONE OR string::len($value) <= 200;
-- Who leads it: an account, where somebody is named.
DEFINE FIELD OVERWRITE leader ON emergency_plan TYPE option<record<app_user>>;
DEFINE FIELD OVERWRITE interval_months ON emergency_plan TYPE int DEFAULT 12
    ASSERT $value >= 1 AND $value <= 60;
-- The day the next drill is due: the last drill's day (or the day it was
-- written, before any) and its interval, written with each drill, never
-- moved back by an earlier one.
DEFINE FIELD OVERWRITE due_on ON emergency_plan TYPE string
    ASSERT string::matches($value, '^[0-9]{4}-[0-9]{2}-[0-9]{2}$');
DEFINE FIELD OVERWRITE written_on ON emergency_plan TYPE string READONLY;
DEFINE FIELD OVERWRITE active ON emergency_plan TYPE bool DEFAULT true;
DEFINE FIELD OVERWRITE created_by ON emergency_plan TYPE record<app_user> READONLY;
DEFINE FIELD OVERWRITE created_at ON emergency_plan TYPE datetime DEFAULT time::now() READONLY;
DEFINE FIELD OVERWRITE version ON emergency_plan TYPE int DEFAULT 1;
DEFINE INDEX OVERWRITE emergency_plan_due ON emergency_plan FIELDS active, due_on;
DEFINE EVENT OVERWRITE emergency_plan_version_moves ON TABLE emergency_plan
    WHEN $event = "UPDATE" AND $after.version != $before.version + 1
    THEN { THROW '{"code":"emergency.stale","field":"version"}' };
DEFINE EVENT OVERWRITE emergency_plan_is_kept ON TABLE emergency_plan
    WHEN $event = "DELETE"
    THEN { THROW '{"code":"emergency.kept"}' };

-- ───────────────────────────── drills ─────────────────────────────
--
-- A drill of a plan on a day: how many took part, who led it, what was
-- learnt; as it was written.
DEFINE TABLE OVERWRITE emergency_drill SCHEMAFULL PERMISSIONS FOR select FULL;
DEFINE FIELD OVERWRITE plan ON emergency_drill TYPE record<emergency_plan> READONLY
    ASSERT record::exists($value);
DEFINE FIELD OVERWRITE held_on ON emergency_drill TYPE string READONLY
    ASSERT string::matches($value, '^[0-9]{4}-[0-9]{2}-[0-9]{2}$');
DEFINE FIELD OVERWRITE participants ON emergency_drill TYPE int DEFAULT 0 READONLY
    ASSERT $value >= 0 AND $value <= 100000;
DEFINE FIELD OVERWRITE learnt ON emergency_drill TYPE option<string> READONLY
    ASSERT $value = NONE OR string::len($value) <= 5000;
DEFINE FIELD OVERWRITE created_by ON emergency_drill TYPE record<app_user> READONLY;
DEFINE FIELD OVERWRITE created_at ON emergency_drill TYPE datetime DEFAULT time::now() READONLY;
DEFINE INDEX OVERWRITE emergency_drill_plan ON emergency_drill FIELDS plan, held_on;
DEFINE EVENT OVERWRITE emergency_drill_is_as_written ON TABLE emergency_drill
    WHEN $event IN ["UPDATE", "DELETE"]
    THEN { THROW '{"code":"emergency.as_written"}' };

-- ───────────────────────────── contacts ─────────────────────────────
DEFINE TABLE OVERWRITE emergency_contact SCHEMAFULL PERMISSIONS FOR select FULL;
DEFINE FIELD OVERWRITE kind ON emergency_contact TYPE string
    ASSERT $value IN ['fire_brigade', 'ambulance', 'police', 'gas', 'electricity', 'water', 'doctor', 'internal', 'other'];
DEFINE FIELD OVERWRITE name ON emergency_contact TYPE string
    VALUE string::trim($value)
    ASSERT string::len($value) > 0 AND string::len($value) <= 200;
DEFINE FIELD OVERWRITE phone ON emergency_contact TYPE string
    VALUE string::trim($value)
    ASSERT string::len($value) > 0 AND string::len($value) <= 40;
DEFINE FIELD OVERWRITE note ON emergency_contact TYPE option<string>
    ASSERT $value = NONE OR string::len($value) <= 500;
-- The plan it belongs to, where it is one plan's.
DEFINE FIELD OVERWRITE plan ON emergency_contact TYPE option<record<emergency_plan>>;
DEFINE FIELD OVERWRITE archived ON emergency_contact TYPE bool DEFAULT false;
DEFINE FIELD OVERWRITE version ON emergency_contact TYPE int DEFAULT 1;
DEFINE EVENT OVERWRITE emergency_contact_version_moves ON TABLE emergency_contact
    WHEN $event = "UPDATE" AND $after.version != $before.version + 1
    THEN { THROW '{"code":"emergency.stale","field":"version"}' };

-- ───────────────────────────── the crisis centre ─────────────────────────────
--
-- Per figure of the board, the count at which it turns amber and red: one
-- row each (its id the figure's key), set again in place (1074); none set
-- reads as zero, which colours nothing (1080).
DEFINE TABLE OVERWRITE crisis_threshold SCHEMAFULL PERMISSIONS FOR select FULL;
DEFINE FIELD OVERWRITE amber ON crisis_threshold TYPE int DEFAULT 0 ASSERT $value >= 0;
DEFINE FIELD OVERWRITE red ON crisis_threshold TYPE int DEFAULT 0 ASSERT $value >= 0;
DEFINE FIELD OVERWRITE version ON crisis_threshold TYPE int DEFAULT 1;
-- The board's one row, `crisis_board:the`, rewritten by the minute's job
-- when its figures change: a screen following it is told, and reads again.
DEFINE TABLE OVERWRITE crisis_board SCHEMAFULL PERMISSIONS FOR select FULL;
DEFINE FIELD OVERWRITE figures ON crisis_board TYPE string;
DEFINE FIELD OVERWRITE at ON crisis_board TYPE datetime DEFAULT time::now() VALUE time::now();
