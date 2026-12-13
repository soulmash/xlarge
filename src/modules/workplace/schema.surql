-- workplace, schema version 3 (spec 129): the cafeteria's menus and who will
-- eat, catering, and cleaning on a schedule.
--
-- Applying this twice must change nothing. Every definition is OVERWRITE.

-- ───────────────────────────── the cafeteria ─────────────────────────────
--
-- A menu: one a day and a meal, its id both (`2026-10-15_lunch`), so a
-- second one for the same day and meal is refused rather than replacing it.
DEFINE TABLE OVERWRITE menu_day SCHEMAFULL PERMISSIONS FOR select, create, update, delete WHERE (company ?? type::record('company', 'the')) IN $auth.companies;
DEFINE FIELD OVERWRITE company ON menu_day TYPE record<company>
    DEFAULT type::record('company', 'the')
    VALUE $before.company ?? $value ?? type::record('company', 'the');
DEFINE FIELD OVERWRITE day ON menu_day TYPE string READONLY
    ASSERT string::matches($value, '^[0-9]{4}-[0-9]{2}-[0-9]{2}$');
DEFINE FIELD OVERWRITE meal ON menu_day TYPE string READONLY
    ASSERT $value IN ['breakfast', 'lunch', 'dinner'];
DEFINE FIELD OVERWRITE soup ON menu_day TYPE option<string>
    ASSERT $value = NONE OR string::len($value) <= 200;
DEFINE FIELD OVERWRITE main_course ON menu_day TYPE option<string>
    ASSERT $value = NONE OR string::len($value) <= 200;
DEFINE FIELD OVERWRITE side ON menu_day TYPE option<string>
    ASSERT $value = NONE OR string::len($value) <= 200;
DEFINE FIELD OVERWRITE dessert ON menu_day TYPE option<string>
    ASSERT $value = NONE OR string::len($value) <= 200;
DEFINE FIELD OVERWRITE note ON menu_day TYPE option<string>
    ASSERT $value = NONE OR string::len($value) <= 1000;
DEFINE FIELD OVERWRITE version ON menu_day TYPE int DEFAULT 1;
DEFINE INDEX OVERWRITE menu_day_once ON menu_day FIELDS company, day, meal UNIQUE;
DEFINE EVENT OVERWRITE menu_day_version_moves ON TABLE menu_day
    WHEN $event = "UPDATE" AND $after.version != $before.version + 1
    THEN { THROW '{"code":"workplace.stale","field":"version"}' };

-- Who will eat: one row a menu and a person, its id both, written by that
-- person until the cut-off.
DEFINE TABLE OVERWRITE meal_mark SCHEMAFULL PERMISSIONS FOR select FULL;
DEFINE FIELD OVERWRITE menu ON meal_mark TYPE record<menu_day> READONLY;
DEFINE FIELD OVERWRITE person ON meal_mark TYPE record<app_user> READONLY;
DEFINE FIELD OVERWRITE eats ON meal_mark TYPE bool DEFAULT true;
DEFINE FIELD OVERWRITE changed_at ON meal_mark TYPE datetime VALUE time::now();
DEFINE INDEX OVERWRITE meal_mark_once ON meal_mark FIELDS menu, person UNIQUE;
DEFINE INDEX OVERWRITE meal_mark_of ON meal_mark FIELDS menu, eats;

-- The hour a day's marks close, where the workspace is: 10 unless said.
DEFINE TABLE OVERWRITE workplace_settings SCHEMAFULL PERMISSIONS FOR select, create, update, delete WHERE (company ?? type::record('company', 'the')) IN $auth.companies;
DEFINE FIELD OVERWRITE company ON workplace_settings TYPE record<company>
    DEFAULT type::record('company', 'the')
    VALUE $before.company ?? $value ?? type::record('company', 'the');
DEFINE FIELD OVERWRITE cutoff_hour ON workplace_settings TYPE int DEFAULT 10
    ASSERT $value >= 0 AND $value <= 23;
DEFINE FIELD OVERWRITE version ON workplace_settings TYPE int DEFAULT 1;
DEFINE EVENT OVERWRITE workplace_settings_version_moves ON TABLE workplace_settings
    WHEN $event = "UPDATE" AND $after.version != $before.version + 1
    THEN { THROW '{"code":"workplace.stale","field":"version"}' };

-- ───────────────────────────── catering ─────────────────────────────
--
-- What was served a day, by a supplier where named, for how many heads and
-- at what cost each, in the workspace's base currency.
DEFINE TABLE OVERWRITE catering SCHEMAFULL PERMISSIONS FOR select, create, update, delete WHERE (company ?? type::record('company', 'the')) IN $auth.companies;
DEFINE FIELD OVERWRITE company ON catering TYPE record<company>
    DEFAULT type::record('company', 'the')
    VALUE $before.company ?? $value ?? type::record('company', 'the');
DEFINE FIELD OVERWRITE day ON catering TYPE string
    ASSERT string::matches($value, '^[0-9]{4}-[0-9]{2}-[0-9]{2}$');
DEFINE FIELD OVERWRITE what ON catering TYPE string
    VALUE string::trim($value)
    ASSERT string::len($value) > 0 AND string::len($value) <= 200;
-- A partner's id, read through what partners publishes.
DEFINE FIELD OVERWRITE supplier ON catering TYPE option<string>;
DEFINE FIELD OVERWRITE headcount ON catering TYPE int
    ASSERT $value >= 0 AND $value <= 100000;
DEFINE FIELD OVERWRITE unit_cost ON catering TYPE decimal DEFAULT 0dec ASSERT $value >= 0dec;
DEFINE FIELD OVERWRITE note ON catering TYPE option<string>
    ASSERT $value = NONE OR string::len($value) <= 1000;
DEFINE FIELD OVERWRITE created_by ON catering TYPE record<app_user> READONLY;
DEFINE FIELD OVERWRITE version ON catering TYPE int DEFAULT 1;
DEFINE INDEX OVERWRITE catering_of_day ON catering FIELDS company, day;
DEFINE EVENT OVERWRITE catering_version_moves ON TABLE catering
    WHEN $event = "UPDATE" AND $after.version != $before.version + 1
    THEN { THROW '{"code":"workplace.stale","field":"version"}' };

-- ───────────────────────────── cleaning ─────────────────────────────
DEFINE TABLE OVERWRITE cleaning_area SCHEMAFULL PERMISSIONS FOR select, create, update, delete WHERE (company ?? type::record('company', 'the')) IN $auth.companies;
DEFINE FIELD OVERWRITE company ON cleaning_area TYPE record<company>
    DEFAULT type::record('company', 'the')
    VALUE $before.company ?? $value ?? type::record('company', 'the');
DEFINE FIELD OVERWRITE name ON cleaning_area TYPE string
    VALUE string::trim($value)
    ASSERT string::len($value) > 0 AND string::len($value) <= 120;
DEFINE FIELD OVERWRITE archived ON cleaning_area TYPE bool DEFAULT false;
DEFINE FIELD OVERWRITE version ON cleaning_area TYPE int DEFAULT 1;

-- A task: an area, a title and how often; due from the last time it was
-- done, or from the day it was made.
DEFINE TABLE OVERWRITE cleaning_task SCHEMAFULL PERMISSIONS FOR select, create, update, delete WHERE (company ?? type::record('company', 'the')) IN $auth.companies;
DEFINE FIELD OVERWRITE company ON cleaning_task TYPE record<company>
    DEFAULT type::record('company', 'the')
    VALUE $before.company ?? $value ?? type::record('company', 'the');
DEFINE FIELD OVERWRITE area ON cleaning_task TYPE record<cleaning_area>;
DEFINE FIELD OVERWRITE title ON cleaning_task TYPE string
    VALUE string::trim($value)
    ASSERT string::len($value) > 0 AND string::len($value) <= 200;
DEFINE FIELD OVERWRITE every ON cleaning_task TYPE string
    ASSERT $value IN ['once', 'daily', 'weekly', 'monthly'];
-- An employee's card id, read through what employees publishes.
DEFINE FIELD OVERWRITE assignee ON cleaning_task TYPE option<string>;
DEFINE FIELD OVERWRITE created_on ON cleaning_task TYPE string READONLY
    ASSERT string::matches($value, '^[0-9]{4}-[0-9]{2}-[0-9]{2}$');
DEFINE FIELD OVERWRITE archived ON cleaning_task TYPE bool DEFAULT false;
DEFINE FIELD OVERWRITE version ON cleaning_task TYPE int DEFAULT 1;
DEFINE INDEX OVERWRITE cleaning_task_of ON cleaning_task FIELDS company, area;
DEFINE EVENT OVERWRITE cleaning_task_version_moves ON TABLE cleaning_task
    WHEN $event = "UPDATE" AND $after.version != $before.version + 1
    THEN { THROW '{"code":"workplace.stale","field":"version"}' };

-- Each time a task was done: a row of its own, one a task and a day (its id
-- both), never changed.
DEFINE TABLE OVERWRITE cleaning_done SCHEMAFULL PERMISSIONS FOR select FULL;
DEFINE FIELD OVERWRITE task ON cleaning_done TYPE record<cleaning_task> READONLY;
DEFINE FIELD OVERWRITE day ON cleaning_done TYPE string READONLY
    ASSERT string::matches($value, '^[0-9]{4}-[0-9]{2}-[0-9]{2}$');
DEFINE FIELD OVERWRITE done_by ON cleaning_done TYPE record<app_user> READONLY;
DEFINE FIELD OVERWRITE note ON cleaning_done TYPE option<string> READONLY
    ASSERT $value = NONE OR string::len($value) <= 1000;
DEFINE FIELD OVERWRITE at ON cleaning_done TYPE datetime VALUE time::now() READONLY;
DEFINE INDEX OVERWRITE cleaning_done_of ON cleaning_done FIELDS task, day UNIQUE;
DEFINE EVENT OVERWRITE cleaning_done_is_as_done ON TABLE cleaning_done
    WHEN $event IN ["UPDATE", "DELETE"]
    THEN { THROW '{"code":"workplace.as_done"}' };


-- recompute
-- Rows written before the company wall belong to the first company. Marks and
-- done rows follow their menu or task, whose parent read carries the wall.
UPDATE menu_day SET company = type::record('company', 'the'), version = version + 1
    WHERE company = NONE;
UPDATE workplace_settings SET company = type::record('company', 'the'), version = version + 1
    WHERE company = NONE;
UPDATE catering SET company = type::record('company', 'the'), version = version + 1
    WHERE company = NONE;
UPDATE cleaning_area SET company = type::record('company', 'the'), version = version + 1
    WHERE company = NONE;
UPDATE cleaning_task SET company = type::record('company', 'the'), version = version + 1
    WHERE company = NONE;
