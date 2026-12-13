-- quality, schema version 4: check points and checks, nonconformities and
-- incidents, customer complaints and their log, and checklists (spec 022, the
-- community half of ADR 0027).
--
-- Applying this twice must change nothing. Every definition is OVERWRITE.

-- ─────────────────────────── check points and checks ───────────────────────────
--
-- Something measured on the way in or on the floor, with its unit and its
-- tolerance: a minimum, a maximum, or both. Put away, it takes no new checks.
DEFINE TABLE OVERWRITE check_point SCHEMAFULL PERMISSIONS FOR select FULL;
DEFINE FIELD OVERWRITE name ON check_point TYPE string
    ASSERT string::len(string::trim($value)) > 0;
DEFINE FIELD OVERWRITE unit ON check_point TYPE option<string>;
DEFINE FIELD OVERWRITE min_value ON check_point TYPE option<decimal>;
DEFINE FIELD OVERWRITE max_value ON check_point TYPE option<decimal>;
DEFINE FIELD OVERWRITE note ON check_point TYPE option<string>;
-- The accreditation scope item this point is bound to, when it is (spec 097's
-- register lives in the enterprise module, so this is the item's id and not a
-- link). Empty means the point is not bound.
DEFINE FIELD OVERWRITE scope ON check_point TYPE option<string>;
DEFINE FIELD OVERWRITE active ON check_point TYPE bool DEFAULT true;
DEFINE FIELD OVERWRITE version ON check_point TYPE int DEFAULT 1;
DEFINE EVENT OVERWRITE check_point_version_moves ON TABLE check_point
    WHEN $event = "UPDATE" AND $after.version != $before.version + 1
    THEN { THROW '{"code":"quality.stale","field":"version"}' };
DEFINE EVENT OVERWRITE check_point_has_a_tolerance ON TABLE check_point
    WHEN $event != "DELETE"
    THEN {
        IF $after.min_value = NONE AND $after.max_value = NONE {
            THROW '{"code":"quality.no_tolerance","field":"minValue"}'
        };
        IF $after.min_value != NONE AND $after.max_value != NONE
           AND $after.min_value > $after.max_value {
            THROW '{"code":"quality.min_above_max","field":"minValue"}'
        };
    };

-- A value recorded against a point: whether it passes is the server's, from
-- the tolerance, inclusive at both ends (docs/invariants.md 753), and the
-- tolerance is copied onto the check as it was (731). Never changed.
DEFINE TABLE OVERWRITE quality_check SCHEMAFULL PERMISSIONS FOR select, create, update, delete WHERE (company ?? type::record('company', 'the')) IN $auth.companies;
DEFINE FIELD OVERWRITE company ON quality_check TYPE record<company>
    DEFAULT type::record('company', 'the')
    VALUE $before.company ?? $value ?? type::record('company', 'the');
DEFINE FIELD OVERWRITE point ON quality_check TYPE record<check_point> READONLY
    ASSERT record::exists($value);
DEFINE FIELD OVERWRITE value ON quality_check TYPE decimal READONLY;
DEFINE FIELD OVERWRITE min_value ON quality_check TYPE option<decimal> READONLY;
DEFINE FIELD OVERWRITE max_value ON quality_check TYPE option<decimal> READONLY;
DEFINE FIELD OVERWRITE passed ON quality_check TYPE bool READONLY;
-- What it was made on — a supplier's batch, an instrument — in words.
DEFINE FIELD OVERWRITE made_on ON quality_check TYPE option<string> READONLY;
DEFINE FIELD OVERWRITE note ON quality_check TYPE option<string> READONLY;
DEFINE FIELD OVERWRITE checked_by ON quality_check TYPE record<app_user> READONLY;
DEFINE FIELD OVERWRITE checked_at ON quality_check TYPE datetime DEFAULT time::now() READONLY;
DEFINE INDEX OVERWRITE quality_check_of ON quality_check FIELDS point, checked_at;
DEFINE EVENT OVERWRITE quality_check_is_judged_by_its_tolerance ON TABLE quality_check
    WHEN $event = "CREATE"
    THEN {
        IF $after.point.active = false {
            THROW '{"code":"quality.point_put_away","field":"point"}'
        };
        IF $after.min_value != $after.point.min_value OR $after.max_value != $after.point.max_value {
            THROW '{"code":"quality.tolerance_as_it_is","field":"point"}'
        };
        LET $passes = ($after.min_value = NONE OR $after.value >= $after.min_value)
                  AND ($after.max_value = NONE OR $after.value <= $after.max_value);
        IF $after.passed != $passes {
            THROW '{"code":"quality.verdict_is_the_server_s","field":"value"}'
        };
    };
DEFINE EVENT OVERWRITE quality_check_is_kept ON TABLE quality_check
    WHEN $event = "UPDATE" OR $event = "DELETE"
    THEN { THROW '{"code":"quality.check_kept"}' };

-- ─────────────────────────── nonconformities and incidents ───────────────────────────
--
-- What went wrong, numbered per year (732): a nonconformity `UYG-`, an
-- incident `OLY-`. Each moves one step at a time from the state the person saw
-- (734, 735). A nonconformity comes from a person, a failing check, a
-- laboratory result out of specification or an escalated incident — each of
-- those at most once (726). Whether a CAPA was opened for it is the enterprise
-- module's to say (P5); this module only keeps the place.
DEFINE TABLE OVERWRITE nonconformity SCHEMAFULL PERMISSIONS FOR select, create, update, delete WHERE (company ?? type::record('company', 'the')) IN $auth.companies;
DEFINE FIELD OVERWRITE company ON nonconformity TYPE record<company>
    DEFAULT type::record('company', 'the')
    VALUE $before.company ?? $value ?? type::record('company', 'the');
DEFINE FIELD OVERWRITE number ON nonconformity TYPE string READONLY
    ASSERT string::matches($value, '^UYG-[0-9]{4}-[0-9]{4,}$');
DEFINE INDEX OVERWRITE nonconformity_number ON nonconformity FIELDS number UNIQUE;
DEFINE FIELD OVERWRITE title ON nonconformity TYPE string
    ASSERT string::len(string::trim($value)) > 0;
DEFINE FIELD OVERWRITE description ON nonconformity TYPE option<string>;
DEFINE FIELD OVERWRITE source ON nonconformity TYPE string READONLY
    ASSERT $value IN ['manual', 'check', 'result', 'incident'];
DEFINE FIELD OVERWRITE severity ON nonconformity TYPE string DEFAULT 'minor'
    ASSERT $value IN ['minor', 'major', 'critical'];
DEFINE FIELD OVERWRITE state ON nonconformity TYPE string DEFAULT 'open'
    ASSERT $value IN ['open', 'investigating', 'closed', 'cancelled'];
DEFINE FIELD OVERWRITE owner ON nonconformity TYPE option<record<app_user>>;
DEFINE FIELD OVERWRITE from_check ON nonconformity TYPE option<record<quality_check>> READONLY;
-- The laboratory's sample test it was opened for, by its id, from the event.
DEFINE FIELD OVERWRITE from_result ON nonconformity TYPE option<string> READONLY;
DEFINE FIELD OVERWRITE from_incident ON nonconformity TYPE option<record<incident>> READONLY;
DEFINE FIELD OVERWRITE capa_opened ON nonconformity TYPE bool DEFAULT false;
DEFINE FIELD OVERWRITE closing_note ON nonconformity TYPE option<string>;
DEFINE FIELD OVERWRITE closed_at ON nonconformity TYPE option<datetime>;
DEFINE FIELD OVERWRITE created_by ON nonconformity TYPE option<record<app_user>> READONLY;
DEFINE FIELD OVERWRITE created_at ON nonconformity TYPE datetime DEFAULT time::now() READONLY;
DEFINE FIELD OVERWRITE version ON nonconformity TYPE int DEFAULT 1;
-- The job that answers it, by its id (spec 110), chosen on its screen.
DEFINE FIELD OVERWRITE work_order ON nonconformity TYPE option<string>
    ASSERT $value = NONE OR string::len($value) <= 40;
DEFINE INDEX OVERWRITE nonconformity_work_order ON nonconformity FIELDS work_order;
DEFINE INDEX OVERWRITE nonconformity_from_check ON nonconformity FIELDS from_check UNIQUE;
DEFINE INDEX OVERWRITE nonconformity_from_result ON nonconformity FIELDS from_result UNIQUE;
DEFINE INDEX OVERWRITE nonconformity_from_incident ON nonconformity FIELDS from_incident UNIQUE;
DEFINE EVENT OVERWRITE nonconformity_version_moves ON TABLE nonconformity
    WHEN $event = "UPDATE" AND $after.version != $before.version + 1
    THEN { THROW '{"code":"quality.stale","field":"version"}' };
DEFINE EVENT OVERWRITE nonconformity_moves_one_step ON TABLE nonconformity
    WHEN $event = "UPDATE" AND $before.state != $after.state
    THEN {
        LET $allowed = { open: ['investigating', 'cancelled'],
                         investigating: ['closed', 'cancelled'], closed: [], cancelled: [] };
        IF !($after.state IN ($allowed[$before.state] ?? [])) {
            THROW '{"code":"quality.cannot_move","field":"state"}'
        };
        IF $after.state IN ['closed', 'cancelled']
           AND string::len(string::trim($after.closing_note ?? '')) = 0 {
            THROW '{"code":"quality.closing_needs_a_note","field":"closingNote"}'
        };
    };
DEFINE EVENT OVERWRITE nonconformity_closed_is_kept ON TABLE nonconformity
    WHEN $event = "UPDATE" AND $before.state IN ['closed', 'cancelled']
    THEN { THROW '{"code":"quality.closed","field":"state"}' };
DEFINE EVENT OVERWRITE nonconformity_is_kept ON TABLE nonconformity
    WHEN $event = "DELETE"
    THEN { THROW '{"code":"quality.kept"}' };

DEFINE TABLE OVERWRITE incident SCHEMAFULL PERMISSIONS FOR select, create, update, delete WHERE (company ?? type::record('company', 'the')) IN $auth.companies;
DEFINE FIELD OVERWRITE company ON incident TYPE record<company>
    DEFAULT type::record('company', 'the')
    VALUE $before.company ?? $value ?? type::record('company', 'the');
DEFINE FIELD OVERWRITE number ON incident TYPE string READONLY
    ASSERT string::matches($value, '^OLY-[0-9]{4}-[0-9]{4,}$');
DEFINE INDEX OVERWRITE incident_number ON incident FIELDS number UNIQUE;
DEFINE FIELD OVERWRITE title ON incident TYPE string
    ASSERT string::len(string::trim($value)) > 0;
DEFINE FIELD OVERWRITE description ON incident TYPE option<string>;
DEFINE FIELD OVERWRITE severity ON incident TYPE string DEFAULT 'minor'
    ASSERT $value IN ['minor', 'major', 'critical'];
DEFINE FIELD OVERWRITE state ON incident TYPE string DEFAULT 'open'
    ASSERT $value IN ['open', 'closed', 'escalated'];
DEFINE FIELD OVERWRITE happened_on ON incident TYPE string
    ASSERT string::matches($value, '^[0-9]{4}-[0-9]{2}-[0-9]{2}$');
DEFINE FIELD OVERWRITE closing_note ON incident TYPE option<string>;
DEFINE FIELD OVERWRITE created_by ON incident TYPE record<app_user> READONLY;
DEFINE FIELD OVERWRITE created_at ON incident TYPE datetime DEFAULT time::now() READONLY;
DEFINE FIELD OVERWRITE version ON incident TYPE int DEFAULT 1;
-- The job that answers it, by its id (spec 110), chosen on its screen.
DEFINE FIELD OVERWRITE work_order ON incident TYPE option<string>
    ASSERT $value = NONE OR string::len($value) <= 40;
DEFINE INDEX OVERWRITE incident_work_order ON incident FIELDS work_order;
DEFINE EVENT OVERWRITE incident_version_moves ON TABLE incident
    WHEN $event = "UPDATE" AND $after.version != $before.version + 1
    THEN { THROW '{"code":"quality.stale","field":"version"}' };
DEFINE EVENT OVERWRITE incident_moves_one_step ON TABLE incident
    WHEN $event = "UPDATE" AND $before.state != $after.state
    THEN {
        LET $allowed = { open: ['closed', 'escalated'], closed: [], escalated: [] };
        IF !($after.state IN ($allowed[$before.state] ?? [])) {
            THROW '{"code":"quality.cannot_move","field":"state"}'
        };
        IF $after.state = 'escalated'
           AND count(SELECT id FROM nonconformity WHERE from_incident = $after.id) != 1 {
            THROW '{"code":"quality.escalated_once","field":"state"}'
        };
    };
DEFINE EVENT OVERWRITE incident_closed_is_kept ON TABLE incident
    WHEN $event = "UPDATE" AND $before.state IN ['closed', 'escalated']
    THEN { THROW '{"code":"quality.closed","field":"state"}' };
DEFINE EVENT OVERWRITE incident_is_kept ON TABLE incident
    WHEN $event = "DELETE"
    THEN { THROW '{"code":"quality.kept"}' };

-- ─────────────────────────── complaints ───────────────────────────
--
-- A customer's complaint, numbered per year (733): new → in review →
-- investigating → action → resolved → closed, one step at a time from the
-- state the person saw, or rejected with a reason (713, 737); closed or
-- rejected, it changes no more (722). Its log of calls, mails and letters is
-- written once and never changed.
DEFINE TABLE OVERWRITE complaint SCHEMAFULL PERMISSIONS FOR select, create, update, delete WHERE (company ?? type::record('company', 'the')) IN $auth.companies;
DEFINE FIELD OVERWRITE company ON complaint TYPE record<company>
    DEFAULT type::record('company', 'the')
    VALUE $before.company ?? $value ?? type::record('company', 'the');
DEFINE FIELD OVERWRITE number ON complaint TYPE string READONLY
    ASSERT string::matches($value, '^SK-[0-9]{4}-[0-9]{4,}$');
DEFINE INDEX OVERWRITE complaint_number ON complaint FIELDS number UNIQUE;
DEFINE FIELD OVERWRITE partner ON complaint TYPE option<record<partner>>
    ASSERT $value = NONE OR record::exists($value);
DEFINE FIELD OVERWRITE customer_name ON complaint TYPE string
    ASSERT string::len(string::trim($value)) > 0;
DEFINE FIELD OVERWRITE title ON complaint TYPE string
    ASSERT string::len(string::trim($value)) > 0;
DEFINE FIELD OVERWRITE description ON complaint TYPE option<string>;
-- What it is about, in words: a sample's code, an order's or an invoice's
-- number.
DEFINE FIELD OVERWRITE about ON complaint TYPE option<string>;
DEFINE FIELD OVERWRITE received_on ON complaint TYPE string
    ASSERT string::matches($value, '^[0-9]{4}-[0-9]{2}-[0-9]{2}$');
DEFINE FIELD OVERWRITE state ON complaint TYPE string DEFAULT 'new'
    ASSERT $value IN ['new', 'in_review', 'investigating', 'action', 'resolved', 'closed', 'rejected'];
DEFINE FIELD OVERWRITE answer ON complaint TYPE option<string>;
DEFINE FIELD OVERWRITE reject_reason ON complaint TYPE option<string>;
DEFINE FIELD OVERWRITE closed_at ON complaint TYPE option<datetime>;
DEFINE FIELD OVERWRITE capa_opened ON complaint TYPE bool DEFAULT false;
DEFINE FIELD OVERWRITE created_by ON complaint TYPE record<app_user> READONLY;
DEFINE FIELD OVERWRITE created_at ON complaint TYPE datetime DEFAULT time::now() READONLY;
DEFINE FIELD OVERWRITE version ON complaint TYPE int DEFAULT 1;
-- The job that answers it, by its id (spec 110), chosen on its screen.
DEFINE FIELD OVERWRITE work_order ON complaint TYPE option<string>
    ASSERT $value = NONE OR string::len($value) <= 40;
DEFINE INDEX OVERWRITE complaint_work_order ON complaint FIELDS work_order;
DEFINE INDEX OVERWRITE complaint_partner ON complaint FIELDS partner;
DEFINE EVENT OVERWRITE complaint_version_moves ON TABLE complaint
    WHEN $event = "UPDATE" AND $after.version != $before.version + 1
    THEN { THROW '{"code":"quality.stale","field":"version"}' };
DEFINE EVENT OVERWRITE complaint_moves_one_step ON TABLE complaint
    WHEN $event = "UPDATE" AND $before.state != $after.state
    THEN {
        LET $next = { new: 'in_review', in_review: 'investigating', investigating: 'action',
                      action: 'resolved', resolved: 'closed' };
        IF $after.state = 'rejected' {
            IF string::len(string::trim($after.reject_reason ?? '')) = 0 {
                THROW '{"code":"quality.reject_needs_a_reason","field":"rejectReason"}'
            };
        } ELSE IF $after.state != ($next[$before.state] ?? '') {
            THROW '{"code":"quality.cannot_move","field":"state"}'
        };
    };
DEFINE EVENT OVERWRITE complaint_closed_is_kept ON TABLE complaint
    WHEN $event = "UPDATE" AND $before.state IN ['closed', 'rejected']
    THEN { THROW '{"code":"quality.closed","field":"state"}' };
DEFINE EVENT OVERWRITE complaint_is_kept ON TABLE complaint
    WHEN $event = "DELETE"
    THEN { THROW '{"code":"quality.kept"}' };

DEFINE TABLE OVERWRITE complaint_message SCHEMAFULL PERMISSIONS FOR select FULL;
DEFINE FIELD OVERWRITE complaint ON complaint_message TYPE record<complaint> READONLY
    ASSERT record::exists($value);
DEFINE FIELD OVERWRITE happened_on ON complaint_message TYPE string READONLY
    ASSERT string::matches($value, '^[0-9]{4}-[0-9]{2}-[0-9]{2}$');
DEFINE FIELD OVERWRITE direction ON complaint_message TYPE string READONLY
    ASSERT $value IN ['from_customer', 'to_customer'];
DEFINE FIELD OVERWRITE channel ON complaint_message TYPE string READONLY
    ASSERT $value IN ['phone', 'email', 'letter', 'meeting', 'other'];
DEFINE FIELD OVERWRITE text ON complaint_message TYPE string READONLY
    ASSERT string::len(string::trim($value)) > 0;
DEFINE FIELD OVERWRITE recorded_by ON complaint_message TYPE record<app_user> READONLY;
DEFINE FIELD OVERWRITE recorded_at ON complaint_message TYPE datetime DEFAULT time::now() READONLY;
DEFINE INDEX OVERWRITE complaint_message_of ON complaint_message FIELDS complaint, recorded_at;
DEFINE EVENT OVERWRITE complaint_message_on_an_open_complaint ON TABLE complaint_message
    WHEN $event = "CREATE" AND $after.complaint.state IN ['closed', 'rejected']
    THEN { THROW '{"code":"quality.closed","field":"complaint"}' };
DEFINE EVENT OVERWRITE complaint_message_is_kept ON TABLE complaint_message
    WHEN $event = "UPDATE" OR $event = "DELETE"
    THEN { THROW '{"code":"quality.message_kept"}' };

-- ─────────────────────────── checklists ───────────────────────────
--
-- A template and its items in order; put away, it is not offered for new
-- runs (1082). A run copies the items as they are when it starts (1079) and is
-- completed once, with who and when, when every required item is ticked
-- (1094).
DEFINE TABLE OVERWRITE checklist_template SCHEMAFULL PERMISSIONS FOR select FULL;
DEFINE FIELD OVERWRITE name ON checklist_template TYPE string
    ASSERT string::len(string::trim($value)) > 0;
DEFINE FIELD OVERWRITE description ON checklist_template TYPE option<string>;
DEFINE FIELD OVERWRITE active ON checklist_template TYPE bool DEFAULT true;
DEFINE FIELD OVERWRITE version ON checklist_template TYPE int DEFAULT 1;
DEFINE EVENT OVERWRITE checklist_template_version_moves ON TABLE checklist_template
    WHEN $event = "UPDATE" AND $after.version != $before.version + 1
    THEN { THROW '{"code":"quality.stale","field":"version"}' };

DEFINE TABLE OVERWRITE checklist_item SCHEMAFULL PERMISSIONS FOR select FULL;
DEFINE FIELD OVERWRITE template ON checklist_item TYPE record<checklist_template> READONLY
    ASSERT record::exists($value);
DEFINE FIELD OVERWRITE position ON checklist_item TYPE int ASSERT $value >= 1;
DEFINE FIELD OVERWRITE text ON checklist_item TYPE string
    ASSERT string::len(string::trim($value)) > 0;
DEFINE FIELD OVERWRITE required ON checklist_item TYPE bool DEFAULT true;
DEFINE INDEX OVERWRITE checklist_item_of ON checklist_item FIELDS template, position UNIQUE;

DEFINE TABLE OVERWRITE checklist_run SCHEMAFULL PERMISSIONS FOR select, create, update, delete WHERE (company ?? type::record('company', 'the')) IN $auth.companies;
DEFINE FIELD OVERWRITE company ON checklist_run TYPE record<company>
    DEFAULT type::record('company', 'the')
    VALUE $before.company ?? $value ?? type::record('company', 'the');
DEFINE FIELD OVERWRITE template ON checklist_run TYPE record<checklist_template> READONLY;
DEFINE FIELD OVERWRITE template_name ON checklist_run TYPE string READONLY;
DEFINE FIELD OVERWRITE state ON checklist_run TYPE string DEFAULT 'open'
    ASSERT $value IN ['open', 'completed'];
DEFINE FIELD OVERWRITE note ON checklist_run TYPE option<string>;
DEFINE FIELD OVERWRITE started_by ON checklist_run TYPE record<app_user> READONLY;
DEFINE FIELD OVERWRITE started_at ON checklist_run TYPE datetime DEFAULT time::now() READONLY;
DEFINE FIELD OVERWRITE completed_by ON checklist_run TYPE option<record<app_user>>;
DEFINE FIELD OVERWRITE completed_at ON checklist_run TYPE option<datetime>;
DEFINE FIELD OVERWRITE version ON checklist_run TYPE int DEFAULT 1;
DEFINE EVENT OVERWRITE checklist_run_version_moves ON TABLE checklist_run
    WHEN $event = "UPDATE" AND $after.version != $before.version + 1
    THEN { THROW '{"code":"quality.stale","field":"version"}' };
DEFINE EVENT OVERWRITE checklist_run_starts_from_a_template_in_use ON TABLE checklist_run
    WHEN $event = "CREATE" AND $after.template.active = false
    THEN { THROW '{"code":"quality.template_put_away","field":"template"}' };
DEFINE EVENT OVERWRITE checklist_run_is_completed_once ON TABLE checklist_run
    WHEN $event = "UPDATE"
    THEN {
        IF $before.state = 'completed' {
            THROW '{"code":"quality.run_completed","field":"state"}'
        };
        IF $after.state = 'completed' {
            IF $after.completed_at = NONE OR $after.completed_by = NONE {
                THROW '{"code":"quality.run_completed","field":"state"}'
            };
            IF count(SELECT id FROM checklist_run_item
                     WHERE run = $after.id AND required = true AND ticked = false) > 0 {
                THROW '{"code":"quality.required_items_left","field":"state"}'
            };
        };
    };

DEFINE TABLE OVERWRITE checklist_run_item SCHEMAFULL PERMISSIONS FOR select FULL;
DEFINE FIELD OVERWRITE run ON checklist_run_item TYPE record<checklist_run> READONLY
    ASSERT record::exists($value);
DEFINE FIELD OVERWRITE position ON checklist_run_item TYPE int READONLY;
DEFINE FIELD OVERWRITE text ON checklist_run_item TYPE string READONLY;
DEFINE FIELD OVERWRITE required ON checklist_run_item TYPE bool READONLY;
DEFINE FIELD OVERWRITE ticked ON checklist_run_item TYPE bool DEFAULT false;
DEFINE FIELD OVERWRITE note ON checklist_run_item TYPE option<string>;
DEFINE FIELD OVERWRITE ticked_by ON checklist_run_item TYPE option<record<app_user>>;
DEFINE FIELD OVERWRITE ticked_at ON checklist_run_item TYPE option<datetime>;
DEFINE INDEX OVERWRITE checklist_run_item_of ON checklist_run_item FIELDS run, position UNIQUE;
DEFINE EVENT OVERWRITE checklist_run_item_on_an_open_run ON TABLE checklist_run_item
    WHEN $event = "UPDATE" AND $after.run.state != 'open'
    THEN { THROW '{"code":"quality.run_completed","field":"run"}' };
DEFINE EVENT OVERWRITE checklist_run_item_is_kept ON TABLE checklist_run_item
    WHEN $event = "DELETE"
    THEN { THROW '{"code":"quality.run_item_kept"}' };
