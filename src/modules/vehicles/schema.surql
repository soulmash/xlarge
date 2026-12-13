-- vehicles, schema version 5 (spec 114; spec 178 C17; spec 197): the fleet
-- register, who drives each vehicle and since when, its load capacity, its
-- chassis number, and its logbook of fuel, maintenance and inspections, the
-- odometer never going back. A row written before the chassis reads it as none.
--
-- Applying this twice must change nothing. Every definition is OVERWRITE.

DEFINE TABLE OVERWRITE vehicle SCHEMAFULL PERMISSIONS FOR select FULL;
DEFINE FIELD OVERWRITE plate ON vehicle TYPE string
    VALUE string::uppercase(string::trim($value))
    ASSERT string::len($value) > 0 AND string::len($value) <= 20;
-- One of a plate however it is written: 34 ABC 123 and 34abc123 are one.
DEFINE FIELD OVERWRITE plate_key ON vehicle VALUE fn::fold_key(string::replace(plate, ' ', ''));
DEFINE INDEX OVERWRITE vehicle_plate ON vehicle FIELDS plate_key UNIQUE;
DEFINE FIELD OVERWRITE make ON vehicle TYPE string
    VALUE string::trim($value)
    ASSERT string::len($value) > 0 AND string::len($value) <= 60;
DEFINE FIELD OVERWRITE model ON vehicle TYPE string
    VALUE string::trim($value)
    ASSERT string::len($value) > 0 AND string::len($value) <= 60;
DEFINE FIELD OVERWRITE year ON vehicle TYPE int ASSERT $value >= 1900 AND $value <= 2100;
DEFINE FIELD OVERWRITE state ON vehicle TYPE string DEFAULT 'active'
    ASSERT $value IN ['active', 'in_service', 'retired'];
-- Who drives it now: a staff card, by id; its history is `vehicle_driver`.
DEFINE FIELD OVERWRITE driver ON vehicle TYPE option<string>;
-- The fixed asset it is, by id, where the workspace keeps assets.
DEFINE FIELD OVERWRITE asset ON vehicle TYPE option<string>;
-- Whose bell its inspection rings.
DEFINE FIELD OVERWRITE manager ON vehicle TYPE option<record<app_user>>;
-- The last reading, which the next may not be below: this row is the guard,
-- written by every entry of the logbook in the same transaction.
DEFINE FIELD OVERWRITE odometer ON vehicle TYPE int DEFAULT 0 ASSERT $value >= 0;
-- How much it can carry: kilograms and cubic metres. None until somebody
-- says. A nought or less is refused; the dispatch plan reads these.
DEFINE FIELD OVERWRITE capacity_kg ON vehicle TYPE option<decimal>
    ASSERT $value = NONE OR $value > 0dec;
DEFINE FIELD OVERWRITE capacity_m3 ON vehicle TYPE option<decimal>
    ASSERT $value = NONE OR $value > 0dec;
-- When its next inspection is due, as its latest inspection said.
DEFINE FIELD OVERWRITE next_inspection ON vehicle TYPE option<string>
    ASSERT $value = NONE OR string::matches($value, '^[0-9]{4}-[0-9]{2}-[0-9]{2}$');
DEFINE FIELD OVERWRITE note ON vehicle TYPE option<string>
    ASSERT $value = NONE OR string::len($value) <= 2000;
-- The chassis number a person types, as free text. None until set.
DEFINE FIELD OVERWRITE chassis ON vehicle TYPE option<string>
    ASSERT $value = NONE OR (
        string::len(string::trim($value)) > 0 AND string::len($value) <= 40
    );
-- The rest of the card (spec 197). None until set, so a
-- vehicle written before these fields keeps the card it had. A hitch is off
-- until somebody says it has one.
DEFINE FIELD OVERWRITE fuel ON vehicle TYPE option<string>
    ASSERT $value = NONE OR $value IN [
        'diesel', 'gasoline', 'full_hybrid', 'plug_in_hybrid_diesel',
        'plug_in_hybrid_gasoline', 'cng', 'lpg', 'hydrogen', 'electric'
    ];
DEFINE FIELD OVERWRITE transmission ON vehicle TYPE option<string>
    ASSERT $value = NONE OR $value IN ['manual', 'automatic'];
DEFINE FIELD OVERWRITE seats ON vehicle TYPE option<int>
    ASSERT $value = NONE OR ($value >= 1 AND $value <= 99);
DEFINE FIELD OVERWRITE doors ON vehicle TYPE option<int>
    ASSERT $value = NONE OR ($value >= 1 AND $value <= 99);
DEFINE FIELD OVERWRITE colour ON vehicle TYPE option<string>
    ASSERT $value = NONE OR (
        string::len(string::trim($value)) > 0 AND string::len($value) <= 40
    );
DEFINE FIELD OVERWRITE location ON vehicle TYPE option<string>
    ASSERT $value = NONE OR (
        string::len(string::trim($value)) > 0 AND string::len($value) <= 80
    );
DEFINE FIELD OVERWRITE trailer_hitch ON vehicle TYPE bool DEFAULT false;
DEFINE FIELD OVERWRITE registered_on ON vehicle TYPE option<string>
    ASSERT $value = NONE OR string::matches($value, '^[0-9]{4}-[0-9]{2}-[0-9]{2}$');
-- The next driver, a staff card by id, the same way `driver` is stored.
DEFINE FIELD OVERWRITE next_driver ON vehicle TYPE option<string>;
DEFINE FIELD OVERWRITE created_by ON vehicle TYPE record<app_user> READONLY;
DEFINE FIELD OVERWRITE created_at ON vehicle TYPE datetime DEFAULT time::now() READONLY;
DEFINE FIELD OVERWRITE version ON vehicle TYPE int DEFAULT 1;
DEFINE INDEX OVERWRITE vehicle_state ON vehicle FIELDS state, next_inspection;

DEFINE EVENT OVERWRITE vehicle_odometer_never_goes_back ON TABLE vehicle
    WHEN $event = "UPDATE" AND $after.odometer < $before.odometer
    THEN { THROW '{"code":"vehicles.odometer_back","field":"odometer","params":{"last":"'
        + <string> $before.odometer + '"}}' };
DEFINE EVENT OVERWRITE vehicle_a_move_is_one_of_its_ways ON TABLE vehicle
    WHEN $event = "UPDATE" AND $before.state != $after.state
         AND [$before.state, $after.state] NOTINSIDE [
             ['active', 'in_service'], ['in_service', 'active'],
             ['active', 'retired'], ['in_service', 'retired']]
    THEN { THROW '{"code":"vehicles.not_now","field":"state"}' };
DEFINE EVENT OVERWRITE vehicle_retired_is_final ON TABLE vehicle
    WHEN $event = "UPDATE" AND $before.state = 'retired'
    THEN { THROW '{"code":"vehicles.final","field":"state"}' };
DEFINE EVENT OVERWRITE vehicle_version_moves ON TABLE vehicle
    WHEN $event = "UPDATE" AND $after.version != $before.version + 1
    THEN { THROW '{"code":"vehicles.stale","field":"version"}' };
DEFINE EVENT OVERWRITE vehicle_is_never_deleted ON TABLE vehicle
    WHEN $event = "DELETE"
    THEN { THROW '{"code":"vehicles.kept"}' };

-- ─────────────────────────────── drivers ───────────────────────────────
DEFINE TABLE OVERWRITE vehicle_driver SCHEMAFULL PERMISSIONS FOR select FULL;
DEFINE FIELD OVERWRITE vehicle ON vehicle_driver TYPE record<vehicle> READONLY;
DEFINE FIELD OVERWRITE employee ON vehicle_driver TYPE string READONLY;
DEFINE FIELD OVERWRITE from_day ON vehicle_driver TYPE string READONLY
    ASSERT string::matches($value, '^[0-9]{4}-[0-9]{2}-[0-9]{2}$');
DEFINE FIELD OVERWRITE until_day ON vehicle_driver TYPE option<string>
    ASSERT $value = NONE OR string::matches($value, '^[0-9]{4}-[0-9]{2}-[0-9]{2}$');
DEFINE FIELD OVERWRITE by ON vehicle_driver TYPE record<app_user> READONLY;
DEFINE FIELD OVERWRITE at ON vehicle_driver TYPE datetime DEFAULT time::now() READONLY;
DEFINE INDEX OVERWRITE vehicle_driver_vehicle ON vehicle_driver FIELDS vehicle, from_day;
DEFINE EVENT OVERWRITE vehicle_driver_ends_after_it_starts ON TABLE vehicle_driver
    WHEN $event != "DELETE" AND $after.until_day != NONE AND $after.until_day < $after.from_day
    THEN { THROW '{"code":"vehicles.ends_before_start","field":"day"}' };
DEFINE EVENT OVERWRITE vehicle_driver_ends_once ON TABLE vehicle_driver
    WHEN $event = "UPDATE" AND $before.until_day != NONE
    THEN { THROW '{"code":"vehicles.ended","field":"day"}' };
DEFINE EVENT OVERWRITE vehicle_driver_is_kept ON TABLE vehicle_driver
    WHEN $event = "DELETE"
    THEN { THROW '{"code":"vehicles.kept"}' };

-- ─────────────────────────────── logbook ───────────────────────────────
--
-- Fuel, maintenance and inspections, as they were written: never changed or
-- deleted, each with the odometer then.
DEFINE TABLE OVERWRITE vehicle_log SCHEMAFULL PERMISSIONS FOR select FULL;
DEFINE FIELD OVERWRITE vehicle ON vehicle_log TYPE record<vehicle> READONLY;
DEFINE FIELD OVERWRITE day ON vehicle_log TYPE string READONLY
    ASSERT string::matches($value, '^[0-9]{4}-[0-9]{2}-[0-9]{2}$');
DEFINE FIELD OVERWRITE kind ON vehicle_log TYPE string READONLY
    ASSERT $value IN ['fuel', 'maintenance', 'inspection'];
DEFINE FIELD OVERWRITE odometer ON vehicle_log TYPE int READONLY ASSERT $value >= 0;
-- Fuel: how many litres; and what anything cost, VAT included.
DEFINE FIELD OVERWRITE litres ON vehicle_log TYPE option<decimal> READONLY
    ASSERT $value = NONE OR $value > 0dec;
DEFINE FIELD OVERWRITE amount ON vehicle_log TYPE option<decimal> READONLY
    ASSERT $value = NONE OR $value >= 0dec;
DEFINE FIELD OVERWRITE note ON vehicle_log TYPE option<string> READONLY
    ASSERT $value = NONE OR string::len($value) <= 500;
-- An inspection: when the next one is due.
DEFINE FIELD OVERWRITE next_due ON vehicle_log TYPE option<string> READONLY
    ASSERT $value = NONE OR string::matches($value, '^[0-9]{4}-[0-9]{2}-[0-9]{2}$');
DEFINE FIELD OVERWRITE by ON vehicle_log TYPE record<app_user> READONLY;
DEFINE FIELD OVERWRITE created_at ON vehicle_log TYPE datetime DEFAULT time::now() READONLY;
DEFINE INDEX OVERWRITE vehicle_log_vehicle ON vehicle_log FIELDS vehicle, day;
DEFINE EVENT OVERWRITE vehicle_log_fuel_has_litres ON TABLE vehicle_log
    WHEN $event = "CREATE" AND $after.kind = 'fuel' AND $after.litres = NONE
    THEN { THROW '{"code":"vehicles.litres_needed","field":"litres"}' };
DEFINE EVENT OVERWRITE vehicle_log_is_kept ON TABLE vehicle_log
    WHEN $event = "UPDATE" OR $event = "DELETE"
    THEN { THROW '{"code":"vehicles.log_kept"}' };

-- ───────────────────────── the brand and model catalogue ─────────────
DEFINE TABLE OVERWRITE vehicle_model SCHEMAFULL PERMISSIONS FOR select FULL;
DEFINE FIELD OVERWRITE brand ON vehicle_model TYPE string
    VALUE string::trim($value)
    ASSERT string::len($value) > 0 AND string::len($value) <= 60;
DEFINE FIELD OVERWRITE model ON vehicle_model TYPE string
    VALUE string::trim($value)
    ASSERT string::len($value) > 0 AND string::len($value) <= 60;
DEFINE FIELD OVERWRITE category ON vehicle_model TYPE option<string>
    ASSERT $value = NONE OR string::len($value) <= 60;
DEFINE FIELD OVERWRITE archived ON vehicle_model TYPE bool DEFAULT false;
DEFINE FIELD OVERWRITE created_at ON vehicle_model TYPE datetime DEFAULT time::now() READONLY;
DEFINE FIELD OVERWRITE version ON vehicle_model TYPE int DEFAULT 1;
DEFINE FIELD OVERWRITE brand_key ON vehicle_model VALUE fn::fold_key(brand);
DEFINE FIELD OVERWRITE model_key ON vehicle_model VALUE fn::fold_key(model);
DEFINE INDEX OVERWRITE vehicle_model_one ON vehicle_model FIELDS brand_key, model_key UNIQUE;
DEFINE EVENT OVERWRITE vehicle_model_version_moves ON TABLE vehicle_model
    WHEN $event = "UPDATE" AND $after.version != $before.version + 1
    THEN { THROW '{"code":"vehicles.stale","field":"version"}' };
DEFINE EVENT OVERWRITE vehicle_models_are_never_deleted ON TABLE vehicle_model
    WHEN $event = "DELETE"
    THEN { THROW '{"code":"vehicles.kept"}' };

-- ─────────────────────────── service types ───────────────────────────
DEFINE TABLE OVERWRITE vehicle_service_type SCHEMAFULL PERMISSIONS FOR select FULL;
DEFINE FIELD OVERWRITE code ON vehicle_service_type TYPE string READONLY
    VALUE string::uppercase(string::trim($value))
    ASSERT string::len($value) > 0 AND string::len($value) <= 24;
DEFINE FIELD OVERWRITE name ON vehicle_service_type TYPE string
    VALUE string::trim($value)
    ASSERT string::len($value) > 0 AND string::len($value) <= 120;
-- The distance after which this service is due again, where it has one.
DEFINE FIELD OVERWRITE interval_km ON vehicle_service_type TYPE option<int>
    ASSERT $value = NONE OR ($value >= 100 AND $value <= 1000000);
DEFINE FIELD OVERWRITE archived ON vehicle_service_type TYPE bool DEFAULT false;
DEFINE FIELD OVERWRITE created_at ON vehicle_service_type TYPE datetime DEFAULT time::now() READONLY;
DEFINE FIELD OVERWRITE version ON vehicle_service_type TYPE int DEFAULT 1;
DEFINE INDEX OVERWRITE vehicle_service_type_code ON vehicle_service_type FIELDS code UNIQUE;
DEFINE EVENT OVERWRITE vehicle_service_type_version_moves ON TABLE vehicle_service_type
    WHEN $event = "UPDATE" AND $after.version != $before.version + 1
    THEN { THROW '{"code":"vehicles.stale","field":"version"}' };
DEFINE EVENT OVERWRITE vehicle_service_types_are_never_deleted ON TABLE vehicle_service_type
    WHEN $event = "DELETE"
    THEN { THROW '{"code":"vehicles.kept"}' };

-- A logbook entry may name the kind of service it was.
DEFINE FIELD OVERWRITE service_type ON vehicle_log TYPE option<record<vehicle_service_type>>
    ASSERT $value = NONE OR record::exists($value);

-- ───────────────────────────── contracts ─────────────────────────────
--
-- Lease, traffic insurance, kasko, MTV and HGS, each with its end day. The
-- contract's end is what the bell watches; a contract is ended early rather
-- than deleted so last year's cost still counts.
DEFINE TABLE OVERWRITE vehicle_contract SCHEMAFULL PERMISSIONS FOR select FULL;
DEFINE FIELD OVERWRITE vehicle ON vehicle_contract TYPE record<vehicle> READONLY
    ASSERT record::exists($value);
DEFINE FIELD OVERWRITE kind ON vehicle_contract TYPE string READONLY
    ASSERT $value IN ['lease', 'traffic_insurance', 'kasko', 'mtv', 'hgs'];
DEFINE FIELD OVERWRITE provider ON vehicle_contract TYPE string
    VALUE string::trim($value)
    ASSERT string::len($value) > 0 AND string::len($value) <= 200;
DEFINE FIELD OVERWRITE reference ON vehicle_contract TYPE option<string>
    ASSERT $value = NONE OR string::len($value) <= 120;
DEFINE FIELD OVERWRITE start_day ON vehicle_contract TYPE string READONLY
    ASSERT string::matches($value, '^[0-9]{4}-[0-9]{2}-[0-9]{2}$');
DEFINE FIELD OVERWRITE end_day ON vehicle_contract TYPE string
    ASSERT string::matches($value, '^[0-9]{4}-[0-9]{2}-[0-9]{2}$');
-- What it costs, VAT included; whole kurus as every money line.
DEFINE FIELD OVERWRITE amount ON vehicle_contract TYPE decimal DEFAULT 0dec
    ASSERT $value >= 0dec;
DEFINE FIELD OVERWRITE note ON vehicle_contract TYPE option<string>
    ASSERT $value = NONE OR string::len($value) <= 1000;
DEFINE FIELD OVERWRITE ended ON vehicle_contract TYPE bool DEFAULT false;
DEFINE FIELD OVERWRITE created_by ON vehicle_contract TYPE record<app_user> READONLY;
DEFINE FIELD OVERWRITE created_at ON vehicle_contract TYPE datetime DEFAULT time::now() READONLY;
DEFINE FIELD OVERWRITE version ON vehicle_contract TYPE int DEFAULT 1;
DEFINE INDEX OVERWRITE vehicle_contract_vehicle ON vehicle_contract FIELDS vehicle, end_day;
DEFINE INDEX OVERWRITE vehicle_contract_end ON vehicle_contract FIELDS ended, end_day;
DEFINE EVENT OVERWRITE vehicle_contract_ends_after_it_starts ON TABLE vehicle_contract
    WHEN $event != "DELETE" AND $after.end_day < $after.start_day
    THEN { THROW '{"code":"vehicles.ends_before_start","field":"end_day"}' };
DEFINE EVENT OVERWRITE vehicle_contract_version_moves ON TABLE vehicle_contract
    WHEN $event = "UPDATE" AND $after.version != $before.version + 1
    THEN { THROW '{"code":"vehicles.stale","field":"version"}' };
DEFINE EVENT OVERWRITE vehicle_contracts_are_never_deleted ON TABLE vehicle_contract
    WHEN $event = "DELETE"
    THEN { THROW '{"code":"vehicles.kept"}' };
