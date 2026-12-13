-- currency, schema version 3.
--
-- The currencies a workspace may write a document in, and what one of them
-- was worth in the workspace's own on a day. A document carries its currency
-- and, when it is not the workspace's own, the rate it was written at; there
-- is no ledger in two currencies (ADR 0007).
--
-- Applied twice with no effect the second time.

DEFINE TABLE OVERWRITE currency SCHEMAFULL PERMISSIONS FOR select FULL;

-- ISO 4217: three capital letters. One row per code.
DEFINE FIELD OVERWRITE code ON currency TYPE string READONLY
    ASSERT string::matches($value, '^[A-Z]{3}$');
DEFINE FIELD OVERWRITE name ON currency TYPE string
    ASSERT string::len(string::trim($value)) > 0;
-- How many places of decimals an amount in it is written to: 2 for the lira,
-- 0 for the yen, 3 for the Kuwaiti dinar. ISO 4217's, and never more than 4.
DEFINE FIELD OVERWRITE places ON currency TYPE int READONLY
    ASSERT $value >= 0 AND $value <= 4;
-- Offered for a document. The workspace's own currency is offered whether or
-- not this is set, and cannot be switched off (the actions say so; the
-- workspace's own currency lives on the workspace, not in this database).
DEFINE FIELD OVERWRITE in_use ON currency TYPE bool DEFAULT false;
DEFINE FIELD OVERWRITE version ON currency TYPE int DEFAULT 1;

DEFINE EVENT OVERWRITE currency_version_moves ON TABLE currency
    WHEN $event = "UPDATE" AND $after.version != $before.version + 1
    THEN { THROW '{"code":"currency.stale","field":"version"}' };

DEFINE INDEX OVERWRITE currency_code ON currency FIELDS code UNIQUE;

-- What one of a currency was worth in the workspace's own, on a day: one
-- euro is 38.4217 lira. Its id is the currency's code and the day, so a second
-- rate for the same day is the same row, written again (docs/invariants.md
-- 458). The unique index is the same rule for a write that picks another id.
DEFINE TABLE OVERWRITE exchange_rate SCHEMAFULL PERMISSIONS FOR select FULL;

DEFINE FIELD OVERWRITE currency ON exchange_rate TYPE record<currency> READONLY
    ASSERT record::exists($value);
-- The workspace's day it is for, as a date: `2026-09-30`.
DEFINE FIELD OVERWRITE day ON exchange_rate TYPE string READONLY
    ASSERT string::matches($value, '^[0-9]{4}-[0-9]{2}-[0-9]{2}$');
-- Positive, and at most six places, as the Central Bank publishes and an
-- invoice keeps it (docs/invariants.md 403). The door checks the six too.
-- `math::round` takes one argument here, so six places means a million times
-- the rate is a whole number.
DEFINE FIELD OVERWRITE rate ON exchange_rate TYPE decimal
    ASSERT $value > 0dec AND math::round($value * 1000000dec) = $value * 1000000dec;
-- Typed by a person, or read from the Central Bank (with the invoice, P4).
DEFINE FIELD OVERWRITE source ON exchange_rate TYPE string DEFAULT 'manual'
    ASSERT $value IN ['manual', 'tcmb'];
-- The bank's forex selling rate beside its buying one, kept as it published
-- them; an invoice carries the buying rate (spec 023).
DEFINE FIELD OVERWRITE selling ON exchange_rate TYPE option<decimal>
    ASSERT $value = NONE OR $value > 0dec;
DEFINE FIELD OVERWRITE entered_by ON exchange_rate TYPE string;
DEFINE FIELD OVERWRITE entered_at ON exchange_rate TYPE datetime
    VALUE time::now();

DEFINE INDEX OVERWRITE exchange_rate_day ON exchange_rate FIELDS day;
DEFINE INDEX OVERWRITE exchange_rate_once ON exchange_rate FIELDS currency, day UNIQUE;

-- Where the Central Bank's daily rates are read from (spec 023): one row, the
-- address the workspace gave — none, and nothing is called — with the bulletin
-- last read and what went wrong the last time, `unreachable` or `unreadable`.
DEFINE TABLE OVERWRITE rate_source SCHEMAFULL PERMISSIONS FOR select FULL;
DEFINE FIELD OVERWRITE url ON rate_source TYPE option<string>
    ASSERT $value = NONE OR string::starts_with($value, 'https://');
DEFINE FIELD OVERWRITE set_by ON rate_source TYPE string;
DEFINE FIELD OVERWRITE last_day ON rate_source TYPE option<string>;
DEFINE FIELD OVERWRITE read_at ON rate_source TYPE option<datetime>;
DEFINE FIELD OVERWRITE last_error ON rate_source TYPE option<string>
    ASSERT $value = NONE OR $value IN ['unreachable', 'unreadable'];
