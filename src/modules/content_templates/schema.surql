-- content_templates, schema version 2 (spec 122, 178): the workspace's ready
-- texts, each for a kind of record, in a language, with placeholders a
-- screen fills from the record it is about.
--
-- Applying this twice must change nothing. Every definition is OVERWRITE.

DEFINE TABLE OVERWRITE ready_text SCHEMAFULL PERMISSIONS FOR select FULL;
DEFINE FIELD OVERWRITE title ON ready_text TYPE string
    ASSERT string::len($value) > 0 AND string::len($value) <= 200;
DEFINE FIELD OVERWRITE category ON ready_text TYPE option<string>
    ASSERT $value = NONE OR string::len($value) <= 60;
DEFINE FIELD OVERWRITE language ON ready_text TYPE string
    ASSERT $value IN ['en', 'tr', 'de'];
-- What kind of record it is written for: its placeholders are that kind's.
DEFINE FIELD OVERWRITE kind ON ready_text TYPE string
    ASSERT $value IN ['partner', 'quote', 'order', 'invoice', 'sample', 'person'];
-- A mail template's subject, filled from the same record as its body; nothing
-- on a text that is only words for a screen's box (spec 178).
DEFINE FIELD OVERWRITE subject ON ready_text TYPE option<string>
    ASSERT $value = NONE OR (string::len($value) > 0 AND string::len($value) <= 200);
DEFINE FIELD OVERWRITE body ON ready_text TYPE string
    ASSERT string::len($value) > 0 AND string::len($value) <= 8000;
DEFINE FIELD OVERWRITE archived ON ready_text TYPE bool DEFAULT false;
DEFINE FIELD OVERWRITE created_at ON ready_text TYPE datetime DEFAULT time::now() READONLY;
DEFINE FIELD OVERWRITE version ON ready_text TYPE int DEFAULT 1;
DEFINE INDEX OVERWRITE ready_text_kind ON ready_text FIELDS kind, language;
DEFINE EVENT OVERWRITE ready_text_version_moves ON TABLE ready_text
    WHEN $event = "UPDATE" AND $after.version != $before.version + 1
    THEN { THROW '{"code":"content_templates.stale","field":"version"}' };
DEFINE EVENT OVERWRITE ready_text_is_kept ON TABLE ready_text
    WHEN $event = "DELETE"
    THEN { THROW '{"code":"content_templates.kept"}' };
