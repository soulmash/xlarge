-- customer_portal, schema version 9 (comments only): a note names the rule it
-- keeps, not an internal review id. Versions 1 to 8 stay.
--
-- customer_portal, schema version 8: a sign-up mail goes to an address once a
-- day, whoever asks. Versions 1 to 7 stay.
--
-- customer_portal, schema version 7: a sign-up on the site waits for its
-- mail. Versions 1 to 6 stay.
--
-- customer_portal, schema version 6: a link belongs to one company (spec 189,
-- security review 2026-11-27). An operator's link is the company they are
-- writing in; a sign-up's link is `company:the`. Versions 1 to 5 stay.
--
-- customer_portal, schema version 5: a code's cap is one row both requests
-- write, and the mailed address is the customer's to erase. Versions 1 to 4
-- stay.
--
-- customer_portal, schema version 4: one press spends a code (invariant 859).
-- Versions 1 to 3 stay.
--
-- customer_portal, schema version 1.
--
-- A customer's own page: the samples a laboratory holds for them, and their
-- reports, and nothing else. It is opened by a **link** the laboratory hands
-- the customer — one live link per customer — and a link opens a session that
-- may read that one customer's rows and call nothing but the portal's own
-- actions (the registry holds that line, both ways).
--
-- Applying this twice must change nothing. Every definition is OVERWRITE.

DEFINE TABLE OVERWRITE portal_link SCHEMAFULL PERMISSIONS NONE;
-- The company the link belongs to: the writing company of the operator who
-- issued it, or `company:the` when the customer signed up on the site. A
-- link is listed, withdrawn and opened inside that one company (spec 189).
DEFINE FIELD OVERWRITE company ON portal_link TYPE record<company>
    DEFAULT type::record('company', 'the')
    VALUE $before.company ?? $value ?? type::record('company', 'the');

DEFINE FIELD OVERWRITE partner ON portal_link TYPE record<partner>
    ASSERT record::exists($value) READONLY;
-- What the link's secret hashes to. The secret is shown once, to the person who
-- issued it, and never stored: a copy of this table opens nothing.
DEFINE FIELD OVERWRITE secret_hash ON portal_link TYPE string
    ASSERT string::len($value) = 64 READONLY;
DEFINE INDEX OVERWRITE portal_link_secret ON portal_link FIELDS secret_hash UNIQUE;
DEFINE FIELD OVERWRITE expires_at ON portal_link TYPE datetime READONLY;
-- Withdrawn by the laboratory, or replaced by a new link. Once.
DEFINE FIELD OVERWRITE withdrawn_at ON portal_link TYPE option<datetime>;
DEFINE EVENT OVERWRITE portal_link_is_withdrawn_once ON TABLE portal_link
    WHEN $event = "UPDATE" AND $before.withdrawn_at != NONE
        AND $after.withdrawn_at != $before.withdrawn_at
    THEN { THROW '{"code":"customer_portal.already_withdrawn"}' };
-- **One live link per customer in a company**: a key only while it is live,
-- NONE after, so the unique index holds exactly the live ones (ADR 0014,
-- idiom 10). The key is `(partner, company)`, so two companies serving the
-- same customer each keep their own link.
DEFINE FIELD OVERWRITE live_key ON portal_link
    VALUE IF withdrawn_at = NONE
          THEN string::concat(record::id(partner), '|',
                              record::id(company ?? type::record('company', 'the')))
          ELSE NONE END;
DEFINE INDEX OVERWRITE portal_link_one_live ON portal_link FIELDS live_key UNIQUE;
DEFINE INDEX OVERWRITE portal_link_partner ON portal_link FIELDS company, partner;
-- A member of the laboratory, when they issued it. None when the customer
-- signed up on the site: there is no user behind that (spec 178, B14).
DEFINE FIELD OVERWRITE issued_by ON portal_link TYPE option<record<app_user>>
    ASSERT $value = NONE OR record::exists($value) READONLY;
DEFINE FIELD OVERWRITE issued_at ON portal_link TYPE datetime DEFAULT time::now() READONLY;
DEFINE FIELD OVERWRITE last_opened_at ON portal_link TYPE option<datetime>;
-- A link is part of who was let in, when, and by whom: it is withdrawn, never
-- removed.
DEFINE EVENT OVERWRITE portal_link_is_kept ON TABLE portal_link
    WHEN $event = "DELETE"
    THEN { THROW '{"code":"customer_portal.link_is_kept"}' };

-- customer_portal, schema version 2: a decision's code (spec 018).
--
-- A customer decides a quote in the portal with the link and a code: six
-- digits mailed to the address the customer has on file and to no other, ten
-- minutes, used once (docs/invariants.md 859). Five wrong tries kill the code
-- and lock the link for a quarter of an hour, in which no new code is sent
-- (860, 861); a new code waits half a minute after the last (872), and a link
-- is sent at most three an hour. Only the code's digest is kept.
DEFINE TABLE OVERWRITE portal_code SCHEMAFULL PERMISSIONS NONE;
DEFINE FIELD OVERWRITE link ON portal_code TYPE record<portal_link> READONLY
    ASSERT record::exists($value);
DEFINE FIELD OVERWRITE quote ON portal_code TYPE string READONLY;
-- The customer the code was mailed to. Erasure clears `email` through this
-- link. A row written before the field has none until the recompute below.
DEFINE FIELD OVERWRITE partner ON portal_code TYPE option<record<partner>>
    VALUE $value ?? link.partner;
DEFINE FIELD OVERWRITE email ON portal_code TYPE string;
DEFINE FIELD OVERWRITE code_hash ON portal_code TYPE string READONLY
    ASSERT string::len($value) = 64;
DEFINE FIELD OVERWRITE requested_at ON portal_code TYPE datetime DEFAULT time::now();
DEFINE FIELD OVERWRITE requested_ns ON portal_code TYPE int VALUE fn::at_ns(requested_at);
DEFINE FIELD OVERWRITE expires_at ON portal_code TYPE datetime;
DEFINE FIELD OVERWRITE tries ON portal_code TYPE int DEFAULT 0 ASSERT $value >= 0 AND $value <= 5;
DEFINE FIELD OVERWRITE used_at ON portal_code TYPE option<datetime>;
DEFINE FIELD OVERWRITE locked_until ON portal_code TYPE option<datetime>;
DEFINE INDEX OVERWRITE portal_code_of_link ON portal_code FIELDS link, requested_ns;
-- Used once: a used code is spent, and so is one a fifth wrong try killed.
DEFINE EVENT OVERWRITE portal_code_is_spent_once ON TABLE portal_code
    WHEN $event = "UPDATE" AND ($before.used_at != NONE OR $before.tries >= 5)
         AND ($after.used_at != $before.used_at OR $after.tries != $before.tries)
    THEN { THROW '{"code":"customer_portal.code_expired","field":"oneTimeCode"}' };
DEFINE EVENT OVERWRITE portal_code_is_kept ON TABLE portal_code
    WHEN $event = "DELETE"
    THEN { THROW '{"code":"customer_portal.code_expired"}' };
-- The address stays, except when erasure replaces it. The customer it was
-- mailed to stays once it is known.
DEFINE EVENT OVERWRITE portal_code_email_is_erased_or_kept ON TABLE portal_code
    WHEN $event = "UPDATE" AND $before.email != $after.email
        AND string::starts_with($after.email, "Erased #") = false
    THEN { THROW '{"code":"customer_portal.code_expired","field":"oneTimeCode"}' };
DEFINE EVENT OVERWRITE portal_code_partner_stays ON TABLE portal_code
    WHEN $event = "UPDATE" AND $before.partner != NONE AND $after.partner != NONE
        AND $before.partner != $after.partner
    THEN { THROW '{"code":"customer_portal.code_expired","field":"oneTimeCode"}' };

-- customer_portal, schema version 3: signing up on the site (spec 178, B14).
--
-- The form's box links to the workspace's privacy page. The page's words are
-- the lawyer's and are not stored here. This row records that the box was
-- ticked, and the path it linked to, which is only `/privacy`.
DEFINE TABLE OVERWRITE portal_consent SCHEMAFULL PERMISSIONS FOR select FULL;
DEFINE FIELD OVERWRITE partner ON portal_consent TYPE record<partner> READONLY
    ASSERT record::exists($value);
DEFINE FIELD OVERWRITE privacy_path ON portal_consent TYPE string READONLY
    ASSERT $value = '/privacy';
DEFINE FIELD OVERWRITE accepted_at ON portal_consent TYPE datetime
    DEFAULT time::now() READONLY;
DEFINE INDEX OVERWRITE portal_consent_partner ON portal_consent FIELDS partner UNIQUE;

-- customer_portal, schema version 4: one press spends a code (invariant 859).
--
-- Two presses at once both read the code as waiting, and both have been seen
-- to set `used_at`. The quote then refused the second with its own state.
-- The press that spends the code also inserts one row here, keyed by the
-- code. The unique index admits one insert. The other is the database's own
-- duplicate, which the decision answers as a spent code.
DEFINE TABLE OVERWRITE portal_code_use SCHEMAFULL PERMISSIONS NONE;
DEFINE FIELD OVERWRITE code ON portal_code_use TYPE record<portal_code> READONLY
    ASSERT record::exists($value);
DEFINE INDEX OVERWRITE portal_code_use_once ON portal_code_use FIELDS code UNIQUE;
DEFINE EVENT OVERWRITE portal_code_use_is_kept ON TABLE portal_code_use
    WHEN $event = "DELETE"
    THEN { THROW '{"code":"customer_portal.code_expired"}' };

-- customer_portal, schema version 5: the hourly cap and the cooldown are a
-- write both requests make to one sequence, so two at once cannot both
-- insert (invariant 872). The code's id is the claim's once, and a second
-- claim of the same code is the database's own duplicate.
DEFINE TABLE OVERWRITE portal_code_claim SCHEMAFULL PERMISSIONS NONE;
DEFINE FIELD OVERWRITE link ON portal_code_claim TYPE record<portal_link> READONLY
    ASSERT record::exists($value);
DEFINE FIELD OVERWRITE seq ON portal_code_claim TYPE int READONLY ASSERT $value >= 1;
DEFINE FIELD OVERWRITE at_ns ON portal_code_claim TYPE int READONLY;
DEFINE FIELD OVERWRITE code ON portal_code_claim TYPE record<portal_code> READONLY
    ASSERT record::exists($value);
DEFINE INDEX OVERWRITE portal_code_claim_seq ON portal_code_claim FIELDS link, seq UNIQUE;
DEFINE INDEX OVERWRITE portal_code_claim_code ON portal_code_claim FIELDS code UNIQUE;
DEFINE EVENT OVERWRITE portal_code_claim_is_kept ON TABLE portal_code_claim
    WHEN $event = "DELETE"
    THEN { THROW '{"code":"customer_portal.code_expired"}' };

-- customer_portal, schema version 7: a sign-up waits for its mail.
--
-- A stranger's sign-up makes no partner and no link: it keeps the name, the
-- address and the digest of a link mailed to that address, for a day. The
-- link answered makes the partner and the portal link, and the row goes.
-- One answer per link: the use row's unique index admits one insert, as a
-- quote's code is spent once (invariant 859).
DEFINE TABLE OVERWRITE portal_sign_up SCHEMAFULL PERMISSIONS NONE;
DEFINE FIELD OVERWRITE name ON portal_sign_up TYPE string READONLY;
DEFINE FIELD OVERWRITE email ON portal_sign_up TYPE string READONLY;
DEFINE FIELD OVERWRITE confirm_kept ON portal_sign_up TYPE string READONLY
    ASSERT string::len($value) = 64;
DEFINE FIELD OVERWRITE asked_at ON portal_sign_up TYPE datetime DEFAULT time::now() READONLY;
DEFINE FIELD OVERWRITE expires_at ON portal_sign_up TYPE datetime;
DEFINE INDEX OVERWRITE portal_sign_up_kept ON portal_sign_up FIELDS confirm_kept UNIQUE;
DEFINE INDEX OVERWRITE portal_sign_up_expires ON portal_sign_up FIELDS expires_at;
DEFINE TABLE OVERWRITE portal_sign_up_use SCHEMAFULL PERMISSIONS NONE;
DEFINE FIELD OVERWRITE sign_up ON portal_sign_up_use TYPE string READONLY;
DEFINE FIELD OVERWRITE used_at ON portal_sign_up_use TYPE datetime DEFAULT time::now() READONLY;
DEFINE INDEX OVERWRITE portal_sign_up_use_once ON portal_sign_up_use FIELDS sign_up UNIQUE;

-- customer_portal, schema version 8: an address is mailed a sign-up link once
-- a day, whoever asks. The id is the company and the
-- digest of the lowercased address; the address itself is not kept. A row a
-- day old is swept by the next ask.
DEFINE TABLE OVERWRITE portal_sign_up_mailed SCHEMAFULL PERMISSIONS NONE;
DEFINE FIELD OVERWRITE company ON portal_sign_up_mailed TYPE record<company>
    DEFAULT type::record('company', 'the')
    VALUE $before.company ?? $value ?? type::record('company', 'the');
DEFINE FIELD OVERWRITE at ON portal_sign_up_mailed TYPE datetime;
DEFINE INDEX OVERWRITE portal_sign_up_mailed_at ON portal_sign_up_mailed FIELDS at;

-- recompute
UPDATE portal_code WHERE requested_ns = NONE;
UPDATE portal_code SET partner = link.partner WHERE partner = NONE;
FOR $code IN (SELECT id, link, requested_ns FROM portal_code ORDER BY link, requested_ns, id) {
    LET $have = count(SELECT id FROM portal_code_claim WHERE code = $code.id);
    IF $have = 0 {
        LET $max = (SELECT VALUE seq FROM portal_code_claim WHERE link = $code.link ORDER BY seq DESC LIMIT 1);
        LET $next = IF array::len($max) = 0 THEN 1 ELSE $max[0] + 1 END;
        CREATE portal_code_claim SET
            link = $code.link, seq = $next, at_ns = $code.requested_ns ?? 0, code = $code.id;
    };
};
