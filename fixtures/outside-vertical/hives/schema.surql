-- hives, schema version 1. Applying this twice changes nothing.

DEFINE TABLE OVERWRITE hive SCHEMAFULL PERMISSIONS FOR select FULL;
DEFINE FIELD OVERWRITE name ON hive TYPE string
    ASSERT string::len(string::trim($value)) > 0;
-- The key the hive's scale sends its weights with, through the instrument
-- door. None for a hive nobody weighs. A fixture keeps it as given; a module
-- in service keeps only its hash.
DEFINE FIELD OVERWRITE scale_key ON hive TYPE option<string>;
DEFINE FIELD OVERWRITE created_at ON hive TYPE datetime DEFAULT time::now() READONLY;
DEFINE FIELD OVERWRITE version ON hive TYPE int DEFAULT 1;
DEFINE INDEX OVERWRITE hive_scale_key ON hive FIELDS scale_key UNIQUE;

DEFINE EVENT OVERWRITE hive_version_moves ON TABLE hive
    WHEN $event = "UPDATE" AND $after.version != $before.version + 1
    THEN { THROW '{"code":"hives.stale","field":"version"}' };

-- One weight, once: a scale that sends the same minute again is a duplicate.
DEFINE TABLE OVERWRITE hive_weight SCHEMAFULL PERMISSIONS FOR select FULL;
DEFINE FIELD OVERWRITE hive ON hive_weight TYPE record<hive>;
DEFINE FIELD OVERWRITE at ON hive_weight TYPE datetime;
DEFINE FIELD OVERWRITE kilograms ON hive_weight TYPE decimal;
DEFINE INDEX OVERWRITE hive_weight_once ON hive_weight FIELDS hive, at UNIQUE;
