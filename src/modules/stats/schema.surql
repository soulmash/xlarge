-- stats, schema version 3 (spec 109): a gauge study, a capability study, an
-- experiment, and the readings each was opened with. The figures are read
-- from those readings and never stored. Applying this twice must change nothing.

DEFINE TABLE OVERWRITE msa_study SCHEMAFULL PERMISSIONS FOR select FULL;
DEFINE FIELD OVERWRITE code ON msa_study TYPE string READONLY
    ASSERT string::len($value) > 0 AND string::len($value) <= 40;
DEFINE INDEX OVERWRITE msa_study_code ON msa_study FIELDS code UNIQUE;
DEFINE FIELD OVERWRITE name ON msa_study TYPE string READONLY
    ASSERT string::len(string::trim($value)) > 0 AND string::len($value) <= 200;
DEFINE FIELD OVERWRITE characteristic ON msa_study TYPE string READONLY
    ASSERT string::len(string::trim($value)) > 0 AND string::len($value) <= 200;
DEFINE FIELD OVERWRITE opened_by ON msa_study TYPE record<app_user> READONLY;
DEFINE EVENT OVERWRITE msa_study_is_kept ON TABLE msa_study
    WHEN $event = "UPDATE" OR $event = "DELETE"
    THEN { THROW '{"code":"stats.kept"}' };

-- One reading. The study, the operator, the part and the repeat together
-- are the cell, and a cell is written once.
DEFINE TABLE OVERWRITE msa_reading SCHEMAFULL PERMISSIONS FOR select FULL;
DEFINE FIELD OVERWRITE study ON msa_reading TYPE record<msa_study> READONLY;
DEFINE FIELD OVERWRITE operator ON msa_reading TYPE string READONLY
    ASSERT string::len(string::trim($value)) > 0 AND string::len($value) <= 80;
DEFINE FIELD OVERWRITE part ON msa_reading TYPE string READONLY
    ASSERT string::len(string::trim($value)) > 0 AND string::len($value) <= 80;
DEFINE FIELD OVERWRITE trial ON msa_reading TYPE int READONLY
    ASSERT $value >= 1 AND $value <= 100;
DEFINE FIELD OVERWRITE value ON msa_reading TYPE decimal READONLY;
DEFINE INDEX OVERWRITE msa_reading_once ON msa_reading FIELDS study, operator, part, trial UNIQUE;
DEFINE EVENT OVERWRITE msa_reading_is_kept ON TABLE msa_reading
    WHEN $event = "UPDATE" OR $event = "DELETE"
    THEN { THROW '{"code":"stats.kept"}' };

-- A capability study. Cp, Cpk, Pp, Ppk and the histogram are read from the
-- readings. The limits are inputs, not figures.
DEFINE TABLE OVERWRITE capability_study SCHEMAFULL PERMISSIONS FOR select FULL;
DEFINE FIELD OVERWRITE code ON capability_study TYPE string READONLY
    ASSERT string::len($value) > 0 AND string::len($value) <= 40;
DEFINE INDEX OVERWRITE capability_study_code ON capability_study FIELDS code UNIQUE;
DEFINE FIELD OVERWRITE name ON capability_study TYPE string READONLY
    ASSERT string::len(string::trim($value)) > 0 AND string::len($value) <= 200;
DEFINE FIELD OVERWRITE characteristic ON capability_study TYPE string READONLY
    ASSERT string::len(string::trim($value)) > 0 AND string::len($value) <= 200;
DEFINE FIELD OVERWRITE lsl ON capability_study TYPE option<decimal> READONLY;
DEFINE FIELD OVERWRITE usl ON capability_study TYPE option<decimal> READONLY;
DEFINE FIELD OVERWRITE opened_by ON capability_study TYPE record<app_user> READONLY;
DEFINE EVENT OVERWRITE capability_study_is_kept ON TABLE capability_study
    WHEN $event = "UPDATE" OR $event = "DELETE"
    THEN { THROW '{"code":"stats.kept"}' };

DEFINE TABLE OVERWRITE capability_reading SCHEMAFULL PERMISSIONS FOR select FULL;
DEFINE FIELD OVERWRITE study ON capability_reading TYPE record<capability_study> READONLY;
DEFINE FIELD OVERWRITE n ON capability_reading TYPE int READONLY
    ASSERT $value >= 0;
DEFINE FIELD OVERWRITE subgroup ON capability_reading TYPE int READONLY;
DEFINE FIELD OVERWRITE value ON capability_reading TYPE decimal READONLY;
DEFINE INDEX OVERWRITE capability_reading_once ON capability_reading FIELDS study, n UNIQUE;
DEFINE EVENT OVERWRITE capability_reading_is_kept ON TABLE capability_reading
    WHEN $event = "UPDATE" OR $event = "DELETE"
    THEN { THROW '{"code":"stats.kept"}' };

-- An experiment. The mean and the effects are read from the runs.
DEFINE TABLE OVERWRITE experiment SCHEMAFULL PERMISSIONS FOR select FULL;
DEFINE FIELD OVERWRITE code ON experiment TYPE string READONLY
    ASSERT string::len($value) > 0 AND string::len($value) <= 40;
DEFINE INDEX OVERWRITE experiment_code ON experiment FIELDS code UNIQUE;
DEFINE FIELD OVERWRITE name ON experiment TYPE string READONLY
    ASSERT string::len(string::trim($value)) > 0 AND string::len($value) <= 200;
DEFINE FIELD OVERWRITE opened_by ON experiment TYPE record<app_user> READONLY;
DEFINE EVENT OVERWRITE experiment_is_kept ON TABLE experiment
    WHEN $event = "UPDATE" OR $event = "DELETE"
    THEN { THROW '{"code":"stats.kept"}' };

DEFINE TABLE OVERWRITE experiment_factor SCHEMAFULL PERMISSIONS FOR select FULL;
DEFINE FIELD OVERWRITE experiment ON experiment_factor TYPE record<experiment> READONLY;
DEFINE FIELD OVERWRITE name ON experiment_factor TYPE string READONLY
    ASSERT string::len(string::trim($value)) > 0 AND string::len($value) <= 40;
DEFINE FIELD OVERWRITE position ON experiment_factor TYPE int READONLY
    ASSERT $value >= 0 AND $value <= 5;
DEFINE INDEX OVERWRITE experiment_factor_place ON experiment_factor FIELDS experiment, position UNIQUE;
DEFINE INDEX OVERWRITE experiment_factor_name ON experiment_factor FIELDS experiment, name UNIQUE;
DEFINE EVENT OVERWRITE experiment_factor_is_kept ON TABLE experiment_factor
    WHEN $event = "UPDATE" OR $event = "DELETE"
    THEN { THROW '{"code":"stats.kept"}' };

-- `n` is the order the runs were typed in. `run_order` is the order they
-- are carried out, chosen once when the experiment is opened.
DEFINE TABLE OVERWRITE experiment_run SCHEMAFULL PERMISSIONS FOR select FULL;
DEFINE FIELD OVERWRITE experiment ON experiment_run TYPE record<experiment> READONLY;
DEFINE FIELD OVERWRITE n ON experiment_run TYPE int READONLY
    ASSERT $value >= 0;
DEFINE FIELD OVERWRITE run_order ON experiment_run TYPE int READONLY
    ASSERT $value >= 1;
DEFINE FIELD OVERWRITE response ON experiment_run TYPE decimal READONLY;
DEFINE INDEX OVERWRITE experiment_run_n ON experiment_run FIELDS experiment, n UNIQUE;
DEFINE INDEX OVERWRITE experiment_run_order ON experiment_run FIELDS experiment, run_order UNIQUE;
DEFINE EVENT OVERWRITE experiment_run_is_kept ON TABLE experiment_run
    WHEN $event = "UPDATE" OR $event = "DELETE"
    THEN { THROW '{"code":"stats.kept"}' };

DEFINE TABLE OVERWRITE experiment_level SCHEMAFULL PERMISSIONS FOR select FULL;
DEFINE FIELD OVERWRITE experiment ON experiment_level TYPE record<experiment> READONLY;
DEFINE FIELD OVERWRITE run ON experiment_level TYPE record<experiment_run> READONLY;
DEFINE FIELD OVERWRITE factor ON experiment_level TYPE record<experiment_factor> READONLY;
DEFINE FIELD OVERWRITE level ON experiment_level TYPE int READONLY
    ASSERT $value = -1 OR $value = 1;
DEFINE INDEX OVERWRITE experiment_level_once ON experiment_level FIELDS run, factor UNIQUE;
DEFINE EVENT OVERWRITE experiment_level_is_kept ON TABLE experiment_level
    WHEN $event = "UPDATE" OR $event = "DELETE"
    THEN { THROW '{"code":"stats.kept"}' };
