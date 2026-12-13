-- meetings, schema version 4 (spec 124, spec 178, spec 196): the register of meetings, numbered,
-- with who attends, an agenda and the minutes; planned, then held or
-- cancelled; and the action items decided in them.
--
-- Applying this twice must change nothing. Every definition is OVERWRITE.

-- ───────────────────────────── meetings ─────────────────────────────
DEFINE TABLE OVERWRITE meeting SCHEMAFULL PERMISSIONS FOR select FULL;
-- TOP-2026-0001, from the platform's series, once.
DEFINE FIELD OVERWRITE code ON meeting TYPE string READONLY;
DEFINE INDEX OVERWRITE meeting_code ON meeting FIELDS code UNIQUE;
DEFINE FIELD OVERWRITE title ON meeting TYPE string
    VALUE string::trim($value)
    ASSERT string::len($value) > 0 AND string::len($value) <= 200;
DEFINE FIELD OVERWRITE starts_at ON meeting TYPE datetime;
DEFINE FIELD OVERWRITE ends_at ON meeting TYPE datetime;
-- The workspace's day it starts on, written by the action (rule 15).
DEFINE FIELD OVERWRITE day ON meeting TYPE string
    ASSERT string::matches($value, '^[0-9]{4}-[0-9]{2}-[0-9]{2}$');
DEFINE FIELD OVERWRITE place ON meeting TYPE option<string>
    ASSERT $value = NONE OR string::len($value) <= 200;
DEFINE FIELD OVERWRITE agenda ON meeting TYPE option<string>
    ASSERT $value = NONE OR string::len($value) <= 5000;
DEFINE FIELD OVERWRITE minutes ON meeting TYPE option<string>
    ASSERT $value = NONE OR string::len($value) <= 20000;
-- Who attends: accounts, each once.
DEFINE FIELD OVERWRITE attendees ON meeting TYPE array<record<app_user>> DEFAULT []
    VALUE array::distinct($value);
DEFINE FIELD OVERWRITE organiser ON meeting TYPE record<app_user> READONLY;
-- The deal a meeting was planned from (spec 196, CRM's port). A plain record
-- id held as text, so this module names no other module's table; a meeting
-- with none is a meeting like any other, and the meetings that stood before
-- this field still read.
DEFINE FIELD OVERWRITE deal ON meeting TYPE option<string>
    ASSERT $value = NONE OR string::matches($value, '^[a-z_]+:[A-Za-z0-9_]+$');
DEFINE INDEX OVERWRITE meeting_deal ON meeting FIELDS deal;
-- A new meeting is planned; held with its minutes, or cancelled with why.
DEFINE FIELD OVERWRITE state ON meeting TYPE string DEFAULT 'planned'
    ASSERT $value IN ['planned', 'held', 'cancelled'];
DEFINE FIELD OVERWRITE reason ON meeting TYPE option<string>
    ASSERT $value = NONE OR string::len($value) <= 500;
DEFINE FIELD OVERWRITE created_at ON meeting TYPE datetime DEFAULT time::now() READONLY;
DEFINE FIELD OVERWRITE version ON meeting TYPE int DEFAULT 1;
DEFINE INDEX OVERWRITE meeting_day ON meeting FIELDS day;
DEFINE EVENT OVERWRITE meeting_ends_after_it_starts ON TABLE meeting
    WHEN $after.ends_at < $after.starts_at
    THEN { THROW '{"code":"meetings.ends_before_it_starts","field":"endsAt"}' };
DEFINE EVENT OVERWRITE meeting_a_move_is_one_of_its_ways ON TABLE meeting
    WHEN $event = "UPDATE" AND $before.state != $after.state
         AND [$before.state, $after.state] NOTINSIDE [['planned', 'held'], ['planned', 'cancelled']]
    THEN { THROW '{"code":"meetings.not_now","field":"state"}' };
DEFINE EVENT OVERWRITE meeting_held_has_its_minutes ON TABLE meeting
    WHEN $after.state = 'held' AND string::len($after.minutes ?? '') = 0
    THEN { THROW '{"code":"meetings.minutes_needed","field":"minutes"}' };
DEFINE EVENT OVERWRITE meeting_cancelled_is_final ON TABLE meeting
    WHEN $event = "UPDATE" AND $before.state = 'cancelled'
    THEN { THROW '{"code":"meetings.cancelled","field":"state"}' };
DEFINE EVENT OVERWRITE meeting_version_moves ON TABLE meeting
    WHEN $event = "UPDATE" AND $after.version != $before.version + 1
    THEN { THROW '{"code":"meetings.stale","field":"version"}' };
DEFINE EVENT OVERWRITE meeting_is_kept ON TABLE meeting
    WHEN $event = "DELETE"
    THEN { THROW '{"code":"meetings.kept"}' };

-- ───────────────────────────── action items ─────────────────────────────
--
-- Decided in a meeting: a person, a due day and what to do; open, then
-- closed with the day, reopened with the day cleared; deleted only while
-- open.
DEFINE TABLE OVERWRITE meeting_action SCHEMAFULL PERMISSIONS FOR select FULL;
DEFINE FIELD OVERWRITE meeting ON meeting_action TYPE record<meeting> READONLY
    ASSERT record::exists($value);
DEFINE FIELD OVERWRITE person ON meeting_action TYPE record<app_user>;
DEFINE FIELD OVERWRITE due_on ON meeting_action TYPE string
    ASSERT string::matches($value, '^[0-9]{4}-[0-9]{2}-[0-9]{2}$');
DEFINE FIELD OVERWRITE text ON meeting_action TYPE string
    VALUE string::trim($value)
    ASSERT string::len($value) > 0 AND string::len($value) <= 1000;
DEFINE FIELD OVERWRITE state ON meeting_action TYPE string DEFAULT 'open'
    ASSERT $value IN ['open', 'closed'];
DEFINE FIELD OVERWRITE closed_on ON meeting_action TYPE option<string>;
DEFINE FIELD OVERWRITE created_by ON meeting_action TYPE record<app_user> READONLY;
DEFINE FIELD OVERWRITE created_at ON meeting_action TYPE datetime DEFAULT time::now() READONLY;
DEFINE FIELD OVERWRITE version ON meeting_action TYPE int DEFAULT 1;
DEFINE INDEX OVERWRITE meeting_action_meeting ON meeting_action FIELDS meeting;
DEFINE INDEX OVERWRITE meeting_action_open ON meeting_action FIELDS state, due_on;
-- Closed carries its day, open none (960).
DEFINE EVENT OVERWRITE meeting_action_closed_has_its_day ON TABLE meeting_action
    WHEN ($after.state = 'closed') != ($after.closed_on != NONE)
    THEN { THROW '{"code":"meetings.closed_day","field":"state"}' };
DEFINE EVENT OVERWRITE meeting_action_version_moves ON TABLE meeting_action
    WHEN $event = "UPDATE" AND $after.version != $before.version + 1
    THEN { THROW '{"code":"meetings.stale","field":"version"}' };
DEFINE EVENT OVERWRITE meeting_action_deleted_while_open ON TABLE meeting_action
    WHEN $event = "DELETE" AND $before.state != 'open'
    THEN { THROW '{"code":"meetings.closed_is_kept"}' };

-- A calendar event (spec 178, B43): one span of time, an optional repeat
-- written as RRULE, and invitations that are accepted or declined. It is
-- not a meeting and it has no amount.
DEFINE TABLE OVERWRITE calendar_event SCHEMAFULL PERMISSIONS FOR select FULL;
DEFINE FIELD OVERWRITE title ON calendar_event TYPE string
    VALUE string::trim($value)
    ASSERT string::len($value) > 0 AND string::len($value) <= 200;
DEFINE FIELD OVERWRITE starts_at ON calendar_event TYPE datetime;
DEFINE FIELD OVERWRITE ends_at ON calendar_event TYPE datetime;
DEFINE FIELD OVERWRITE day ON calendar_event TYPE string
    ASSERT string::matches($value, '^[0-9]{4}-[0-9]{2}-[0-9]{2}$');
DEFINE FIELD OVERWRITE rrule ON calendar_event TYPE option<string>
    ASSERT $value = NONE OR (string::len($value) > 0 AND string::len($value) <= 200);
-- Reminders before it and every repeat (spec 178, task 1): minutes before the
-- start, and whether the bell or the mail carries each one.
DEFINE FIELD OVERWRITE reminders ON calendar_event TYPE array<object> DEFAULT []
    ASSERT array::len($value) <= 5;
DEFINE FIELD OVERWRITE reminders.*.minutes ON calendar_event TYPE int
    ASSERT $value >= 0 AND $value <= 10080;
DEFINE FIELD OVERWRITE reminders.*.notification ON calendar_event TYPE bool DEFAULT false;
DEFINE FIELD OVERWRITE reminders.*.mail ON calendar_event TYPE bool DEFAULT false;
DEFINE FIELD OVERWRITE organiser ON calendar_event TYPE record<app_user> READONLY
    ASSERT record::exists($value);
DEFINE FIELD OVERWRITE version ON calendar_event TYPE int DEFAULT 1;
DEFINE INDEX OVERWRITE calendar_event_day ON calendar_event FIELDS day;
DEFINE EVENT OVERWRITE calendar_event_ends_after_it_starts ON TABLE calendar_event
    WHEN $after.ends_at < $after.starts_at
    THEN { THROW '{"code":"meetings.ends_before_it_starts","field":"endsAt"}' };
DEFINE EVENT OVERWRITE calendar_event_version_moves ON TABLE calendar_event
    WHEN $event = "UPDATE" AND $after.version != $before.version + 1
    THEN { THROW '{"code":"meetings.stale","field":"version"}' };

-- One person's answer to one event. Asked, then accepted or declined.
DEFINE TABLE OVERWRITE calendar_invite SCHEMAFULL PERMISSIONS FOR select FULL;
DEFINE FIELD OVERWRITE event ON calendar_invite TYPE record<calendar_event>
    ASSERT record::exists($value);
DEFINE FIELD OVERWRITE person ON calendar_invite TYPE record<app_user> READONLY
    ASSERT record::exists($value);
DEFINE FIELD OVERWRITE answer ON calendar_invite TYPE string DEFAULT 'asked'
    ASSERT $value IN ['asked', 'accepted', 'declined'];
DEFINE FIELD OVERWRITE version ON calendar_invite TYPE int DEFAULT 1;
DEFINE INDEX OVERWRITE calendar_invite_of ON calendar_invite FIELDS event, person UNIQUE;
DEFINE EVENT OVERWRITE calendar_invite_version_moves ON TABLE calendar_invite
    WHEN $event = "UPDATE" AND $after.version != $before.version + 1
    THEN { THROW '{"code":"meetings.stale","field":"version"}' };
