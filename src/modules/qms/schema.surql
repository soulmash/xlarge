-- qms, schema version 8 (spec 100, spec 101, spec 102): a CAPA, its actions, its 6M causes and
-- the effectiveness check. One CAPA per source. It closes only from in
-- progress, and only once every action is done and effectiveness is
-- recorded. The workspace's own days say when an overdue action is also
-- told to the manager. Applying this twice must change nothing.
--
-- `audit_finding` is named so a finding opens one CAPA. Its table is below
-- (spec 101).

DEFINE TABLE OVERWRITE capa SCHEMAFULL PERMISSIONS FOR select FULL;
DEFINE FIELD OVERWRITE number ON capa TYPE string READONLY
    ASSERT string::matches($value, '^CAPA-[0-9]{4}-[0-9]{4,}$');
DEFINE INDEX OVERWRITE capa_number ON capa FIELDS number UNIQUE;
DEFINE FIELD OVERWRITE title ON capa TYPE string READONLY
    ASSERT string::len(string::trim($value)) > 0;
DEFINE FIELD OVERWRITE source_kind ON capa TYPE string READONLY
    ASSERT $value IN ['nonconformity', 'incident', 'complaint', 'audit_finding'];
DEFINE FIELD OVERWRITE source_id ON capa TYPE string READONLY
    ASSERT string::len($value) > 0 AND string::len($value) <= 80;
DEFINE INDEX OVERWRITE capa_source ON capa FIELDS source_kind, source_id UNIQUE;
DEFINE FIELD OVERWRITE state ON capa TYPE string DEFAULT 'open'
    ASSERT $value IN ['open', 'in_progress', 'closed'];
DEFINE FIELD OVERWRITE opened_by ON capa TYPE record<app_user> READONLY;
DEFINE FIELD OVERWRITE opened_at ON capa TYPE datetime DEFAULT time::now() READONLY;
DEFINE FIELD OVERWRITE closed_at ON capa TYPE option<datetime>;
DEFINE FIELD OVERWRITE version ON capa TYPE int DEFAULT 1;
DEFINE INDEX OVERWRITE capa_state ON capa FIELDS state;
DEFINE EVENT OVERWRITE capa_version_moves ON TABLE capa
    WHEN $event = "UPDATE" AND $after.version != $before.version + 1
    THEN { THROW '{"code":"qms.stale","field":"version"}' };
DEFINE EVENT OVERWRITE capa_moves_one_step ON TABLE capa
    WHEN $event = "UPDATE" AND $before.state != $after.state
    THEN {
        LET $allowed = { open: ['in_progress'], in_progress: ['closed'], closed: [] };
        IF !($after.state IN ($allowed[$before.state] ?? [])) {
            THROW '{"code":"qms.cannot_move","field":"state"}'
        };
        LET $actions = array::len(SELECT VALUE id FROM capa_action WHERE capa = $after.id);
        LET $open = array::len(SELECT VALUE id FROM capa_action WHERE capa = $after.id AND done = false);
        LET $effect = array::len(SELECT VALUE id FROM capa_effectiveness WHERE capa = $after.id);
        IF $after.state = 'closed' AND ($actions = 0 OR $open > 0 OR $effect = 0) {
            THROW '{"code":"qms.not_ready"}'
        };
    };
DEFINE EVENT OVERWRITE capa_is_closed ON TABLE capa
    WHEN $event = "UPDATE" AND $before.state = 'closed'
    THEN { THROW '{"code":"qms.closed","field":"state"}' };
DEFINE EVENT OVERWRITE capa_is_kept ON TABLE capa
    WHEN $event = "DELETE"
    THEN { THROW '{"code":"qms.kept"}' };

-- One thing somebody does, corrective or preventive, with a person and a day.
DEFINE TABLE OVERWRITE capa_action SCHEMAFULL PERMISSIONS FOR select FULL;
DEFINE FIELD OVERWRITE capa ON capa_action TYPE record<capa>;
DEFINE FIELD OVERWRITE kind ON capa_action TYPE string
    ASSERT $value IN ['corrective', 'preventive'];
DEFINE FIELD OVERWRITE what ON capa_action TYPE string
    ASSERT string::len(string::trim($value)) > 0 AND string::len($value) <= 2000;
DEFINE FIELD OVERWRITE assignee ON capa_action TYPE record<app_user>;
DEFINE FIELD OVERWRITE due_on ON capa_action TYPE string
    ASSERT string::matches($value, '^[0-9]{4}-[0-9]{2}-[0-9]{2}$');
DEFINE FIELD OVERWRITE done ON capa_action TYPE bool DEFAULT false;
DEFINE FIELD OVERWRITE done_at ON capa_action TYPE option<datetime>;
DEFINE FIELD OVERWRITE version ON capa_action TYPE int DEFAULT 1;
DEFINE INDEX OVERWRITE capa_action_capa ON capa_action FIELDS capa;
DEFINE INDEX OVERWRITE capa_action_due ON capa_action FIELDS done, due_on;
DEFINE EVENT OVERWRITE capa_action_version_moves ON TABLE capa_action
    WHEN $event = "UPDATE" AND $after.version != $before.version + 1
    THEN { THROW '{"code":"qms.stale","field":"version"}' };
DEFINE EVENT OVERWRITE capa_action_done_once ON TABLE capa_action
    WHEN $event = "UPDATE" AND $before.done = true
    THEN { THROW '{"code":"qms.action_done","field":"done"}' };
DEFINE EVENT OVERWRITE capa_action_is_kept ON TABLE capa_action
    WHEN $event = "UPDATE" AND ($before.kind != $after.kind OR $before.what != $after.what
        OR $before.assignee != $after.assignee OR $before.due_on != $after.due_on
        OR $before.capa != $after.capa)
    THEN { THROW '{"code":"qms.action_kept"}' };
DEFINE EVENT OVERWRITE capa_action_on_a_closed_capa ON TABLE capa_action
    WHEN $event = "CREATE" AND $after.capa.state = 'closed'
    THEN { THROW '{"code":"qms.closed","field":"state"}' };
DEFINE EVENT OVERWRITE capa_action_is_not_deleted ON TABLE capa_action
    WHEN $event = "DELETE"
    THEN { THROW '{"code":"qms.kept"}' };

-- 6M, one row for each category somebody used: man, machine, method,
-- material, measurement, milieu.
DEFINE TABLE OVERWRITE capa_cause SCHEMAFULL PERMISSIONS FOR select FULL;
DEFINE FIELD OVERWRITE capa ON capa_cause TYPE record<capa>;
DEFINE FIELD OVERWRITE category ON capa_cause TYPE string
    ASSERT $value IN ['man', 'machine', 'method', 'material', 'measurement', 'milieu'];
DEFINE FIELD OVERWRITE note ON capa_cause TYPE option<string>
    ASSERT $value = NONE OR string::len($value) <= 2000;
DEFINE INDEX OVERWRITE capa_cause_once ON capa_cause FIELDS capa, category UNIQUE;
DEFINE EVENT OVERWRITE capa_cause_is_kept ON TABLE capa_cause
    WHEN $event = "UPDATE"
    THEN { THROW '{"code":"qms.cause_kept","field":"category"}' };
DEFINE EVENT OVERWRITE capa_cause_on_a_closed_capa ON TABLE capa_cause
    WHEN $event = "CREATE" AND $after.capa.state = 'closed'
    THEN { THROW '{"code":"qms.closed","field":"state"}' };
DEFINE EVENT OVERWRITE capa_cause_is_not_deleted ON TABLE capa_cause
    WHEN $event = "DELETE"
    THEN { THROW '{"code":"qms.kept"}' };

-- Whether it worked, written once.
DEFINE TABLE OVERWRITE capa_effectiveness SCHEMAFULL PERMISSIONS FOR select FULL;
DEFINE FIELD OVERWRITE capa ON capa_effectiveness TYPE record<capa>;
DEFINE FIELD OVERWRITE effective ON capa_effectiveness TYPE bool;
DEFINE FIELD OVERWRITE note ON capa_effectiveness TYPE option<string>
    ASSERT $value = NONE OR string::len($value) <= 2000;
DEFINE FIELD OVERWRITE checked_by ON capa_effectiveness TYPE record<app_user> READONLY;
DEFINE FIELD OVERWRITE checked_on ON capa_effectiveness TYPE string READONLY
    ASSERT string::matches($value, '^[0-9]{4}-[0-9]{2}-[0-9]{2}$');
DEFINE INDEX OVERWRITE capa_effectiveness_once ON capa_effectiveness FIELDS capa UNIQUE;
DEFINE EVENT OVERWRITE capa_effectiveness_is_kept ON TABLE capa_effectiveness
    WHEN $event = "UPDATE"
    THEN { THROW '{"code":"qms.effectiveness_kept"}' };
DEFINE EVENT OVERWRITE capa_effectiveness_on_a_closed_capa ON TABLE capa_effectiveness
    WHEN $event = "CREATE" AND $after.capa.state = 'closed'
    THEN { THROW '{"code":"qms.closed","field":"state"}' };
DEFINE EVENT OVERWRITE capa_effectiveness_is_not_deleted ON TABLE capa_effectiveness
    WHEN $event = "DELETE"
    THEN { THROW '{"code":"qms.kept"}' };

-- How long an overdue action waits before the manager is told. One row,
-- `the`. Seven unless set (spec 100, decision 4).
DEFINE TABLE OVERWRITE qms_setting SCHEMAFULL PERMISSIONS FOR select FULL;
DEFINE FIELD OVERWRITE escalate_after_days ON qms_setting TYPE int DEFAULT 7
    ASSERT $value >= 1 AND $value <= 365;
-- Where a risk's score (likelihood × impact, read, never stored) changes band.
-- Five and ten unless the owner sets others (spec 101, decision 3).
DEFINE FIELD OVERWRITE medium_from ON qms_setting TYPE int DEFAULT 5
    ASSERT $value >= 1 AND $value <= 25;
DEFINE FIELD OVERWRITE high_from ON qms_setting TYPE int DEFAULT 10
    ASSERT $value >= 2 AND $value <= 25;

-- The question bank (spec 101). Clause headings are sown once; the workspace
-- may change a title and add a clause. A question is kept, so an answer
-- still has somewhere to point.
DEFINE TABLE OVERWRITE audit_question SCHEMAFULL PERMISSIONS FOR select FULL;
DEFINE FIELD OVERWRITE clause ON audit_question TYPE string READONLY
    ASSERT string::len(string::trim($value)) > 0 AND string::len($value) <= 40;
DEFINE INDEX OVERWRITE audit_question_clause ON audit_question FIELDS clause UNIQUE;
DEFINE FIELD OVERWRITE title ON audit_question TYPE string
    ASSERT string::len(string::trim($value)) > 0 AND string::len($value) <= 200;
DEFINE FIELD OVERWRITE position ON audit_question TYPE int;
DEFINE INDEX OVERWRITE audit_question_position ON audit_question FIELDS position;
DEFINE EVENT OVERWRITE audit_question_is_kept ON TABLE audit_question
    WHEN $event = "DELETE"
    THEN { THROW '{"code":"qms.question_kept"}' };

-- An internal audit: planned, then carried out, then closed.
-- The table is `internal_audit`. The platform already owns `audit` as the chain.
DEFINE TABLE OVERWRITE internal_audit SCHEMAFULL PERMISSIONS FOR select FULL;
DEFINE FIELD OVERWRITE number ON internal_audit TYPE string READONLY
    ASSERT string::matches($value, '^AUD-[0-9]{4}-[0-9]{4,}$');
DEFINE INDEX OVERWRITE audit_number ON internal_audit FIELDS number UNIQUE;
DEFINE FIELD OVERWRITE title ON internal_audit TYPE string READONLY
    ASSERT string::len(string::trim($value)) > 0 AND string::len($value) <= 500;
DEFINE FIELD OVERWRITE planned_on ON internal_audit TYPE string READONLY
    ASSERT string::matches($value, '^[0-9]{4}-[0-9]{2}-[0-9]{2}$');
DEFINE FIELD OVERWRITE state ON internal_audit TYPE string DEFAULT 'planned'
    ASSERT $value IN ['planned', 'in_progress', 'closed'];
DEFINE FIELD OVERWRITE opened_by ON internal_audit TYPE record<app_user> READONLY;
DEFINE FIELD OVERWRITE opened_at ON internal_audit TYPE datetime DEFAULT time::now() READONLY;
DEFINE FIELD OVERWRITE closed_at ON internal_audit TYPE option<datetime>;
DEFINE FIELD OVERWRITE version ON internal_audit TYPE int DEFAULT 1;
DEFINE INDEX OVERWRITE audit_state ON internal_audit FIELDS state;
DEFINE EVENT OVERWRITE audit_version_moves ON TABLE internal_audit
    WHEN $event = "UPDATE" AND $after.version != $before.version + 1
    THEN { THROW '{"code":"qms.changed","field":"version"}' };
DEFINE EVENT OVERWRITE audit_moves_one_step ON TABLE internal_audit
    WHEN $event = "UPDATE" AND $before.state != $after.state
    THEN {
        LET $allowed = { planned: ['in_progress'], in_progress: ['closed'], closed: [] };
        IF !($after.state IN ($allowed[$before.state] ?? [])) {
            THROW '{"code":"qms.cannot_move","field":"state"}'
        };
    };
DEFINE EVENT OVERWRITE audit_is_closed ON TABLE internal_audit
    WHEN $event = "UPDATE" AND $before.state = 'closed'
    THEN { THROW '{"code":"qms.audit_closed","field":"state"}' };
DEFINE EVENT OVERWRITE audit_is_kept ON TABLE internal_audit
    WHEN $event = "DELETE"
    THEN { THROW '{"code":"qms.kept"}' };

-- One answer per question on an audit, written while the audit is carried out.
DEFINE TABLE OVERWRITE audit_answer SCHEMAFULL PERMISSIONS FOR select FULL;
DEFINE FIELD OVERWRITE audit ON audit_answer TYPE record<internal_audit>;
DEFINE FIELD OVERWRITE question ON audit_answer TYPE record<audit_question>;
DEFINE FIELD OVERWRITE result ON audit_answer TYPE string
    ASSERT $value IN ['conforming', 'nonconforming', 'not_applicable'];
DEFINE FIELD OVERWRITE note ON audit_answer TYPE option<string>
    ASSERT $value = NONE OR string::len($value) <= 2000;
DEFINE FIELD OVERWRITE answered_by ON audit_answer TYPE record<app_user>;
DEFINE FIELD OVERWRITE answered_at ON audit_answer TYPE datetime DEFAULT time::now();
DEFINE INDEX OVERWRITE audit_answer_once ON audit_answer FIELDS audit, question UNIQUE;
DEFINE INDEX OVERWRITE audit_answer_audit ON audit_answer FIELDS audit;
DEFINE EVENT OVERWRITE audit_answer_while_open ON TABLE audit_answer
    WHEN ($event = "CREATE" OR $event = "UPDATE") AND $after.audit.state != 'in_progress'
    THEN { THROW '{"code":"qms.cannot_move","field":"state"}' };
DEFINE EVENT OVERWRITE audit_answer_link_is_kept ON TABLE audit_answer
    WHEN $event = "UPDATE" AND ($before.audit != $after.audit OR $before.question != $after.question)
    THEN { THROW '{"code":"qms.answer_kept"}' };
DEFINE EVENT OVERWRITE audit_answer_is_kept ON TABLE audit_answer
    WHEN $event = "DELETE"
    THEN { THROW '{"code":"qms.kept"}' };

-- A finding: open, then resolved, then verified, then closed. One CAPA,
-- through the source bridge, and the finding's own life is not that CAPA.
DEFINE TABLE OVERWRITE audit_finding SCHEMAFULL PERMISSIONS FOR select FULL;
DEFINE FIELD OVERWRITE audit ON audit_finding TYPE record<internal_audit>;
DEFINE FIELD OVERWRITE title ON audit_finding TYPE string READONLY
    ASSERT string::len(string::trim($value)) > 0 AND string::len($value) <= 500;
DEFINE FIELD OVERWRITE question ON audit_finding TYPE option<record<audit_question>>;
DEFINE FIELD OVERWRITE state ON audit_finding TYPE string DEFAULT 'open'
    ASSERT $value IN ['open', 'resolved', 'verified', 'closed'];
DEFINE FIELD OVERWRITE opened_by ON audit_finding TYPE record<app_user> READONLY;
DEFINE FIELD OVERWRITE opened_at ON audit_finding TYPE datetime DEFAULT time::now() READONLY;
DEFINE FIELD OVERWRITE resolved_at ON audit_finding TYPE option<datetime>;
DEFINE FIELD OVERWRITE verified_at ON audit_finding TYPE option<datetime>;
DEFINE FIELD OVERWRITE closed_at ON audit_finding TYPE option<datetime>;
DEFINE FIELD OVERWRITE version ON audit_finding TYPE int DEFAULT 1;
DEFINE INDEX OVERWRITE audit_finding_audit ON audit_finding FIELDS audit;
DEFINE INDEX OVERWRITE audit_finding_state ON audit_finding FIELDS state;
DEFINE EVENT OVERWRITE audit_finding_version_moves ON TABLE audit_finding
    WHEN $event = "UPDATE" AND $after.version != $before.version + 1
    THEN { THROW '{"code":"qms.changed","field":"version"}' };
DEFINE EVENT OVERWRITE audit_finding_moves_one_step ON TABLE audit_finding
    WHEN $event = "UPDATE" AND $before.state != $after.state
    THEN {
        LET $allowed = { open: ['resolved'], resolved: ['verified'], verified: ['closed'], closed: [] };
        IF !($after.state IN ($allowed[$before.state] ?? [])) {
            THROW '{"code":"qms.cannot_move","field":"state"}'
        };
    };
DEFINE EVENT OVERWRITE audit_finding_while_the_audit_is_open ON TABLE audit_finding
    WHEN $event = "CREATE" AND $after.audit.state != 'in_progress'
    THEN { THROW '{"code":"qms.cannot_move","field":"state"}' };
DEFINE EVENT OVERWRITE audit_finding_is_closed ON TABLE audit_finding
    WHEN $event = "UPDATE" AND $before.state = 'closed'
    THEN { THROW '{"code":"qms.finding_closed","field":"state"}' };
DEFINE EVENT OVERWRITE audit_finding_words_are_kept ON TABLE audit_finding
    WHEN $event = "UPDATE" AND ($before.title != $after.title OR $before.audit != $after.audit
        OR $before.question != $after.question)
    THEN { THROW '{"code":"qms.finding_kept"}' };
DEFINE EVENT OVERWRITE audit_finding_is_kept ON TABLE audit_finding
    WHEN $event = "DELETE"
    THEN { THROW '{"code":"qms.kept"}' };

-- A management review. The inputs are copied when it is drafted and never
-- read again. Customer feedback and quality objectives are spec 102, so
-- those two are absent. Finalised, the review is not edited.
DEFINE TABLE OVERWRITE management_review SCHEMAFULL PERMISSIONS FOR select FULL;
DEFINE FIELD OVERWRITE number ON management_review TYPE string READONLY
    ASSERT string::matches($value, '^MR-[0-9]{4}-[0-9]{4,}$');
DEFINE INDEX OVERWRITE management_review_number ON management_review FIELDS number UNIQUE;
DEFINE FIELD OVERWRITE title ON management_review TYPE string READONLY
    ASSERT string::len(string::trim($value)) > 0 AND string::len($value) <= 200;
DEFINE FIELD OVERWRITE held_on ON management_review TYPE string READONLY
    ASSERT string::matches($value, '^[0-9]{4}-[0-9]{2}-[0-9]{2}$');
DEFINE FIELD OVERWRITE state ON management_review TYPE string DEFAULT 'draft'
    ASSERT $value IN ['draft', 'final'];
DEFINE FIELD OVERWRITE audits_open ON management_review TYPE int READONLY;
DEFINE FIELD OVERWRITE audits_closed ON management_review TYPE int READONLY;
DEFINE FIELD OVERWRITE findings_open ON management_review TYPE int READONLY;
DEFINE FIELD OVERWRITE findings_closed ON management_review TYPE int READONLY;
DEFINE FIELD OVERWRITE capas_open ON management_review TYPE int READONLY;
DEFINE FIELD OVERWRITE capas_closed ON management_review TYPE int READONLY;
DEFINE FIELD OVERWRITE complaints_open ON management_review TYPE int READONLY;
DEFINE FIELD OVERWRITE complaints_closed ON management_review TYPE int READONLY;
DEFINE FIELD OVERWRITE customer_feedback ON management_review TYPE option<string> READONLY;
DEFINE FIELD OVERWRITE objectives ON management_review TYPE option<string> READONLY;
DEFINE FIELD OVERWRITE decisions ON management_review TYPE option<string>
    ASSERT $value = NONE OR (string::len(string::trim($value)) > 0 AND string::len($value) <= 4000);
DEFINE FIELD OVERWRITE opened_by ON management_review TYPE record<app_user> READONLY;
DEFINE FIELD OVERWRITE opened_at ON management_review TYPE datetime DEFAULT time::now() READONLY;
DEFINE FIELD OVERWRITE finalised_at ON management_review TYPE option<datetime>;
DEFINE FIELD OVERWRITE version ON management_review TYPE int DEFAULT 1;
DEFINE INDEX OVERWRITE management_review_state ON management_review FIELDS state;
DEFINE EVENT OVERWRITE management_review_version_moves ON TABLE management_review
    WHEN $event = "UPDATE" AND $after.version != $before.version + 1
    THEN { THROW '{"code":"qms.changed","field":"version"}' };
DEFINE EVENT OVERWRITE management_review_moves_one_step ON TABLE management_review
    WHEN $event = "UPDATE" AND $before.state != $after.state
    THEN {
        LET $allowed = { draft: ['final'], final: [] };
        IF !($after.state IN ($allowed[$before.state] ?? [])) {
            THROW '{"code":"qms.cannot_move","field":"state"}'
        };
    };
DEFINE EVENT OVERWRITE management_review_is_final ON TABLE management_review
    WHEN $event = "UPDATE" AND $before.state = 'final'
    THEN { THROW '{"code":"qms.review_final","field":"state"}' };
DEFINE EVENT OVERWRITE management_review_inputs_are_kept ON TABLE management_review
    WHEN $event = "UPDATE" AND ($before.audits_open != $after.audits_open
        OR $before.audits_closed != $after.audits_closed
        OR $before.findings_open != $after.findings_open
        OR $before.findings_closed != $after.findings_closed
        OR $before.capas_open != $after.capas_open
        OR $before.capas_closed != $after.capas_closed
        OR $before.complaints_open != $after.complaints_open
        OR $before.complaints_closed != $after.complaints_closed
        OR $before.customer_feedback != $after.customer_feedback
        OR $before.objectives != $after.objectives)
    THEN { THROW '{"code":"qms.review_final","field":"inputs"}' };
DEFINE EVENT OVERWRITE management_review_is_kept ON TABLE management_review
    WHEN $event = "DELETE"
    THEN { THROW '{"code":"qms.kept"}' };

DEFINE TABLE OVERWRITE management_review_action SCHEMAFULL PERMISSIONS FOR select FULL;
DEFINE FIELD OVERWRITE review ON management_review_action TYPE record<management_review>;
DEFINE FIELD OVERWRITE what ON management_review_action TYPE string
    ASSERT string::len(string::trim($value)) > 0 AND string::len($value) <= 2000;
DEFINE INDEX OVERWRITE management_review_action_review ON management_review_action FIELDS review;
DEFINE EVENT OVERWRITE management_review_action_while_draft ON TABLE management_review_action
    WHEN $event = "CREATE" AND $after.review.state != 'draft'
    THEN { THROW '{"code":"qms.review_final","field":"state"}' };
DEFINE EVENT OVERWRITE management_review_action_is_kept ON TABLE management_review_action
    WHEN $event = "UPDATE" OR $event = "DELETE"
    THEN { THROW '{"code":"qms.review_action_kept"}' };

-- A risk or an opportunity. The score is likelihood × impact and is read,
-- never stored. The review day is what the clock rings on, once per day.
DEFINE TABLE OVERWRITE risk SCHEMAFULL PERMISSIONS FOR select FULL;
DEFINE FIELD OVERWRITE title ON risk TYPE string
    ASSERT string::len(string::trim($value)) > 0 AND string::len($value) <= 200;
DEFINE FIELD OVERWRITE kind ON risk TYPE string
    ASSERT $value IN ['risk', 'opportunity'];
DEFINE FIELD OVERWRITE likelihood ON risk TYPE int
    ASSERT $value >= 1 AND $value <= 5;
DEFINE FIELD OVERWRITE impact ON risk TYPE int
    ASSERT $value >= 1 AND $value <= 5;
DEFINE FIELD OVERWRITE treatment ON risk TYPE option<string>
    ASSERT $value = NONE OR (string::len(string::trim($value)) > 0 AND string::len($value) <= 2000);
DEFINE FIELD OVERWRITE review_on ON risk TYPE string
    ASSERT string::matches($value, '^[0-9]{4}-[0-9]{2}-[0-9]{2}$');
DEFINE FIELD OVERWRITE state ON risk TYPE string DEFAULT 'open'
    ASSERT $value IN ['open', 'closed'];
DEFINE FIELD OVERWRITE opened_by ON risk TYPE record<app_user> READONLY;
DEFINE FIELD OVERWRITE opened_at ON risk TYPE datetime DEFAULT time::now() READONLY;
DEFINE FIELD OVERWRITE closed_at ON risk TYPE option<datetime>;
DEFINE FIELD OVERWRITE version ON risk TYPE int DEFAULT 1;
DEFINE INDEX OVERWRITE risk_state ON risk FIELDS state;
DEFINE INDEX OVERWRITE risk_review_on ON risk FIELDS state, review_on;
DEFINE EVENT OVERWRITE risk_version_moves ON TABLE risk
    WHEN $event = "UPDATE" AND $after.version != $before.version + 1
    THEN { THROW '{"code":"qms.changed","field":"version"}' };
DEFINE EVENT OVERWRITE risk_moves_one_step ON TABLE risk
    WHEN $event = "UPDATE" AND $before.state != $after.state
    THEN {
        LET $allowed = { open: ['closed'], closed: [] };
        IF !($after.state IN ($allowed[$before.state] ?? [])) {
            THROW '{"code":"qms.cannot_move","field":"state"}'
        };
    };
DEFINE EVENT OVERWRITE risk_is_closed ON TABLE risk
    WHEN $event = "UPDATE" AND $before.state = 'closed'
    THEN { THROW '{"code":"qms.risk_closed","field":"state"}' };
DEFINE EVENT OVERWRITE risk_is_kept ON TABLE risk
    WHEN $event = "DELETE"
    THEN { THROW '{"code":"qms.kept"}' };

DEFINE TABLE OVERWRITE risk_review SCHEMAFULL PERMISSIONS FOR select FULL;
DEFINE FIELD OVERWRITE risk ON risk_review TYPE record<risk>;
DEFINE FIELD OVERWRITE note ON risk_review TYPE string
    ASSERT string::len(string::trim($value)) > 0 AND string::len($value) <= 2000;
DEFINE FIELD OVERWRITE reviewed_on ON risk_review TYPE string READONLY
    ASSERT string::matches($value, '^[0-9]{4}-[0-9]{2}-[0-9]{2}$');
DEFINE FIELD OVERWRITE next_on ON risk_review TYPE string READONLY
    ASSERT string::matches($value, '^[0-9]{4}-[0-9]{2}-[0-9]{2}$');
DEFINE FIELD OVERWRITE reviewed_by ON risk_review TYPE record<app_user> READONLY;
DEFINE INDEX OVERWRITE risk_review_risk ON risk_review FIELDS risk;
DEFINE EVENT OVERWRITE risk_review_while_open ON TABLE risk_review
    WHEN $event = "CREATE" AND $after.risk.state != 'open'
    THEN { THROW '{"code":"qms.risk_closed","field":"state"}' };
DEFINE EVENT OVERWRITE risk_review_is_kept ON TABLE risk_review
    WHEN $event = "UPDATE" OR $event = "DELETE"
    THEN { THROW '{"code":"qms.kept"}' };

-- A quality objective is active when it is created (spec 102). A result is
-- one period, once, and neither row is edited or deleted.

DEFINE TABLE OVERWRITE quality_objective SCHEMAFULL PERMISSIONS FOR select FULL;
DEFINE FIELD OVERWRITE title ON quality_objective TYPE string READONLY
    ASSERT string::len(string::trim($value)) > 0 AND string::len($value) <= 200;
DEFINE FIELD OVERWRITE target ON quality_objective TYPE string READONLY
    ASSERT string::len(string::trim($value)) > 0 AND string::len($value) <= 200;
DEFINE FIELD OVERWRITE measure ON quality_objective TYPE string READONLY
    ASSERT string::len(string::trim($value)) > 0 AND string::len($value) <= 200;
DEFINE FIELD OVERWRITE state ON quality_objective TYPE string DEFAULT 'active' READONLY
    ASSERT $value = 'active';
DEFINE FIELD OVERWRITE created_by ON quality_objective TYPE record<app_user> READONLY;
DEFINE FIELD OVERWRITE created_at ON quality_objective TYPE datetime DEFAULT time::now() READONLY;
DEFINE FIELD OVERWRITE version ON quality_objective TYPE int DEFAULT 1;
DEFINE EVENT OVERWRITE quality_objective_is_kept ON TABLE quality_objective
    WHEN $event = "UPDATE" OR $event = "DELETE"
    THEN { THROW '{"code":"qms.kept"}' };

DEFINE TABLE OVERWRITE quality_objective_result SCHEMAFULL PERMISSIONS FOR select FULL;
DEFINE FIELD OVERWRITE objective ON quality_objective_result TYPE record<quality_objective> READONLY;
DEFINE FIELD OVERWRITE period ON quality_objective_result TYPE string READONLY
    ASSERT string::matches($value, '^[0-9]{4}-(0[1-9]|1[0-2])$');
DEFINE FIELD OVERWRITE value ON quality_objective_result TYPE string READONLY
    ASSERT string::len(string::trim($value)) > 0 AND string::len($value) <= 200;
DEFINE FIELD OVERWRITE note ON quality_objective_result TYPE option<string> READONLY;
DEFINE FIELD OVERWRITE recorded_by ON quality_objective_result TYPE record<app_user> READONLY;
DEFINE INDEX OVERWRITE quality_objective_result_period ON quality_objective_result
    FIELDS objective, period UNIQUE;
DEFINE EVENT OVERWRITE quality_objective_result_is_kept ON TABLE quality_objective_result
    WHEN $event = "UPDATE" OR $event = "DELETE"
    THEN { THROW '{"code":"qms.kept"}' };

-- A satisfaction survey and its answers (spec 102). The twelve-month trend
-- is read from the answers and never stored. A portal rating is one per
-- report and customer, and it is not edited.

DEFINE TABLE OVERWRITE satisfaction_survey SCHEMAFULL PERMISSIONS FOR select FULL;
DEFINE FIELD OVERWRITE title ON satisfaction_survey TYPE string READONLY
    ASSERT string::len(string::trim($value)) > 0 AND string::len($value) <= 200;
DEFINE FIELD OVERWRITE asked_on ON satisfaction_survey TYPE string READONLY
    ASSERT string::matches($value, '^[0-9]{4}-[0-9]{2}-[0-9]{2}$');
DEFINE FIELD OVERWRITE created_by ON satisfaction_survey TYPE record<app_user> READONLY;
DEFINE FIELD OVERWRITE created_at ON satisfaction_survey TYPE datetime DEFAULT time::now() READONLY;
DEFINE FIELD OVERWRITE version ON satisfaction_survey TYPE int DEFAULT 1;
DEFINE EVENT OVERWRITE satisfaction_survey_is_kept ON TABLE satisfaction_survey
    WHEN $event = "UPDATE" OR $event = "DELETE"
    THEN { THROW '{"code":"qms.kept"}' };

DEFINE TABLE OVERWRITE satisfaction_answer SCHEMAFULL PERMISSIONS FOR select FULL;
DEFINE FIELD OVERWRITE survey ON satisfaction_answer TYPE record<satisfaction_survey> READONLY;
DEFINE FIELD OVERWRITE score ON satisfaction_answer TYPE int READONLY
    ASSERT $value >= 1 AND $value <= 5;
DEFINE FIELD OVERWRITE note ON satisfaction_answer TYPE option<string> READONLY;
DEFINE FIELD OVERWRITE recorded_by ON satisfaction_answer TYPE record<app_user> READONLY;
DEFINE INDEX OVERWRITE satisfaction_answer_survey ON satisfaction_answer FIELDS survey;
DEFINE EVENT OVERWRITE satisfaction_answer_is_kept ON TABLE satisfaction_answer
    WHEN $event = "UPDATE" OR $event = "DELETE"
    THEN { THROW '{"code":"qms.kept"}' };

DEFINE TABLE OVERWRITE portal_rating SCHEMAFULL PERMISSIONS FOR select FULL;
DEFINE FIELD OVERWRITE report ON portal_rating TYPE string READONLY
    ASSERT string::len($value) > 0 AND string::len($value) <= 40;
DEFINE FIELD OVERWRITE customer ON portal_rating TYPE string READONLY
    ASSERT string::len($value) > 0 AND string::len($value) <= 40;
DEFINE FIELD OVERWRITE score ON portal_rating TYPE int READONLY
    ASSERT $value >= 1 AND $value <= 5;
DEFINE FIELD OVERWRITE note ON portal_rating TYPE option<string> READONLY;
DEFINE FIELD OVERWRITE rated_on ON portal_rating TYPE string READONLY
    ASSERT string::matches($value, '^[0-9]{4}-[0-9]{2}-[0-9]{2}$');
DEFINE INDEX OVERWRITE portal_rating_once ON portal_rating FIELDS report, customer UNIQUE;
DEFINE EVENT OVERWRITE portal_rating_is_kept ON TABLE portal_rating
    WHEN $event = "UPDATE" OR $event = "DELETE"
    THEN { THROW '{"code":"qms.kept"}' };

-- The annual quality report (spec 102). Read once, frozen, signed. The PDF
-- is a regulated file. The row is not edited and not deleted.

DEFINE TABLE OVERWRITE annual_report SCHEMAFULL PERMISSIONS FOR select FULL;
DEFINE FIELD OVERWRITE year ON annual_report TYPE int READONLY
    ASSERT $value >= 2000 AND $value <= 2100;
DEFINE INDEX OVERWRITE annual_report_year ON annual_report FIELDS year UNIQUE;
DEFINE FIELD OVERWRITE frozen ON annual_report TYPE string READONLY
    ASSERT string::len($value) > 0;
DEFINE FIELD OVERWRITE pdf ON annual_report TYPE string READONLY
    ASSERT string::len($value) > 0 AND string::len($value) <= 40;
DEFINE FIELD OVERWRITE signature ON annual_report TYPE string READONLY
    ASSERT string::len($value) > 0 AND string::len($value) <= 40;
DEFINE FIELD OVERWRITE made_by ON annual_report TYPE record<app_user> READONLY;
DEFINE FIELD OVERWRITE made_at ON annual_report TYPE datetime DEFAULT time::now() READONLY;
DEFINE EVENT OVERWRITE annual_report_is_kept ON TABLE annual_report
    WHEN $event = "UPDATE" OR $event = "DELETE"
    THEN { THROW '{"code":"qms.kept"}' };
