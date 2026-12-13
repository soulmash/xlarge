-- lunch, schema version 3 (specs 178 and 200): the suppliers a workspace orders
-- from, a menu a day with a price for each dish, one order a person a day
-- before the cut-off, a balance in whole minor currency units kept as a ledger, and the
-- order sent to its supplier.
--
-- Applying this twice must change nothing. Every definition is OVERWRITE.

-- ─────────────────────────── suppliers ───────────────────────────
DEFINE TABLE OVERWRITE lunch_supplier SCHEMAFULL PERMISSIONS FOR select FULL;
DEFINE FIELD OVERWRITE name ON lunch_supplier TYPE string
    VALUE string::trim($value)
    ASSERT string::len($value) > 0 AND string::len($value) <= 200;
DEFINE FIELD OVERWRITE email ON lunch_supplier TYPE option<string>
    ASSERT $value = NONE OR string::is_email($value);
DEFINE FIELD OVERWRITE phone ON lunch_supplier TYPE option<string>
    ASSERT $value = NONE OR string::len(string::trim($value)) <= 40;
DEFINE FIELD OVERWRITE archived ON lunch_supplier TYPE bool DEFAULT false;
DEFINE FIELD OVERWRITE created_at ON lunch_supplier TYPE datetime DEFAULT time::now() READONLY;
DEFINE FIELD OVERWRITE version ON lunch_supplier TYPE int DEFAULT 1;
DEFINE INDEX OVERWRITE lunch_supplier_name ON lunch_supplier FIELDS name;
DEFINE EVENT OVERWRITE lunch_supplier_version_moves ON TABLE lunch_supplier
    WHEN $event = "UPDATE" AND $after.version != $before.version + 1
    THEN { THROW '{"code":"lunch.stale","field":"version"}' };
DEFINE EVENT OVERWRITE lunch_supplier_is_kept ON TABLE lunch_supplier
    WHEN $event = "DELETE"
    THEN { THROW '{"code":"lunch.kept"}' };

-- ─────────────────────────── the menu ───────────────────────────
-- One menu a day, its id both, so a second one for the same day is refused.
DEFINE TABLE OVERWRITE lunch_menu SCHEMAFULL PERMISSIONS FOR select FULL;
DEFINE FIELD OVERWRITE day ON lunch_menu TYPE string READONLY
    ASSERT string::matches($value, '^[0-9]{4}-[0-9]{2}-[0-9]{2}$');
DEFINE FIELD OVERWRITE supplier ON lunch_menu TYPE record<lunch_supplier> READONLY
    ASSERT record::exists($value) AND $value.archived = false;
DEFINE FIELD OVERWRITE note ON lunch_menu TYPE option<string>
    ASSERT $value = NONE OR string::len($value) <= 500;
DEFINE FIELD OVERWRITE created_at ON lunch_menu TYPE datetime DEFAULT time::now() READONLY;
DEFINE FIELD OVERWRITE version ON lunch_menu TYPE int DEFAULT 1;
DEFINE INDEX OVERWRITE lunch_menu_day ON lunch_menu FIELDS day UNIQUE;
DEFINE EVENT OVERWRITE lunch_menu_version_moves ON TABLE lunch_menu
    WHEN $event = "UPDATE" AND $after.version != $before.version + 1
    THEN { THROW '{"code":"lunch.stale","field":"version"}' };
DEFINE EVENT OVERWRITE lunch_menu_is_kept ON TABLE lunch_menu
    WHEN $event = "DELETE"
    THEN { THROW '{"code":"lunch.menu_kept"}' };

-- A dish on a day's menu, with its price in whole minor currency units. A menu with the same
-- dish twice is refused, folded, so `Lentil` and `lentil` are one.
DEFINE TABLE OVERWRITE lunch_item SCHEMAFULL PERMISSIONS FOR select FULL;
DEFINE FIELD OVERWRITE menu ON lunch_item TYPE record<lunch_menu> READONLY
    ASSERT record::exists($value);
DEFINE FIELD OVERWRITE name ON lunch_item TYPE string
    VALUE string::trim($value)
    ASSERT string::len($value) > 0 AND string::len($value) <= 120;
DEFINE FIELD OVERWRITE name_key ON lunch_item VALUE fn::fold_key(name);
DEFINE FIELD OVERWRITE price ON lunch_item TYPE int
    ASSERT $value >= 0 AND $value <= 100000000;
DEFINE FIELD OVERWRITE currency ON lunch_item TYPE string DEFAULT 'TRY'
    ASSERT $value = 'TRY';
DEFINE FIELD OVERWRITE vegetarian ON lunch_item TYPE bool DEFAULT false;
DEFINE FIELD OVERWRITE version ON lunch_item TYPE int DEFAULT 1;
DEFINE INDEX OVERWRITE lunch_item_name ON lunch_item FIELDS menu, name_key UNIQUE;
DEFINE EVENT OVERWRITE lunch_item_version_moves ON TABLE lunch_item
    WHEN $event = "UPDATE" AND $after.version != $before.version + 1
    THEN { THROW '{"code":"lunch.stale","field":"version"}' };
-- A dish that nobody ordered may be taken off the menu. One that was ordered
-- is refused in the action (`lunch.item_ordered`): the line keeps the name
-- and the price it was sold at.

-- ─────────────────────────── orders ───────────────────────────
-- One order a person a day; written only before the cut-off (`lunch_setting`).
-- Its state says whether it is placed, cancelled or sent to the supplier.
DEFINE TABLE OVERWRITE lunch_order SCHEMAFULL PERMISSIONS FOR select FULL;
DEFINE FIELD OVERWRITE day ON lunch_order TYPE string READONLY
    ASSERT string::matches($value, '^[0-9]{4}-[0-9]{2}-[0-9]{2}$');
DEFINE FIELD OVERWRITE person ON lunch_order TYPE record<app_user> READONLY
    ASSERT record::exists($value);
DEFINE FIELD OVERWRITE state ON lunch_order TYPE string DEFAULT 'placed'
    ASSERT $value IN ['placed', 'cancelled', 'sent'];
DEFINE FIELD OVERWRITE currency ON lunch_order TYPE string DEFAULT 'TRY'
    ASSERT $value = 'TRY';
DEFINE FIELD OVERWRITE placed_at ON lunch_order TYPE datetime DEFAULT time::now() READONLY;
DEFINE FIELD OVERWRITE sent_at ON lunch_order TYPE option<datetime>;
DEFINE FIELD OVERWRITE version ON lunch_order TYPE int DEFAULT 1;
DEFINE INDEX OVERWRITE lunch_order_once ON lunch_order FIELDS day, person UNIQUE;
DEFINE INDEX OVERWRITE lunch_order_day ON lunch_order FIELDS day, state;
DEFINE EVENT OVERWRITE lunch_order_version_moves ON TABLE lunch_order
    WHEN $event = "UPDATE" AND $after.version != $before.version + 1
    THEN { THROW '{"code":"lunch.stale","field":"version"}' };
DEFINE EVENT OVERWRITE lunch_order_is_kept ON TABLE lunch_order
    WHEN $event = "DELETE"
    THEN { THROW '{"code":"lunch.order_kept"}' };

-- A line takes its dish's name and price as they were when it was ordered:
-- tomorrow's price rise does not rewrite yesterday's lunch.
DEFINE TABLE OVERWRITE lunch_line SCHEMAFULL PERMISSIONS FOR select FULL;
DEFINE FIELD OVERWRITE lunch_order ON lunch_line TYPE record<lunch_order> READONLY
    ASSERT record::exists($value);
DEFINE FIELD OVERWRITE item ON lunch_line TYPE record<lunch_item> READONLY
    ASSERT record::exists($value);
DEFINE FIELD OVERWRITE name ON lunch_line TYPE string READONLY
    ASSERT string::len($value) > 0 AND string::len($value) <= 120;
DEFINE FIELD OVERWRITE price ON lunch_line TYPE int READONLY
    ASSERT $value >= 0 AND $value <= 100000000;
DEFINE FIELD OVERWRITE currency ON lunch_line TYPE string DEFAULT 'TRY'
    ASSERT $value = 'TRY';
DEFINE FIELD OVERWRITE quantity ON lunch_line TYPE int READONLY
    ASSERT $value >= 1 AND $value <= 20;
DEFINE INDEX OVERWRITE lunch_line_order ON lunch_line FIELDS lunch_order;
DEFINE EVENT OVERWRITE lunch_line_is_as_written ON TABLE lunch_line
    WHEN $event = "UPDATE" AND $before.currency != NONE
    THEN { THROW '{"code":"lunch.line_as_written"}' };

-- ─────────────────────────── the balance ───────────────────────────
-- Whole minor currency units in and out: a top-up is positive, an order's charge negative,
-- and a cancellation gives it back. The balance is their sum, never stored.
DEFINE TABLE OVERWRITE lunch_credit SCHEMAFULL PERMISSIONS FOR select FULL;
DEFINE FIELD OVERWRITE person ON lunch_credit TYPE record<app_user> READONLY
    ASSERT record::exists($value);
DEFINE FIELD OVERWRITE amount ON lunch_credit TYPE int READONLY
    ASSERT $value != 0 AND $value >= -100000000 AND $value <= 100000000;
DEFINE FIELD OVERWRITE currency ON lunch_credit TYPE string DEFAULT 'TRY'
    ASSERT $value = 'TRY';
DEFINE FIELD OVERWRITE reason ON lunch_credit TYPE string READONLY
    ASSERT $value IN ['top_up', 'order', 'cancel'];
DEFINE FIELD OVERWRITE lunch_order ON lunch_credit TYPE option<record<lunch_order>> READONLY
    ASSERT $value = NONE OR record::exists($value);
DEFINE FIELD OVERWRITE note ON lunch_credit TYPE option<string> READONLY
    ASSERT $value = NONE OR string::len($value) <= 500;
DEFINE FIELD OVERWRITE created_by ON lunch_credit TYPE record<app_user> READONLY;
DEFINE FIELD OVERWRITE at ON lunch_credit TYPE datetime DEFAULT time::now() READONLY;
DEFINE INDEX OVERWRITE lunch_credit_person ON lunch_credit FIELDS person;
DEFINE EVENT OVERWRITE lunch_credit_is_as_written ON TABLE lunch_credit
    WHEN $event = "DELETE" OR ($event = "UPDATE" AND $before.currency != NONE)
    THEN { THROW '{"code":"lunch.credit_as_written"}' };

-- One row a person. A top-up, an order and a cancellation touch it before
-- they read or write the ledger, so two orders on different days meet here
-- and the second sees the debit the first has committed. The balance stays
-- the sum of the credits; this row is only where they meet.
DEFINE TABLE OVERWRITE lunch_purse SCHEMAFULL PERMISSIONS FOR select FULL;
DEFINE FIELD OVERWRITE touched ON lunch_purse TYPE int DEFAULT 0;

-- ─────────────────────────── the cut-off ───────────────────────────
-- One row, `lunch_setting:the`: the local time an order closes.
DEFINE TABLE OVERWRITE lunch_setting SCHEMAFULL PERMISSIONS FOR select FULL;
DEFINE FIELD OVERWRITE cutoff ON lunch_setting TYPE string
    ASSERT string::matches($value, '^([01][0-9]|2[0-3]):[0-5][0-9]$');
DEFINE FIELD OVERWRITE version ON lunch_setting TYPE int DEFAULT 1;
DEFINE EVENT OVERWRITE lunch_setting_version_moves ON TABLE lunch_setting
    WHEN $event = "UPDATE" AND $after.version != $before.version + 1
    THEN { THROW '{"code":"lunch.stale","field":"version"}' };

-- recompute
-- Rows from schema 2 already held whole minor currency units. Label that money TRY once;
-- the kept-row events admit only this first currency backfill.
UPDATE lunch_item SET currency = 'TRY', version = version + 1 WHERE currency = NONE;
UPDATE lunch_order SET currency = 'TRY', version = version + 1 WHERE currency = NONE;
UPDATE lunch_line SET currency = 'TRY' WHERE currency = NONE;
UPDATE lunch_credit SET currency = 'TRY' WHERE currency = NONE;
