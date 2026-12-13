-- loyalty, schema version 4 (spec 178, A54; spec 199; spec 200): programs, their rules and
-- rewards, the cards and codes a customer carries, and every change to them.
--
-- A program says what kind of loyalty it offers: points for what a customer
-- spends, a buy-X-get-Y rule, a discount code, a gift card or an e-wallet.
-- A card or a code is what a customer presents, and a redemption says which
-- document it was used on. A single-use code is spent once: the database's
-- unique key and its event make the second use impossible, whatever two
-- callers do at once (spec 178, A54).

DEFINE TABLE OVERWRITE loyalty_program SCHEMAFULL PERMISSIONS FOR select, create, update, delete WHERE (company ?? type::record('company', 'the')) IN $auth.companies;
DEFINE FIELD OVERWRITE company ON loyalty_program TYPE record<company>
    DEFAULT type::record('company', 'the')
    VALUE $before.company ?? $value ?? type::record('company', 'the');
DEFINE FIELD OVERWRITE code ON loyalty_program TYPE string
    VALUE string::uppercase(string::trim($value))
    ASSERT string::len($value) > 0 AND string::len($value) <= 40;
DEFINE FIELD OVERWRITE name ON loyalty_program TYPE string
    ASSERT string::len(string::trim($value)) > 0 AND string::len($value) <= 120;
-- points: a card earns points for every kurus spent. buy_x_get_y: a free
-- quantity for a bought quantity. discount: a per cent off. gift_card and
-- ewallet: a balance in whole minor units that a top-up raises and a
-- redemption lowers.
DEFINE FIELD OVERWRITE kind ON loyalty_program TYPE string
    ASSERT $value IN ['points', 'buy_x_get_y', 'discount', 'gift_card', 'ewallet'];
DEFINE FIELD OVERWRITE active ON loyalty_program TYPE bool DEFAULT true;
-- Points earned for each kurus spent, at the currency's places. A program of
-- another kind keeps nought.
DEFINE FIELD OVERWRITE points_per_kurus ON loyalty_program TYPE decimal DEFAULT 0dec
    ASSERT $value >= 0dec;
-- A discount program's per cent, and a buy-X-get-Y program's quantity and
-- product. Nought and none where the kind does not use them.
DEFINE FIELD OVERWRITE percent ON loyalty_program TYPE decimal DEFAULT 0dec
    ASSERT $value >= 0dec AND $value <= 100dec;
DEFINE FIELD OVERWRITE buy_qty ON loyalty_program TYPE int DEFAULT 0
    ASSERT $value >= 0;
DEFINE FIELD OVERWRITE get_qty ON loyalty_program TYPE int DEFAULT 0
    ASSERT $value >= 0;
DEFINE FIELD OVERWRITE product ON loyalty_program TYPE option<record<product>>
    ASSERT $value = NONE OR record::exists($value);
DEFINE FIELD OVERWRITE created_at ON loyalty_program TYPE datetime DEFAULT time::now() READONLY;
DEFINE FIELD OVERWRITE version ON loyalty_program TYPE int DEFAULT 1;
DEFINE INDEX OVERWRITE loyalty_program_code ON loyalty_program FIELDS company, code UNIQUE;
DEFINE EVENT OVERWRITE loyalty_program_version_moves ON TABLE loyalty_program
    WHEN $event = "UPDATE" AND $after.version != $before.version + 1
    THEN { THROW '{"code":"loyalty.stale","field":"version"}' };

-- A rule narrows a program: a minimum spend before it applies, or the points
-- a redemption costs. A reward is what points buy.
DEFINE TABLE OVERWRITE loyalty_rule SCHEMAFULL PERMISSIONS FOR select, create, update, delete WHERE (company ?? type::record('company', 'the')) IN $auth.companies;
DEFINE FIELD OVERWRITE company ON loyalty_rule TYPE record<company>
    DEFAULT type::record('company', 'the')
    VALUE $before.company ?? $value ?? type::record('company', 'the');
DEFINE FIELD OVERWRITE program ON loyalty_rule TYPE record<loyalty_program> READONLY
    ASSERT record::exists($value);
DEFINE FIELD OVERWRITE name ON loyalty_rule TYPE string
    ASSERT string::len(string::trim($value)) > 0 AND string::len($value) <= 120;
DEFINE FIELD OVERWRITE kind ON loyalty_rule TYPE string
    ASSERT $value IN ['earn', 'redeem', 'min_spend'];
DEFINE FIELD OVERWRITE min_spend_kurus ON loyalty_rule TYPE int DEFAULT 0
    ASSERT $value >= 0;
DEFINE FIELD OVERWRITE points ON loyalty_rule TYPE int DEFAULT 0
    ASSERT $value >= 0;
DEFINE FIELD OVERWRITE percent ON loyalty_rule TYPE option<decimal>
    ASSERT $value = NONE OR ($value >= 0dec AND $value <= 100dec);
DEFINE FIELD OVERWRITE active ON loyalty_rule TYPE bool DEFAULT true;
DEFINE FIELD OVERWRITE version ON loyalty_rule TYPE int DEFAULT 1;
DEFINE EVENT OVERWRITE loyalty_rule_version_moves ON TABLE loyalty_rule
    WHEN $event = "UPDATE" AND $after.version != $before.version + 1
    THEN { THROW '{"code":"loyalty.stale","field":"version"}' };

DEFINE TABLE OVERWRITE loyalty_reward SCHEMAFULL PERMISSIONS FOR select, create, update, delete WHERE (company ?? type::record('company', 'the')) IN $auth.companies;
DEFINE FIELD OVERWRITE company ON loyalty_reward TYPE record<company>
    DEFAULT type::record('company', 'the')
    VALUE $before.company ?? $value ?? type::record('company', 'the');
DEFINE FIELD OVERWRITE program ON loyalty_reward TYPE record<loyalty_program> READONLY
    ASSERT record::exists($value);
DEFINE FIELD OVERWRITE name ON loyalty_reward TYPE string
    ASSERT string::len(string::trim($value)) > 0 AND string::len($value) <= 120;
-- discount: a per cent off; free_item: a quantity of a product; gift: a
-- balance in whole minor units.
DEFINE FIELD OVERWRITE kind ON loyalty_reward TYPE string
    ASSERT $value IN ['discount', 'free_item', 'gift'];
DEFINE FIELD OVERWRITE points_cost ON loyalty_reward TYPE int
    ASSERT $value >= 0;
DEFINE FIELD OVERWRITE percent ON loyalty_reward TYPE option<decimal>
    ASSERT $value = NONE OR ($value >= 0dec AND $value <= 100dec);
DEFINE FIELD OVERWRITE amount_kurus ON loyalty_reward TYPE option<int>
    ASSERT $value = NONE OR $value >= 0;
DEFINE FIELD OVERWRITE product ON loyalty_reward TYPE option<record<product>>
    ASSERT $value = NONE OR record::exists($value);
DEFINE FIELD OVERWRITE active ON loyalty_reward TYPE bool DEFAULT true;
DEFINE FIELD OVERWRITE version ON loyalty_reward TYPE int DEFAULT 1;
DEFINE EVENT OVERWRITE loyalty_reward_version_moves ON TABLE loyalty_reward
    WHEN $event = "UPDATE" AND $after.version != $before.version + 1
    THEN { THROW '{"code":"loyalty.stale","field":"version"}' };

-- A card a customer carries: its points, or the balance of a gift card or an
-- e-wallet. The code is how it is found at the till.
DEFINE TABLE OVERWRITE loyalty_card SCHEMAFULL PERMISSIONS FOR select, create, update, delete WHERE (company ?? type::record('company', 'the')) IN $auth.companies;
DEFINE FIELD OVERWRITE company ON loyalty_card TYPE record<company>
    DEFAULT type::record('company', 'the')
    VALUE $before.company ?? $value ?? type::record('company', 'the');
DEFINE FIELD OVERWRITE code ON loyalty_card TYPE string
    VALUE string::uppercase(string::trim($value))
    ASSERT string::len($value) > 0 AND string::len($value) <= 60;
DEFINE FIELD OVERWRITE program ON loyalty_card TYPE record<loyalty_program> READONLY
    ASSERT record::exists($value);
DEFINE FIELD OVERWRITE partner ON loyalty_card TYPE option<record<partner>>
    ASSERT $value = NONE OR record::exists($value);
DEFINE FIELD OVERWRITE kind ON loyalty_card TYPE string
    ASSERT $value IN ['points', 'gift_card', 'ewallet'];
DEFINE FIELD OVERWRITE active ON loyalty_card TYPE bool DEFAULT true;
DEFINE FIELD OVERWRITE points ON loyalty_card TYPE int DEFAULT 0
    ASSERT $value >= 0;
DEFINE FIELD OVERWRITE balance_kurus ON loyalty_card TYPE int DEFAULT 0
    ASSERT $value >= 0;
DEFINE FIELD OVERWRITE created_at ON loyalty_card TYPE datetime DEFAULT time::now() READONLY;
DEFINE FIELD OVERWRITE version ON loyalty_card TYPE int DEFAULT 1;
DEFINE INDEX OVERWRITE loyalty_card_code ON loyalty_card FIELDS company, code UNIQUE;
DEFINE EVENT OVERWRITE loyalty_card_version_moves ON TABLE loyalty_card
    WHEN $event = "UPDATE" AND $after.version != $before.version + 1
    THEN { THROW '{"code":"loyalty.stale","field":"version"}' };
-- A code a customer presents once, or as often as its program allows. A
-- single-use code's second use is refused here, not only by the action that
-- happens to check first: the unique key and the event are the rule.
DEFINE TABLE OVERWRITE loyalty_code SCHEMAFULL PERMISSIONS FOR select, create, update, delete WHERE (company ?? type::record('company', 'the')) IN $auth.companies;
DEFINE FIELD OVERWRITE company ON loyalty_code TYPE record<company>
    DEFAULT type::record('company', 'the')
    VALUE $before.company ?? $value ?? type::record('company', 'the');
DEFINE FIELD OVERWRITE code ON loyalty_code TYPE string
    VALUE string::uppercase(string::trim($value))
    ASSERT string::len($value) > 0 AND string::len($value) <= 60;
DEFINE FIELD OVERWRITE program ON loyalty_code TYPE record<loyalty_program> READONLY
    ASSERT record::exists($value);
DEFINE FIELD OVERWRITE partner ON loyalty_code TYPE option<record<partner>>
    ASSERT $value = NONE OR record::exists($value);
-- A per cent, for a discount code; the program's own when none is written.
DEFINE FIELD OVERWRITE percent ON loyalty_code TYPE option<decimal>
    ASSERT $value = NONE OR ($value >= 0dec AND $value <= 100dec);
DEFINE FIELD OVERWRITE single_use ON loyalty_code TYPE bool DEFAULT true;
DEFINE FIELD OVERWRITE used_on ON loyalty_code TYPE option<datetime>;
DEFINE FIELD OVERWRITE active ON loyalty_code TYPE bool DEFAULT true;
DEFINE FIELD OVERWRITE created_at ON loyalty_code TYPE datetime DEFAULT time::now() READONLY;
DEFINE FIELD OVERWRITE version ON loyalty_code TYPE int DEFAULT 1;
DEFINE INDEX OVERWRITE loyalty_code_code ON loyalty_code FIELDS company, code UNIQUE;
DEFINE EVENT OVERWRITE loyalty_code_version_moves ON TABLE loyalty_code
    WHEN $event = "UPDATE" AND $after.version != $before.version + 1
    THEN { THROW '{"code":"loyalty.stale","field":"version"}' };
DEFINE EVENT OVERWRITE loyalty_code_is_spent_once ON TABLE loyalty_code
    WHEN $event = "UPDATE" AND $before.used_on != NONE AND $after.used_on != $before.used_on
    THEN { THROW '{"code":"loyalty.code_used","field":"code"}' };
DEFINE EVENT OVERWRITE loyalty_code_has_one_use_only ON TABLE loyalty_code
    WHEN $event = "UPDATE" AND $after.single_use = true AND $before.used_on != NONE
    THEN { THROW '{"code":"loyalty.code_used","field":"code"}' };

-- One use of a code on one document: a quote, an order or a till sale. The
-- same code twice on the same document is one row, refused by the index.
DEFINE TABLE OVERWRITE loyalty_redemption SCHEMAFULL PERMISSIONS FOR select, create, update, delete WHERE (company ?? type::record('company', 'the')) IN $auth.companies;
DEFINE FIELD OVERWRITE company ON loyalty_redemption TYPE record<company>
    DEFAULT type::record('company', 'the')
    VALUE $before.company ?? $value ?? type::record('company', 'the');
-- A code, a card, or both: whichever the customer presented. `subject` is the
-- one id the once-per-document index is built on, so an optional link does not
-- leave the uniqueness to a database that skips NONE.
DEFINE FIELD OVERWRITE subject ON loyalty_redemption TYPE string READONLY
    ASSERT string::len(string::trim($value)) > 0;
DEFINE FIELD OVERWRITE code ON loyalty_redemption TYPE option<record<loyalty_code>> READONLY
    ASSERT $value = NONE OR record::exists($value);
DEFINE FIELD OVERWRITE card ON loyalty_redemption TYPE option<record<loyalty_card>> READONLY
    ASSERT $value = NONE OR record::exists($value);
DEFINE FIELD OVERWRITE document_kind ON loyalty_redemption TYPE string READONLY
    ASSERT $value IN ['quote', 'order', 'sale'];
DEFINE FIELD OVERWRITE document ON loyalty_redemption TYPE string READONLY
    ASSERT string::len(string::trim($value)) > 0;
DEFINE FIELD OVERWRITE amount_kurus ON loyalty_redemption TYPE int
    ASSERT $value >= 0;
-- The former decimal amount may be scaled by the migration below. Once it is
-- an integer minor-unit amount, the redemption stays exactly as it was used.
DEFINE EVENT OVERWRITE loyalty_redemption_amount_is_kept ON TABLE loyalty_redemption
    WHEN $event = "UPDATE" AND type::is_decimal($before.amount_kurus) != true
        AND $after.amount_kurus != $before.amount_kurus
    THEN { THROW '{"code":"loyalty.redemption_is_kept"}' };
DEFINE FIELD OVERWRITE points ON loyalty_redemption TYPE int DEFAULT 0;
DEFINE FIELD OVERWRITE at ON loyalty_redemption TYPE datetime DEFAULT time::now() READONLY;
DEFINE FIELD OVERWRITE by ON loyalty_redemption TYPE record<app_user> READONLY;
DEFINE INDEX OVERWRITE loyalty_redemption_once ON loyalty_redemption
    FIELDS subject, document_kind, document UNIQUE;

-- Every change to a card or a code: points earned, a redemption, a top-up, an
-- issue. Append-only: a history that can be edited answers nothing.
DEFINE TABLE OVERWRITE loyalty_history SCHEMAFULL PERMISSIONS FOR select, create, update, delete WHERE (company ?? type::record('company', 'the')) IN $auth.companies;
DEFINE FIELD OVERWRITE company ON loyalty_history TYPE record<company>
    DEFAULT type::record('company', 'the')
    VALUE $before.company ?? $value ?? type::record('company', 'the');
DEFINE FIELD OVERWRITE program ON loyalty_history TYPE record<loyalty_program> READONLY
    ASSERT record::exists($value);
DEFINE FIELD OVERWRITE card ON loyalty_history TYPE option<record<loyalty_card>> READONLY
    ASSERT $value = NONE OR record::exists($value);
DEFINE FIELD OVERWRITE code ON loyalty_history TYPE option<record<loyalty_code>> READONLY
    ASSERT $value = NONE OR record::exists($value);
DEFINE FIELD OVERWRITE kind ON loyalty_history TYPE string READONLY
    ASSERT $value IN ['issue', 'earn', 'redeem', 'top_up'];
DEFINE FIELD OVERWRITE points ON loyalty_history TYPE int DEFAULT 0;
DEFINE FIELD OVERWRITE amount_kurus ON loyalty_history TYPE int DEFAULT 0;
DEFINE FIELD OVERWRITE document_kind ON loyalty_history TYPE option<string>
    ASSERT $value = NONE OR $value IN ['quote', 'order', 'sale'];
DEFINE FIELD OVERWRITE document ON loyalty_history TYPE option<string>;
DEFINE FIELD OVERWRITE at ON loyalty_history TYPE datetime DEFAULT time::now() READONLY;
DEFINE FIELD OVERWRITE by ON loyalty_history TYPE option<record<app_user>> READONLY
    ASSERT $value = NONE OR record::exists($value);
DEFINE INDEX OVERWRITE loyalty_history_card ON loyalty_history FIELDS card, at;
DEFINE INDEX OVERWRITE loyalty_history_code ON loyalty_history FIELDS code, at;
DEFINE EVENT OVERWRITE loyalty_history_is_kept ON TABLE loyalty_history
    WHEN $event = "DELETE"
        OR ($event = "UPDATE" AND type::is_decimal($before.amount_kurus) != true)
    THEN { THROW '{"code":"loyalty.history_is_kept"}' };

-- One row both an issued card and an issued code touch, so the same text
-- cannot land on both tables at once. One row, id `the`.
DEFINE TABLE OVERWRITE loyalty_present_gate SCHEMAFULL PERMISSIONS FOR select FULL;
DEFINE FIELD OVERWRITE touched ON loyalty_present_gate TYPE int DEFAULT 0;

-- recompute
-- The kurus-named columns held major-unit decimals (spec 200). One scale now:
-- whole minor units. TRY's stored 500.00 is 50,000 kurus. Only a former decimal
-- row moves, nought included, so a later schema apply cannot scale it again.
-- The version moves with the write because each table's `_version_moves` event
-- refuses one that does not. The two kept-row events admit only this change of
-- type and scale; once integer, redemptions and history stay immutable.
UPDATE loyalty_rule SET min_spend_kurus = <int>(min_spend_kurus * 100), version = version + 1
    WHERE type::is_decimal(min_spend_kurus);
UPDATE loyalty_reward SET amount_kurus = <int>(amount_kurus * 100), version = version + 1
    WHERE type::is_decimal(amount_kurus);
UPDATE loyalty_card SET balance_kurus = <int>(balance_kurus * 100), version = version + 1
    WHERE type::is_decimal(balance_kurus);
UPDATE loyalty_redemption SET amount_kurus = <int>(amount_kurus * 100)
    WHERE type::is_decimal(amount_kurus);
UPDATE loyalty_history SET amount_kurus = <int>(amount_kurus * 100)
    WHERE type::is_decimal(amount_kurus);
