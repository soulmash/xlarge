-- equipment, schema version 9.
--
-- The one register of instruments and assets, the work done on them, and the
-- plans that raise that work on its day. Calibration links here and describes
-- no instrument of its own (equipment_is_the_only_register_of_an_instrument).
-- No column points at a work centre (the roadmap); manufacturing adds that
-- link from its own side. Nothing is deleted (contract rule 16). Applied twice
-- with no effect the second time.

-- ─────────────────────────────── equipment ───────────────────────────

DEFINE TABLE OVERWRITE equipment SCHEMAFULL PERMISSIONS FOR select, create, update, delete WHERE (company ?? type::record('company', 'the')) IN $auth.companies;
DEFINE FIELD OVERWRITE company ON equipment TYPE record<company>
    DEFAULT type::record('company', 'the')
    VALUE $before.company ?? $value ?? type::record('company', 'the');

-- What is painted on the instrument: BAL-01. READONLY: last year's work and
-- certificates name it.
DEFINE FIELD OVERWRITE code ON equipment TYPE string READONLY
    VALUE string::trim($value)
    ASSERT string::len($value) > 0 AND string::len($value) <= 64;
-- One code per workspace whatever its case, archived rows included
-- (docs/invariants.md 780). fn::fold_key, not uppercase: the Turkish dotted
-- capital folds to the dotted small letter, as a person reads it.
DEFINE FIELD OVERWRITE code_key ON equipment VALUE fn::fold_key(code);
DEFINE INDEX OVERWRITE equipment_code ON equipment FIELDS company, code_key UNIQUE;
DEFINE EVENT OVERWRITE equipment_code_is_spelt_one_way ON TABLE equipment
    WHEN $event != "DELETE" AND string::matches($after.code, '\\p{Mn}')
    THEN { THROW '{"code":"equipment.code_not_normalised","field":"code"}' };

DEFINE FIELD OVERWRITE name ON equipment TYPE string
    VALUE string::trim($value) ASSERT string::len($value) > 0;

-- Words a person reads; nothing computes with them. Blank is nothing.
DEFINE FIELD OVERWRITE category ON equipment TYPE option<string>
    VALUE IF $value = NONE OR string::len(string::trim($value)) = 0 THEN NONE
          ELSE string::trim($value) END;
DEFINE FIELD OVERWRITE serial_no ON equipment TYPE option<string>
    VALUE IF $value = NONE OR string::len(string::trim($value)) = 0 THEN NONE
          ELSE string::trim($value) END;
DEFINE FIELD OVERWRITE location ON equipment TYPE option<string>
    VALUE IF $value = NONE OR string::len(string::trim($value)) = 0 THEN NONE
          ELSE string::trim($value) END;

-- The asset this one is part of. This workspace's, because a workspace is a
-- database (idiom 11).
DEFINE FIELD OVERWRITE parent ON equipment TYPE option<record<equipment>>
    ASSERT $value = NONE OR record::exists($value);

DEFINE FIELD OVERWRITE archived ON equipment TYPE bool DEFAULT false;
-- What its meter counts, if it has one (spec 034): hours run, cycles or
-- kilometres; or energy (spec 127): kilowatt-hours, cubic metres of gas or
-- of water. Fixed once it has a reading (`equipment_meter_is_fixed`).
DEFINE FIELD OVERWRITE meter_unit ON equipment TYPE option<string>
    ASSERT $value = NONE OR $value IN ['hours', 'cycles', 'km', 'kwh', 'gas_m3', 'water_m3'];
DEFINE FIELD OVERWRITE created_at ON equipment TYPE datetime DEFAULT time::now() READONLY;
DEFINE FIELD OVERWRITE updated_at ON equipment TYPE datetime DEFAULT time::now() VALUE time::now();
DEFINE FIELD OVERWRITE version ON equipment TYPE int DEFAULT 1;

DEFINE EVENT OVERWRITE equipment_version_moves ON TABLE equipment
    WHEN $event = "UPDATE" AND $after.version != $before.version + 1
    THEN { THROW '{"code":"equipment.stale","field":"version"}' };
DEFINE EVENT OVERWRITE equipment_is_never_deleted ON TABLE equipment
    WHEN $event = "DELETE" THEN { THROW '{"code":"equipment.never_deleted"}' };

-- ───────────────────────────── the asset tree ────────────────────────
-- No asset is its own parent or its parent's parent (docs/invariants.md 783),
-- including while two people write. The same shape as
-- employees_reporting_line_has_no_loop (employees/schema.surql:255-287): the
-- walk, the NONE complement, the refusing bound, and one key every change of
-- parent writes, so two such changes collide and the loser's rerun sees the
-- winner's edge (idiom 12). The seed creates the key before any race.
DEFINE EVENT OVERWRITE equipment_tree_has_no_loop ON TABLE equipment
    WHEN $event != "DELETE" AND $after.parent != NONE
         AND ($event = "CREATE" OR $after.parent != $before.parent)
    THEN {
        IF $after.parent = $after.id {
            THROW '{"code":"equipment.own_parent","field":"parent"}'
        };
        LET $above = array::complement(
            $after.parent.{..64+collect+inclusive}.parent, [NONE]);
        IF $after.id IN $above {
            THROW '{"code":"equipment.parent_loop","field":"parent"}'
        };
        IF array::len($above) > 64 {
            THROW '{"code":"equipment.tree_too_deep","field":"parent"}'
        };
        UPSERT type::record('equipment_tree', IF record::id($after.company ?? type::record('company', 'the')) = 'the'
            THEN 'only' ELSE record::id($after.company ?? type::record('company', 'the')) END)
            SET company = $after.company ?? type::record('company', 'the'), at = time::now();
    };
DEFINE TABLE OVERWRITE equipment_tree SCHEMAFULL PERMISSIONS FOR select, create, update, delete WHERE (company ?? type::record('company', 'the')) IN $auth.companies;
DEFINE FIELD OVERWRITE company ON equipment_tree TYPE record<company>
    DEFAULT type::record('company', 'the')
    VALUE $before.company ?? $value ?? type::record('company', 'the');
DEFINE FIELD OVERWRITE at ON equipment_tree TYPE datetime DEFAULT time::now();
DEFINE EVENT OVERWRITE equipment_tree_stays ON TABLE equipment_tree
    WHEN $event = "DELETE" THEN { THROW '{"code":"equipment.never_deleted"}' };

-- ─────────────────────────── maintenance plans ───────────────────────

DEFINE TABLE OVERWRITE maintenance_plan SCHEMAFULL PERMISSIONS FOR select, create, update, delete WHERE (company ?? type::record('company', 'the')) IN $auth.companies;
DEFINE FIELD OVERWRITE company ON maintenance_plan TYPE record<company>
    DEFAULT type::record('company', 'the')
    VALUE $before.company ?? $value ?? type::record('company', 'the');
-- Required, the idiom-13 way (option type, and the event below names the
-- absence). READONLY: a plan never moves to another instrument.
DEFINE FIELD OVERWRITE equipment ON maintenance_plan TYPE option<record<equipment>> READONLY
    ASSERT $value = NONE OR record::exists($value);
DEFINE FIELD OVERWRITE title ON maintenance_plan TYPE string
    VALUE string::trim($value) ASSERT string::len($value) > 0;
-- No ASSERT: it would refuse as db.invalid_value before the event names it.
DEFINE FIELD OVERWRITE interval_days ON maintenance_plan TYPE int;
-- A calendar day where the workspace is (ADR 0007): text that sorts as a day.
DEFINE FIELD OVERWRITE next_due_on ON maintenance_plan TYPE option<string>
    ASSERT $value = NONE OR string::matches($value, '^[0-9]{4}-[0-9]{2}-[0-9]{2}$');
-- Due by its meter too, whichever comes first (spec 034): every so many of
-- the instrument's units, and the reading at which it next falls due. The
-- mark is NONE until the instrument has a reading: a new interval waits for
-- one rather than raising work at once (docs/invariants.md 785).
DEFINE FIELD OVERWRITE interval_meter ON maintenance_plan TYPE option<decimal>;
DEFINE FIELD OVERWRITE next_meter_due ON maintenance_plan TYPE option<decimal>;
DEFINE FIELD OVERWRITE archived ON maintenance_plan TYPE bool DEFAULT false;
DEFINE FIELD OVERWRITE created_at ON maintenance_plan TYPE datetime DEFAULT time::now() READONLY;
DEFINE FIELD OVERWRITE updated_at ON maintenance_plan TYPE datetime DEFAULT time::now() VALUE time::now();
DEFINE FIELD OVERWRITE version ON maintenance_plan TYPE int DEFAULT 1;
DEFINE INDEX OVERWRITE maintenance_plan_due ON maintenance_plan FIELDS next_due_on;

DEFINE EVENT OVERWRITE maintenance_plan_is_whole ON TABLE maintenance_plan
    WHEN $event != "DELETE"
    THEN {
        IF $after.equipment = NONE {
            -- The row holds NONE, so there is no code to repeat. The hole is
            -- filled: a missing param is drawn as an ellipsis.
            THROW '{"code":"equipment.no_such_equipment","field":"equipment","params":{"code": ""}}' };
        IF $after.interval_days <= 0 {
            THROW '{"code":"equipment.interval_not_positive","field":"intervalDays"}' };
        IF $after.next_due_on = NONE {
            THROW '{"code":"equipment.day_required","field":"nextDueOn"}' };
        IF $after.interval_meter != NONE AND $after.interval_meter <= 0dec {
            THROW '{"code":"equipment.meter_interval_not_positive","field":"intervalMeter"}' };
        IF $after.interval_meter != NONE AND $after.equipment.meter_unit = NONE {
            THROW '{"code":"equipment.meter_unit_needed","field":"intervalMeter"}' };
    };
DEFINE EVENT OVERWRITE maintenance_plan_version_moves ON TABLE maintenance_plan
    WHEN $event = "UPDATE" AND $after.version != $before.version + 1
    THEN { THROW '{"code":"equipment.stale","field":"version"}' };
DEFINE EVENT OVERWRITE maintenance_plan_is_never_deleted ON TABLE maintenance_plan
    WHEN $event = "DELETE" THEN { THROW '{"code":"equipment.never_deleted"}' };

-- ────────────────────────── maintenance stages ───────────────────────
-- The stages the workspace keeps for its maintenance work (spec 178): its
-- own names and order, each saying which of the four fixed states it stands
-- for. A stage is put away, never deleted. The four sown ones are named by
-- the dictionary until somebody renames them.

DEFINE TABLE OVERWRITE maintenance_stage SCHEMAFULL PERMISSIONS FOR select, create, update, delete WHERE (company ?? type::record('company', 'the')) IN $auth.companies;
DEFINE FIELD OVERWRITE company ON maintenance_stage TYPE record<company>
    DEFAULT type::record('company', 'the')
    VALUE $before.company ?? $value ?? type::record('company', 'the');
DEFINE FIELD OVERWRITE name ON maintenance_stage TYPE option<string>
    VALUE IF $value = NONE OR string::len(string::trim($value)) = 0 THEN NONE
          ELSE string::trim($value) END;
DEFINE FIELD OVERWRITE kind ON maintenance_stage TYPE string
    ASSERT $value IN ['new', 'in_progress', 'done', 'cancelled'];
DEFINE FIELD OVERWRITE position ON maintenance_stage TYPE int ASSERT $value >= 0;
DEFINE FIELD OVERWRITE archived ON maintenance_stage TYPE bool DEFAULT false;
DEFINE FIELD OVERWRITE version ON maintenance_stage TYPE int DEFAULT 1;
DEFINE INDEX OVERWRITE maintenance_stage_order ON maintenance_stage FIELDS position;
DEFINE EVENT OVERWRITE maintenance_stage_version_moves ON TABLE maintenance_stage
    WHEN $event = "UPDATE" AND $after.version != $before.version + 1
    THEN { THROW '{"code":"equipment.stale","field":"version"}' };
DEFINE EVENT OVERWRITE maintenance_stage_is_never_deleted ON TABLE maintenance_stage
    WHEN $event = "DELETE" THEN { THROW '{"code":"equipment.never_deleted"}' };
-- A stage that stands for another state may not be moved while work is in
-- it: the state of that work would stop meaning the stage it is in.
DEFINE EVENT OVERWRITE maintenance_stage_kind_fits_its_work ON TABLE maintenance_stage
    WHEN $event = "UPDATE" AND $after.kind != $before.kind
    THEN {
        IF count(SELECT id FROM maintenance_request
                 WHERE stage = $after.id LIMIT 1) > 0 {
            THROW '{"code":"equipment.stage_in_use","field":"kind"}' };
    };

-- ────────────────────────── maintenance requests ─────────────────────

DEFINE TABLE OVERWRITE maintenance_request SCHEMAFULL PERMISSIONS FOR select, create, update, delete WHERE (company ?? type::record('company', 'the')) IN $auth.companies;
DEFINE FIELD OVERWRITE company ON maintenance_request TYPE record<company>
    DEFAULT type::record('company', 'the')
    VALUE $before.company ?? $value ?? type::record('company', 'the');
-- For an instrument, always: the legacy allowed none (0035_maintenance.sql:45).
DEFINE FIELD OVERWRITE equipment ON maintenance_request TYPE option<record<equipment>> READONLY
    ASSERT $value = NONE OR record::exists($value);
DEFINE FIELD OVERWRITE title ON maintenance_request TYPE string
    VALUE string::trim($value) ASSERT string::len($value) > 0;
DEFINE FIELD OVERWRITE description ON maintenance_request TYPE option<string>
    VALUE IF $value = NONE OR string::len(string::trim($value)) = 0 THEN NONE
          ELSE string::trim($value) END;
-- A repair, or routine work a plan asked for (docs/invariants.md 766).
-- How soon it has to be seen to.
-- Optional in type, and read with its default (`?? 'x'`), because a row
-- written before this field existed has none: measured on surrealdb 3.2.4, a
-- field added as `string DEFAULT` makes every older row refuse any update
-- ("Expected string but found NONE"), and one added READONLY cannot be filled
-- in afterwards either.
DEFINE FIELD OVERWRITE priority ON maintenance_request TYPE option<string>
    ASSERT $value = NONE OR $value IN ['low', 'normal', 'high', 'urgent'];
DEFINE FIELD OVERWRITE kind ON maintenance_request TYPE string DEFAULT 'corrective' READONLY
    ASSERT $value IN ['corrective', 'preventive'];
DEFINE FIELD OVERWRITE state ON maintenance_request TYPE string DEFAULT 'new'
    ASSERT $value IN ['new', 'in_progress', 'done', 'cancelled'];
-- The stage the work stands in, from the workspace's own stages (spec 178).
-- Its kind is the state above; the two always say the same thing.
DEFINE FIELD OVERWRITE stage ON maintenance_request TYPE option<record<maintenance_stage>>
    ASSERT $value = NONE OR record::exists($value);
-- How long the work took, in whole minutes (spec 178). None until somebody
-- says. Never negative.
DEFINE FIELD OVERWRITE duration_minutes ON maintenance_request TYPE option<int>
    ASSERT $value = NONE OR $value >= 0;
-- Who does it: an employee's card of this workspace (idiom 11). Another
-- workspace's card is a row that is not here. Cards are never deleted, so the
-- order of a write and a card's change cannot matter.
DEFINE FIELD OVERWRITE assignee ON maintenance_request TYPE option<record<employees>>
    ASSERT $value = NONE OR record::exists($value);
-- The plan that raised it and the due day it was raised for. Only the
-- due-date run writes these.
DEFINE FIELD OVERWRITE plan ON maintenance_request TYPE option<record<maintenance_plan>> READONLY
    ASSERT $value = NONE OR record::exists($value);
DEFINE FIELD OVERWRITE due_on ON maintenance_request TYPE option<string> READONLY
    ASSERT $value = NONE OR string::matches($value, '^[0-9]{4}-[0-9]{2}-[0-9]{2}$');
-- The reading it fell due at, when its plan's meter raised it (spec 034).
-- Such a request carries the day it was raised as its due day, so the key
-- below stays one request per plan per day.
DEFINE FIELD OVERWRITE due_meter ON maintenance_request TYPE option<decimal> READONLY;
-- What the work cost (spec 034): a decimal in the workspace's base currency,
-- never negative, said while the work is in progress or once it is done; the
-- value it replaced is in the chain. Totals are read, never kept (ADR 0007).
DEFINE FIELD OVERWRITE cost ON maintenance_request TYPE option<decimal>;
DEFINE EVENT OVERWRITE maintenance_request_cost_is_for_work ON TABLE maintenance_request
    WHEN $event != "DELETE"
    THEN {
        IF $after.cost != NONE AND $after.cost < 0dec {
            THROW '{"code":"equipment.cost_negative","field":"cost"}' };
        IF ($event = "CREATE" AND $after.cost != NONE)
            OR ($event = "UPDATE" AND $after.cost != $before.cost
                AND !($after.state IN ['in_progress', 'done'])) {
            THROW '{"code":"equipment.cost_not_now","field":"cost"}' };
    };
-- A plan has at most one open request, whichever way it fell due (spec 034;
-- ADR 0014 idiom 10): the plan while the work is open, NONE once it is done
-- or cancelled, under a unique index that ignores NONE.
DEFINE FIELD OVERWRITE open_plan ON maintenance_request
    VALUE IF state IN ['new', 'in_progress'] THEN plan ELSE NONE END;
DEFINE INDEX OVERWRITE maintenance_request_open_per_plan ON maintenance_request FIELDS open_plan UNIQUE;
-- The workspace's day each step was taken on, written by equipment.move_request
-- from the clock, never from the caller (docs/invariants.md 790). A day and
-- not an instant, because calibration's guard compares it with a due day.
DEFINE FIELD OVERWRITE started_on ON maintenance_request TYPE option<string>
    ASSERT $value = NONE OR string::matches($value, '^[0-9]{4}-[0-9]{2}-[0-9]{2}$');
DEFINE FIELD OVERWRITE done_on ON maintenance_request TYPE option<string>
    ASSERT $value = NONE OR string::matches($value, '^[0-9]{4}-[0-9]{2}-[0-9]{2}$');
DEFINE FIELD OVERWRITE created_at ON maintenance_request TYPE datetime DEFAULT time::now() READONLY;
DEFINE FIELD OVERWRITE updated_at ON maintenance_request TYPE datetime DEFAULT time::now() VALUE time::now();
DEFINE FIELD OVERWRITE version ON maintenance_request TYPE int DEFAULT 1;

-- One request per plan per due day, however often and by whoever the run is
-- started (docs/invariants.md 761). Plain composite, never a computed array
-- (an array is indexed element by element). A request with no plan has plan =
-- NONE and never collides. This is the key two concurrent runs both write.
DEFINE INDEX OVERWRITE maintenance_request_once_per_due ON maintenance_request FIELDS plan, due_on UNIQUE;
DEFINE INDEX OVERWRITE maintenance_request_of ON maintenance_request FIELDS equipment;

DEFINE EVENT OVERWRITE maintenance_request_version_moves ON TABLE maintenance_request
    WHEN $event = "UPDATE" AND $after.version != $before.version + 1
    THEN { THROW '{"code":"equipment.stale","field":"version"}' };
DEFINE EVENT OVERWRITE maintenance_request_is_never_deleted ON TABLE maintenance_request
    WHEN $event = "DELETE" THEN { THROW '{"code":"equipment.never_deleted"}' };

-- A request names an instrument that is in use. A plan's request is
-- preventive, carries its due day, and is for the plan's own instrument. The
-- plan's instrument is READONLY, so reading it cannot race.
DEFINE EVENT OVERWRITE maintenance_request_is_whole ON TABLE maintenance_request
    WHEN $event != "DELETE"
    THEN {
        IF $after.equipment = NONE {
            -- The row holds NONE, so there is no code to repeat. The hole is
            -- filled: a missing param is drawn as an ellipsis.
            THROW '{"code":"equipment.no_such_equipment","field":"equipment","params":{"code": ""}}' };
        IF $event = "CREATE" AND $after.equipment.archived = true {
            THROW '{"code":"equipment.instrument_archived","field":"equipment"}' };
        IF $after.plan != NONE AND ($after.kind != 'preventive' OR $after.due_on = NONE) {
            THROW '{"code":"equipment.plan_request_is_preventive","field":"plan"}' };
        IF $after.plan != NONE AND $after.plan.equipment != $after.equipment {
            THROW '{"code":"equipment.plan_of_another_instrument","field":"plan"}' };
    };

-- A stage and the state it stands for are one thing (spec 178): work in a
-- stage whose kind is another state would read two ways on two screens.
DEFINE EVENT OVERWRITE maintenance_request_stage_matches_state ON TABLE maintenance_request
    WHEN $event != "DELETE" AND $after.stage != $before.stage
         AND $after.stage != NONE AND $after.stage.kind != $after.state
    THEN { THROW '{"code":"equipment.stage_state_mismatch","field":"stage"}' };

-- Born new (docs/invariants.md 766), and moved only along its transitions
-- (772). The shape of tenant_state_machine (platform.surql:42-56). No reopen:
-- the legacy offered it in code and never on a screen.
DEFINE EVENT OVERWRITE maintenance_request_is_born_new ON TABLE maintenance_request
    WHEN $event = "CREATE" AND $after.state != 'new'
    THEN { THROW '{"code":"equipment.request_born_new","field":"state"}' };
DEFINE EVENT OVERWRITE maintenance_request_moves_along_its_transitions ON TABLE maintenance_request
    WHEN $event = "UPDATE" AND $before.state != $after.state
    THEN {
        LET $allowed = {
            new: ['in_progress', 'cancelled'],
            in_progress: ['done', 'cancelled'],
            done: [],
            cancelled: []
        };
        -- turkish-on-purpose: the half-English sentence is the defect itself.
        -- The parameters carry the dictionary key, not the column value: a
        -- code crosses the wire and the words come from the dictionary (ADR
        -- 0007). `'new'` and `'done'` are not keys, so a Turkish reader was
        -- told "İş new durumundan done durumuna geçemez." beside a dropdown
        -- that had just shown those same states as "Yeni" and "Bitti". The
        -- idiom is the platform's own, in
        -- `approval_step_is_not_decided_by_whoever_asked`.
        IF !($after.state IN ($allowed[$before.state] ?? [])) {
            THROW '{"code":"equipment.illegal_transition","field":"state","params":{"from":"'
                + 'equipment.state.' + $before.state
                + '","to":"' + 'equipment.state.' + $after.state + '"}}'
        };
    };

-- Every step carries its day, and a day once written is never moved: the day
-- work started is what calibration's guard judged (docs/invariants.md 790).
DEFINE EVENT OVERWRITE maintenance_request_steps_carry_their_day ON TABLE maintenance_request
    WHEN $event != "DELETE"
    THEN {
        LET $s = $after.state;
        IF ($s = 'new' AND ($after.started_on != NONE OR $after.done_on != NONE))
            OR ($s = 'in_progress' AND ($after.started_on = NONE OR $after.done_on != NONE))
            OR ($s = 'done' AND ($after.started_on = NONE OR $after.done_on = NONE))
            OR ($s = 'cancelled' AND $after.done_on != NONE) {
            THROW '{"code":"equipment.step_without_its_day","field":"state"}'
        };
        IF $after.done_on != NONE AND $after.done_on < $after.started_on {
            THROW '{"code":"equipment.done_before_started","field":"doneOn"}'
        };
        -- A day once written is never moved, and a request that is closed
        -- gains no day at all: a request cancelled from `new` has no start day,
        -- and nothing may give it one afterwards.
        IF $event = "UPDATE"
            AND (($before.started_on != NONE AND $after.started_on != $before.started_on)
              OR ($before.done_on != NONE AND $after.done_on != $before.done_on)
              OR ($before.state IN ['done', 'cancelled']
                  AND ($after.started_on != $before.started_on
                       OR $after.done_on != $before.done_on))) {
            THROW '{"code":"equipment.stamp_is_fixed","field":"state"}'
        };
    };

-- ───────────────────────────── faults (spec 034) ─────────────────────
--
-- Somebody saying something is broken: anybody signed in, from a phone. It may
-- name an instrument of this workspace, or none (a leaking tap). Born
-- `reported`, moved reported → acknowledged → in progress → resolved, or to
-- resolved from any open state, and nowhere else; resolving stamps the instant
-- once, and a resolved fault is closed. Nothing is deleted.
DEFINE TABLE OVERWRITE equipment_fault SCHEMAFULL PERMISSIONS FOR select, create, update, delete WHERE (company ?? type::record('company', 'the')) IN $auth.companies;
DEFINE FIELD OVERWRITE company ON equipment_fault TYPE record<company>
    DEFAULT type::record('company', 'the')
    VALUE $before.company ?? $value ?? type::record('company', 'the');
DEFINE FIELD OVERWRITE title ON equipment_fault TYPE string
    VALUE string::trim($value) ASSERT string::len($value) > 0;
DEFINE FIELD OVERWRITE description ON equipment_fault TYPE option<string>
    VALUE IF $value = NONE OR string::len(string::trim($value)) = 0 THEN NONE
          ELSE string::trim($value) END;
DEFINE FIELD OVERWRITE location ON equipment_fault TYPE option<string>
    VALUE IF $value = NONE OR string::len(string::trim($value)) = 0 THEN NONE
          ELSE string::trim($value) END;
DEFINE FIELD OVERWRITE equipment ON equipment_fault TYPE option<record<equipment>>
    ASSERT $value = NONE OR record::exists($value);
DEFINE FIELD OVERWRITE severity ON equipment_fault TYPE string DEFAULT 'medium'
    ASSERT $value IN ['low', 'medium', 'high', 'critical'];
-- Whether the fault stops the instrument being used (spec 034, question 1),
-- a tick apart from its severity: an open fault that says so is what puts an
-- instrument out of service, what stops its bookings, and the only down time
-- its reliability counts.
DEFINE FIELD OVERWRITE stops_use ON equipment_fault TYPE bool DEFAULT false;
DEFINE FIELD OVERWRITE state ON equipment_fault TYPE string DEFAULT 'reported'
    ASSERT $value IN ['reported', 'acknowledged', 'in_progress', 'resolved'];
-- Who said it, from the session and never from the request.
DEFINE FIELD OVERWRITE reporter ON equipment_fault TYPE record<app_user> READONLY;
-- The work that fixes it: one request for this fault's instrument. A request
-- may carry several faults (three people reporting one broken pump).
DEFINE FIELD OVERWRITE request ON equipment_fault TYPE option<record<maintenance_request>>
    ASSERT $value = NONE OR record::exists($value);
DEFINE FIELD OVERWRITE resolved_at ON equipment_fault TYPE option<datetime>;
DEFINE FIELD OVERWRITE resolution ON equipment_fault TYPE option<string>
    VALUE IF $value = NONE OR string::len(string::trim($value)) = 0 THEN NONE
          ELSE string::trim($value) END;
DEFINE FIELD OVERWRITE created_at ON equipment_fault TYPE datetime DEFAULT time::now() READONLY;
DEFINE FIELD OVERWRITE updated_at ON equipment_fault TYPE datetime DEFAULT time::now() VALUE time::now();
DEFINE FIELD OVERWRITE version ON equipment_fault TYPE int DEFAULT 1;
-- How the list sorts, newest key first: open before resolved, then critical
-- before low by rank and never by spelling (the legacy sorted its Turkish
-- words, and critical came third), then the newest. A sort key, as an
-- instrument's folded code is; nothing is counted with it.
DEFINE FIELD OVERWRITE list_key ON equipment_fault
    VALUE string::concat(
        IF state = 'resolved' THEN '0' ELSE '1' END,
        <string> ({ critical: 3, high: 2, medium: 1, low: 0 }[severity] ?? 1),
        time::format(created_at, '%Y-%m-%dT%H:%M:%S%.9f'));
DEFINE INDEX OVERWRITE equipment_fault_of ON equipment_fault FIELDS equipment, state;
DEFINE INDEX OVERWRITE equipment_fault_list ON equipment_fault FIELDS list_key;
DEFINE INDEX OVERWRITE equipment_fault_request ON equipment_fault FIELDS request;
DEFINE INDEX OVERWRITE equipment_fault_reporter ON equipment_fault FIELDS reporter;

DEFINE EVENT OVERWRITE equipment_fault_version_moves ON TABLE equipment_fault
    WHEN $event = "UPDATE" AND $after.version != $before.version + 1
    THEN { THROW '{"code":"equipment.stale","field":"version"}' };
DEFINE EVENT OVERWRITE equipment_fault_is_never_deleted ON TABLE equipment_fault
    WHEN $event = "DELETE" THEN { THROW '{"code":"equipment.never_deleted"}' };

-- Born reported, unlinked and unstamped, whoever writes (docs/invariants.md
-- 921).
DEFINE EVENT OVERWRITE equipment_fault_is_born_reported ON TABLE equipment_fault
    WHEN $event = "CREATE"
         AND ($after.state != 'reported' OR $after.request != NONE
              OR $after.resolved_at != NONE OR $after.resolution != NONE)
    THEN { THROW '{"code":"equipment.fault_born_reported","field":"state"}' };

-- Its transitions (955), and resolving stamps the instant once.
DEFINE EVENT OVERWRITE equipment_fault_moves_along_its_transitions ON TABLE equipment_fault
    WHEN $event = "UPDATE" AND $before.state != $after.state
    THEN {
        LET $allowed = {
            reported: ['acknowledged', 'resolved'],
            acknowledged: ['in_progress', 'resolved'],
            in_progress: ['resolved'],
            resolved: []
        };
        IF !($after.state IN ($allowed[$before.state] ?? [])) {
            THROW '{"code":"equipment.fault_cannot_move","field":"state","params":{"from":"'
                + 'equipment.fault_state.' + $before.state
                + '","to":"' + 'equipment.fault_state.' + $after.state + '"}}'
        };
    };
DEFINE EVENT OVERWRITE equipment_fault_resolving_stamps_once ON TABLE equipment_fault
    WHEN $event = "UPDATE" AND $before.company != NONE
    THEN {
        IF ($after.state = 'resolved') != ($after.resolved_at != NONE) {
            THROW '{"code":"equipment.fault_stamp","field":"state"}'
        };
        -- A resolved fault is closed (1053): nothing on it changes again, its
        -- instrument above all, which would move its down time.
        IF $before.state = 'resolved' {
            THROW '{"code":"equipment.fault_closed","field":"state"}'
        };
    };

-- What it names (938, 939): an instrument of this workspace in use when it
-- is reported or moved to one, and a request for that same instrument that is
-- still open when it is linked.
DEFINE EVENT OVERWRITE equipment_fault_names_what_it_may ON TABLE equipment_fault
    WHEN $event != "DELETE"
    THEN {
        IF $after.equipment != NONE
            AND ($event = "CREATE" OR $after.equipment != $before.equipment)
            AND $after.equipment.archived = true {
            THROW '{"code":"equipment.instrument_archived","field":"equipment"}'
        };
        IF $after.request != NONE AND $after.equipment = NONE {
            THROW '{"code":"equipment.fault_needs_an_instrument","field":"request"}'
        };
        IF $after.request != NONE AND $after.request.equipment != $after.equipment {
            THROW '{"code":"equipment.fault_request_of_another_instrument","field":"request"}'
        };
        IF $after.request != NONE AND $after.request != $before.request
            AND !($after.request.state IN ['new', 'in_progress']) {
            THROW '{"code":"equipment.fault_request_closed","field":"request"}'
        };
        -- Once linked, a fault stays with its request: one request per fault.
        IF $event = "UPDATE" AND $before.request != NONE
            AND $after.request != $before.request {
            THROW '{"code":"equipment.fault_linked_already","field":"request"}'
        };
    };

-- ───────────────────────────── meters (spec 034) ─────────────────────
--
-- One row per instrument that two writes about it both touch: a reading, a
-- booking, a fault that stops it. Two at once collide on it, and the second,
-- run again, sees the first (ADR 0014, idiom 12).
DEFINE TABLE OVERWRITE equipment_key SCHEMAFULL PERMISSIONS FOR select, create, update, delete WHERE (company ?? type::record('company', 'the')) IN $auth.companies;
DEFINE FIELD OVERWRITE company ON equipment_key TYPE record<company>
    DEFAULT type::record('company', 'the')
    VALUE $before.company ?? $value ?? type::record('company', 'the');
DEFINE FIELD OVERWRITE at ON equipment_key TYPE datetime DEFAULT time::now();
DEFINE EVENT OVERWRITE equipment_key_stays ON TABLE equipment_key
    WHEN $event = "DELETE" THEN { THROW '{"code":"equipment.never_deleted"}' };

-- What an instrument's meter read: stamped by the server, never lower than
-- the last reading still counted, and struck out with who and why when it was
-- wrong, never changed or deleted.
DEFINE TABLE OVERWRITE equipment_reading SCHEMAFULL PERMISSIONS FOR select, create, update, delete WHERE (company ?? type::record('company', 'the')) IN $auth.companies;
DEFINE FIELD OVERWRITE company ON equipment_reading TYPE record<company>
    DEFAULT type::record('company', 'the')
    VALUE $before.company ?? $value ?? type::record('company', 'the');
DEFINE FIELD OVERWRITE equipment ON equipment_reading TYPE record<equipment> READONLY
    ASSERT record::exists($value);
DEFINE FIELD OVERWRITE value ON equipment_reading TYPE decimal READONLY;
DEFINE FIELD OVERWRITE read_at ON equipment_reading TYPE datetime
    VALUE $before ?? time::now() READONLY;
DEFINE FIELD OVERWRITE recorded_by ON equipment_reading TYPE record<app_user> READONLY;
DEFINE FIELD OVERWRITE struck_at ON equipment_reading TYPE option<datetime>;
DEFINE FIELD OVERWRITE struck_by ON equipment_reading TYPE option<record<app_user>>;
DEFINE FIELD OVERWRITE struck_why ON equipment_reading TYPE option<string>
    VALUE IF $value = NONE OR string::len(string::trim($value)) = 0 THEN NONE
          ELSE string::trim($value) END;
DEFINE FIELD OVERWRITE version ON equipment_reading TYPE int DEFAULT 1;
DEFINE INDEX OVERWRITE equipment_reading_of ON equipment_reading FIELDS equipment, read_at;

DEFINE EVENT OVERWRITE equipment_reading_is_never_deleted ON TABLE equipment_reading
    WHEN $event = "DELETE" THEN { THROW '{"code":"equipment.never_deleted"}' };
DEFINE EVENT OVERWRITE equipment_reading_counts_up ON TABLE equipment_reading
    WHEN $event = "CREATE"
    THEN {
        IF $after.equipment.meter_unit = NONE {
            THROW '{"code":"equipment.meter_unit_needed","field":"value"}' };
        IF $after.equipment.archived = true {
            THROW '{"code":"equipment.instrument_archived","field":"equipment"}' };
        IF $after.value < 0dec {
            THROW '{"code":"equipment.reading_negative","field":"value"}' };
        LET $last = (SELECT VALUE value FROM equipment_reading
            WHERE equipment = $after.equipment AND struck_at = NONE AND id != $after.id ORDER BY value DESC LIMIT 1)[0];
        IF $last != NONE AND $after.value < $last {
            THROW '{"code":"equipment.reading_below_last","field":"value","params":{"last":"'
                + <string> $last + '"}}' };
        UPSERT type::record('equipment_key', record::id($after.equipment))
            SET company = $after.company ?? type::record('company', 'the'), at = time::now();
    };
-- Struck out once, with why and by whom; nothing else on it changes.
DEFINE EVENT OVERWRITE equipment_reading_is_struck_once ON TABLE equipment_reading
    WHEN $event = "UPDATE" AND $before.company != NONE
    THEN {
        IF $before.struck_at != NONE {
            THROW '{"code":"equipment.reading_struck_already","field":"struckWhy"}' };
        IF $after.struck_at = NONE OR $after.struck_by = NONE OR $after.struck_why = NONE {
            THROW '{"code":"equipment.reading_strike_needs_why","field":"struckWhy"}' };
        IF $after.version != $before.version + 1 {
            THROW '{"code":"equipment.stale","field":"version"}' };
        UPSERT type::record('equipment_key', record::id($after.equipment))
            SET company = $after.company ?? type::record('company', 'the'), at = time::now();
    };

-- Its meter's unit is fixed once the instrument has a reading.
DEFINE EVENT OVERWRITE equipment_meter_is_fixed ON TABLE equipment
    WHEN $event = "UPDATE" AND $after.meter_unit != $before.meter_unit
    THEN {
        IF count(SELECT id FROM equipment_reading WHERE equipment = $after.id LIMIT 1) > 0 {
            THROW '{"code":"equipment.meter_unit_fixed","field":"meterUnit"}' };
    };

-- ──────────────────────────── bookings (spec 034) ───────────────────
--
-- An instrument booked from one instant to another, for a purpose. A booking
-- runs up to its end and not including it, so two back to back do not overlap
-- (docs/invariants.md 779). Refused for an instrument put away (773) or out
-- of service, and when it overlaps another live booking of the instrument.
-- Cancelled, never deleted, and a cancelled booking frees its time (784).
-- Every booking, and every fault that stops or frees an instrument, writes the
-- instrument's key row: two at once collide there, and the second, run again,
-- sees the first (ADR 0014, idiom 12), so no race books one slot twice and no
-- booking slips past the fault that stopped its instrument.
DEFINE TABLE OVERWRITE equipment_booking SCHEMAFULL PERMISSIONS FOR select, create, update, delete WHERE (company ?? type::record('company', 'the')) IN $auth.companies;
DEFINE FIELD OVERWRITE company ON equipment_booking TYPE record<company>
    DEFAULT type::record('company', 'the')
    VALUE $before.company ?? $value ?? type::record('company', 'the');
DEFINE FIELD OVERWRITE equipment ON equipment_booking TYPE record<equipment> READONLY
    ASSERT record::exists($value);
DEFINE FIELD OVERWRITE purpose ON equipment_booking TYPE string READONLY
    VALUE string::trim($value) ASSERT string::len($value) > 0;
DEFINE FIELD OVERWRITE note ON equipment_booking TYPE option<string> READONLY
    VALUE IF $value = NONE OR string::len(string::trim($value)) = 0 THEN NONE
          ELSE string::trim($value) END;
DEFINE FIELD OVERWRITE starts_at ON equipment_booking TYPE datetime READONLY;
DEFINE FIELD OVERWRITE starts_ns ON equipment_booking TYPE int VALUE fn::at_ns(starts_at);
DEFINE FIELD OVERWRITE ends_at ON equipment_booking TYPE datetime READONLY;
-- Who booked it, from the session and never from the request.
DEFINE FIELD OVERWRITE booked_by ON equipment_booking TYPE record<app_user> READONLY;
DEFINE FIELD OVERWRITE state ON equipment_booking TYPE string DEFAULT 'booked'
    ASSERT $value IN ['booked', 'cancelled'];
DEFINE FIELD OVERWRITE cancelled_at ON equipment_booking TYPE option<datetime>;
DEFINE FIELD OVERWRITE cancelled_by ON equipment_booking TYPE option<record<app_user>>;
DEFINE FIELD OVERWRITE created_at ON equipment_booking TYPE datetime DEFAULT time::now() READONLY;
DEFINE FIELD OVERWRITE version ON equipment_booking TYPE int DEFAULT 1;
DEFINE INDEX OVERWRITE equipment_booking_of ON equipment_booking FIELDS equipment, starts_ns;
DEFINE INDEX OVERWRITE equipment_booking_starts ON equipment_booking FIELDS starts_ns;

DEFINE EVENT OVERWRITE equipment_booking_is_never_deleted ON TABLE equipment_booking
    WHEN $event = "DELETE" THEN { THROW '{"code":"equipment.never_deleted"}' };

DEFINE EVENT OVERWRITE equipment_booking_fits ON TABLE equipment_booking
    WHEN $event = "CREATE"
    THEN {
        IF $after.state != 'booked' OR $after.cancelled_at != NONE OR $after.cancelled_by != NONE {
            THROW '{"code":"equipment.booking_born_booked","field":"state"}' };
        IF $after.ends_at <= $after.starts_at {
            THROW '{"code":"equipment.booking_ends_before_it_starts","field":"endsAt"}' };
        IF $after.equipment.archived = true {
            THROW '{"code":"equipment.instrument_archived","field":"equipment"}' };
        -- The key first, so a second booking or a stopping fault written at
        -- the same moment collides here whatever the reads below find.
        UPSERT type::record('equipment_key', record::id($after.equipment))
            SET company = $after.company ?? type::record('company', 'the'), at = time::now();
        IF count(SELECT id FROM equipment_fault
                 WHERE equipment = $after.equipment AND stops_use = true
                       AND state != 'resolved' LIMIT 1) > 0 {
            THROW '{"code":"equipment.out_of_service","field":"equipment"}' };
        IF count(SELECT id FROM equipment_booking
                 WHERE equipment = $after.equipment AND state = 'booked' AND id != $after.id
                       AND starts_ns < fn::at_ns($after.ends_at) AND ends_at > $after.starts_at
                 LIMIT 1) > 0 {
            THROW '{"code":"equipment.booking_overlaps","field":"startsAt"}' };
    };

-- Cancelled once, with who and when; nothing else on it changes.
-- Cancelling is the only change, once `starts_ns` is there. The fill of that
-- companion on a booking written before it existed is not a cancellation
-- (ADR 0043).
DEFINE EVENT OVERWRITE equipment_booking_is_cancelled_once ON TABLE equipment_booking
    WHEN $event = "UPDATE" AND $before.company != NONE AND $before.starts_ns != NONE
    THEN {
        IF $before.state = 'cancelled' {
            THROW '{"code":"equipment.booking_cancelled_already","field":"state"}' };
        IF $after.state != 'cancelled' OR $after.cancelled_at = NONE OR $after.cancelled_by = NONE {
            THROW '{"code":"equipment.booking_only_cancelled","field":"state"}' };
        IF $after.version != $before.version + 1 {
            THROW '{"code":"equipment.stale","field":"version"}' };
    };

-- A fault that stops an instrument, or stops stopping it, writes the
-- instrument's key: a booking written at the same moment collides with it and,
-- run again, sees it (spec 034).
DEFINE EVENT OVERWRITE equipment_fault_stopping_meets_on_the_key ON TABLE equipment_fault
    WHEN $event != "DELETE"
    THEN {
        LET $was = $event = "UPDATE" AND $before.stops_use = true
            AND $before.state != 'resolved' AND $before.equipment != NONE;
        LET $is = $after.stops_use = true AND $after.state != 'resolved'
            AND $after.equipment != NONE;
        IF $was AND (!$is OR $before.equipment != $after.equipment) {
            UPSERT type::record('equipment_key', record::id($before.equipment))
                SET company = $before.company ?? type::record('company', 'the'), at = time::now();
        };
        IF $is AND (!$was OR $before.equipment != $after.equipment) {
            UPSERT type::record('equipment_key', record::id($after.equipment))
            SET company = $after.company ?? type::record('company', 'the'), at = time::now();
        };
    };

-- ─────────────────────────── teams and parts (spec 178) ──────────────
-- A team looks after an instrument. A request that names no team is given
-- the instrument's team, by whoever writes the request. A part taken while
-- the work is open is its own row: it does not change the request's cost
-- and it does not move the request's version. Nothing here is deleted.
-- These are definitions, so they stay above the recompute marker: a new
-- workspace skips everything after it.

DEFINE TABLE OVERWRITE maintenance_team SCHEMAFULL PERMISSIONS FOR select, create, update, delete WHERE (company ?? type::record('company', 'the')) IN $auth.companies;
DEFINE FIELD OVERWRITE company ON maintenance_team TYPE record<company>
    DEFAULT type::record('company', 'the')
    VALUE $before.company ?? $value ?? type::record('company', 'the');
DEFINE FIELD OVERWRITE name ON maintenance_team TYPE string
    VALUE string::trim($value)
    ASSERT string::len($value) >= 1 AND string::len($value) <= 200;
DEFINE FIELD OVERWRITE version ON maintenance_team TYPE int DEFAULT 1;
DEFINE EVENT OVERWRITE maintenance_team_version_moves ON TABLE maintenance_team
    WHEN $event = "UPDATE" AND $after.version != $before.version + 1
    THEN { THROW '{"code":"equipment.stale","field":"version"}' };
DEFINE EVENT OVERWRITE maintenance_team_is_never_deleted ON TABLE maintenance_team
    WHEN $event = "DELETE" THEN { THROW '{"code":"equipment.never_deleted"}' };

DEFINE TABLE OVERWRITE maintenance_team_member SCHEMAFULL PERMISSIONS FOR select, create, update, delete WHERE (company ?? type::record('company', 'the')) IN $auth.companies;
DEFINE FIELD OVERWRITE company ON maintenance_team_member TYPE record<company>
    DEFAULT type::record('company', 'the')
    VALUE $before.company ?? $value ?? type::record('company', 'the');
DEFINE FIELD OVERWRITE team ON maintenance_team_member TYPE record<maintenance_team>
    ASSERT record::exists($value);
DEFINE FIELD OVERWRITE employee ON maintenance_team_member TYPE record<employees>
    ASSERT record::exists($value);
DEFINE INDEX OVERWRITE maintenance_team_member_once ON maintenance_team_member
    FIELDS team, employee UNIQUE;
DEFINE EVENT OVERWRITE maintenance_team_member_is_never_deleted ON TABLE maintenance_team_member
    WHEN $event = "DELETE" THEN { THROW '{"code":"equipment.never_deleted"}' };

DEFINE TABLE OVERWRITE maintenance_part SCHEMAFULL PERMISSIONS FOR select, create, update, delete WHERE (company ?? type::record('company', 'the')) IN $auth.companies;
DEFINE FIELD OVERWRITE company ON maintenance_part TYPE record<company>
    DEFAULT type::record('company', 'the')
    VALUE $before.company ?? $value ?? type::record('company', 'the');
DEFINE FIELD OVERWRITE request ON maintenance_part TYPE record<maintenance_request>
    ASSERT record::exists($value);
DEFINE FIELD OVERWRITE sku ON maintenance_part TYPE string
    VALUE string::trim($value) ASSERT string::len($value) > 0;
DEFINE FIELD OVERWRITE name ON maintenance_part TYPE string
    VALUE string::trim($value) ASSERT string::len($value) > 0;
DEFINE FIELD OVERWRITE qty ON maintenance_part TYPE decimal ASSERT $value > 0dec;
DEFINE FIELD OVERWRITE lot ON maintenance_part TYPE option<string>
    VALUE IF $value = NONE OR string::len(string::trim($value)) = 0 THEN NONE
          ELSE string::trim($value) END;
DEFINE FIELD OVERWRITE shelf ON maintenance_part TYPE string
    VALUE string::trim($value) ASSERT string::len($value) > 0;
DEFINE FIELD OVERWRITE version ON maintenance_part TYPE int DEFAULT 1;
DEFINE EVENT OVERWRITE maintenance_part_version_moves ON TABLE maintenance_part
    WHEN $event = "UPDATE" AND $after.version != $before.version + 1
    THEN { THROW '{"code":"equipment.stale","field":"version"}' };
DEFINE EVENT OVERWRITE maintenance_part_is_never_deleted ON TABLE maintenance_part
    WHEN $event = "DELETE" THEN { THROW '{"code":"equipment.never_deleted"}' };

-- The team that looks after this instrument, and the employee it is assigned
-- to. Both are this workspace's rows (idiom 11).
DEFINE FIELD OVERWRITE team ON equipment TYPE option<record<maintenance_team>>
    ASSERT $value = NONE OR record::exists($value);
DEFINE FIELD OVERWRITE holder ON equipment TYPE option<record<employees>>
    ASSERT $value = NONE OR record::exists($value);

-- The team the request landed on. Named on the request, or copied from the
-- instrument when the request names none.
DEFINE FIELD OVERWRITE team ON maintenance_request TYPE option<record<maintenance_team>>
    ASSERT $value = NONE OR record::exists($value);

-- Open work a plan raised before the one-open-request key existed is given
-- the key once, here, so the index sees it; a second application finds none.
UPDATE maintenance_request SET version = version + 1
    WHERE state IN ['new', 'in_progress'] AND plan != NONE AND open_plan = NONE;

-- spec 199: a child cannot be attached through the company wall, even by a raw write.
DEFINE EVENT OVERWRITE equipment_links_are_in_its_company ON TABLE equipment
    WHEN $event != "DELETE" AND (
        ($after.parent != NONE AND ($after.company ?? type::record('company', 'the')) != ($after.parent.company ?? type::record('company', 'the')))
        OR ($after.team != NONE AND ($after.company ?? type::record('company', 'the')) != ($after.team.company ?? type::record('company', 'the'))))
    THEN { THROW '{"code":"equipment.company_mismatch","field":"parent"}' };
DEFINE EVENT OVERWRITE maintenance_plan_is_in_its_company ON TABLE maintenance_plan
    WHEN $event != "DELETE"
        AND ($after.company ?? type::record('company', 'the')) != ($after.equipment.company ?? type::record('company', 'the'))
    THEN { THROW '{"code":"equipment.company_mismatch","field":"equipment"}' };
DEFINE EVENT OVERWRITE maintenance_request_is_in_its_company ON TABLE maintenance_request
    WHEN $event != "DELETE" AND (
        ($after.company ?? type::record('company', 'the')) != ($after.equipment.company ?? type::record('company', 'the'))
        OR ($after.plan != NONE AND ($after.company ?? type::record('company', 'the')) != ($after.plan.company ?? type::record('company', 'the')))
        OR ($after.stage != NONE AND ($after.company ?? type::record('company', 'the')) != ($after.stage.company ?? type::record('company', 'the')))
        OR ($after.team != NONE AND ($after.company ?? type::record('company', 'the')) != ($after.team.company ?? type::record('company', 'the'))))
    THEN { THROW '{"code":"equipment.company_mismatch","field":"equipment"}' };
DEFINE EVENT OVERWRITE equipment_fault_is_in_its_company ON TABLE equipment_fault
    WHEN $event != "DELETE" AND (
        ($after.equipment != NONE AND ($after.company ?? type::record('company', 'the')) != ($after.equipment.company ?? type::record('company', 'the')))
        OR ($after.request != NONE AND ($after.company ?? type::record('company', 'the')) != ($after.request.company ?? type::record('company', 'the'))))
    THEN { THROW '{"code":"equipment.company_mismatch","field":"equipment"}' };
DEFINE EVENT OVERWRITE equipment_reading_is_in_its_company ON TABLE equipment_reading
    WHEN $event != "DELETE"
        AND ($after.company ?? type::record('company', 'the')) != ($after.equipment.company ?? type::record('company', 'the'))
    THEN { THROW '{"code":"equipment.company_mismatch","field":"equipment"}' };
DEFINE EVENT OVERWRITE equipment_booking_is_in_its_company ON TABLE equipment_booking
    WHEN $event != "DELETE"
        AND ($after.company ?? type::record('company', 'the')) != ($after.equipment.company ?? type::record('company', 'the'))
    THEN { THROW '{"code":"equipment.company_mismatch","field":"equipment"}' };
DEFINE EVENT OVERWRITE maintenance_team_member_is_in_its_company ON TABLE maintenance_team_member
    WHEN $event != "DELETE"
        AND ($after.company ?? type::record('company', 'the')) != ($after.team.company ?? type::record('company', 'the'))
    THEN { THROW '{"code":"equipment.company_mismatch","field":"team"}' };
DEFINE EVENT OVERWRITE maintenance_part_is_in_its_company ON TABLE maintenance_part
    WHEN $event != "DELETE"
        AND ($after.company ?? type::record('company', 'the')) != ($after.request.company ?? type::record('company', 'the'))
    THEN { THROW '{"code":"equipment.company_mismatch","field":"request"}' };

-- recompute
-- The four stages a workspace starts with, for one that carried this module
-- before stages existed; a new workspace is given them by the seed. Each is
-- the dictionary's word for its kind until somebody renames it.
IF !record::exists(type::record('maintenance_stage', 'new')) {
    CREATE type::record('maintenance_stage', 'new') SET kind = 'new', position = 10;
};
IF !record::exists(type::record('maintenance_stage', 'in_progress')) {
    CREATE type::record('maintenance_stage', 'in_progress') SET kind = 'in_progress', position = 20;
};
IF !record::exists(type::record('maintenance_stage', 'done')) {
    CREATE type::record('maintenance_stage', 'done') SET kind = 'done', position = 30;
};
IF !record::exists(type::record('maintenance_stage', 'cancelled')) {
    CREATE type::record('maintenance_stage', 'cancelled') SET kind = 'cancelled', position = 40;
};
UPDATE maintenance_request SET stage = type::record('maintenance_stage', state),
    version = version + 1
    WHERE stage = NONE;
UPDATE equipment_booking WHERE starts_ns = NONE;


-- spec 199: rows written before the company wall belong to the first company.
UPDATE equipment SET company = type::record('company', 'the'), version = version + 1 WHERE company = NONE;
UPDATE equipment_tree SET company = type::record('company', 'the') WHERE company = NONE;
UPDATE maintenance_plan SET company = type::record('company', 'the'), version = version + 1 WHERE company = NONE;
UPDATE maintenance_stage SET company = type::record('company', 'the'), version = version + 1 WHERE company = NONE;
UPDATE maintenance_request SET company = type::record('company', 'the'), version = version + 1 WHERE company = NONE;
UPDATE equipment_fault SET company = type::record('company', 'the'), version = version + 1 WHERE company = NONE;
UPDATE equipment_key SET company = type::record('company', 'the') WHERE company = NONE;
UPDATE equipment_reading SET company = type::record('company', 'the'), version = version + 1 WHERE company = NONE;
UPDATE equipment_booking SET company = type::record('company', 'the'), version = version + 1 WHERE company = NONE;
UPDATE maintenance_team SET company = type::record('company', 'the'), version = version + 1 WHERE company = NONE;
UPDATE maintenance_team_member SET company = type::record('company', 'the') WHERE company = NONE;
UPDATE maintenance_part SET company = type::record('company', 'the'), version = version + 1 WHERE company = NONE;
