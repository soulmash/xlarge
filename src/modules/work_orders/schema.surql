-- work_orders, schema version 2 (spec 110; spec 199): jobs given to people, numbered
-- IS-2026-0001, moved open → in progress → waiting for approval → closed, sent
-- back from waiting with a reason, or cancelled before they are closed.
--
-- Applying this twice must change nothing. Every definition is OVERWRITE.

DEFINE TABLE OVERWRITE work_order SCHEMAFULL PERMISSIONS FOR select, create, update, delete WHERE (company ?? type::record('company', 'the')) IN $auth.companies;
DEFINE FIELD OVERWRITE company ON work_order TYPE record<company>
    DEFAULT type::record('company', 'the')
    VALUE $before.company ?? $value ?? type::record('company', 'the');
DEFINE FIELD OVERWRITE code ON work_order TYPE string READONLY;
DEFINE INDEX OVERWRITE work_order_code ON work_order FIELDS company, code UNIQUE;
DEFINE FIELD OVERWRITE title ON work_order TYPE string
    VALUE string::trim($value)
    ASSERT string::len($value) > 0 AND string::len($value) <= 200;
DEFINE FIELD OVERWRITE kind ON work_order TYPE string
    ASSERT $value IN ['general', 'test', 'calibration', 'inspection'];
DEFINE FIELD OVERWRITE priority ON work_order TYPE string DEFAULT 'normal'
    ASSERT $value IN ['low', 'normal', 'high', 'urgent'];
-- A day where the workspace is, as text: a job due on the 14th is due on the
-- 14th wherever its server runs.
DEFINE FIELD OVERWRITE due_on ON work_order TYPE option<string>
    ASSERT $value = NONE OR string::matches($value, '^[0-9]{4}-[0-9]{2}-[0-9]{2}$');
DEFINE FIELD OVERWRITE description ON work_order TYPE option<string>
    ASSERT $value = NONE OR string::len($value) <= 4000;
-- Who it is given to: accounts of this workspace, each once (768, 788).
DEFINE FIELD OVERWRITE people ON work_order TYPE array<record<app_user>> DEFAULT []
    ASSERT array::len($value) <= 20 AND array::len(array::distinct($value)) = array::len($value);
-- An instrument of equipment's register, by id, when the job is about one.
DEFINE FIELD OVERWRITE instrument ON work_order TYPE option<string>;
-- A new job is open (789).
DEFINE FIELD OVERWRITE state ON work_order TYPE string DEFAULT 'open'
    ASSERT $value IN ['open', 'in_progress', 'waiting', 'closed', 'cancelled'];
-- Who asked for the close, with what was done; who closed it; why it was
-- sent back or cancelled.
DEFINE FIELD OVERWRITE asked_by ON work_order TYPE option<record<app_user>>;
DEFINE FIELD OVERWRITE asked_note ON work_order TYPE option<string>
    ASSERT $value = NONE OR string::len($value) <= 2000;
DEFINE FIELD OVERWRITE closed_by ON work_order TYPE option<record<app_user>>;
DEFINE FIELD OVERWRITE reason ON work_order TYPE option<string>
    ASSERT $value = NONE OR string::len($value) <= 500;
DEFINE FIELD OVERWRITE started_at ON work_order TYPE option<datetime>;
DEFINE FIELD OVERWRITE asked_at ON work_order TYPE option<datetime>;
DEFINE FIELD OVERWRITE closed_at ON work_order TYPE option<datetime>;
DEFINE FIELD OVERWRITE cancelled_at ON work_order TYPE option<datetime>;
DEFINE FIELD OVERWRITE created_by ON work_order TYPE record<app_user> READONLY;
DEFINE FIELD OVERWRITE created_at ON work_order TYPE datetime DEFAULT time::now() READONLY;
DEFINE FIELD OVERWRITE version ON work_order TYPE int DEFAULT 1;
DEFINE INDEX OVERWRITE work_order_state ON work_order FIELDS state, due_on;
DEFINE INDEX OVERWRITE work_order_people ON work_order FIELDS people;

DEFINE EVENT OVERWRITE work_order_a_move_is_one_of_its_ways ON TABLE work_order
    WHEN $event = "UPDATE" AND $before.state != $after.state
         AND [$before.state, $after.state] NOTINSIDE [
             ['open', 'in_progress'], ['in_progress', 'waiting'],
             ['waiting', 'in_progress'], ['waiting', 'closed'],
             ['open', 'cancelled'], ['in_progress', 'cancelled'], ['waiting', 'cancelled']]
    THEN { THROW '{"code":"work_orders.not_now","field":"state"}' };
-- Closed or cancelled, a job is what it was.
DEFINE EVENT OVERWRITE work_order_closed_is_final ON TABLE work_order
    WHEN $event = "UPDATE" AND $before.state IN ['closed', 'cancelled']
    THEN { THROW '{"code":"work_orders.final","field":"state"}' };
-- Four eyes (spec 037): whoever asked for the close does not approve it.
DEFINE EVENT OVERWRITE work_order_closed_by_another ON TABLE work_order
    WHEN $event = "UPDATE" AND $after.state = 'closed'
         AND ($after.closed_by = NONE OR $after.closed_by = $after.asked_by)
    THEN { THROW '{"code":"work_orders.needs_another","field":"state"}' };
DEFINE EVENT OVERWRITE work_order_version_moves ON TABLE work_order
    WHEN $event = "UPDATE" AND $after.version != $before.version + 1
    THEN { THROW '{"code":"work_orders.stale","field":"version"}' };
DEFINE EVENT OVERWRITE work_order_is_never_deleted ON TABLE work_order
    WHEN $event = "DELETE"
    THEN { THROW '{"code":"work_orders.kept"}' };

-- spec 199: rows written before the company wall belong to the first company.
UPDATE work_order SET company = type::record('company', 'the'), version = version + 1 WHERE company = NONE;
