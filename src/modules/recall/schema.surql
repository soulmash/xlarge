-- recall, schema version 2 (spec 108): one recall, the results and
-- certificates it read when it was opened, one notice per customer,
-- and one traceability pack for a lot. Applying this twice must change
-- nothing.

DEFINE TABLE OVERWRITE recall SCHEMAFULL PERMISSIONS FOR select FULL;
DEFINE FIELD OVERWRITE code ON recall TYPE string READONLY
    ASSERT string::len($value) > 0 AND string::len($value) <= 40;
DEFINE INDEX OVERWRITE recall_code ON recall FIELDS code UNIQUE;
DEFINE FIELD OVERWRITE source ON recall TYPE string READONLY
    ASSERT string::len($value) > 0 AND string::len($value) <= 80;
DEFINE FIELD OVERWRITE source_code ON recall TYPE string READONLY
    ASSERT string::len($value) > 0 AND string::len($value) <= 80;
DEFINE FIELD OVERWRITE source_kind ON recall TYPE string READONLY
    ASSERT $value IN ['lot', 'standard'];
DEFINE FIELD OVERWRITE state ON recall TYPE string ASSERT $value IN ['open'];
DEFINE FIELD OVERWRITE opened_by ON recall TYPE record<app_user> READONLY;
DEFINE EVENT OVERWRITE recall_is_kept ON TABLE recall
    WHEN $event = "UPDATE" OR $event = "DELETE"
    THEN { THROW '{"code":"recall.kept"}' };

-- A result or a certificate, copied at the moment the recall was opened.
-- A later change to the live row does not move this copy.
DEFINE TABLE OVERWRITE recall_finding SCHEMAFULL PERMISSIONS FOR select FULL;
DEFINE FIELD OVERWRITE recall ON recall_finding TYPE record<recall> READONLY;
DEFINE FIELD OVERWRITE kind ON recall_finding TYPE string READONLY
    ASSERT $value IN ['result', 'certificate'];
DEFINE FIELD OVERWRITE subject ON recall_finding TYPE string READONLY
    ASSERT string::len($value) > 0 AND string::len($value) <= 80;
DEFINE INDEX OVERWRITE recall_finding_once ON recall_finding FIELDS recall, kind, subject UNIQUE;
DEFINE FIELD OVERWRITE sample_code ON recall_finding TYPE option<string> READONLY;
DEFINE FIELD OVERWRITE method_code ON recall_finding TYPE option<string> READONLY;
DEFINE FIELD OVERWRITE parameter ON recall_finding TYPE option<string> READONLY;
DEFINE FIELD OVERWRITE value_text ON recall_finding TYPE option<string> READONLY;
DEFINE FIELD OVERWRITE result_state ON recall_finding TYPE option<string> READONLY;
DEFINE FIELD OVERWRITE used_on ON recall_finding TYPE option<string> READONLY;
DEFINE FIELD OVERWRITE number ON recall_finding TYPE option<string> READONLY;
DEFINE FIELD OVERWRITE revision ON recall_finding TYPE option<int> READONLY;
DEFINE FIELD OVERWRITE lot_code ON recall_finding TYPE option<string> READONLY;
DEFINE FIELD OVERWRITE day ON recall_finding TYPE option<string> READONLY;
DEFINE EVENT OVERWRITE recall_finding_is_kept ON TABLE recall_finding
    WHEN $event = "UPDATE" OR $event = "DELETE"
    THEN { THROW '{"code":"recall.kept"}' };

-- One customer, told once. The address is written with the row. A later
-- pass may only mark it queued, and may record the mail's id once.
DEFINE TABLE OVERWRITE recall_notice SCHEMAFULL PERMISSIONS FOR select FULL;
DEFINE FIELD OVERWRITE recall ON recall_notice TYPE record<recall> READONLY;
DEFINE FIELD OVERWRITE partner ON recall_notice TYPE string READONLY
    ASSERT string::len($value) > 0 AND string::len($value) <= 80;
DEFINE INDEX OVERWRITE recall_notice_once ON recall_notice FIELDS recall, partner UNIQUE;
DEFINE FIELD OVERWRITE partner_name ON recall_notice TYPE string READONLY
    ASSERT string::len($value) <= 200;
DEFINE FIELD OVERWRITE address ON recall_notice TYPE option<string> READONLY;
DEFINE FIELD OVERWRITE queued ON recall_notice TYPE bool DEFAULT false;
DEFINE FIELD OVERWRITE mail ON recall_notice TYPE option<string>;
-- One traceability pack for one lot. Asked for, made in the background,
-- and its link kept seven days (spec 108, decision 2).
DEFINE TABLE OVERWRITE recall_pack SCHEMAFULL PERMISSIONS NONE;
DEFINE FIELD OVERWRITE code ON recall_pack TYPE string READONLY
    ASSERT string::len($value) > 0 AND string::len($value) <= 40;
DEFINE INDEX OVERWRITE recall_pack_code ON recall_pack FIELDS code UNIQUE;
DEFINE FIELD OVERWRITE lot ON recall_pack TYPE string READONLY
    ASSERT string::len($value) > 0 AND string::len($value) <= 80;
DEFINE FIELD OVERWRITE lot_code ON recall_pack TYPE string READONLY
    ASSERT string::len($value) > 0 AND string::len($value) <= 80;
DEFINE FIELD OVERWRITE state ON recall_pack TYPE string
    ASSERT $value IN ['waiting', 'ready', 'expired'];
DEFINE FIELD OVERWRITE pdf ON recall_pack TYPE option<string>;
DEFINE FIELD OVERWRITE archive ON recall_pack TYPE option<string>;
DEFINE FIELD OVERWRITE token ON recall_pack TYPE option<string>;
DEFINE FIELD OVERWRITE until ON recall_pack TYPE option<datetime>;
DEFINE FIELD OVERWRITE asked_by ON recall_pack TYPE record<app_user> READONLY;
DEFINE EVENT OVERWRITE recall_pack_moves ON TABLE recall_pack
    WHEN $event = "UPDATE" AND $before.state != $after.state
    THEN {
        IF !(($before.state = 'waiting' AND $after.state = 'ready')
            OR ($before.state = 'ready' AND $after.state = 'expired')) {
            THROW '{"code":"recall.kept"}'
        };
    };
DEFINE EVENT OVERWRITE recall_pack_fields_stay ON TABLE recall_pack
    WHEN $event = "UPDATE" AND $before.state = $after.state
    THEN { THROW '{"code":"recall.kept"}' };
DEFINE EVENT OVERWRITE recall_pack_is_kept ON TABLE recall_pack
    WHEN $event = "DELETE"
    THEN { THROW '{"code":"recall.kept"}' };

DEFINE EVENT OVERWRITE recall_notice_marks_once ON TABLE recall_notice
    WHEN $event = "UPDATE" OR $event = "DELETE"
    THEN {
        IF $event = "DELETE"
            OR ($before.queued = true AND $after.queued = false)
            OR ($before.mail != NONE AND $before.mail != $after.mail) {
            THROW '{"code":"recall.kept"}'
        };
    };
