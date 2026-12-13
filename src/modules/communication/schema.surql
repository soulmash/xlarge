-- communication, schema version 3 (spec 128), depends on partners: the announcement board, for
-- everybody, a department or a team, from a day until a day; pinned ones on
-- the first screen; and who has read each, once.
--
-- Applying this twice must change nothing. Every definition is OVERWRITE.

DEFINE TABLE OVERWRITE announcement SCHEMAFULL PERMISSIONS FOR select FULL;
DEFINE FIELD OVERWRITE title ON announcement TYPE string
    VALUE string::trim($value)
    ASSERT string::len($value) > 0 AND string::len($value) <= 200;
DEFINE FIELD OVERWRITE body ON announcement TYPE string
    ASSERT string::len($value) > 0 AND string::len($value) <= 20000;
-- For everybody, a department, or a team.
DEFINE FIELD OVERWRITE audience ON announcement TYPE string DEFAULT 'all'
    ASSERT $value IN ['all', 'department', 'team'];
-- The department or the team, by its id; none when it is for everybody
-- (1035).
DEFINE FIELD OVERWRITE target ON announcement TYPE option<string>;
DEFINE FIELD OVERWRITE from_on ON announcement TYPE string
    ASSERT string::matches($value, '^[0-9]{4}-[0-9]{2}-[0-9]{2}$');
DEFINE FIELD OVERWRITE until_on ON announcement TYPE option<string>
    ASSERT $value = NONE OR string::matches($value, '^[0-9]{4}-[0-9]{2}-[0-9]{2}$');
DEFINE FIELD OVERWRITE pinned ON announcement TYPE bool DEFAULT false;
-- Withdrawn once it has begun, never deleted.
DEFINE FIELD OVERWRITE withdrawn_on ON announcement TYPE option<string>;
-- Whether its audience was told, on its first day.
DEFINE FIELD OVERWRITE told ON announcement TYPE bool DEFAULT false;
-- Who wrote it, never changed by a change (923).
DEFINE FIELD OVERWRITE written_by ON announcement TYPE record<app_user> READONLY;
DEFINE FIELD OVERWRITE created_at ON announcement TYPE datetime DEFAULT time::now() READONLY;
DEFINE FIELD OVERWRITE version ON announcement TYPE int DEFAULT 1;
DEFINE INDEX OVERWRITE announcement_days ON announcement FIELDS from_on, until_on;
DEFINE EVENT OVERWRITE announcement_for_all_names_nobody ON TABLE announcement
    WHEN $event != "DELETE" AND (($after.audience = 'all') != ($after.target = NONE))
    THEN { THROW '{"code":"communication.audience","field":"target"}' };
DEFINE EVENT OVERWRITE announcement_ends_after_it_begins ON TABLE announcement
    WHEN $event != "DELETE" AND $after.until_on != NONE AND $after.until_on < $after.from_on
    THEN { THROW '{"code":"communication.ends_before_it_begins","field":"untilOn"}' };
-- Marking it told is the bell's, and moves nothing anybody reads at a
-- version.
DEFINE EVENT OVERWRITE announcement_version_moves ON TABLE announcement
    WHEN $event = "UPDATE" AND $after.version != $before.version + 1
         AND $before.told = $after.told
    THEN { THROW '{"code":"communication.stale","field":"version"}' };
DEFINE EVENT OVERWRITE announcement_is_kept ON TABLE announcement
    WHEN $event = "DELETE"
    THEN { THROW '{"code":"communication.kept"}' };

-- Who has read it: one row an announcement and an account, its id both,
-- written the first time it is opened (912).
DEFINE TABLE OVERWRITE announcement_read SCHEMAFULL PERMISSIONS FOR select FULL;
DEFINE FIELD OVERWRITE announcement ON announcement_read TYPE record<announcement> READONLY;
DEFINE FIELD OVERWRITE reader ON announcement_read TYPE record<app_user> READONLY;
DEFINE FIELD OVERWRITE at ON announcement_read TYPE datetime DEFAULT time::now() READONLY;
DEFINE INDEX OVERWRITE announcement_read_of ON announcement_read FIELDS announcement;

-- ───────────────────────────── SMS (spec 192) ─────────────────────────────
--
-- One provider and its key, sealed under the server's sealing key; the messages
-- this workspace sent (never their words), for the per-tenant counter; and the
-- numbers that asked not to be written to again.
DEFINE TABLE OVERWRITE sms_settings SCHEMAFULL PERMISSIONS FOR select FULL;
DEFINE FIELD OVERWRITE open ON sms_settings TYPE bool DEFAULT false;
DEFINE FIELD OVERWRITE provider ON sms_settings TYPE string DEFAULT 'netgsm'
    ASSERT $value IN ['netgsm', 'iletimerkezi', 'twilio'];
DEFINE FIELD OVERWRITE sender ON sms_settings TYPE option<string>
    ASSERT $value = NONE OR (string::len(string::trim($value)) > 0 AND string::len($value) <= 40);
DEFINE FIELD OVERWRITE version ON sms_settings TYPE int DEFAULT 1;
DEFINE EVENT OVERWRITE sms_settings_version_moves ON TABLE sms_settings
    WHEN $event = "UPDATE" AND $after.version != $before.version + 1
    THEN { THROW '{"code":"communication.stale","field":"version"}' };

-- The provider's credential, sealed. No takeout carries it and no read answers
-- it: the screen is told only whether one can be opened.
DEFINE TABLE OVERWRITE sms_secret SCHEMAFULL PERMISSIONS NONE;
DEFINE FIELD OVERWRITE sealed ON sms_secret TYPE string;
DEFINE FIELD OVERWRITE key_id ON sms_secret TYPE string;

-- One message the workspace sent. The words are not kept; the number is the
-- person's and is erased with them.
DEFINE TABLE OVERWRITE sms_message SCHEMAFULL PERMISSIONS FOR select FULL;
DEFINE FIELD OVERWRITE phone ON sms_message TYPE option<string>;
DEFINE FIELD OVERWRITE kind ON sms_message TYPE string
    ASSERT $value IN ['transactional', 'marketing', 'receipt'];
DEFINE FIELD OVERWRITE provider ON sms_message TYPE string;
DEFINE FIELD OVERWRITE provider_id ON sms_message TYPE option<string>;
DEFINE FIELD OVERWRITE state ON sms_message TYPE string DEFAULT 'sent'
    ASSERT $value IN ['sent', 'delivered', 'pending', 'failed', 'unknown'];
DEFINE FIELD OVERWRITE day ON sms_message TYPE string
    ASSERT string::matches($value, '^[0-9]{4}-[0-9]{2}-[0-9]{2}$');
DEFINE FIELD OVERWRITE at ON sms_message TYPE datetime DEFAULT time::now() READONLY;
DEFINE FIELD OVERWRITE sent_by ON sms_message TYPE option<record<app_user>>;
DEFINE INDEX OVERWRITE sms_message_day ON sms_message FIELDS day;
DEFINE INDEX OVERWRITE sms_message_phone ON sms_message FIELDS phone;
DEFINE INDEX OVERWRITE sms_message_provider ON sms_message FIELDS provider_id;

-- A number that asked not to be written to. Kept as proof after it is lifted.
DEFINE TABLE OVERWRITE sms_opt_out SCHEMAFULL PERMISSIONS FOR select FULL;
DEFINE FIELD OVERWRITE phone ON sms_opt_out TYPE option<string>;
DEFINE FIELD OVERWRITE reason ON sms_opt_out TYPE option<string>
    ASSERT $value = NONE OR string::len($value) <= 500;
DEFINE FIELD OVERWRITE at ON sms_opt_out TYPE datetime DEFAULT time::now() READONLY;
DEFINE FIELD OVERWRITE withdrawn_on ON sms_opt_out TYPE option<string>;
DEFINE FIELD OVERWRITE version ON sms_opt_out TYPE int DEFAULT 1;
DEFINE INDEX OVERWRITE sms_opt_out_phone ON sms_opt_out FIELDS phone UNIQUE;
DEFINE EVENT OVERWRITE sms_opt_out_version_moves ON TABLE sms_opt_out
    WHEN $event = "UPDATE" AND $after.version != $before.version + 1
    THEN { THROW '{"code":"communication.stale","field":"version"}' };

-- ─────────────────────────── logged mail ───────────────────────────
--
-- A mail an add-in logged on a partner (spec 192, group E): its subject, who
-- sent it and when. The words stay in the mail client; this is the trace that
-- keeps the conversation on the partner's card.
DEFINE TABLE OVERWRITE logged_mail SCHEMAFULL PERMISSIONS FOR select FULL;
DEFINE FIELD OVERWRITE partner ON logged_mail TYPE record<partner>
    ASSERT record::exists($value);
DEFINE FIELD OVERWRITE subject ON logged_mail TYPE string
    ASSERT string::len(string::trim($value)) > 0;
DEFINE FIELD OVERWRITE from_address ON logged_mail TYPE string
    ASSERT string::contains($value, '@');
DEFINE FIELD OVERWRITE received_at ON logged_mail TYPE option<string>;
DEFINE FIELD OVERWRITE note ON logged_mail TYPE option<string>
    ASSERT $value = NONE OR string::len($value) <= 2000;
DEFINE FIELD OVERWRITE created_at ON logged_mail TYPE datetime DEFAULT time::now();
DEFINE FIELD OVERWRITE created_by ON logged_mail TYPE record<app_user>;
DEFINE FIELD OVERWRITE version ON logged_mail TYPE int DEFAULT 1;
DEFINE INDEX OVERWRITE logged_mail_partner ON logged_mail FIELDS partner;
