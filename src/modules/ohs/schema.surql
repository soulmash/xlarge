-- ohs, schema version 3 (specs 115 and 118): incidents and near misses
-- reported by anybody, investigated with their causes and their actions as
-- jobs, closed when every job is done; the risk register with its reviews;
-- who reads the health details; and a person's health card, the blood group.
--
-- Applying this twice must change nothing. Every definition is OVERWRITE.

-- ───────────────────────────── incidents ─────────────────────────────
DEFINE TABLE OVERWRITE ohs_incident SCHEMAFULL PERMISSIONS FOR select FULL;
DEFINE FIELD OVERWRITE code ON ohs_incident TYPE string READONLY;
DEFINE INDEX OVERWRITE ohs_incident_code ON ohs_incident FIELDS code UNIQUE;
DEFINE FIELD OVERWRITE kind ON ohs_incident TYPE string
    ASSERT $value IN ['injury', 'near_miss', 'damage'];
-- The instant it happened; shown in the workspace's timezone.
DEFINE FIELD OVERWRITE occurred_at ON ohs_incident TYPE datetime;
-- Where: a department, by id, and words.
DEFINE FIELD OVERWRITE department ON ohs_incident TYPE option<string>;
DEFINE FIELD OVERWRITE place ON ohs_incident TYPE option<string>
    ASSERT $value = NONE OR string::len($value) <= 200;
DEFINE FIELD OVERWRITE what ON ohs_incident TYPE string
    VALUE string::trim($value)
    ASSERT string::len($value) > 0 AND string::len($value) <= 4000;
-- Health data (a special category, KVKK): who was hurt — a staff card, or
-- words for somebody else — and how. Read only by the workspace's health
-- readers; never in the chain or a log; erased with the person.
DEFINE FIELD OVERWRITE hurt_employee ON ohs_incident TYPE option<record<employees>>;
DEFINE FIELD OVERWRITE hurt_other ON ohs_incident TYPE option<string>
    ASSERT $value = NONE OR string::len($value) <= 200;
DEFINE FIELD OVERWRITE injury ON ohs_incident TYPE option<string>
    ASSERT $value = NONE OR string::len($value) <= 2000;
-- A photo: an attachment of the platform's, by id.
DEFINE FIELD OVERWRITE photo ON ohs_incident TYPE option<string>;
DEFINE FIELD OVERWRITE state ON ohs_incident TYPE string DEFAULT 'reported'
    ASSERT $value IN ['reported', 'investigating', 'actions', 'closed'];
DEFINE FIELD OVERWRITE investigator ON ohs_incident TYPE option<record<app_user>>;
DEFINE FIELD OVERWRITE causes ON ohs_incident TYPE option<string>
    ASSERT $value = NONE OR string::len($value) <= 4000;
-- Its actions: jobs of work_orders, by id.
DEFINE FIELD OVERWRITE jobs ON ohs_incident TYPE array<string> DEFAULT [];
DEFINE FIELD OVERWRITE reason ON ohs_incident TYPE option<string>
    ASSERT $value = NONE OR string::len($value) <= 500;
DEFINE FIELD OVERWRITE reported_by ON ohs_incident TYPE record<app_user> READONLY;
DEFINE FIELD OVERWRITE created_at ON ohs_incident TYPE datetime DEFAULT time::now() READONLY;
DEFINE FIELD OVERWRITE closed_at ON ohs_incident TYPE option<datetime>;
DEFINE FIELD OVERWRITE version ON ohs_incident TYPE int DEFAULT 1;
DEFINE INDEX OVERWRITE ohs_incident_state ON ohs_incident FIELDS state;
DEFINE INDEX OVERWRITE ohs_incident_reported_by ON ohs_incident FIELDS reported_by;

-- Reported → investigating → actions → closed; closed back to investigating.
DEFINE EVENT OVERWRITE ohs_incident_a_move_is_one_of_its_ways ON TABLE ohs_incident
    WHEN $event = "UPDATE" AND $before.state != $after.state
         AND [$before.state, $after.state] NOTINSIDE [
             ['reported', 'investigating'], ['investigating', 'actions'],
             ['actions', 'closed'], ['closed', 'investigating']]
    THEN { THROW '{"code":"ohs.not_now","field":"state"}' };
DEFINE EVENT OVERWRITE ohs_incident_version_moves ON TABLE ohs_incident
    WHEN $event = "UPDATE" AND $after.version != $before.version + 1
    THEN { THROW '{"code":"ohs.stale","field":"version"}' };
DEFINE EVENT OVERWRITE ohs_incident_is_never_deleted ON TABLE ohs_incident
    WHEN $event = "DELETE"
    THEN { THROW '{"code":"ohs.kept"}' };

-- ──────────────────────────── health readers ────────────────────────────
--
-- Whom the owner names to read the health details, person by person: not a
-- permission, since an owner holds every permission. One row.
DEFINE TABLE OVERWRITE ohs_settings SCHEMAFULL PERMISSIONS FOR select FULL;
DEFINE FIELD OVERWRITE health_readers ON ohs_settings TYPE array<record<app_user>> DEFAULT []
    ASSERT array::len(array::distinct($value)) = array::len($value);
DEFINE FIELD OVERWRITE version ON ohs_settings TYPE int DEFAULT 1;

-- ───────────────────────────── health cards ─────────────────────────────
--
-- A staff card's health card (spec 118), keyed by the staff card's id: the
-- blood group, health data, read and written by the health readers above
-- alone; with none named, by nobody. The decision of 2026-09-18 put
-- it here, in the health file, and not on the staff card.
DEFINE TABLE OVERWRITE ohs_health_card SCHEMAFULL PERMISSIONS FOR select FULL;
DEFINE FIELD OVERWRITE employee ON ohs_health_card TYPE record<employees> READONLY
    ASSERT record::exists($value);
DEFINE FIELD OVERWRITE blood_group ON ohs_health_card TYPE option<string>
    ASSERT $value = NONE OR $value IN ['o_pos', 'o_neg', 'a_pos', 'a_neg', 'b_pos', 'b_neg',
                                       'ab_pos', 'ab_neg'];
DEFINE FIELD OVERWRITE version ON ohs_health_card TYPE int DEFAULT 1;
DEFINE INDEX OVERWRITE ohs_health_card_employee ON ohs_health_card FIELDS employee UNIQUE;
DEFINE EVENT OVERWRITE ohs_health_card_version_moves ON TABLE ohs_health_card
    WHEN $event = "UPDATE" AND $after.version != $before.version + 1
    THEN { THROW '{"code":"ohs.stale","field":"version"}' };
DEFINE EVENT OVERWRITE ohs_health_card_is_kept ON TABLE ohs_health_card
    WHEN $event = "DELETE"
    THEN { THROW '{"code":"ohs.kept"}' };

-- ─────────────────────────────── risks ───────────────────────────────
DEFINE TABLE OVERWRITE ohs_risk SCHEMAFULL PERMISSIONS FOR select FULL;
DEFINE FIELD OVERWRITE code ON ohs_risk TYPE string READONLY;
DEFINE INDEX OVERWRITE ohs_risk_code ON ohs_risk FIELDS code UNIQUE;
DEFINE FIELD OVERWRITE hazard ON ohs_risk TYPE string
    VALUE string::trim($value)
    ASSERT string::len($value) > 0 AND string::len($value) <= 200;
-- The place or task it is about.
DEFINE FIELD OVERWRITE place ON ohs_risk TYPE string
    VALUE string::trim($value)
    ASSERT string::len($value) > 0 AND string::len($value) <= 200;
DEFINE FIELD OVERWRITE likelihood_before ON ohs_risk TYPE int ASSERT $value >= 1 AND $value <= 5;
DEFINE FIELD OVERWRITE severity_before ON ohs_risk TYPE int ASSERT $value >= 1 AND $value <= 5;
DEFINE FIELD OVERWRITE likelihood_after ON ohs_risk TYPE int ASSERT $value >= 1 AND $value <= 5;
DEFINE FIELD OVERWRITE severity_after ON ohs_risk TYPE int ASSERT $value >= 1 AND $value <= 5;
DEFINE FIELD OVERWRITE controls ON ohs_risk TYPE option<string>
    ASSERT $value = NONE OR string::len($value) <= 4000;
DEFINE FIELD OVERWRITE owner ON ohs_risk TYPE record<app_user>;
DEFINE FIELD OVERWRITE cycle_months ON ohs_risk TYPE int DEFAULT 12
    ASSERT $value >= 1 AND $value <= 120;
-- When it is next reviewed: from the last review, or from the day it was
-- written.
DEFINE FIELD OVERWRITE next_review ON ohs_risk TYPE string
    ASSERT string::matches($value, '^[0-9]{4}-[0-9]{2}-[0-9]{2}$');
DEFINE FIELD OVERWRITE archived ON ohs_risk TYPE bool DEFAULT false;
DEFINE FIELD OVERWRITE created_at ON ohs_risk TYPE datetime DEFAULT time::now() READONLY;
DEFINE FIELD OVERWRITE version ON ohs_risk TYPE int DEFAULT 1;
DEFINE INDEX OVERWRITE ohs_risk_review ON ohs_risk FIELDS archived, next_review;
DEFINE EVENT OVERWRITE ohs_risk_version_moves ON TABLE ohs_risk
    WHEN $event = "UPDATE" AND $after.version != $before.version + 1
    THEN { THROW '{"code":"ohs.stale","field":"version"}' };
DEFINE EVENT OVERWRITE ohs_risk_is_kept ON TABLE ohs_risk
    WHEN $event = "DELETE"
    THEN { THROW '{"code":"ohs.kept"}' };

DEFINE TABLE OVERWRITE ohs_risk_review SCHEMAFULL PERMISSIONS FOR select FULL;
DEFINE FIELD OVERWRITE risk ON ohs_risk_review TYPE record<ohs_risk> READONLY;
DEFINE FIELD OVERWRITE day ON ohs_risk_review TYPE string READONLY
    ASSERT string::matches($value, '^[0-9]{4}-[0-9]{2}-[0-9]{2}$');
DEFINE FIELD OVERWRITE note ON ohs_risk_review TYPE option<string> READONLY
    ASSERT $value = NONE OR string::len($value) <= 2000;
DEFINE FIELD OVERWRITE by ON ohs_risk_review TYPE record<app_user> READONLY;
DEFINE FIELD OVERWRITE at ON ohs_risk_review TYPE datetime DEFAULT time::now() READONLY;
DEFINE INDEX OVERWRITE ohs_risk_review_risk ON ohs_risk_review FIELDS risk, day;
DEFINE EVENT OVERWRITE ohs_risk_review_is_kept ON TABLE ohs_risk_review
    WHEN $event = "UPDATE" OR $event = "DELETE"
    THEN { THROW '{"code":"ohs.kept"}' };
