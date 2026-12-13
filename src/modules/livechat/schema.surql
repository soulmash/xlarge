-- livechat, schema version 6 (comments only): a note names the rule it
-- keeps, not an internal review id. Versions 1 to 5 stay.
--
-- livechat, schema version 5 (spec 178, B42; spec 197; spec 199).
-- A site visitor's chat with an operator of the company: the settings, and
-- one conversation tied to a group channel. The words themselves are channel
-- messages (spec 178, B41), so the staff side is the talk screen they already
-- know. Applying this twice must change nothing. Every definition is OVERWRITE.

-- One row per company, with the company as its id. Nothing is answered while chatting is off.
DEFINE TABLE OVERWRITE livechat_setting SCHEMAFULL PERMISSIONS FOR select, create, update, delete WHERE (company ?? type::record('company', 'the')) IN $auth.companies;
DEFINE FIELD OVERWRITE company ON livechat_setting TYPE record<company>
    DEFAULT type::record('company', 'the')
    VALUE $before.company ?? $value ?? type::record('company', 'the');
DEFINE FIELD OVERWRITE online ON livechat_setting TYPE bool DEFAULT false;
DEFINE FIELD OVERWRITE welcome ON livechat_setting TYPE string DEFAULT ''
    ASSERT string::len($value) <= 500;
DEFINE FIELD OVERWRITE offline_text ON livechat_setting TYPE string DEFAULT ''
    ASSERT string::len($value) <= 1000;
-- The scripted bot's steps, one a line (spec 178, im_livechat): `say: …`,
-- `choice: prompt | first | second`, `email: prompt`, `handover`, `end`.
-- Empty means no bot; the chat opens straight onto the operator's queue.
DEFINE FIELD OVERWRITE bot ON livechat_setting TYPE string DEFAULT ''
    ASSERT string::len($value) <= 4000;
DEFINE FIELD OVERWRITE version ON livechat_setting TYPE int DEFAULT 1;
DEFINE EVENT OVERWRITE livechat_setting_version_moves ON TABLE livechat_setting
    WHEN $event = "UPDATE" AND $after.version != $before.version + 1
    THEN { THROW '{"code":"livechat.stale","field":"version"}' };

-- A visitor's conversation. Its channel is the staff side. The visitor holds
-- a token; only its digest is kept. The address and the name are that
-- person's, and are erased with them.
DEFINE TABLE OVERWRITE livechat_conversation SCHEMAFULL PERMISSIONS NONE;
DEFINE FIELD OVERWRITE company ON livechat_conversation TYPE record<company>
    DEFAULT type::record('company', 'the')
    VALUE $before.company ?? $value ?? type::record('company', 'the');
DEFINE FIELD OVERWRITE channel ON livechat_conversation TYPE record<channel> READONLY;
DEFINE FIELD OVERWRITE token_hash ON livechat_conversation TYPE string READONLY
    ASSERT string::len($value) = 64;
DEFINE FIELD OVERWRITE name ON livechat_conversation TYPE option<string>
    ASSERT $value = NONE OR (string::len($value) > 0 AND string::len($value) <= 120);
DEFINE FIELD OVERWRITE email ON livechat_conversation TYPE option<string>
    ASSERT $value = NONE OR string::is_email($value);
DEFINE FIELD OVERWRITE state ON livechat_conversation TYPE string DEFAULT 'open'
    ASSERT $value IN ['open', 'offline', 'closed'];
DEFINE FIELD OVERWRITE opened_at ON livechat_conversation TYPE datetime DEFAULT time::now() READONLY;
DEFINE FIELD OVERWRITE last_at ON livechat_conversation TYPE datetime DEFAULT time::now();
-- The visitor's messages in the current minute, and when that minute began.
DEFINE FIELD OVERWRITE sent ON livechat_conversation TYPE int DEFAULT 0 ASSERT $value >= 0;
DEFINE FIELD OVERWRITE window_at ON livechat_conversation TYPE datetime DEFAULT time::now();
DEFINE FIELD OVERWRITE transcript_at ON livechat_conversation TYPE option<datetime>;
-- A visitor's ask mails the words only to an address its owner proved (audit
-- J): the digest of the link that address was mailed and when, and whether
-- the link was posted. A new address from the bot clears all three.
DEFINE FIELD OVERWRITE proof_kept ON livechat_conversation TYPE option<string>
    ASSERT $value = NONE OR string::len($value) = 64;
DEFINE FIELD OVERWRITE proof_at ON livechat_conversation TYPE option<datetime>;
DEFINE FIELD OVERWRITE email_proved ON livechat_conversation TYPE bool DEFAULT false;
-- The bot's place in the script, and whether it has handed the visitor over.
-- A script's `handover` or its `end` sets bot_done; an operator's first answer
-- does too, because the bot runs only before a person joins (spec 178).
DEFINE FIELD OVERWRITE bot_step ON livechat_conversation TYPE int DEFAULT 0
    ASSERT $value >= 0;
DEFINE FIELD OVERWRITE bot_done ON livechat_conversation TYPE bool DEFAULT false;
-- When the visitor joined the queue: at once without a bot, else at hand-over.
DEFINE FIELD OVERWRITE queued_at ON livechat_conversation TYPE option<datetime>;
-- The operator who first answered. A rating counts for that person.
DEFINE FIELD OVERWRITE operator ON livechat_conversation TYPE option<string>;
-- The visitor's rating at the end: good, fine or bad, and an optional line.
DEFINE FIELD OVERWRITE rating ON livechat_conversation TYPE option<string>
    ASSERT $value = NONE OR $value IN ['good', 'fine', 'bad'];
DEFINE FIELD OVERWRITE rating_note ON livechat_conversation TYPE option<string>
    ASSERT $value = NONE OR string::len($value) <= 500;
DEFINE FIELD OVERWRITE rating_at ON livechat_conversation TYPE option<datetime>;
-- Names an operator put on this conversation. The catalog of names is public;
-- the conversation that carries them stays private.
DEFINE FIELD OVERWRITE tags ON livechat_conversation TYPE array<string> DEFAULT [];
-- The operator the expertise rule chose when the chat opened. A rating still
-- counts the person who first answered (`operator`), not this one.
DEFINE FIELD OVERWRITE routed ON livechat_conversation TYPE option<string>
    ASSERT $value = NONE OR (string::len($value) > 0 AND string::len($value) <= 64);
DEFINE FIELD OVERWRITE version ON livechat_conversation TYPE int DEFAULT 1;
DEFINE INDEX OVERWRITE livechat_conversation_token ON livechat_conversation FIELDS token_hash UNIQUE;
DEFINE INDEX OVERWRITE livechat_conversation_last ON livechat_conversation FIELDS company, last_at;
DEFINE INDEX OVERWRITE livechat_conversation_proof ON livechat_conversation FIELDS proof_kept;
DEFINE EVENT OVERWRITE livechat_conversation_version_moves ON TABLE livechat_conversation
    WHEN $event = "UPDATE" AND $after.version != $before.version + 1
    THEN { THROW '{"code":"livechat.stale","field":"version"}' };

-- A rule for the button on a page (spec 197). The longest path prefix wins;
-- a blank country matches any visitor; a country matches only that country.
-- `position` breaks a tie: the lower one wins.
DEFINE TABLE OVERWRITE livechat_rule SCHEMAFULL PERMISSIONS FOR select, create, update, delete WHERE (company ?? type::record('company', 'the')) IN $auth.companies;
DEFINE FIELD OVERWRITE company ON livechat_rule TYPE record<company>
    DEFAULT type::record('company', 'the')
    VALUE $before.company ?? $value ?? type::record('company', 'the');
DEFINE FIELD OVERWRITE path ON livechat_rule TYPE string
    ASSERT string::starts_with($value, '/') AND string::len($value) <= 200
    AND !string::contains($value, ' ') AND !string::contains($value, '..');
DEFINE FIELD OVERWRITE country ON livechat_rule TYPE string DEFAULT ''
    ASSERT $value = '' OR (string::len($value) = 2 AND $value = string::uppercase($value));
DEFINE FIELD OVERWRITE action ON livechat_rule TYPE string DEFAULT 'show'
    ASSERT $value IN ['show', 'notify', 'open', 'hide'];
DEFINE FIELD OVERWRITE position ON livechat_rule TYPE int DEFAULT 10 ASSERT $value >= 0;
DEFINE INDEX OVERWRITE livechat_rule_place ON livechat_rule FIELDS company, path, country UNIQUE;

-- A name an operator can put on a conversation.
DEFINE TABLE OVERWRITE livechat_tag SCHEMAFULL PERMISSIONS FOR select, create, update, delete WHERE (company ?? type::record('company', 'the')) IN $auth.companies;
DEFINE FIELD OVERWRITE company ON livechat_tag TYPE record<company>
    DEFAULT type::record('company', 'the')
    VALUE $before.company ?? $value ?? type::record('company', 'the');
DEFINE FIELD OVERWRITE name ON livechat_tag TYPE string
    ASSERT string::len($value) > 0 AND string::len($value) <= 80;
DEFINE FIELD OVERWRITE name_key ON livechat_tag TYPE string VALUE fn::fold_key(name);
DEFINE INDEX OVERWRITE livechat_tag_name ON livechat_tag FIELDS company, name_key UNIQUE;

-- An expertise used to choose an operator (spec 197).
DEFINE TABLE OVERWRITE livechat_expertise SCHEMAFULL PERMISSIONS FOR select, create, update, delete WHERE (company ?? type::record('company', 'the')) IN $auth.companies;
DEFINE FIELD OVERWRITE company ON livechat_expertise TYPE record<company>
    DEFAULT type::record('company', 'the')
    VALUE $before.company ?? $value ?? type::record('company', 'the');
DEFINE FIELD OVERWRITE name ON livechat_expertise TYPE string
    ASSERT string::len($value) > 0 AND string::len($value) <= 80;
DEFINE FIELD OVERWRITE name_key ON livechat_expertise TYPE string VALUE fn::fold_key(name);
DEFINE INDEX OVERWRITE livechat_expertise_name ON livechat_expertise FIELDS company, name_key UNIQUE;

-- Which operator holds which expertise. The account id is not a secret.
DEFINE TABLE OVERWRITE livechat_operator_skill SCHEMAFULL PERMISSIONS FOR select, create, update, delete WHERE (company ?? type::record('company', 'the')) IN $auth.companies;
DEFINE FIELD OVERWRITE company ON livechat_operator_skill TYPE record<company>
    DEFAULT type::record('company', 'the')
    VALUE $before.company ?? $value ?? type::record('company', 'the');
DEFINE FIELD OVERWRITE operator ON livechat_operator_skill TYPE string
    ASSERT string::len($value) > 0 AND string::len($value) <= 64;
DEFINE FIELD OVERWRITE expertise ON livechat_operator_skill TYPE record<livechat_expertise>;
DEFINE INDEX OVERWRITE livechat_operator_skill_once ON livechat_operator_skill FIELDS company, operator, expertise UNIQUE;

-- How many chats this company opened in the current minute. `open` writes
-- this row in the same transaction as the conversation, so two visitors at
-- the last slot cannot both land. One row per company, with its id.
DEFINE TABLE OVERWRITE livechat_open_gate SCHEMAFULL PERMISSIONS FOR select, create, update, delete WHERE (company ?? type::record('company', 'the')) IN $auth.companies;
DEFINE FIELD OVERWRITE company ON livechat_open_gate TYPE record<company>
    DEFAULT type::record('company', 'the')
    VALUE $before.company ?? $value ?? type::record('company', 'the');
DEFINE FIELD OVERWRITE opened ON livechat_open_gate TYPE int DEFAULT 0 ASSERT $value >= 0;
DEFINE FIELD OVERWRITE window_at ON livechat_open_gate TYPE option<datetime>;

-- When an address was last mailed a link to prove it: one a day per
-- address, whichever chat asks. The id is the company and the digest of the
-- address; the address itself is not kept, and a row a day old is swept by
-- the next ask.
DEFINE TABLE OVERWRITE livechat_proof_mailed SCHEMAFULL PERMISSIONS NONE;
DEFINE FIELD OVERWRITE company ON livechat_proof_mailed TYPE record<company>
    DEFAULT type::record('company', 'the')
    VALUE $before.company ?? $value ?? type::record('company', 'the');
DEFINE FIELD OVERWRITE at ON livechat_proof_mailed TYPE datetime;
DEFINE INDEX OVERWRITE livechat_proof_mailed_at ON livechat_proof_mailed FIELDS at;

-- spec 199: rows written before the company wall belong to the first company.
UPDATE livechat_setting SET company = type::record('company', 'the'), version = version + 1 WHERE company = NONE;
UPDATE livechat_conversation SET company = type::record('company', 'the'), version = version + 1 WHERE company = NONE;
UPDATE livechat_rule SET company = type::record('company', 'the') WHERE company = NONE;
UPDATE livechat_tag SET company = type::record('company', 'the') WHERE company = NONE;
UPDATE livechat_expertise SET company = type::record('company', 'the') WHERE company = NONE;
UPDATE livechat_operator_skill SET company = type::record('company', 'the') WHERE company = NONE;
UPDATE livechat_open_gate SET company = type::record('company', 'the') WHERE company = NONE;
