-- Banks and cheques (spec 028).
--
-- bank, schema version 4 (spec 196): a prenumbered cheque book and its leaf
-- layout belong to a bank account. A physical leaf is kept, printed or void,
-- and its number is unique inside its account and company. Schema version 3
-- (spec 189) put the company on an account. A statement line copies that
-- company. A cheque and a reconcile rule take the company the session is
-- working in, which is the company its accounts belong to. A match copies the
-- line's company. A row written before the field reads as `company:the` and is
-- not rewritten. Versions 1 and 2 stay. Each DEFINE OVERWRITE is idempotent.
-- A second apply does not rewrite a row.

-- ─────────────────────────── bank accounts ───────────────────────────
--
-- The company's own accounts: a name, the bank, an IBAN kept without spaces
-- and in capitals — its form and its mod-97 digits checked where it is typed
-- — a currency, the lira unless given (docs/invariants.md 474), and the
-- ledger account its money sits in. Archived rather than deleted.
DEFINE TABLE OVERWRITE bank_account SCHEMAFULL PERMISSIONS FOR select, create, update, delete WHERE (company ?? type::record('company', 'the')) IN $auth.companies;
-- The company this account belongs to (spec 189). A row written before the
-- field has none stored, and a read treats that as `company:the`. The value
-- fills on the next write of that row and then stays. This migration does
-- not rewrite a row.
DEFINE FIELD OVERWRITE company ON bank_account TYPE record<company>
    DEFAULT type::record('company', 'the')
    VALUE $before.company ?? $value ?? type::record('company', 'the');
DEFINE FIELD OVERWRITE name ON bank_account TYPE string
    ASSERT string::len(string::trim($value)) > 0;
DEFINE FIELD OVERWRITE bank ON bank_account TYPE string
    ASSERT string::len(string::trim($value)) > 0;
DEFINE FIELD OVERWRITE iban ON bank_account TYPE string READONLY
    ASSERT string::matches($value, '^[A-Z]{2}[0-9]{2}[A-Z0-9]{11,30}$');
DEFINE INDEX OVERWRITE bank_account_iban ON bank_account FIELDS iban UNIQUE;
DEFINE FIELD OVERWRITE currency ON bank_account TYPE string READONLY DEFAULT 'TRY'
    ASSERT string::matches($value, '^[A-Z]{3}$');
DEFINE FIELD OVERWRITE ledger_account ON bank_account TYPE string
    ASSERT string::matches($value, '^[0-9]{3}([.][0-9A-Z]{1,6})*$');
-- Prenumbered cheque books and the position of each field on their leaf.
-- Zero configuration change keeps the original leaf's fields and no stub.
DEFINE FIELD OVERWRITE prenumbered_cheques ON bank_account TYPE bool DEFAULT false;
DEFINE FIELD OVERWRITE next_cheque_number ON bank_account TYPE int DEFAULT 1 ASSERT $value >= 1;
DEFINE FIELD OVERWRITE cheque_date_top ON bank_account TYPE int DEFAULT 10 ASSERT $value >= 0;
DEFINE FIELD OVERWRITE cheque_date_left ON bank_account TYPE int DEFAULT 140 ASSERT $value >= 0;
DEFINE FIELD OVERWRITE cheque_payee_top ON bank_account TYPE int DEFAULT 30 ASSERT $value >= 0;
DEFINE FIELD OVERWRITE cheque_payee_left ON bank_account TYPE int DEFAULT 20 ASSERT $value >= 0;
DEFINE FIELD OVERWRITE cheque_amount_top ON bank_account TYPE int DEFAULT 30 ASSERT $value >= 0;
DEFINE FIELD OVERWRITE cheque_amount_left ON bank_account TYPE int DEFAULT 140 ASSERT $value >= 0;
DEFINE FIELD OVERWRITE cheque_words_top ON bank_account TYPE int DEFAULT 50 ASSERT $value >= 0;
DEFINE FIELD OVERWRITE cheque_words_left ON bank_account TYPE int DEFAULT 20 ASSERT $value >= 0;
DEFINE FIELD OVERWRITE cheque_memo_top ON bank_account TYPE int DEFAULT 70 ASSERT $value >= 0;
DEFINE FIELD OVERWRITE cheque_memo_left ON bank_account TYPE int DEFAULT 20 ASSERT $value >= 0;
DEFINE FIELD OVERWRITE cheque_print_stub ON bank_account TYPE bool DEFAULT false;
DEFINE EVENT OVERWRITE bank_account_cheque_next_never_back ON TABLE bank_account
    WHEN $event = "UPDATE" AND $after.next_cheque_number < $before.next_cheque_number
    THEN { THROW '{"code":"bank.cheque_number_used","field":"nextChequeNumber"}' };
DEFINE FIELD OVERWRITE archived ON bank_account TYPE bool DEFAULT false;
DEFINE FIELD OVERWRITE created_at ON bank_account TYPE datetime DEFAULT time::now() READONLY;
DEFINE FIELD OVERWRITE version ON bank_account TYPE int DEFAULT 1;
DEFINE EVENT OVERWRITE bank_account_version_moves ON TABLE bank_account
    WHEN $event = "UPDATE" AND $after.version != $before.version + 1
    THEN { THROW '{"code":"bank.stale","field":"version"}' };
DEFINE EVENT OVERWRITE bank_account_is_kept ON TABLE bank_account
    WHEN $event = "DELETE"
    THEN { THROW '{"code":"bank.account_is_kept"}' };

-- ─────────────────────────── statement lines ───────────────────────────
--
-- What the bank says happened. A line with the bank's own id is recorded once
-- per account (472); one without is told apart by its day, amount,
-- description and the bank's running balance after it, when the statement
-- gave one — two real payments of one amount on one day both stay. Open,
-- matched to an invoice by the payment it recorded, or ignored.
DEFINE TABLE OVERWRITE bank_line SCHEMAFULL PERMISSIONS FOR select, create, update, delete WHERE (company ?? type::record('company', 'the')) IN $auth.companies;
-- The account's company, copied when the line is written (spec 189). A line
-- does not take the company the session happens to be working in.
DEFINE FIELD OVERWRITE company ON bank_line TYPE record<company>
    DEFAULT type::record('company', 'the')
    VALUE $before.company ?? $value ?? type::record('company', 'the');
DEFINE FIELD OVERWRITE account ON bank_line TYPE record<bank_account> READONLY
    ASSERT record::exists($value);
DEFINE FIELD OVERWRITE bank_id ON bank_line TYPE option<string> READONLY;
DEFINE FIELD OVERWRITE day ON bank_line TYPE string READONLY
    ASSERT string::matches($value, '^[0-9]{4}-[0-9]{2}-[0-9]{2}$');
DEFINE FIELD OVERWRITE amount ON bank_line TYPE decimal READONLY ASSERT $value > 0dec;
DEFINE FIELD OVERWRITE direction ON bank_line TYPE string READONLY
    ASSERT $value IN ['in', 'out'];
DEFINE FIELD OVERWRITE description ON bank_line TYPE string READONLY;
DEFINE FIELD OVERWRITE counterparty ON bank_line TYPE option<string> READONLY;
DEFINE FIELD OVERWRITE balance ON bank_line TYPE option<decimal> READONLY;
-- The line told apart when the bank gave no id: its account, day, amount,
-- description and balance, only where there is a balance.
DEFINE FIELD OVERWRITE fingerprint ON bank_line TYPE option<string> READONLY;
DEFINE INDEX OVERWRITE bank_line_once ON bank_line FIELDS account, bank_id UNIQUE;
DEFINE INDEX OVERWRITE bank_line_told_apart ON bank_line FIELDS account, fingerprint UNIQUE;
DEFINE FIELD OVERWRITE state ON bank_line TYPE string DEFAULT 'open'
    ASSERT $value IN ['open', 'matched', 'ignored'];
-- The invoice it paid and the payment it recorded there, while matched.
DEFINE FIELD OVERWRITE invoice ON bank_line TYPE option<string>;
DEFINE FIELD OVERWRITE payment ON bank_line TYPE option<string>;
DEFINE FIELD OVERWRITE decided_by ON bank_line TYPE option<string>;
DEFINE FIELD OVERWRITE decided_at ON bank_line TYPE option<datetime>;
DEFINE FIELD OVERWRITE created_at ON bank_line TYPE datetime DEFAULT time::now() READONLY;
DEFINE FIELD OVERWRITE version ON bank_line TYPE int DEFAULT 1;
DEFINE INDEX OVERWRITE bank_line_state ON bank_line FIELDS account, state;
DEFINE EVENT OVERWRITE bank_line_moves_in_order ON TABLE bank_line
    WHEN $event = "UPDATE"
    THEN {
        LET $allowed = {
            open: ['matched', 'ignored'],
            matched: ['open'],
            ignored: ['open'],
        };
        IF $before.state != $after.state AND !($after.state IN ($allowed[$before.state] ?? [])) {
            THROW '{"code":"bank.line_cannot_move","field":"state"}'
        };
        IF $after.state = 'matched' AND ($after.payment = NONE OR $after.invoice = NONE) {
            THROW '{"code":"bank.match_names_its_payment","field":"invoice"}'
        };
        IF $after.state != 'matched' AND $after.payment != NONE {
            THROW '{"code":"bank.match_names_its_payment","field":"invoice"}'
        };
        IF $after.version != $before.version + 1 {
            THROW '{"code":"bank.stale","field":"version"}'
        };
    };
DEFINE EVENT OVERWRITE bank_line_is_kept ON TABLE bank_line
    WHEN $event = "DELETE"
    THEN { THROW '{"code":"bank.line_is_kept"}' };

-- ─────────────────────────── cheques ───────────────────────────
--
-- A cheque received or issued. Its first state is the server's, from its kind
-- (469): a received cheque is in the portfolio, an issued one issued. It
-- moves only along its ways, from the state the person saw (461).
DEFINE TABLE OVERWRITE cheque SCHEMAFULL PERMISSIONS FOR select, create, update, delete WHERE (company ?? type::record('company', 'the')) IN $auth.companies;
-- The company this cheque belongs to (spec 189): the one the session is
-- working in when it is written, which is the company of that session's
-- accounts. A row written before the field reads as `company:the`.
DEFINE FIELD OVERWRITE company ON cheque TYPE record<company>
    DEFAULT type::record('company', 'the')
    VALUE $before.company ?? $value ?? type::record('company', 'the');
DEFINE FIELD OVERWRITE kind ON cheque TYPE string READONLY
    ASSERT $value IN ['received', 'issued'];
DEFINE FIELD OVERWRITE partner ON cheque TYPE option<record<partner>> READONLY;
DEFINE FIELD OVERWRITE bank ON cheque TYPE string READONLY
    ASSERT string::len(string::trim($value)) > 0;
DEFINE FIELD OVERWRITE account ON cheque TYPE option<record<bank_account>> READONLY
    ASSERT $value = NONE OR record::exists($value);
DEFINE FIELD OVERWRITE number ON cheque TYPE string READONLY
    ASSERT string::len(string::trim($value)) > 0;
DEFINE FIELD OVERWRITE amount ON cheque TYPE decimal READONLY ASSERT $value > 0dec;
DEFINE FIELD OVERWRITE currency ON cheque TYPE string READONLY DEFAULT 'TRY'
    ASSERT string::matches($value, '^[A-Z]{3}$');
DEFINE FIELD OVERWRITE due_on ON cheque TYPE string READONLY
    ASSERT string::matches($value, '^[0-9]{4}-[0-9]{2}-[0-9]{2}$');
DEFINE FIELD OVERWRITE state ON cheque TYPE string
    ASSERT $value IN ['portfolio', 'deposited', 'issued', 'cleared', 'bounced', 'endorsed', 'returned'];
DEFINE FIELD OVERWRITE note ON cheque TYPE option<string>;
DEFINE FIELD OVERWRITE created_by ON cheque TYPE string READONLY;
DEFINE FIELD OVERWRITE created_at ON cheque TYPE datetime DEFAULT time::now() READONLY;
DEFINE FIELD OVERWRITE version ON cheque TYPE int DEFAULT 1;
-- One number is one cheque of one company (spec 189). The workspace's first
-- company keeps the series already printed.
DEFINE INDEX OVERWRITE cheque_number ON cheque FIELDS company, kind, bank, number UNIQUE;
DEFINE INDEX OVERWRITE cheque_state ON cheque FIELDS state, due_on;
DEFINE EVENT OVERWRITE cheque_starts_where_its_kind_says ON TABLE cheque
    WHEN $event = "CREATE"
    THEN {
        IF $after.state != (IF $after.kind = 'received' THEN 'portfolio' ELSE 'issued' END) {
            THROW '{"code":"bank.cheque_starts_by_its_kind","field":"state"}'
        };
    };
DEFINE EVENT OVERWRITE cheque_moves_along_its_ways ON TABLE cheque
    WHEN $event = "UPDATE"
    THEN {
        LET $ways = {
            portfolio: ['deposited', 'endorsed', 'returned'],
            deposited: ['cleared', 'bounced'],
            issued: ['cleared', 'bounced'],
            cleared: [], bounced: [], endorsed: [], returned: [],
        };
        IF $before.state != $after.state AND !($after.state IN ($ways[$before.state] ?? [])) {
            THROW '{"code":"bank.cheque_cannot_move","field":"state"}'
        };
        IF $after.version != $before.version + 1 {
            THROW '{"code":"bank.stale","field":"version"}'
        };
    };
DEFINE EVENT OVERWRITE cheque_is_kept ON TABLE cheque
    WHEN $event = "DELETE"
    THEN { THROW '{"code":"bank.cheque_is_kept"}' };

-- A physical prenumbered leaf. Printed or void, it is never deleted and its
-- number is never reused. The account and company are both in the uniqueness
-- key so another company's book may print the same digits independently.
DEFINE TABLE OVERWRITE cheque_leaf SCHEMAFULL PERMISSIONS FOR select, create, update, delete WHERE (company ?? type::record('company', 'the')) IN $auth.companies;
DEFINE FIELD OVERWRITE company ON cheque_leaf TYPE record<company>
    DEFAULT type::record('company', 'the')
    VALUE $before.company ?? $value ?? type::record('company', 'the');
DEFINE FIELD OVERWRITE account ON cheque_leaf TYPE record<bank_account> READONLY
    ASSERT record::exists($value);
DEFINE FIELD OVERWRITE cheque ON cheque_leaf TYPE option<record<cheque>> READONLY
    ASSERT $value = NONE OR record::exists($value);
DEFINE FIELD OVERWRITE number ON cheque_leaf TYPE string READONLY
    ASSERT string::matches($value, '^[0-9]+$');
DEFINE FIELD OVERWRITE state ON cheque_leaf TYPE string DEFAULT 'printed'
    ASSERT $value IN ['printed', 'void'];
DEFINE FIELD OVERWRITE created_by ON cheque_leaf TYPE string READONLY;
DEFINE FIELD OVERWRITE created_at ON cheque_leaf TYPE datetime DEFAULT time::now() READONLY;
DEFINE FIELD OVERWRITE voided_by ON cheque_leaf TYPE option<string>;
DEFINE FIELD OVERWRITE voided_at ON cheque_leaf TYPE option<datetime>;
DEFINE FIELD OVERWRITE version ON cheque_leaf TYPE int DEFAULT 1;
DEFINE INDEX OVERWRITE cheque_leaf_number ON cheque_leaf FIELDS company, account, number UNIQUE;
DEFINE INDEX OVERWRITE cheque_leaf_cheque_once ON cheque_leaf FIELDS cheque UNIQUE;
DEFINE EVENT OVERWRITE cheque_leaf_only_voids ON TABLE cheque_leaf
    WHEN $event = "UPDATE"
    THEN {
        IF $before.state = 'void' OR $after.state != 'void' {
            THROW '{"code":"bank.cheque_leaf_cannot_move","field":"state"}'
        };
        IF $after.version != $before.version + 1 {
            THROW '{"code":"bank.stale","field":"version"}'
        };
    };
DEFINE EVENT OVERWRITE cheque_leaf_is_kept ON TABLE cheque_leaf
    WHEN $event = "DELETE"
    THEN { THROW '{"code":"bank.cheque_leaf_is_kept"}' };

-- ─────────────────────────── reconciliation rules ───────────────────────────
--
-- Bank, schema version 2 (spec 178). A rule says a statement line whose
-- description contains a text, whose amount is an amount, or both, belongs
-- to a ledger account and, where named, a partner. It proposes; a person
-- confirms. Confirming records that choice. It does not post: a payment is
-- still the invoice match, and a second posting from the same line would
-- count the money twice.
DEFINE TABLE OVERWRITE bank_reconcile_rule SCHEMAFULL PERMISSIONS FOR select, create, update, delete WHERE (company ?? type::record('company', 'the')) IN $auth.companies;
-- The company this rule belongs to (spec 189). A rule of one company never
-- matches a line of another. A row written before the field reads as
-- `company:the`.
DEFINE FIELD OVERWRITE company ON bank_reconcile_rule TYPE record<company>
    DEFAULT type::record('company', 'the')
    VALUE $before.company ?? $value ?? type::record('company', 'the');
DEFINE FIELD OVERWRITE name ON bank_reconcile_rule TYPE string
    ASSERT string::len(string::trim($value)) > 0 AND string::len($value) <= 80;
DEFINE FIELD OVERWRITE text ON bank_reconcile_rule TYPE option<string>
    ASSERT $value = NONE OR (string::len($value) > 0 AND string::len($value) <= 200);
DEFINE FIELD OVERWRITE amount ON bank_reconcile_rule TYPE option<decimal>
    ASSERT $value = NONE OR $value > 0dec;
DEFINE FIELD OVERWRITE direction ON bank_reconcile_rule TYPE option<string>
    ASSERT $value = NONE OR $value IN ['in', 'out'];
DEFINE FIELD OVERWRITE account ON bank_reconcile_rule TYPE string
    ASSERT string::matches($value, '^[0-9]{3}([.][0-9A-Z]{1,6})*$');
DEFINE FIELD OVERWRITE partner ON bank_reconcile_rule TYPE option<record<partner>>
    ASSERT $value = NONE OR record::exists($value);
DEFINE FIELD OVERWRITE archived ON bank_reconcile_rule TYPE bool DEFAULT false;
DEFINE FIELD OVERWRITE created_at ON bank_reconcile_rule TYPE datetime DEFAULT time::now() READONLY;
DEFINE FIELD OVERWRITE version ON bank_reconcile_rule TYPE int DEFAULT 1;
-- A rule with neither a text nor an amount would match every line.
DEFINE EVENT OVERWRITE bank_reconcile_rule_marks_something ON TABLE bank_reconcile_rule
    WHEN $event != "DELETE"
    THEN {
        IF ($after.text = NONE OR string::len(string::trim($after.text)) = 0) AND $after.amount = NONE {
            THROW '{"code":"bank.rule_needs_a_mark"}'
        };
    };
DEFINE EVENT OVERWRITE bank_reconcile_rule_version_moves ON TABLE bank_reconcile_rule
    WHEN $event = "UPDATE" AND $after.version != $before.version + 1
    THEN { THROW '{"code":"bank.stale","field":"version"}' };
DEFINE EVENT OVERWRITE bank_reconcile_rule_is_kept ON TABLE bank_reconcile_rule
    WHEN $event = "DELETE"
    THEN { THROW '{"code":"bank.rule_is_kept"}' };

-- The choice a person confirmed for one line: the rule's account and partner.
-- One line, one confirmation.
DEFINE TABLE OVERWRITE bank_reconciliation SCHEMAFULL PERMISSIONS FOR select, create, update, delete WHERE (company ?? type::record('company', 'the')) IN $auth.companies;
-- The line's company, copied when the match is confirmed (spec 189).
DEFINE FIELD OVERWRITE company ON bank_reconciliation TYPE record<company>
    DEFAULT type::record('company', 'the')
    VALUE $before.company ?? $value ?? type::record('company', 'the');
DEFINE FIELD OVERWRITE line ON bank_reconciliation TYPE record<bank_line> READONLY
    ASSERT record::exists($value);
DEFINE FIELD OVERWRITE rule ON bank_reconciliation TYPE record<bank_reconcile_rule> READONLY
    ASSERT record::exists($value);
DEFINE FIELD OVERWRITE account ON bank_reconciliation TYPE string
    ASSERT string::matches($value, '^[0-9]{3}([.][0-9A-Z]{1,6})*$');
DEFINE FIELD OVERWRITE partner ON bank_reconciliation TYPE option<record<partner>>
    ASSERT $value = NONE OR record::exists($value);
DEFINE FIELD OVERWRITE confirmed_by ON bank_reconciliation TYPE string READONLY;
DEFINE FIELD OVERWRITE confirmed_at ON bank_reconciliation TYPE datetime DEFAULT time::now() READONLY;
DEFINE FIELD OVERWRITE version ON bank_reconciliation TYPE int DEFAULT 1;
DEFINE INDEX OVERWRITE bank_reconciliation_line ON bank_reconciliation FIELDS line UNIQUE;
DEFINE EVENT OVERWRITE bank_reconciliation_is_kept ON TABLE bank_reconciliation
    WHEN $event = "DELETE"
    THEN { THROW '{"code":"bank.reconciliation_is_kept"}' };
