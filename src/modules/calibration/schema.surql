-- calibration, schema version 2: bounded certificate numbers and notes.
-- Version 1 stays; applying this schema does not rewrite an existing row.
--
-- Which instruments are under calibration control, and every reading ever
-- issued for them. The hard entry gate of phase 3 reads this: a result may be
-- entered only against an instrument whose calibration is current on the day
-- (calibration.lock_status, published.rs).
--
-- An instrument is described once, in equipment; nothing here names one by
-- anything but its link (equipment_is_the_only_register_of_an_instrument). No
-- column points at a reference standard (that is phase 7's) or at any
-- laboratory table: phase 3 reads the lock, it is not linked from here.
--
-- Nothing is deleted, and an issued reading is never rewritten: a correction
-- is a new revision that names the one it revises.

-- ───────────────────────────── programmes ────────────────────────────

-- One instrument under calibration control, and the reading in force.
DEFINE TABLE OVERWRITE calibration SCHEMAFULL PERMISSIONS FOR select FULL;

-- The instrument. Required, the idiom-13 way: an option type, and the event
-- below names its absence. This workspace's, because a workspace is a
-- database (idiom 11). READONLY: a programme never moves to another instrument.
DEFINE FIELD OVERWRITE equipment ON calibration TYPE option<record<equipment>> READONLY
    ASSERT $value = NONE OR record::exists($value);

-- How many days a reading lasts when its certificate gives no due day.
-- No ASSERT, so the event below names the refusal on the right field.
DEFINE FIELD OVERWRITE interval_days ON calibration TYPE int;
DEFINE FIELD OVERWRITE note ON calibration TYPE option<string>
    ASSERT $value = NONE OR string::len($value) <= 2000
    VALUE IF $value = NONE OR string::len(string::trim($value)) = 0 THEN NONE
          ELSE string::trim($value) END;

-- `active` or `retired`, and retired is for good (docs/invariants.md 804).
-- There is no stored "overdue" or "valid": whether a reading is in date is a
-- question about a day, asked when somebody needs to know
-- (the_gate_reads_the_date_and_not_the_stored_state).
DEFINE FIELD OVERWRITE state ON calibration TYPE string DEFAULT 'active'
    ASSERT $value IN ['active', 'retired'];

-- The reading in force: the newest by the day it was calibrated, not the last
-- one typed in. A backdated certificate entered late is kept, and does not
-- replace a newer reading — least of all a newer failure.
DEFINE FIELD OVERWRITE current ON calibration TYPE option<record<calibration_record>>;

-- Who put the instrument under control. From the session, never the caller
-- (docs/invariants.md 791). No record::exists: the machine is app_user:system.
DEFINE FIELD OVERWRITE created_by ON calibration TYPE record<app_user> READONLY;
DEFINE FIELD OVERWRITE created_at ON calibration TYPE datetime DEFAULT time::now() READONLY;
DEFINE FIELD OVERWRITE updated_at ON calibration TYPE datetime DEFAULT time::now() VALUE time::now();
DEFINE FIELD OVERWRITE version ON calibration TYPE int DEFAULT 1;

-- At most one active programme per instrument (idiom 10). `state ?? 'active'`
-- rather than `state`: fields are computed in the order of their names, and
-- `active_key` comes before `state`, so at creation `state` has not had its
-- default yet — without the fallback the key would be NONE, which the unique
-- index ignores, and a second enrolment would land.
DEFINE FIELD OVERWRITE active_key ON calibration
    VALUE IF (state ?? 'active') = 'active' THEN equipment ELSE NONE END;
DEFINE INDEX OVERWRITE calibration_one_active ON calibration FIELDS active_key UNIQUE;
DEFINE INDEX OVERWRITE calibration_of ON calibration FIELDS equipment;

DEFINE EVENT OVERWRITE calibration_version_moves ON TABLE calibration
    WHEN $event = "UPDATE" AND $after.version != $before.version + 1
    THEN { THROW '{"code":"calibration.stale","field":"version"}' };
DEFINE EVENT OVERWRITE calibration_is_never_deleted ON TABLE calibration
    WHEN $event = "DELETE" THEN { THROW '{"code":"calibration.never_deleted"}' };

DEFINE EVENT OVERWRITE calibration_is_whole ON TABLE calibration
    WHEN $event != "DELETE"
    THEN {
        IF $after.equipment = NONE {
            -- The row holds NONE, so there is no code to repeat. The hole is
            -- filled: a missing param is drawn as an ellipsis.
            THROW '{"code":"calibration.no_such_equipment","field":"equipment","params":{"code": ""}}' };
        IF $after.interval_days <= 0 {
            THROW '{"code":"calibration.interval_not_positive","field":"intervalDays"}' };
    };

-- Active to retired, and never back (docs/invariants.md 804, 806).
DEFINE EVENT OVERWRITE calibration_moves_along_its_transitions ON TABLE calibration
    WHEN $event = "UPDATE" AND $before.state != $after.state
    THEN {
        -- The parameters carry the dictionary key, not the column value: a code
        -- crosses the wire and the words come from the dictionary (ADR 0007).
        -- `calibration.state.active` / `.retired` are in both dictionaries; the
        -- bare values were not, so each language printed the English column.
        IF !($before.state = 'active' AND $after.state = 'retired') {
            THROW '{"code":"calibration.illegal_transition","field":"state","params":{"from":"'
                + 'calibration.state.' + $before.state
                + '","to":"' + 'calibration.state.' + $after.state + '"}}'
        };
    };

-- The reading in force is one of this programme's own, the programme is
-- active when it changes, and it only moves forward in time: a reading
-- calibrated before the one in force cannot replace it, unless it is a
-- revision of that very reading (a corrected certificate).
DEFINE EVENT OVERWRITE calibration_current_moves_forward ON TABLE calibration
    WHEN $event = "UPDATE" AND $after.current != $before.current
    THEN {
        IF $after.current = NONE {
            THROW '{"code":"calibration.current_is_kept","field":"current"}' };
        IF $after.state != 'active' {
            THROW '{"code":"calibration.retired","field":"current"}' };
        IF $after.current.calibration != $after.id {
            THROW '{"code":"calibration.record_of_another_programme","field":"current"}' };
        IF $before.current != NONE
            AND $after.current.revises != $before.current
            AND $after.current.calibrated_on < $before.current.calibrated_on {
            THROW '{"code":"calibration.older_than_current","field":"calibratedOn"}' };
    };

-- ────────────────────────────── readings ─────────────────────────────

-- One issued reading: what was calibrated, when, until when, and whether it
-- passed. Issued means fixed.
DEFINE TABLE OVERWRITE calibration_record SCHEMAFULL PERMISSIONS FOR select FULL;

DEFINE FIELD OVERWRITE calibration ON calibration_record TYPE record<calibration> READONLY
    ASSERT record::exists($value);
-- Calendar days (ADR 0007), as the certificate prints them.
DEFINE FIELD OVERWRITE calibrated_on ON calibration_record TYPE string READONLY
    ASSERT string::matches($value, '^[0-9]{4}-[0-9]{2}-[0-9]{2}$');
DEFINE FIELD OVERWRITE due_on ON calibration_record TYPE string READONLY
    ASSERT string::matches($value, '^[0-9]{4}-[0-9]{2}-[0-9]{2}$');
DEFINE FIELD OVERWRITE outcome ON calibration_record TYPE string READONLY
    ASSERT $value IN ['pass', 'fail'];
DEFINE FIELD OVERWRITE certificate_no ON calibration_record TYPE option<string> READONLY
    ASSERT $value = NONE OR string::len($value) <= 200;
DEFINE FIELD OVERWRITE note ON calibration_record TYPE option<string> READONLY
    ASSERT $value = NONE OR string::len($value) <= 2000;
-- The workspace's day it was typed in, so a reading cannot be dated after it.
DEFINE FIELD OVERWRITE recorded_on ON calibration_record TYPE string READONLY
    ASSERT string::matches($value, '^[0-9]{4}-[0-9]{2}-[0-9]{2}$');
-- 0 for a reading as first issued; a correction is the next number, names the
-- reading it revises, and says why.
DEFINE FIELD OVERWRITE revision ON calibration_record TYPE int DEFAULT 0 READONLY;
DEFINE FIELD OVERWRITE revises ON calibration_record TYPE option<record<calibration_record>> READONLY;
DEFINE FIELD OVERWRITE reason ON calibration_record TYPE option<string> READONLY
    ASSERT $value = NONE OR string::len($value) <= 2000;
DEFINE FIELD OVERWRITE created_by ON calibration_record TYPE record<app_user> READONLY;
DEFINE FIELD OVERWRITE created_at ON calibration_record TYPE datetime DEFAULT time::now() READONLY;

-- A reading is revised once; a second correction revises the first
-- correction. NONE — a first issue — is skipped by the index.
DEFINE INDEX OVERWRITE calibration_record_revised_once ON calibration_record FIELDS revises UNIQUE;
DEFINE INDEX OVERWRITE calibration_record_of ON calibration_record FIELDS calibration;

-- Issued means fixed: no update and no delete, by anybody.
DEFINE EVENT OVERWRITE calibration_record_is_never_rewritten ON TABLE calibration_record
    WHEN $event != "CREATE"
    THEN { THROW '{"code":"calibration.record_issued"}' };

DEFINE EVENT OVERWRITE calibration_record_is_whole ON TABLE calibration_record
    WHEN $event = "CREATE"
    THEN {
        IF $after.calibration.state != 'active' {
            THROW '{"code":"calibration.retired","field":"equipment"}' };
        IF $after.due_on < $after.calibrated_on {
            THROW '{"code":"calibration.due_before_calibrated","field":"dueOn"}' };
        IF $after.calibrated_on > $after.recorded_on {
            THROW '{"code":"calibration.calibrated_in_the_future","field":"calibratedOn"}' };
        IF $after.revision > 0 AND ($after.revises = NONE OR $after.reason = NONE) {
            THROW '{"code":"calibration.reason_required","field":"reason"}' };
        IF $after.revises != NONE AND (
            $after.revises.calibration != $after.calibration
            OR $after.revision != $after.revises.revision + 1) {
            THROW '{"code":"calibration.revision_out_of_line","field":"revises"}' };
    };
