-- What the platform owns inside every tenant database: the people, their
-- sessions, and the codes that let them in.
--
-- People live in the tenant, not above it. A tenant's export carries its
-- people, deleting a tenant deletes them, and a query cannot reach into
-- another tenant's user table because there is no such table in this database.
-- The cost is that the same person working for two tenants has two accounts;
-- the previous system paid the opposite price, with 243 hand-written isolation
-- predicates and 26 of them wrong.

DEFINE TABLE IF NOT EXISTS app_user SCHEMAFULL;

-- Stored lowercase so that "Ahmet@" and "ahmet@" cannot become two accounts.
DEFINE FIELD IF NOT EXISTS email ON app_user TYPE string
    ASSERT string::is_email($value) AND $value = string::lowercase($value);
DEFINE FIELD IF NOT EXISTS name ON app_user TYPE string
    ASSERT string::len(string::trim($value)) > 0;

-- The five roles of ADR 0007, unchanged from the previous system. A customer
-- reading their own results is not a sixth role; the portal is a token.
DEFINE FIELD IF NOT EXISTS role ON app_user TYPE string
    ASSERT $value IN ["owner", "manager", "operator", "accountant", "staff"];

DEFINE FIELD IF NOT EXISTS state ON app_user TYPE string
    ASSERT $value IN ["invited", "active", "disabled"]
    DEFAULT "invited";

-- An argon2id PHC string, or nothing at all: a person who only ever signs in
-- with an e-mail code never has a password to steal.
DEFINE FIELD IF NOT EXISTS password_hash ON app_user TYPE option<string>;

-- Brute force is counted in the database rather than in one process's memory.
-- The previous system's limiter was per process, so a second server doubled
-- every allowance and a restart cleared them all.
DEFINE FIELD IF NOT EXISTS failed_attempts ON app_user TYPE int DEFAULT 0;
DEFINE FIELD IF NOT EXISTS locked_until ON app_user TYPE option<datetime>;

DEFINE FIELD IF NOT EXISTS created_at ON app_user TYPE datetime DEFAULT time::now() READONLY;
DEFINE FIELD IF NOT EXISTS updated_at ON app_user TYPE datetime
    DEFAULT time::now()
    VALUE time::now();
DEFINE FIELD IF NOT EXISTS version ON app_user TYPE int DEFAULT 1;

DEFINE INDEX IF NOT EXISTS app_user_email_unique ON app_user FIELDS email UNIQUE;

-- A tenant without an owner is a tenant nobody can administer. The rule is
-- here rather than in a handler because there are already three ways to change
-- a role and there will be more.
DEFINE EVENT IF NOT EXISTS last_owner_stays ON TABLE app_user
    WHEN ($event = "UPDATE"
            AND (($before.role = "owner" AND $after.role != "owner")
              OR ($before.state = "active" AND $after.state != "active" AND $after.role = "owner")))
        OR ($event = "DELETE" AND $before.role = "owner")
    THEN {
        LET $owners = count(SELECT id FROM app_user WHERE role = "owner" AND state = "active");
        IF $owners < 1 {
            THROW '{"code":"identity.last_owner","field":"role"}'
        };
    };

-- Sessions. The raw token is shown to its owner once and never stored; what
-- stays here is a SHA-256 digest, so a copy of this database is not a ring of
-- working keys.
DEFINE TABLE IF NOT EXISTS session SCHEMAFULL;

DEFINE FIELD IF NOT EXISTS token_hash ON session TYPE string
    ASSERT string::len($value) = 64;
DEFINE FIELD IF NOT EXISTS user ON session TYPE record<app_user>;
-- Who is holding it: a person at a keyboard, an agent acting for that person,
-- or a customer following a link. The audit chain reads this, so it is a field
-- rather than a guess made from the shape of the request.
DEFINE FIELD IF NOT EXISTS kind ON session TYPE string
    ASSERT $value IN ["person", "agent", "portal"]
    DEFAULT "person";
DEFINE FIELD IF NOT EXISTS created_at ON session TYPE datetime DEFAULT time::now() READONLY;
-- Absolute, set once at sign-in. No refresh and no sliding window: at the end
-- of it a person signs in again, which is the behaviour the previous system
-- had and the one thing about its sessions that needed no repair.
DEFINE FIELD IF NOT EXISTS expires_at ON session TYPE datetime;
DEFINE FIELD IF NOT EXISTS last_used_at ON session TYPE option<datetime>;
DEFINE FIELD IF NOT EXISTS revoked_at ON session TYPE option<datetime>;

DEFINE INDEX IF NOT EXISTS session_token_unique ON session FIELDS token_hash UNIQUE;
DEFINE INDEX IF NOT EXISTS session_user ON session FIELDS user;

-- A one-time code sent by e-mail. Hashed like a token, because it is one.
DEFINE TABLE IF NOT EXISTS login_code SCHEMAFULL;

DEFINE FIELD IF NOT EXISTS code_hash ON login_code TYPE string
    ASSERT string::len($value) = 64;
DEFINE FIELD IF NOT EXISTS user ON login_code TYPE record<app_user>;
DEFINE FIELD IF NOT EXISTS created_at ON login_code TYPE datetime DEFAULT time::now() READONLY;
DEFINE FIELD IF NOT EXISTS expires_at ON login_code TYPE datetime;
DEFINE FIELD IF NOT EXISTS attempts ON login_code TYPE int DEFAULT 0;
DEFINE FIELD IF NOT EXISTS used_at ON login_code TYPE option<datetime>;

DEFINE INDEX IF NOT EXISTS login_code_user ON login_code FIELDS user;

-- The audit chain: what was done, by whom, and in what order.
--
-- Append-only in the database rather than by agreement, and hash-linked so that
-- removing or editing an entry is visible rather than silent. The previous
-- system wrote audit rows from 12 places and none of them were linked: an entry
-- could be deleted and nothing would ever say so.
DEFINE TABLE IF NOT EXISTS audit SCHEMAFULL;

DEFINE FIELD IF NOT EXISTS seq ON audit TYPE int READONLY;
DEFINE FIELD IF NOT EXISTS at ON audit TYPE datetime DEFAULT time::now() READONLY;
-- Who is answerable. An agent is never an actor of its own: it carries the
-- session of the person it acts for, and `kind` says that it was an agent.
DEFINE FIELD IF NOT EXISTS actor ON audit TYPE string READONLY;
DEFINE FIELD IF NOT EXISTS actor_email ON audit TYPE string READONLY;
DEFINE FIELD IF NOT EXISTS kind ON audit TYPE string READONLY;
DEFINE FIELD IF NOT EXISTS action ON audit TYPE string READONLY;
DEFINE FIELD IF NOT EXISTS tenant ON audit TYPE string READONLY;
-- What was asked, what it looked like before, and what it looked like after.
-- Flexible on purpose: an audit row that only fits the shapes we thought of
-- today is an audit row that stops being written tomorrow.
DEFINE FIELD IF NOT EXISTS input ON audit TYPE option<object> FLEXIBLE READONLY;
DEFINE FIELD IF NOT EXISTS before ON audit TYPE option<object> FLEXIBLE READONLY;
DEFINE FIELD IF NOT EXISTS after ON audit TYPE option<object> FLEXIBLE READONLY;
DEFINE FIELD IF NOT EXISTS prev_hash ON audit TYPE string READONLY;
DEFINE FIELD IF NOT EXISTS hash ON audit TYPE string
    ASSERT string::len($value) = 64
    READONLY;

DEFINE INDEX IF NOT EXISTS audit_seq_unique ON audit FIELDS seq UNIQUE;
DEFINE INDEX IF NOT EXISTS audit_action ON audit FIELDS action;

-- There is deliberately no SEQUENCE here. A sequence would hand two servers the
-- numbers 5 and 6 while both still saw 4 as the newest entry, and both would
-- link back to it: two chains, one table. The unique index below is what makes
-- the race visible, and the writer reads the head again and tries once more.

-- The table takes entries and gives none back. READONLY fields already refuse
-- a change field by field; this refuses the whole shape of the idea, including
-- a delete, and says so in the product's own error language.
DEFINE EVENT IF NOT EXISTS audit_is_append_only ON TABLE audit
    WHEN $event = "UPDATE" OR $event = "DELETE"
    THEN { THROW '{"code":"audit.append_only"}' };

-- Numbers people read out loud: invoice numbers, sample codes, job references.
--
-- One row per series, and the number is taken by a single statement, so two
-- requests arriving together take two different numbers rather than the same
-- one twice. The previous system counted rows to find the next number, which is
-- correct exactly until two people click at once.
DEFINE TABLE IF NOT EXISTS number_series SCHEMAFULL;

DEFINE FIELD IF NOT EXISTS key ON number_series TYPE string
    ASSERT string::len($value) > 0;
DEFINE FIELD IF NOT EXISTS prefix ON number_series TYPE string DEFAULT "";
DEFINE FIELD IF NOT EXISTS padding ON number_series TYPE int
    ASSERT $value >= 0 AND $value <= 12
    DEFAULT 6;
-- When the count starts again: never, at the turn of the year, or each month.
DEFINE FIELD IF NOT EXISTS reset ON number_series TYPE string
    ASSERT $value IN ["never", "yearly", "monthly"]
    DEFAULT "never";
-- Whether the period appears in the number itself: INV-2026-000001.
DEFINE FIELD IF NOT EXISTS show_period ON number_series TYPE bool DEFAULT false;
-- The period the count belongs to, as the product wrote it.
DEFINE FIELD IF NOT EXISTS period ON number_series TYPE string DEFAULT "";
DEFINE FIELD IF NOT EXISTS next ON number_series TYPE int DEFAULT 0;
DEFINE FIELD IF NOT EXISTS updated_at ON number_series TYPE datetime
    DEFAULT time::now()
    VALUE time::now();

DEFINE INDEX IF NOT EXISTS number_series_key ON number_series FIELDS key UNIQUE;

-- Work that runs without anybody clicking.
--
-- A job is an action on a schedule, so there is no second way to run work: the
-- same registry, the same permission check, the same audit entry, with the
-- machine named as the actor. The lock is a record rather than a process-local
-- mutex, because two servers behind one address is the ordinary case and each
-- of them has its own memory.
DEFINE TABLE IF NOT EXISTS job SCHEMAFULL;

DEFINE FIELD IF NOT EXISTS key ON job TYPE string ASSERT string::len($value) > 0;
-- The action to call and what to pass it. A job that names an action nobody
-- wrote fails loudly on its first run rather than silently for ever.
DEFINE FIELD IF NOT EXISTS action ON job TYPE string;
DEFINE FIELD IF NOT EXISTS input ON job TYPE option<object> FLEXIBLE;
DEFINE FIELD IF NOT EXISTS enabled ON job TYPE bool DEFAULT true;

-- How often: every so many seconds, or at a time of day in the tenant's own
-- timezone. "Daily at eight" means eight where the tenant is.
DEFINE FIELD IF NOT EXISTS schedule ON job TYPE string
    ASSERT $value IN ["every", "daily", "manual"]
    DEFAULT "manual";
DEFINE FIELD IF NOT EXISTS every_seconds ON job TYPE option<int>;
DEFINE FIELD IF NOT EXISTS at_hour ON job TYPE option<int>;
DEFINE FIELD IF NOT EXISTS at_minute ON job TYPE option<int>;

DEFINE FIELD IF NOT EXISTS next_run_at ON job TYPE option<datetime>;
DEFINE FIELD IF NOT EXISTS last_run_at ON job TYPE option<datetime>;
DEFINE FIELD IF NOT EXISTS last_error ON job TYPE option<string>;
DEFINE FIELD IF NOT EXISTS runs ON job TYPE int DEFAULT 0;
DEFINE FIELD IF NOT EXISTS failures ON job TYPE int DEFAULT 0;

-- The lock. `locked_until` is a lease rather than a flag: a server that dies
-- holding a job does not hold it for ever, and nobody has to clear it by hand.
DEFINE FIELD IF NOT EXISTS locked_by ON job TYPE option<string>;
DEFINE FIELD IF NOT EXISTS locked_until ON job TYPE option<datetime>;

DEFINE INDEX IF NOT EXISTS job_key_unique ON job FIELDS key UNIQUE;
DEFINE INDEX IF NOT EXISTS job_due ON job FIELDS next_run_at;

-- Things a person should be told about.
--
-- A bell that fills by itself. The client is told over a stream rather than
-- asking every minute: the previous system polled every sixty seconds, had a
-- webhook registration form that never fired, and had no realtime transport
-- anywhere in its tree.
DEFINE TABLE IF NOT EXISTS notification SCHEMAFULL;

-- Who it is for. A person by id, or everybody holding a role.
DEFINE FIELD IF NOT EXISTS user ON notification TYPE option<string>;
DEFINE FIELD IF NOT EXISTS role ON notification TYPE option<string>;
-- What to say, as a code and its parameters. Never a sentence: the client
-- turns it into words in the language the person reads.
DEFINE FIELD IF NOT EXISTS code ON notification TYPE string;
DEFINE FIELD IF NOT EXISTS params ON notification TYPE option<object> FLEXIBLE;
DEFINE FIELD IF NOT EXISTS level ON notification TYPE string
    ASSERT $value IN ["info", "warning", "danger"]
    DEFAULT "info";
-- Where it points, as a screen name, so the bell can take somebody somewhere.
DEFINE FIELD IF NOT EXISTS link ON notification TYPE option<string>;
-- What raised it, when a rule did.
DEFINE FIELD IF NOT EXISTS rule ON notification TYPE option<string>;
-- What it is about, so the same alert about the same thing is raised once.
DEFINE FIELD IF NOT EXISTS about ON notification TYPE option<string>;
DEFINE FIELD IF NOT EXISTS created_at ON notification TYPE datetime
    DEFAULT time::now()
    READONLY;
DEFINE FIELD IF NOT EXISTS read_at ON notification TYPE option<datetime>;

DEFINE INDEX IF NOT EXISTS notification_user ON notification FIELDS user;
DEFINE INDEX IF NOT EXISTS notification_once ON notification FIELDS rule, about UNIQUE;

-- The rules that raise them.
--
-- Rows, not code. The previous system had nineteen blocks of SQL written into
-- its source, so changing a threshold meant a release. A rule here is a query
-- that returns rows and a code to say about each one; an owner can add, change
-- or switch one off without anybody rebuilding anything.
DEFINE TABLE IF NOT EXISTS alert_rule SCHEMAFULL;

DEFINE FIELD IF NOT EXISTS key ON alert_rule TYPE string ASSERT string::len($value) > 0;
DEFINE FIELD IF NOT EXISTS name ON alert_rule TYPE string;
-- A read that returns rows. Each row becomes one notification, and the row's
-- own fields fill the parameters of the message.
DEFINE FIELD IF NOT EXISTS query ON alert_rule TYPE string
    ASSERT string::starts_with(string::uppercase(string::trim($value)), "SELECT");
DEFINE FIELD IF NOT EXISTS code ON alert_rule TYPE string;
DEFINE FIELD IF NOT EXISTS level ON alert_rule TYPE string
    ASSERT $value IN ["info", "warning", "danger"]
    DEFAULT "warning";
DEFINE FIELD IF NOT EXISTS role ON alert_rule TYPE option<string>;
DEFINE FIELD IF NOT EXISTS link ON alert_rule TYPE option<string>;
DEFINE FIELD IF NOT EXISTS enabled ON alert_rule TYPE bool DEFAULT true;
DEFINE FIELD IF NOT EXISTS created_at ON alert_rule TYPE datetime DEFAULT time::now() READONLY;
DEFINE FIELD IF NOT EXISTS updated_at ON alert_rule TYPE datetime
    DEFAULT time::now()
    VALUE time::now();

DEFINE INDEX IF NOT EXISTS alert_rule_key_unique ON alert_rule FIELDS key UNIQUE;

-- Files, and the rows that remember them.
--
-- The bytes live in a store (a folder, or a bucket); the row says what they
-- are, what they belong to and how long they have to be kept. A tenant's
-- export carries both, and deleting a tenant takes both, or neither promise is
-- true.
DEFINE TABLE IF NOT EXISTS attachment SCHEMAFULL;

DEFINE FIELD IF NOT EXISTS key ON attachment TYPE string ASSERT string::len($value) > 0;
DEFINE FIELD IF NOT EXISTS name ON attachment TYPE string
    ASSERT string::len(string::trim($value)) > 0;
DEFINE FIELD IF NOT EXISTS content_type ON attachment TYPE string DEFAULT "application/octet-stream";
DEFINE FIELD IF NOT EXISTS size ON attachment TYPE int ASSERT $value >= 0;
-- What was written, so that what is read back can be checked against it.
DEFINE FIELD IF NOT EXISTS checksum ON attachment TYPE string
    ASSERT string::len($value) = 64;
DEFINE FIELD IF NOT EXISTS about ON attachment TYPE option<string>;
-- How long it has to be kept (ADR 0007). A laboratory report is not a profile
-- picture, and the answer belongs to the file rather than to whoever is
-- clearing space in a hurry.
DEFINE FIELD IF NOT EXISTS retention ON attachment TYPE string
    ASSERT $value IN ["ordinary", "regulated", "scratch"]
    DEFAULT "ordinary";
DEFINE FIELD IF NOT EXISTS created_at ON attachment TYPE datetime DEFAULT time::now() READONLY;
DEFINE FIELD IF NOT EXISTS created_by ON attachment TYPE string READONLY;

DEFINE INDEX IF NOT EXISTS attachment_about ON attachment FIELDS about;
DEFINE INDEX IF NOT EXISTS attachment_key_unique ON attachment FIELDS key UNIQUE;
