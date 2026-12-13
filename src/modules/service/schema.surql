-- service, schema version 2 (spec 090): jobs at a customer's site, their
-- parts and labour, completed once and invoiced once.
--
-- A job moves planned → in progress → completing → done, or is cancelled
-- from planned or in progress. Completing records its progress so an
-- interrupted call can finish or roll back without moving a part twice.

DEFINE TABLE OVERWRITE service_job SCHEMAFULL PERMISSIONS FOR select, create, update, delete WHERE (company ?? type::record('company', 'the')) IN $auth.companies;
DEFINE FIELD OVERWRITE company ON service_job TYPE record<company>
    DEFAULT type::record('company', 'the')
    VALUE $before.company ?? $value ?? type::record('company', 'the');
DEFINE FIELD OVERWRITE code ON service_job TYPE string READONLY;
DEFINE INDEX OVERWRITE service_job_code ON service_job FIELDS company, code UNIQUE;
DEFINE FIELD OVERWRITE partner ON service_job TYPE record<partner> READONLY
    ASSERT record::exists($value);
DEFINE FIELD OVERWRITE site ON service_job TYPE option<string>
    ASSERT $value = NONE OR string::len($value) <= 500;
DEFINE FIELD OVERWRITE technician ON service_job TYPE option<record<app_user>>
    ASSERT $value = NONE OR record::exists($value);
DEFINE FIELD OVERWRITE planned_at ON service_job TYPE datetime;
-- The workspace's day of `planned_at`, written by the action (rule 15).
DEFINE FIELD OVERWRITE planned_on ON service_job TYPE string
    ASSERT string::matches($value, '^[0-9]{4}-[0-9]{2}-[0-9]{2}$');
-- The internal place of stock's its parts come from: a technician's van.
DEFINE FIELD OVERWRITE shelf ON service_job TYPE string;
DEFINE FIELD OVERWRITE description ON service_job TYPE string
    VALUE string::trim($value)
    ASSERT string::len($value) > 0 AND string::len($value) <= 2000;
DEFINE FIELD OVERWRITE state ON service_job TYPE string DEFAULT 'planned'
    ASSERT $value IN ['planned', 'in_progress', 'completing', 'done', 'cancelled'];
-- What was used and done, as it was charged.
DEFINE FIELD OVERWRITE used ON service_job TYPE array<object> DEFAULT [];
DEFINE FIELD OVERWRITE used.* ON service_job TYPE object;
DEFINE FIELD OVERWRITE used.*.kind ON service_job TYPE string ASSERT $value IN ['part', 'labour'];
DEFINE FIELD OVERWRITE used.*.product ON service_job TYPE option<string>;
DEFINE FIELD OVERWRITE used.*.sku ON service_job TYPE option<string>;
DEFINE FIELD OVERWRITE used.*.name ON service_job TYPE string;
DEFINE FIELD OVERWRITE used.*.qty ON service_job TYPE decimal ASSERT $value > 0dec;
DEFINE FIELD OVERWRITE used.*.price ON service_job TYPE decimal ASSERT $value >= 0dec;
DEFINE FIELD OVERWRITE used.*.vat ON service_job TYPE string;
DEFINE FIELD OVERWRITE used.*.rate ON service_job TYPE decimal ASSERT $value >= 0dec;
DEFINE FIELD OVERWRITE used.*.chargeable ON service_job TYPE bool;
DEFINE FIELD OVERWRITE note ON service_job TYPE option<string>
    ASSERT $value = NONE OR string::len($value) <= 2000;
DEFINE FIELD OVERWRITE reason ON service_job TYPE option<string>
    ASSERT $value = NONE OR string::len($value) <= 500;
DEFINE FIELD OVERWRITE started_at ON service_job TYPE option<datetime>;
DEFINE FIELD OVERWRITE done_at ON service_job TYPE option<datetime>;
DEFINE FIELD OVERWRITE done_on ON service_job TYPE option<string>;
DEFINE FIELD OVERWRITE cancelled_at ON service_job TYPE option<datetime>;
-- The invoice draft its chargeable lines became, once. A draft whose first
-- mark did not finish stays named here so the next call adopts it.
DEFINE FIELD OVERWRITE invoice ON service_job TYPE option<string>;
DEFINE FIELD OVERWRITE spare_draft ON service_job TYPE option<string>;
-- Completion progress is internal. Every change carries the version read;
-- the count and the pre-issue shelf balance make a retry safe after a stop.
DEFINE FIELD OVERWRITE parts_out ON service_job TYPE int DEFAULT 0 ASSERT $value >= 0;
DEFINE FIELD OVERWRITE undoing ON service_job TYPE bool DEFAULT false;
DEFINE FIELD OVERWRITE hold_code ON service_job TYPE option<string>;
DEFINE FIELD OVERWRITE peek_line ON service_job TYPE option<int> ASSERT $value = NONE OR $value >= 0;
DEFINE FIELD OVERWRITE peek_qty ON service_job TYPE option<decimal>;
DEFINE FIELD OVERWRITE peek_at ON service_job TYPE option<datetime>;
DEFINE FIELD OVERWRITE complete_version ON service_job TYPE option<int>;
DEFINE FIELD OVERWRITE created_at ON service_job TYPE datetime DEFAULT time::now() READONLY;
DEFINE FIELD OVERWRITE version ON service_job TYPE int DEFAULT 1;
DEFINE INDEX OVERWRITE service_job_day ON service_job FIELDS company, planned_on, technician;
DEFINE EVENT OVERWRITE service_job_a_move_is_one_of_its_ways ON TABLE service_job
    WHEN $event = "UPDATE" AND $before.state != $after.state
         AND [$before.state, $after.state] NOTINSIDE [
             ['planned', 'in_progress'], ['planned', 'cancelled'],
             ['in_progress', 'completing'], ['in_progress', 'cancelled'],
             ['completing', 'done'], ['completing', 'in_progress']]
    THEN { THROW '{"code":"service.cannot_move","field":"state"}' };
-- Done or cancelled, a job is what it was: only its invoice is written, once.
DEFINE EVENT OVERWRITE service_job_done_is_final ON TABLE service_job
    WHEN $event = "UPDATE" AND $before.state IN ['done', 'cancelled']
         AND ($after.state != $before.state OR $after.used != $before.used
              OR $after.technician != $before.technician OR $after.planned_at != $before.planned_at
              OR $after.site != $before.site OR $after.description != $before.description
              OR $after.note != $before.note OR $after.shelf != $before.shelf
              OR ($before.invoice != NONE AND $after.invoice != $before.invoice))
    THEN { THROW '{"code":"service.done","field":"state"}' };
-- A job's lines change while it is open; its completion note is written as
-- it is completed.
DEFINE EVENT OVERWRITE service_job_lines_while_open ON TABLE service_job
    WHEN $event = "UPDATE" AND $after.used != $before.used
         AND $before.state NOTINSIDE ['planned', 'in_progress']
    THEN { THROW '{"code":"service.not_open","field":"used"}' };
DEFINE EVENT OVERWRITE service_job_version_moves ON TABLE service_job
    WHEN $event = "UPDATE" AND $after.version != $before.version + 1
    THEN { THROW '{"code":"service.stale","field":"version"}' };
DEFINE EVENT OVERWRITE service_job_is_never_deleted ON TABLE service_job
    WHEN $event = "DELETE"
    THEN { THROW '{"code":"service.kept"}' };
-- Completing writes the note the job was completed with; never an empty one.
DEFINE EVENT OVERWRITE service_job_completes_with_a_note ON TABLE service_job
    WHEN $event = "UPDATE" AND $after.state = 'completing' AND $before.state = 'in_progress'
         AND string::len(string::trim($after.note ?? '')) = 0
    THEN { THROW '{"code":"service.note_needed","field":"note"}' };


-- recompute
-- A job written before the company wall belongs to the first company. Moving
-- the version is required by the table's own optimistic-concurrency event.
UPDATE service_job SET company = type::record('company', 'the'), version = version + 1
    WHERE company = NONE;
