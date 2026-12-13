-- helpdesk, schema version 5 (comments only): a note names the rule it
-- keeps, not an internal review id. Versions 1 to 4 stay.
--
-- helpdesk, schema version 4 (spec 121, spec 199): a company's tickets, numbered, with
-- their thread of messages (an internal note the customer never sees), moved
-- open, in progress, waiting, solved and closed, and reopened within the
-- owner's days; and the knowledge base, articles drafted and published.
--
-- Applying this twice must change nothing. Every definition is OVERWRITE.

-- ────────────────────────────── tickets ──────────────────────────────
DEFINE TABLE OVERWRITE ticket SCHEMAFULL PERMISSIONS FOR select, create, update, delete WHERE (company ?? type::record('company', 'the')) IN $auth.companies;
DEFINE FIELD OVERWRITE company ON ticket TYPE record<company>
    DEFAULT type::record('company', 'the')
    VALUE $before.company ?? $value ?? type::record('company', 'the');
DEFINE FIELD OVERWRITE code ON ticket TYPE string READONLY;
DEFINE INDEX OVERWRITE ticket_code ON ticket FIELDS company, code UNIQUE;
DEFINE FIELD OVERWRITE partner ON ticket TYPE record<partner> READONLY
    ASSERT record::exists($value);
DEFINE FIELD OVERWRITE title ON ticket TYPE string
    ASSERT string::len($value) > 0 AND string::len($value) <= 200;
DEFINE FIELD OVERWRITE priority ON ticket TYPE string DEFAULT 'normal'
    ASSERT $value IN ['low', 'normal', 'high', 'urgent'];
-- The day it is due by, from the workspace's hours for its priority.
DEFINE FIELD OVERWRITE due_on ON ticket TYPE string;
DEFINE FIELD OVERWRITE assignee ON ticket TYPE option<record<app_user>>;
DEFINE FIELD OVERWRITE state ON ticket TYPE string DEFAULT 'open'
    ASSERT $value IN ['open', 'in_progress', 'waiting', 'solved', 'closed'];
-- The day it was last solved or closed, which a reopening counts from.
DEFINE FIELD OVERWRITE settled_on ON ticket TYPE option<string>;
-- Articles of the knowledge base it points to.
DEFINE FIELD OVERWRITE articles ON ticket TYPE array<record<kb_article>> DEFAULT [];
-- Opened by the customer through the portal, or by the staff.
DEFINE FIELD OVERWRITE from_portal ON ticket TYPE bool DEFAULT false READONLY;
DEFINE FIELD OVERWRITE created_by ON ticket TYPE option<record<app_user>> READONLY;
DEFINE FIELD OVERWRITE created_at ON ticket TYPE datetime DEFAULT time::now() READONLY;
DEFINE FIELD OVERWRITE version ON ticket TYPE int DEFAULT 1;
DEFINE INDEX OVERWRITE ticket_partner ON ticket FIELDS company, partner;
DEFINE INDEX OVERWRITE ticket_state ON ticket FIELDS company, state;
DEFINE EVENT OVERWRITE ticket_version_moves ON TABLE ticket
    WHEN $event = "UPDATE" AND $after.version != $before.version + 1
    THEN { THROW '{"code":"helpdesk.stale","field":"version"}' };
DEFINE EVENT OVERWRITE ticket_is_kept ON TABLE ticket
    WHEN $event = "DELETE"
    THEN { THROW '{"code":"helpdesk.kept"}' };
DEFINE EVENT OVERWRITE ticket_a_move_is_one_of_its_ways ON TABLE ticket
    WHEN $event = "UPDATE" AND $before.state != $after.state
         AND [$before.state, $after.state] NOTINSIDE [
             ['open', 'in_progress'], ['open', 'waiting'], ['open', 'solved'],
             ['in_progress', 'waiting'], ['in_progress', 'solved'],
             ['waiting', 'in_progress'], ['waiting', 'solved'],
             ['solved', 'closed'], ['solved', 'open'], ['closed', 'open']]
    THEN { THROW '{"code":"helpdesk.not_now","field":"state"}' };

-- A message on a ticket: the staff's or the customer's, or an internal note
-- the customer never sees. Never changed or deleted; a correction is a new
-- one. It names the ticket's partner, whom it goes with when erased.
DEFINE TABLE OVERWRITE ticket_message SCHEMAFULL PERMISSIONS FOR select, create, update, delete WHERE (company ?? type::record('company', 'the')) IN $auth.companies;
DEFINE FIELD OVERWRITE company ON ticket_message TYPE record<company>
    DEFAULT type::record('company', 'the')
    VALUE $before.company ?? $value ?? type::record('company', 'the');
DEFINE FIELD OVERWRITE ticket ON ticket_message TYPE record<ticket> READONLY
    ASSERT record::exists($value);
DEFINE FIELD OVERWRITE partner ON ticket_message TYPE record<partner> READONLY;
DEFINE FIELD OVERWRITE body ON ticket_message TYPE string
    ASSERT string::len($value) > 0 AND string::len($value) <= 8000;
DEFINE FIELD OVERWRITE internal ON ticket_message TYPE bool DEFAULT false READONLY;
DEFINE FIELD OVERWRITE from_portal ON ticket_message TYPE bool DEFAULT false READONLY;
DEFINE FIELD OVERWRITE author ON ticket_message TYPE option<record<app_user>> READONLY;
DEFINE FIELD OVERWRITE files ON ticket_message TYPE array<string> DEFAULT [] READONLY;
DEFINE FIELD OVERWRITE created_at ON ticket_message TYPE datetime DEFAULT time::now() READONLY;
DEFINE INDEX OVERWRITE ticket_message_ticket ON ticket_message FIELDS ticket;
-- The customer writes no internal note.
DEFINE EVENT OVERWRITE ticket_message_is_one_or_the_other ON TABLE ticket_message
    WHEN $event = "CREATE" AND $after.internal AND $after.from_portal
    THEN { THROW '{"code":"helpdesk.not_internal","field":"internal"}' };
-- Never changed but by an erasure, which rewrites the body alone.
DEFINE EVENT OVERWRITE ticket_message_is_kept ON TABLE ticket_message
    WHEN $event = "DELETE"
       OR ($event = "UPDATE" AND (
            $after.company != ($before.company ?? type::record('company', 'the'))
            OR $before.ticket != $after.ticket
            OR $before.partner != $after.partner
            OR $before.internal != $after.internal
            OR $before.from_portal != $after.from_portal
            OR $before.author != $after.author
            OR $before.files != $after.files
            OR $before.created_at != $after.created_at
            OR ($before.company != NONE AND $before.body = $after.body)
            OR ($before.company != NONE AND string::starts_with($after.body, 'Erased #') = false)))
    THEN { THROW '{"code":"helpdesk.kept"}' };

-- ─────────────────────────── knowledge base ───────────────────────────
DEFINE TABLE OVERWRITE kb_article SCHEMAFULL PERMISSIONS FOR select, create, update, delete WHERE (company ?? type::record('company', 'the')) IN $auth.companies;
DEFINE FIELD OVERWRITE company ON kb_article TYPE record<company>
    DEFAULT type::record('company', 'the')
    VALUE $before.company ?? $value ?? type::record('company', 'the');
DEFINE FIELD OVERWRITE title ON kb_article TYPE string
    ASSERT string::len($value) > 0 AND string::len($value) <= 200;
DEFINE FIELD OVERWRITE category ON kb_article TYPE option<string>
    ASSERT $value = NONE OR string::len($value) <= 60;
DEFINE FIELD OVERWRITE tags ON kb_article TYPE array<string> DEFAULT [];
DEFINE FIELD OVERWRITE tags.* ON kb_article TYPE string
    ASSERT string::len($value) > 0 AND string::len($value) <= 40;
-- The draft, edited until it is published.
DEFINE FIELD OVERWRITE body ON kb_article TYPE string DEFAULT ''
    ASSERT string::len($value) <= 40000;
-- The text as last published, and its number; a draft is published again.
DEFINE FIELD OVERWRITE published_title ON kb_article TYPE option<string>;
DEFINE FIELD OVERWRITE published_body ON kb_article TYPE option<string>;
DEFINE FIELD OVERWRITE revision ON kb_article TYPE int DEFAULT 0;
DEFINE FIELD OVERWRITE published_on ON kb_article TYPE option<string>;
DEFINE FIELD OVERWRITE archived ON kb_article TYPE bool DEFAULT false;
DEFINE FIELD OVERWRITE created_at ON kb_article TYPE datetime DEFAULT time::now() READONLY;
DEFINE FIELD OVERWRITE version ON kb_article TYPE int DEFAULT 1;
DEFINE EVENT OVERWRITE kb_article_version_moves ON TABLE kb_article
    WHEN $event = "UPDATE" AND $after.version != $before.version + 1
    THEN { THROW '{"code":"helpdesk.stale","field":"version"}' };
DEFINE EVENT OVERWRITE kb_article_is_kept ON TABLE kb_article
    WHEN $event = "DELETE"
    THEN { THROW '{"code":"helpdesk.kept"}' };

-- Every published text, as it was: kept, never changed.
DEFINE TABLE OVERWRITE kb_revision SCHEMAFULL PERMISSIONS FOR select, create, update, delete WHERE (company ?? type::record('company', 'the')) IN $auth.companies;
DEFINE FIELD OVERWRITE company ON kb_revision TYPE record<company>
    DEFAULT type::record('company', 'the')
    VALUE $before.company ?? $value ?? type::record('company', 'the');
DEFINE FIELD OVERWRITE article ON kb_revision TYPE record<kb_article> READONLY;
DEFINE FIELD OVERWRITE revision ON kb_revision TYPE int READONLY;
DEFINE FIELD OVERWRITE title ON kb_revision TYPE string READONLY;
DEFINE FIELD OVERWRITE body ON kb_revision TYPE string READONLY;
DEFINE FIELD OVERWRITE by ON kb_revision TYPE record<app_user> READONLY;
DEFINE FIELD OVERWRITE at ON kb_revision TYPE datetime DEFAULT time::now() READONLY;
DEFINE INDEX OVERWRITE kb_revision_number ON kb_revision FIELDS article, revision UNIQUE;
DEFINE EVENT OVERWRITE kb_revision_is_kept ON TABLE kb_revision
    WHEN $event = "DELETE" OR ($event = "UPDATE" AND (
         $after.company != ($before.company ?? type::record('company', 'the'))
         OR $after.article != $before.article OR $after.revision != $before.revision
         OR $after.title != $before.title OR $after.body != $before.body
         OR $after.by != $before.by OR $after.at != $before.at))
    THEN { THROW '{"code":"helpdesk.kept"}' };

-- ───────────────────────────── settings ─────────────────────────────
--
-- The company's: hours to answer by priority, how many days a customer may
-- reopen a ticket, and whether the knowledge base is shown in the portal
-- (off unless the owner says).
DEFINE TABLE OVERWRITE helpdesk_settings SCHEMAFULL PERMISSIONS FOR select, create, update, delete WHERE (company ?? type::record('company', 'the')) IN $auth.companies;
DEFINE FIELD OVERWRITE company ON helpdesk_settings TYPE record<company>
    DEFAULT type::record('company', 'the')
    VALUE $before.company ?? $value ?? type::record('company', 'the');
DEFINE FIELD OVERWRITE hours_low ON helpdesk_settings TYPE int DEFAULT 120 ASSERT $value >= 1;
DEFINE FIELD OVERWRITE hours_normal ON helpdesk_settings TYPE int DEFAULT 48 ASSERT $value >= 1;
DEFINE FIELD OVERWRITE hours_high ON helpdesk_settings TYPE int DEFAULT 24 ASSERT $value >= 1;
DEFINE FIELD OVERWRITE hours_urgent ON helpdesk_settings TYPE int DEFAULT 4 ASSERT $value >= 1;
DEFINE FIELD OVERWRITE reopen_days ON helpdesk_settings TYPE int DEFAULT 14
    ASSERT $value >= 1 AND $value <= 365;
DEFINE FIELD OVERWRITE portal_articles ON helpdesk_settings TYPE bool DEFAULT false;
DEFINE FIELD OVERWRITE version ON helpdesk_settings TYPE int DEFAULT 1;
DEFINE EVENT OVERWRITE helpdesk_settings_version_moves ON TABLE helpdesk_settings
    WHEN $event = "UPDATE" AND $after.version != $before.version + 1
    THEN { THROW '{"code":"helpdesk.stale","field":"version"}' };

-- spec 199: rows written before the company wall belong to the first company.
UPDATE ticket SET company = type::record('company', 'the'), version = version + 1 WHERE company = NONE;
UPDATE ticket_message SET company = type::record('company', 'the') WHERE company = NONE;
UPDATE kb_article SET company = type::record('company', 'the'), version = version + 1 WHERE company = NONE;
UPDATE kb_revision SET company = type::record('company', 'the') WHERE company = NONE;
UPDATE helpdesk_settings SET company = type::record('company', 'the'), version = version + 1 WHERE company = NONE;

-- Version 4: a ticket opened from a letter whose sender
-- the receiving server did not prove (SPF, DKIM and DMARC not all passing)
-- says so, and staff see it. Written when the ticket is opened, never after;
-- a ticket from before has none and reads as not marked.
DEFINE FIELD OVERWRITE sender_unproved ON ticket TYPE option<bool> READONLY;
