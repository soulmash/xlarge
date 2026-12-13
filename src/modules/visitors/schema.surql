-- visitors, schema version 1 (spec 127): visitors expected, checked in and
-- out at reception, or cancelled; who is in the building, read; a visitor's
-- name and company kept the owner's days and then erased by the nightly
-- sweep. No copy of an identity card, nor its number (the Board's principle
-- decision 2025/2120).
--
-- Applying this twice must change nothing. Every definition is OVERWRITE.

DEFINE TABLE OVERWRITE visit SCHEMAFULL PERMISSIONS FOR select FULL;
DEFINE FIELD OVERWRITE name ON visit TYPE string
    VALUE string::trim($value)
    ASSERT string::len($value) > 0 AND string::len($value) <= 200;
DEFINE FIELD OVERWRITE company ON visit TYPE option<string>
    ASSERT $value = NONE OR string::len($value) <= 200;
DEFINE FIELD OVERWRITE purpose ON visit TYPE option<string>
    ASSERT $value = NONE OR string::len($value) <= 500;
-- Whom they visit: an account, where somebody is named.
DEFINE FIELD OVERWRITE host ON visit TYPE option<record<app_user>>;
DEFINE FIELD OVERWRITE note ON visit TYPE option<string>
    ASSERT $value = NONE OR string::len($value) <= 1000;
-- The day expected, where the workspace is.
DEFINE FIELD OVERWRITE expected_on ON visit TYPE string
    ASSERT string::matches($value, '^[0-9]{4}-[0-9]{2}-[0-9]{2}$');
-- Expected, then in, then out; or cancelled while expected (956 to 958).
DEFINE FIELD OVERWRITE state ON visit TYPE string DEFAULT 'expected'
    ASSERT $value IN ['expected', 'in', 'out', 'cancelled'];
-- The moments, the server's.
DEFINE FIELD OVERWRITE in_at ON visit TYPE option<datetime>;
DEFINE FIELD OVERWRITE out_at ON visit TYPE option<datetime>;
DEFINE FIELD OVERWRITE erased ON visit TYPE bool DEFAULT false;
DEFINE FIELD OVERWRITE created_by ON visit TYPE record<app_user> READONLY;
DEFINE FIELD OVERWRITE created_at ON visit TYPE datetime DEFAULT time::now() READONLY;
DEFINE FIELD OVERWRITE version ON visit TYPE int DEFAULT 1;
DEFINE INDEX OVERWRITE visit_day ON visit FIELDS expected_on;
DEFINE INDEX OVERWRITE visit_state ON visit FIELDS state;
DEFINE EVENT OVERWRITE visit_a_move_is_one_of_its_ways ON TABLE visit
    WHEN $event = "UPDATE" AND $before.state != $after.state
         AND [$before.state, $after.state] NOTINSIDE [
             ['expected', 'in'], ['in', 'out'], ['expected', 'cancelled']]
    THEN { THROW '{"code":"visitors.not_now","field":"state"}' };
DEFINE EVENT OVERWRITE visit_version_moves ON TABLE visit
    WHEN $event = "UPDATE" AND $after.version != $before.version + 1
    THEN { THROW '{"code":"visitors.stale","field":"version"}' };
DEFINE EVENT OVERWRITE visit_is_kept ON TABLE visit
    WHEN $event = "DELETE"
    THEN { THROW '{"code":"visitors.kept"}' };

-- How many days a visitor is kept once their day has passed: the owner's,
-- 90 unless said.
DEFINE TABLE OVERWRITE visitors_settings SCHEMAFULL PERMISSIONS FOR select FULL;
DEFINE FIELD OVERWRITE keep_days ON visitors_settings TYPE int DEFAULT 90
    ASSERT $value >= 1 AND $value <= 180;
DEFINE FIELD OVERWRITE version ON visitors_settings TYPE int DEFAULT 1;
DEFINE EVENT OVERWRITE visitors_settings_version_moves ON TABLE visitors_settings
    WHEN $event = "UPDATE" AND $after.version != $before.version + 1
    THEN { THROW '{"code":"visitors.stale","field":"version"}' };
