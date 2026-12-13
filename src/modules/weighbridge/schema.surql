-- weighbridge, schema version 4 (spec 127; spec 199): weighing tickets numbered
-- KNT-2026-0001, a vehicle's plate, a partner and a product where named, in
-- or out, weights in grams or kilograms and whole grams stored; the net
-- read; deleted only by a manager, softly, with the reason, its number
-- never used again.
--
-- Applying this twice must change nothing. Every definition is OVERWRITE.

DEFINE TABLE OVERWRITE weighing SCHEMAFULL PERMISSIONS FOR select, create, update, delete WHERE (company ?? type::record('company', 'the')) IN $auth.companies;
DEFINE FIELD OVERWRITE company ON weighing TYPE record<company>
    DEFAULT type::record('company', 'the')
    VALUE $before.company ?? $value ?? type::record('company', 'the');
DEFINE FIELD OVERWRITE code ON weighing TYPE string READONLY;
DEFINE INDEX OVERWRITE weighing_code ON weighing FIELDS company, code UNIQUE;
DEFINE FIELD OVERWRITE plate ON weighing TYPE string
    VALUE string::uppercase(string::replace(string::trim($value), ' ', ''))
    ASSERT string::len($value) > 0 AND string::len($value) <= 20;
-- The partner and the product, by their ids, read through their doors.
-- The names are copied when the ticket is written (version 2). A later
-- rename of the partner or the product does not change what the ticket says
-- it was for that day. A ticket from before this field gets the name once,
-- on the next boot, and the event below then keeps it.
DEFINE FIELD OVERWRITE partner ON weighing TYPE option<string>;
DEFINE FIELD OVERWRITE partner_name ON weighing TYPE option<string>
    ASSERT $value = NONE OR string::len($value) > 0;
DEFINE FIELD OVERWRITE product ON weighing TYPE option<string>;
DEFINE FIELD OVERWRITE product_name ON weighing TYPE option<string>
    ASSERT $value = NONE OR string::len($value) > 0;
-- In unless said (1047). The ticket's display unit never changes; grams are stored.
DEFINE FIELD OVERWRITE direction ON weighing TYPE string DEFAULT 'in'
    ASSERT $value IN ['in', 'out'];
DEFINE FIELD OVERWRITE unit ON weighing TYPE string DEFAULT 'kg'
    ASSERT $value IN ['g', 'kg'];
-- A ticket from before grams kept kilograms, READONLY, until the boot converts
-- it and clears them (`tickets::convert_kilograms`).
DEFINE FIELD OVERWRITE first_kg ON weighing TYPE option<int>;
DEFINE FIELD OVERWRITE second_kg ON weighing TYPE option<int>;
DEFINE FIELD OVERWRITE first_g ON weighing TYPE int
    ASSERT $value > 0 AND $value <= 200000000;
-- The second weight, typed once.
DEFINE FIELD OVERWRITE second_g ON weighing TYPE option<int>
    ASSERT $value = NONE OR ($value > 0 AND $value <= 200000000);
DEFINE FIELD OVERWRITE note ON weighing TYPE option<string>
    ASSERT $value = NONE OR string::len($value) <= 500;
DEFINE FIELD OVERWRITE deleted_at ON weighing TYPE option<datetime>;
DEFINE FIELD OVERWRITE deleted_by ON weighing TYPE option<record<app_user>>;
DEFINE FIELD OVERWRITE reason ON weighing TYPE option<string>
    ASSERT $value = NONE OR string::len($value) <= 500;
DEFINE FIELD OVERWRITE created_by ON weighing TYPE record<app_user> READONLY;
DEFINE FIELD OVERWRITE created_at ON weighing TYPE datetime DEFAULT time::now() READONLY;
DEFINE FIELD OVERWRITE version ON weighing TYPE int DEFAULT 1;
DEFINE INDEX OVERWRITE weighing_plate ON weighing FIELDS plate;
-- The events permit the one-time gram migration, then keep the unit and first weight fixed.
DEFINE EVENT OVERWRITE weighing_unit_stays ON TABLE weighing
    WHEN $event = "UPDATE" AND $before.unit != NONE AND $after.unit != $before.unit
    THEN { THROW '{"code":"weighbridge.kept","field":"unit"}' };
DEFINE EVENT OVERWRITE weighing_first_once ON TABLE weighing
    WHEN $event = "UPDATE" AND $before.first_g != NONE AND $after.first_g != $before.first_g
    THEN { THROW '{"code":"weighbridge.kept","field":"first"}' };
DEFINE EVENT OVERWRITE weighing_second_once ON TABLE weighing
    WHEN $event = "UPDATE" AND $before.second_g != NONE AND $after.second_g != $before.second_g
    THEN { THROW '{"code":"weighbridge.second_once","field":"second"}' };
DEFINE EVENT OVERWRITE weighing_deleted_is_final ON TABLE weighing
    WHEN $event = "UPDATE" AND $before.deleted_at != NONE
         AND NOT ($before.first_g = NONE AND $after.first_g = $before.first_kg * 1000
                  AND ($before.second_kg = NONE OR $after.second_g = $before.second_kg * 1000)
                  AND $after.unit = 'kg')
    THEN { THROW '{"code":"weighbridge.deleted","field":"state"}' };
DEFINE EVENT OVERWRITE weighing_deleted_has_why ON TABLE weighing
    WHEN $event != "DELETE" AND $after.deleted_at != NONE
         AND ($after.deleted_by = NONE OR string::len($after.reason ?? '') = 0)
    THEN { THROW '{"code":"weighbridge.say_why","field":"reason"}' };
DEFINE EVENT OVERWRITE weighing_version_moves ON TABLE weighing
    WHEN $event = "UPDATE" AND $after.version != $before.version + 1
    THEN { THROW '{"code":"weighbridge.stale","field":"version"}' };
DEFINE EVENT OVERWRITE weighing_is_kept ON TABLE weighing
    WHEN $event = "DELETE"
    THEN { THROW '{"code":"weighbridge.kept"}' };
-- The copied names. Setting one that was empty is the boot's once-only copy.
-- Changing one that is already there is refused: the ticket is that day.
DEFINE EVENT OVERWRITE weighing_partner_name_stays ON TABLE weighing
    WHEN $event = "UPDATE" AND $before.partner_name != NONE AND $after.partner_name != $before.partner_name
    THEN { THROW '{"code":"weighbridge.name_stays","field":"partner"}' };
DEFINE EVENT OVERWRITE weighing_product_name_stays ON TABLE weighing
    WHEN $event = "UPDATE" AND $before.product_name != NONE AND $after.product_name != $before.product_name
    THEN { THROW '{"code":"weighbridge.name_stays","field":"product"}' };

-- spec 199: rows written before the company wall belong to the first company.
UPDATE weighing SET company = type::record('company', 'the'), version = version + 1
    WHERE company = NONE AND first_g != NONE;
