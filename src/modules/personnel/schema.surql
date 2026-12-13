-- personnel, schema version 2 (spec 118): what the staff card itself does not
-- keep. The decision of 2026-09-18 left a birth day, an
-- emergency contact, education, notes and a photo off the card, for an HR
-- module to add with an access rule and a retention of its own: this is that
-- module. One row a card, keyed by the card's own id, read by the person
-- themself and by `personnel.admin` alone. The blood group is not here: it
-- is health data, and it is the health file's (ohs, spec 115).
--
-- Applying this twice must change nothing. Every definition is OVERWRITE.

DEFINE TABLE OVERWRITE personnel_card SCHEMAFULL PERMISSIONS FOR select FULL;
DEFINE FIELD OVERWRITE employee ON personnel_card TYPE record<employees> READONLY
    ASSERT record::exists($value);
DEFINE FIELD OVERWRITE work_email ON personnel_card TYPE option<string>
    ASSERT $value = NONE OR (string::len($value) <= 254 AND string::is_email($value));
-- A calendar day, `2026-10-14`; only its day and month are shown to the
-- directory's readers, the year to `personnel.admin`.
DEFINE FIELD OVERWRITE birth_day ON personnel_card TYPE option<string>
    ASSERT $value = NONE OR string::matches($value, '^[0-9]{4}-[0-9]{2}-[0-9]{2}$');
-- Somebody else's data, given by the person: kept while they work here and
-- cleared once they have left (`personnel.tidy`), the way the work phone is.
DEFINE FIELD OVERWRITE emergency_name ON personnel_card TYPE option<string>
    ASSERT $value = NONE OR string::len($value) <= 200;
DEFINE FIELD OVERWRITE emergency_relation ON personnel_card TYPE option<string>
    ASSERT $value = NONE OR string::len($value) <= 100;
DEFINE FIELD OVERWRITE emergency_phone ON personnel_card TYPE option<string>
    ASSERT $value = NONE OR string::matches($value, '^[0-9+() .-]{3,32}$');
DEFINE FIELD OVERWRITE notes ON personnel_card TYPE option<string>
    ASSERT $value = NONE OR string::len($value) <= 4000;
-- An attachment of the platform's about the card, by its id: kept without
-- its metadata, removed with the person.
DEFINE FIELD OVERWRITE photo ON personnel_card TYPE option<string>;
DEFINE FIELD OVERWRITE updated_at ON personnel_card TYPE datetime DEFAULT time::now()
    VALUE time::now();
DEFINE FIELD OVERWRITE version ON personnel_card TYPE int DEFAULT 1;
DEFINE INDEX OVERWRITE personnel_card_employee ON personnel_card FIELDS employee UNIQUE;
DEFINE EVENT OVERWRITE personnel_card_version_moves ON TABLE personnel_card
    WHEN $event = "UPDATE" AND $after.version != $before.version + 1
    THEN { THROW '{"code":"personnel.stale","field":"version"}' };
DEFINE EVENT OVERWRITE personnel_card_is_kept ON TABLE personnel_card
    WHEN $event = "DELETE"
    THEN { THROW '{"code":"personnel.kept"}' };

-- The schools a person went to, as many as there are, each the card's: added
-- and taken off with a write to the card's row in the same transaction, so a
-- school is changed at the card's version.
DEFINE TABLE OVERWRITE personnel_school SCHEMAFULL PERMISSIONS FOR select FULL;
DEFINE FIELD OVERWRITE employee ON personnel_school TYPE record<employees> READONLY
    ASSERT record::exists($value);
DEFINE FIELD OVERWRITE school ON personnel_school TYPE string
    ASSERT string::len($value) > 0 AND string::len($value) <= 200;
DEFINE FIELD OVERWRITE field ON personnel_school TYPE option<string>
    ASSERT $value = NONE OR string::len($value) <= 200;
DEFINE FIELD OVERWRITE year ON personnel_school TYPE option<int>
    ASSERT $value = NONE OR ($value >= 1900 AND $value <= 2100);
DEFINE FIELD OVERWRITE created_at ON personnel_school TYPE datetime DEFAULT time::now() READONLY;
DEFINE INDEX OVERWRITE personnel_school_employee ON personnel_school FIELDS employee;
