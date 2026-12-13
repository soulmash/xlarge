-- Inspection bodies (spec 158). An inspection is planned for a customer, an
-- item and a day, in a region, under a scheme. The inspector is authorised
-- for that scheme and that region, or the assignment is refused. Starting
-- copies the checklist. Issuing freezes a file. Nothing here is a type of
-- body: that record is not this edition's.

-- ─────────────────────────── the register ───────────────────────────

DEFINE TABLE OVERWRITE inspection_region SCHEMAFULL PERMISSIONS FOR select FULL;
DEFINE FIELD OVERWRITE name ON inspection_region TYPE string
    ASSERT string::len(string::trim($value)) > 0;
DEFINE FIELD OVERWRITE name_key ON inspection_region TYPE string;
DEFINE FIELD OVERWRITE version ON inspection_region TYPE int DEFAULT 1;
DEFINE INDEX OVERWRITE inspection_region_name ON inspection_region FIELDS name_key UNIQUE;
DEFINE EVENT OVERWRITE inspection_region_version_moves ON TABLE inspection_region
    WHEN $event = "UPDATE" AND $after.version != $before.version + 1
    THEN { THROW '{"code":"inspection.stale","field":"version"}' };
DEFINE EVENT OVERWRITE inspection_region_is_kept ON TABLE inspection_region
    WHEN $event = "DELETE"
    THEN { THROW '{"code":"inspection.region_kept"}' };

DEFINE TABLE OVERWRITE inspection_scheme SCHEMAFULL PERMISSIONS FOR select FULL;
DEFINE FIELD OVERWRITE name ON inspection_scheme TYPE string
    ASSERT string::len(string::trim($value)) > 0;
DEFINE FIELD OVERWRITE name_key ON inspection_scheme TYPE string;
DEFINE FIELD OVERWRITE active ON inspection_scheme TYPE bool DEFAULT true;
DEFINE FIELD OVERWRITE version ON inspection_scheme TYPE int DEFAULT 1;
DEFINE INDEX OVERWRITE inspection_scheme_name ON inspection_scheme FIELDS name_key UNIQUE;
DEFINE EVENT OVERWRITE inspection_scheme_version_moves ON TABLE inspection_scheme
    WHEN $event = "UPDATE" AND $after.version != $before.version + 1
    THEN { THROW '{"code":"inspection.stale","field":"version"}' };
DEFINE EVENT OVERWRITE inspection_scheme_is_kept ON TABLE inspection_scheme
    WHEN $event = "DELETE"
    THEN { THROW '{"code":"inspection.scheme_kept"}' };

DEFINE TABLE OVERWRITE inspection_authorisation SCHEMAFULL PERMISSIONS FOR select FULL;
DEFINE FIELD OVERWRITE employee ON inspection_authorisation TYPE record<employees>
    ASSERT record::exists($value);
DEFINE FIELD OVERWRITE scheme ON inspection_authorisation TYPE record<inspection_scheme>
    ASSERT record::exists($value);
DEFINE FIELD OVERWRITE regions ON inspection_authorisation TYPE array<record<inspection_region>>
    ASSERT array::len($value) > 0;
DEFINE FIELD OVERWRITE basis ON inspection_authorisation TYPE option<string>;
DEFINE FIELD OVERWRITE authorised_by ON inspection_authorisation TYPE record<app_user>;
DEFINE FIELD OVERWRITE authorised_at ON inspection_authorisation TYPE datetime DEFAULT time::now();
DEFINE FIELD OVERWRITE withdrawn ON inspection_authorisation TYPE bool DEFAULT false;
DEFINE FIELD OVERWRITE version ON inspection_authorisation TYPE int DEFAULT 1;
DEFINE INDEX OVERWRITE inspection_authorisation_of ON inspection_authorisation
    FIELDS employee, scheme UNIQUE;
DEFINE EVENT OVERWRITE inspection_authorisation_version_moves ON TABLE inspection_authorisation
    WHEN $event = "UPDATE" AND $after.version != $before.version + 1
    THEN { THROW '{"code":"inspection.stale","field":"version"}' };
DEFINE EVENT OVERWRITE inspection_authorisation_is_kept ON TABLE inspection_authorisation
    WHEN $event = "DELETE"
    THEN { THROW '{"code":"inspection.authorisation_kept"}' };

DEFINE TABLE OVERWRITE inspection_template SCHEMAFULL PERMISSIONS FOR select FULL;
DEFINE FIELD OVERWRITE name ON inspection_template TYPE string
    ASSERT string::len(string::trim($value)) > 0;
DEFINE FIELD OVERWRITE name_key ON inspection_template TYPE string;
DEFINE FIELD OVERWRITE active ON inspection_template TYPE bool DEFAULT true;
DEFINE FIELD OVERWRITE version ON inspection_template TYPE int DEFAULT 1;
DEFINE INDEX OVERWRITE inspection_template_name ON inspection_template FIELDS name_key UNIQUE;
DEFINE EVENT OVERWRITE inspection_template_version_moves ON TABLE inspection_template
    WHEN $event = "UPDATE" AND $after.version != $before.version + 1
    THEN { THROW '{"code":"inspection.stale","field":"version"}' };
DEFINE EVENT OVERWRITE inspection_template_is_kept ON TABLE inspection_template
    WHEN $event = "DELETE"
    THEN { THROW '{"code":"inspection.template_kept"}' };

DEFINE TABLE OVERWRITE inspection_template_item SCHEMAFULL PERMISSIONS FOR select FULL;
DEFINE FIELD OVERWRITE template ON inspection_template_item TYPE record<inspection_template>
    ASSERT record::exists($value);
DEFINE FIELD OVERWRITE position ON inspection_template_item TYPE int ASSERT $value >= 1;
DEFINE FIELD OVERWRITE text ON inspection_template_item TYPE string
    ASSERT string::len(string::trim($value)) > 0;
DEFINE FIELD OVERWRITE required ON inspection_template_item TYPE bool DEFAULT true;
DEFINE INDEX OVERWRITE inspection_template_item_of ON inspection_template_item
    FIELDS template, position UNIQUE;

-- ─────────────────────────── the inspection ───────────────────────────

DEFINE TABLE OVERWRITE inspection SCHEMAFULL PERMISSIONS FOR select FULL;
DEFINE FIELD OVERWRITE code ON inspection TYPE string READONLY
    ASSERT string::len(string::trim($value)) > 0;
DEFINE FIELD OVERWRITE partner ON inspection TYPE record<partner> READONLY
    ASSERT record::exists($value);
DEFINE FIELD OVERWRITE item ON inspection TYPE string
    ASSERT string::len(string::trim($value)) > 0;
DEFINE FIELD OVERWRITE site ON inspection TYPE option<string>;
DEFINE FIELD OVERWRITE region ON inspection TYPE record<inspection_region>
    ASSERT record::exists($value);
DEFINE FIELD OVERWRITE scheme ON inspection TYPE record<inspection_scheme> READONLY
    ASSERT record::exists($value);
DEFINE FIELD OVERWRITE template ON inspection TYPE record<inspection_template> READONLY
    ASSERT record::exists($value);
DEFINE FIELD OVERWRITE inspector ON inspection TYPE option<record<employees>>;
DEFINE FIELD OVERWRITE planned_on ON inspection TYPE string
    ASSERT string::len($value) = 10;
DEFINE FIELD OVERWRITE state ON inspection TYPE string DEFAULT 'planned'
    ASSERT $value IN ['planned', 'in_progress', 'done', 'cancelled'];
DEFINE FIELD OVERWRITE conclusion ON inspection TYPE option<string>;
DEFINE FIELD OVERWRITE started_at ON inspection TYPE option<datetime>;
DEFINE FIELD OVERWRITE completed_at ON inspection TYPE option<datetime>;
DEFINE FIELD OVERWRITE reason ON inspection TYPE option<string>;
DEFINE FIELD OVERWRITE version ON inspection TYPE int DEFAULT 1;
DEFINE INDEX OVERWRITE inspection_code ON inspection FIELDS code UNIQUE;
DEFINE EVENT OVERWRITE inspection_version_moves ON TABLE inspection
    WHEN $event = "UPDATE" AND $after.version != $before.version + 1
    THEN { THROW '{"code":"inspection.stale","field":"version"}' };
DEFINE EVENT OVERWRITE inspection_is_kept ON TABLE inspection
    WHEN $event = "DELETE"
    THEN { THROW '{"code":"inspection.kept"}' };
DEFINE EVENT OVERWRITE inspection_names_a_scheme_in_use ON TABLE inspection
    WHEN $event = "CREATE" AND $after.scheme.active = false
    THEN { THROW '{"code":"inspection.scheme_put_away","field":"scheme"}' };
DEFINE EVENT OVERWRITE inspection_names_a_template_in_use ON TABLE inspection
    WHEN $event = "CREATE" AND $after.template.active = false
    THEN { THROW '{"code":"inspection.template_put_away","field":"template"}' };
-- Planned, then in progress, then done. Cancelled only while it is open.
-- Done only when every required item has a verdict.
DEFINE EVENT OVERWRITE inspection_moves_one_step ON TABLE inspection
    WHEN $event = "UPDATE" AND $before.state != $after.state
    THEN {
        IF $before.state = 'planned' AND $after.state NOT IN ['in_progress', 'cancelled'] {
            THROW '{"code":"inspection.not_now","field":"state"}';
        };
        IF $before.state = 'in_progress' AND $after.state NOT IN ['done', 'cancelled'] {
            THROW '{"code":"inspection.not_now","field":"state"}';
        };
        IF $before.state IN ['done', 'cancelled'] {
            THROW '{"code":"inspection.not_now","field":"state"}';
        };
        IF $after.state = 'done' AND count(SELECT id FROM inspection_line
                WHERE inspection = $after.id AND required = true AND verdict = NONE) > 0 {
            THROW '{"code":"inspection.required_left","field":"state"}';
        };
    };
-- Once it is done or cancelled, the record stays. The conclusion may still
-- be written until a report exists.
DEFINE EVENT OVERWRITE inspection_is_closed ON TABLE inspection
    WHEN $event = "UPDATE" AND $before.state IN ['done', 'cancelled']
    THEN {
        IF $before.state != $after.state
            OR $before.code != $after.code
            OR $before.partner != $after.partner
            OR $before.item != $after.item
            OR $before.site != $after.site
            OR $before.region != $after.region
            OR $before.scheme != $after.scheme
            OR $before.template != $after.template
            OR $before.inspector != $after.inspector
            OR $before.planned_on != $after.planned_on
            OR $before.started_at != $after.started_at
            OR $before.completed_at != $after.completed_at
            OR $before.reason != $after.reason {
            THROW '{"code":"inspection.not_open","field":"state"}';
        };
        IF $before.conclusion != $after.conclusion
            AND count(SELECT id FROM inspection_report WHERE inspection = $after.id) > 0 {
            THROW '{"code":"inspection.issued","field":"conclusion"}';
        };
    };
-- Authorised for the scheme, and for the region. The two refusals stay
-- distinct. An inspector with no account cannot be told.
DEFINE EVENT OVERWRITE inspection_inspector_is_authorised ON TABLE inspection
    WHEN ($event = "CREATE" AND $after.inspector != NONE)
        OR ($event = "UPDATE" AND $after.inspector != NONE
            AND ($before.inspector != $after.inspector
                OR $before.region != $after.region
                OR $before.scheme != $after.scheme))
    THEN {
        IF $after.inspector.user = NONE {
            THROW '{"code":"inspection.no_account","field":"inspector"}';
        };
        IF count(SELECT id FROM inspection_authorisation
                WHERE employee = $after.inspector
                    AND scheme = $after.scheme
                    AND withdrawn = false) = 0 {
            THROW '{"code":"inspection.not_authorised","field":"inspector"}';
        };
        IF count(SELECT id FROM inspection_authorisation
                WHERE employee = $after.inspector
                    AND scheme = $after.scheme
                    AND withdrawn = false
                    AND $after.region IN regions) = 0 {
            THROW '{"code":"inspection.outside_region","field":"region"}';
        };
    };

-- Copied when the inspection starts. The text and whether it is required
-- stay as they were copied.
DEFINE TABLE OVERWRITE inspection_line SCHEMAFULL PERMISSIONS FOR select FULL;
DEFINE FIELD OVERWRITE inspection ON inspection_line TYPE record<inspection> READONLY
    ASSERT record::exists($value);
DEFINE FIELD OVERWRITE position ON inspection_line TYPE int READONLY ASSERT $value >= 1;
DEFINE FIELD OVERWRITE text ON inspection_line TYPE string READONLY;
DEFINE FIELD OVERWRITE required ON inspection_line TYPE bool READONLY;
DEFINE FIELD OVERWRITE verdict ON inspection_line TYPE option<string>
    ASSERT $value = NONE OR $value IN ['in_order', 'not_in_order', 'not_applicable'];
DEFINE FIELD OVERWRITE note ON inspection_line TYPE option<string>;
DEFINE FIELD OVERWRITE ticked_by ON inspection_line TYPE option<record<app_user>>;
DEFINE FIELD OVERWRITE ticked_at ON inspection_line TYPE option<datetime>;
DEFINE INDEX OVERWRITE inspection_line_of ON inspection_line FIELDS inspection, position UNIQUE;
DEFINE EVENT OVERWRITE inspection_line_is_copied_while_under_way ON TABLE inspection_line
    WHEN $event = "CREATE" AND $after.inspection.state != 'in_progress'
    THEN { THROW '{"code":"inspection.not_open","field":"inspection"}' };
DEFINE EVENT OVERWRITE inspection_line_while_under_way ON TABLE inspection_line
    WHEN $event = "UPDATE" AND $after.inspection.state != 'in_progress'
    THEN { THROW '{"code":"inspection.not_open","field":"verdict"}' };
DEFINE EVENT OVERWRITE inspection_line_is_kept ON TABLE inspection_line
    WHEN $event = "DELETE"
    THEN { THROW '{"code":"inspection.line_kept"}' };

-- A photo is a file on one item. After a report exists the row stays.
DEFINE TABLE OVERWRITE inspection_photo SCHEMAFULL PERMISSIONS FOR select FULL;
DEFINE FIELD OVERWRITE line ON inspection_photo TYPE record<inspection_line> READONLY
    ASSERT record::exists($value);
DEFINE FIELD OVERWRITE inspection ON inspection_photo TYPE record<inspection> READONLY
    ASSERT record::exists($value);
DEFINE FIELD OVERWRITE file ON inspection_photo TYPE string READONLY;
DEFINE FIELD OVERWRITE name ON inspection_photo TYPE string READONLY;
DEFINE FIELD OVERWRITE checksum ON inspection_photo TYPE string READONLY;
DEFINE FIELD OVERWRITE taken_by ON inspection_photo TYPE record<app_user> READONLY;
DEFINE FIELD OVERWRITE taken_at ON inspection_photo TYPE datetime DEFAULT time::now() READONLY;
DEFINE EVENT OVERWRITE inspection_photo_while_under_way ON TABLE inspection_photo
    WHEN $event = "CREATE" AND $after.inspection.state != 'in_progress'
    THEN { THROW '{"code":"inspection.not_open","field":"line"}' };
DEFINE EVENT OVERWRITE inspection_photo_stays_once_issued ON TABLE inspection_photo
    WHEN $event = "DELETE"
        AND count(SELECT id FROM inspection_report WHERE inspection = $before.inspection) > 0
    THEN { THROW '{"code":"inspection.photo_kept"}' };

-- The frozen file. The first number is the inspection's. A later file names
-- that number and the reason, and the one before it is marked replaced.
DEFINE TABLE OVERWRITE inspection_report SCHEMAFULL PERMISSIONS FOR select FULL;
DEFINE FIELD OVERWRITE inspection ON inspection_report TYPE record<inspection> READONLY
    ASSERT record::exists($value);
DEFINE FIELD OVERWRITE number ON inspection_report TYPE string READONLY;
DEFINE FIELD OVERWRITE revision ON inspection_report TYPE int READONLY;
DEFINE FIELD OVERWRITE file ON inspection_report TYPE string READONLY;
DEFINE FIELD OVERWRITE digest ON inspection_report TYPE string READONLY;
DEFINE FIELD OVERWRITE amends ON inspection_report TYPE option<string> READONLY;
DEFINE FIELD OVERWRITE reason ON inspection_report TYPE option<string> READONLY;
DEFINE FIELD OVERWRITE issued_by ON inspection_report TYPE record<app_user> READONLY;
DEFINE FIELD OVERWRITE issued_at ON inspection_report TYPE datetime DEFAULT time::now() READONLY;
DEFINE FIELD OVERWRITE replaced_by ON inspection_report TYPE option<record<inspection_report>>;
DEFINE FIELD OVERWRITE report_guard ON inspection_report TYPE string
    VALUE IF replaced_by = NONE
          THEN string::concat(record::id(inspection), ':', <string> revision)
          ELSE <string> id END;
DEFINE INDEX OVERWRITE inspection_report_revision ON inspection_report FIELDS report_guard UNIQUE;
DEFINE FIELD OVERWRITE signature ON inspection_report TYPE option<string>;
-- The people frozen into the PDF are kept as snapshots too. Expiry clears
-- these fields and removes the file, while the report number and digest stay.
DEFINE FIELD OVERWRITE partner_name ON inspection_report TYPE option<string>;
DEFINE FIELD OVERWRITE inspector_name ON inspection_report TYPE option<string>;
DEFINE FIELD OVERWRITE photo_taker_names ON inspection_report TYPE option<string>;
-- Every issued report has a finite purpose and expiry. Rows from before this
-- rule are legacy: visible to the retention reviewer, never silently swept.
DEFINE FIELD OVERWRITE retention_state ON inspection_report TYPE string DEFAULT 'legacy'
    ASSERT $value IN ['legacy', 'active', 'expired'];
DEFINE FIELD OVERWRITE purpose ON inspection_report TYPE option<string>;
DEFINE FIELD OVERWRITE retention_until ON inspection_report TYPE option<datetime>;
DEFINE FIELD OVERWRITE legal_basis ON inspection_report TYPE option<string>;
DEFINE FIELD OVERWRITE legal_hold_until ON inspection_report TYPE option<datetime>;
DEFINE FIELD OVERWRITE erase_after_hold ON inspection_report TYPE bool DEFAULT false;
DEFINE FIELD OVERWRITE expired_at ON inspection_report TYPE option<datetime>;
DEFINE FIELD OVERWRITE reviewed_by ON inspection_report TYPE option<record<app_user>>;
DEFINE FIELD OVERWRITE reviewed_at ON inspection_report TYPE option<datetime>;
DEFINE FIELD OVERWRITE retention_version ON inspection_report TYPE int DEFAULT 1 ASSERT $value >= 1;
DEFINE EVENT OVERWRITE inspection_report_has_a_finite_purpose ON TABLE inspection_report
    WHEN $event = "CREATE" AND $after.retention_state = 'active' AND (
        $after.purpose = NONE
        OR string::len(string::trim($after.purpose ?? '')) = 0
        OR $after.retention_until = NONE
    )
    THEN { THROW '{"code":"inspection.retention_required","field":"retentionUntil"}' };
DEFINE EVENT OVERWRITE inspection_report_hold_is_a_decision ON TABLE inspection_report
    WHEN $event = "CREATE" AND (
        ($after.legal_hold_until = NONE) != ($after.legal_basis = NONE)
        OR ($after.legal_basis != NONE
            AND string::len(string::trim($after.legal_basis ?? '')) = 0)
    )
    THEN { THROW '{"code":"inspection.hold_incomplete","field":"legalBasis"}' };
DEFINE EVENT OVERWRITE inspection_report_is_kept ON TABLE inspection_report
    WHEN $event = "DELETE"
    THEN { THROW '{"code":"inspection.report_kept"}' };
DEFINE EVENT OVERWRITE inspection_report_changes_only_its_mark ON TABLE inspection_report
    WHEN $event = "UPDATE" AND (
        $before.number != $after.number
        OR $before.revision != $after.revision
        OR $before.file != $after.file
        OR $before.digest != $after.digest
        OR $before.amends != $after.amends
        OR ($before.reason != $after.reason AND $after.reason != NONE)
        OR $before.issued_by != $after.issued_by
        OR $before.inspection != $after.inspection
    )
    THEN { THROW '{"code":"inspection.report_kept"}' };
DEFINE EVENT OVERWRITE inspection_report_names_a_finished_inspection ON TABLE inspection_report
    WHEN $event = "CREATE" AND $after.inspection.state != 'done'
    THEN { THROW '{"code":"inspection.not_done","field":"state"}' };
DEFINE EVENT OVERWRITE inspection_report_names_a_conclusion ON TABLE inspection_report
    WHEN $event = "CREATE" AND (
        $after.inspection.conclusion = NONE
        OR string::len(string::trim($after.inspection.conclusion ?? '')) = 0
    )
    THEN { THROW '{"code":"inspection.no_conclusion","field":"conclusion"}' };
DEFINE EVENT OVERWRITE inspection_report_says_why_it_amends ON TABLE inspection_report
    WHEN $event = "CREATE" AND $after.revision > 0 AND (
        $after.reason = NONE OR string::len(string::trim($after.reason ?? '')) = 0
    )
    THEN { THROW '{"code":"inspection.say_why","field":"reason"}' };

-- Existing PDFs wait for an owner decision. The migration in lib.rs moves
-- their files behind the inspection read permission through the files API.
UPDATE inspection_report SET retention_state = 'legacy' WHERE retention_state = NONE;
UPDATE inspection_report SET retention_version = 1 WHERE retention_version = NONE;
UPDATE inspection_report SET erase_after_hold = false WHERE erase_after_hold = NONE;
