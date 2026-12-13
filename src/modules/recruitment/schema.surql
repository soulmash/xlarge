-- recruitment, schema version 11 (spec 119, spec 178 C46, spec 199, spec 201): job openings,
-- the applicants for them moved through the company's stages one at a time, hired once into a
-- staff card; and how long an applicant is kept once their opening closed.
--
-- Applying this twice must change nothing. Every definition is OVERWRITE.

-- ───────────────────────────── openings ─────────────────────────────
DEFINE TABLE OVERWRITE job_opening SCHEMAFULL PERMISSIONS FOR select, create, update, delete WHERE (company ?? type::record('company', 'the')) IN $auth.companies;
DEFINE FIELD OVERWRITE company ON job_opening TYPE record<company>
    DEFAULT type::record('company', 'the')
    VALUE $before.company ?? $value ?? type::record('company', 'the');
DEFINE FIELD OVERWRITE code ON job_opening TYPE string READONLY;
DEFINE INDEX OVERWRITE job_opening_code ON job_opening FIELDS company, code UNIQUE;
DEFINE FIELD OVERWRITE title ON job_opening TYPE string
    ASSERT string::len($value) > 0 AND string::len($value) <= 200;
-- The department and the position, by their codes, through their doors.
DEFINE FIELD OVERWRITE department ON job_opening TYPE option<string>;
DEFINE FIELD OVERWRITE position ON job_opening TYPE option<string>;
DEFINE FIELD OVERWRITE sought ON job_opening TYPE int ASSERT $value >= 1 AND $value <= 1000;
DEFINE FIELD OVERWRITE hired ON job_opening TYPE int DEFAULT 0 ASSERT $value >= 0;
DEFINE FIELD OVERWRITE description ON job_opening TYPE option<string>
    ASSERT $value = NONE OR string::len($value) <= 4000;
-- The local part of the address a mail to this opening lands on. The
-- mailbox's domain, when one is kept, completes it. Taken away from the
-- alias list when the opening closes; the part stays so the screen can
-- still say what it was.
DEFINE FIELD OVERWRITE alias ON job_opening TYPE option<string>
    ASSERT $value = NONE OR (string::len($value) > 0 AND string::len($value) <= 64);
DEFINE FIELD OVERWRITE state ON job_opening TYPE string DEFAULT 'open'
    ASSERT $value IN ['open', 'closed'];
-- The day it closed, which an applicant's keeping counts from.
DEFINE FIELD OVERWRITE closed_on ON job_opening TYPE option<string>;
DEFINE FIELD OVERWRITE created_by ON job_opening TYPE record<app_user> READONLY;
DEFINE FIELD OVERWRITE created_at ON job_opening TYPE datetime DEFAULT time::now() READONLY;
DEFINE FIELD OVERWRITE version ON job_opening TYPE int DEFAULT 1;
DEFINE INDEX OVERWRITE job_opening_state ON job_opening FIELDS state;
DEFINE EVENT OVERWRITE job_opening_version_moves ON TABLE job_opening
    WHEN $event = "UPDATE" AND $after.version != $before.version + 1
    THEN { THROW '{"code":"recruitment.stale","field":"version"}' };
DEFINE EVENT OVERWRITE job_opening_is_kept ON TABLE job_opening
    WHEN $event = "DELETE"
    THEN { THROW '{"code":"recruitment.kept"}' };
-- Closed with its day, open without one; never more hired than sought.
DEFINE EVENT OVERWRITE job_opening_closing_is_one_act ON TABLE job_opening
    WHEN $event IN ["CREATE", "UPDATE"]
    THEN {
        IF ($after.state = 'closed') != ($after.closed_on != NONE) {
            THROW '{"code":"recruitment.closing_is_one_act","field":"state"}'
        };
        IF $after.hired > $after.sought {
            THROW '{"code":"recruitment.filled","field":"sought"}'
        };
    };

-- ────────────────────────────── stages ──────────────────────────────
--
-- The company's stages, keyed by a short key; sown applied, screening,
-- interview, offer (open), hired and rejected; the owner renames, reorders
-- and adds open ones and puts them away.
DEFINE TABLE OVERWRITE recruitment_stage SCHEMAFULL PERMISSIONS FOR select, create, update, delete WHERE (company ?? type::record('company', 'the')) IN $auth.companies;
DEFINE FIELD OVERWRITE company ON recruitment_stage TYPE record<company>
    DEFAULT type::record('company', 'the')
    VALUE $before.company ?? $value ?? type::record('company', 'the');
DEFINE FIELD OVERWRITE kind ON recruitment_stage TYPE string READONLY
    ASSERT $value IN ['open', 'hired', 'rejected'];
-- A name of the owner's; none means the dictionary's word for the key.
DEFINE FIELD OVERWRITE name ON recruitment_stage TYPE option<string>
    ASSERT $value = NONE OR (string::len($value) > 0 AND string::len($value) <= 60);
DEFINE FIELD OVERWRITE position ON recruitment_stage TYPE int;
DEFINE FIELD OVERWRITE archived ON recruitment_stage TYPE bool DEFAULT false;
DEFINE FIELD OVERWRITE version ON recruitment_stage TYPE int DEFAULT 1;
DEFINE EVENT OVERWRITE recruitment_stage_version_moves ON TABLE recruitment_stage
    WHEN $event = "UPDATE" AND $after.version != $before.version + 1
    THEN { THROW '{"code":"recruitment.stale","field":"version"}' };
DEFINE EVENT OVERWRITE recruitment_stage_is_kept ON TABLE recruitment_stage
    WHEN $event = "DELETE"
    THEN { THROW '{"code":"recruitment.kept"}' };

-- ───────────────────────────── applicants ─────────────────────────────
DEFINE TABLE OVERWRITE applicant SCHEMAFULL PERMISSIONS FOR select, create, update, delete WHERE (company ?? type::record('company', 'the')) IN $auth.companies;
DEFINE FIELD OVERWRITE company ON applicant TYPE record<company>
    DEFAULT type::record('company', 'the')
    VALUE $before.company ?? $value ?? type::record('company', 'the');
DEFINE FIELD OVERWRITE opening ON applicant TYPE record<job_opening> READONLY
    ASSERT record::exists($value);
DEFINE FIELD OVERWRITE name ON applicant TYPE string
    ASSERT string::len($value) > 0 AND string::len($value) <= 200;
DEFINE FIELD OVERWRITE email ON applicant TYPE option<string>
    ASSERT $value = NONE OR (string::len($value) <= 254 AND string::is_email($value));
DEFINE FIELD OVERWRITE phone ON applicant TYPE option<string>
    ASSERT $value = NONE OR string::matches($value, '^[0-9+() .-]{3,32}$');
DEFINE FIELD OVERWRITE notes ON applicant TYPE option<string>
    ASSERT $value = NONE OR string::len($value) <= 4000;
-- The CV: an attachment of the platform's about the applicant, by its id.
DEFINE FIELD OVERWRITE cv ON applicant TYPE option<string>;
DEFINE FIELD OVERWRITE stage ON applicant TYPE record<recruitment_stage>
    ASSERT record::exists($value);
DEFINE FIELD OVERWRITE reason ON applicant TYPE option<string>
    ASSERT $value = NONE OR string::len($value) <= 2000;
-- The guard of a hire: set at the version read before the card is made, so
-- two at once leave one card.
DEFINE FIELD OVERWRITE hiring ON applicant TYPE bool DEFAULT false;
-- The staff card the hire wrote, by id, through employees' door.
DEFINE FIELD OVERWRITE card ON applicant TYPE option<string>;
DEFINE FIELD OVERWRITE erased ON applicant TYPE bool DEFAULT false;
-- The day it was rejected, which its keeping counts from (yerly-tech,
-- 2026-10-14: the Board's decision 2021/670, the purpose ends with the
-- rejection).
DEFINE FIELD OVERWRITE rejected_on ON applicant TYPE option<string>;
-- The applicant's own consent to be kept for later openings, past the
-- keeping: the day it was given and how; and the day it was withdrawn. No
-- consent, no pool.
DEFINE FIELD OVERWRITE pool_consent_on ON applicant TYPE option<string>;
DEFINE FIELD OVERWRITE pool_consent_how ON applicant TYPE option<string>
    ASSERT $value = NONE OR string::len($value) <= 500;
DEFINE FIELD OVERWRITE pool_withdrawn_on ON applicant TYPE option<string>;
DEFINE FIELD OVERWRITE created_by ON applicant TYPE record<app_user> READONLY;
DEFINE FIELD OVERWRITE created_at ON applicant TYPE datetime DEFAULT time::now() READONLY;
DEFINE FIELD OVERWRITE version ON applicant TYPE int DEFAULT 1;
DEFINE INDEX OVERWRITE applicant_opening ON applicant FIELDS opening;
DEFINE EVENT OVERWRITE applicant_version_moves ON TABLE applicant
    WHEN $event = "UPDATE" AND $after.version != $before.version + 1
    THEN { THROW '{"code":"recruitment.stale","field":"version"}' };
DEFINE EVENT OVERWRITE applicant_is_kept ON TABLE applicant
    WHEN $event = "DELETE"
    THEN { THROW '{"code":"recruitment.kept"}' };
-- Hired once: a card written is never taken off or replaced.
DEFINE EVENT OVERWRITE applicant_is_hired_once ON TABLE applicant
    WHEN $event = "UPDATE" AND $before.card != NONE AND $after.card != $before.card
    THEN { THROW '{"code":"recruitment.hired_already","field":"card"}' };

-- Each move, as it was made: from where, to where, by whom and when. Never
-- changed or deleted.
DEFINE TABLE OVERWRITE applicant_move SCHEMAFULL PERMISSIONS FOR select, create, update, delete WHERE (company ?? type::record('company', 'the')) IN $auth.companies;
DEFINE FIELD OVERWRITE company ON applicant_move TYPE record<company>
    DEFAULT type::record('company', 'the')
    VALUE $before.company ?? $value ?? type::record('company', 'the');
DEFINE FIELD OVERWRITE applicant ON applicant_move TYPE record<applicant> READONLY;
DEFINE FIELD OVERWRITE from_stage ON applicant_move TYPE option<record<recruitment_stage>> READONLY;
DEFINE FIELD OVERWRITE to_stage ON applicant_move TYPE record<recruitment_stage> READONLY;
DEFINE FIELD OVERWRITE by ON applicant_move TYPE record<app_user> READONLY;
DEFINE FIELD OVERWRITE at ON applicant_move TYPE datetime DEFAULT time::now() READONLY;
DEFINE INDEX OVERWRITE applicant_move_applicant ON applicant_move FIELDS applicant;
DEFINE EVENT OVERWRITE applicant_move_is_kept ON TABLE applicant_move
    WHEN $event = "DELETE" OR ($event = "UPDATE" AND (
         $before.company != NONE OR $after.company != type::record('company', 'the')
         OR $after.applicant != $before.applicant OR $after.from_stage != $before.from_stage
         OR $after.to_stage != $before.to_stage OR $after.by != $before.by
         OR $after.at != $before.at))
    THEN { THROW '{"code":"recruitment.kept"}' };

-- ───────────────────────────── keeping ─────────────────────────────
--
-- How many days an applicant is kept once their opening closed, before the
-- nightly sweep erases them: 30 days unless the owner says fewer (decided
-- 2026-10-14); longer only with the applicant's consent.
DEFINE TABLE OVERWRITE recruitment_settings SCHEMAFULL PERMISSIONS FOR select, create, update, delete WHERE (company ?? type::record('company', 'the')) IN $auth.companies;
DEFINE FIELD OVERWRITE company ON recruitment_settings TYPE record<company>
    DEFAULT type::record('company', 'the')
    VALUE $before.company ?? $value ?? type::record('company', 'the');
DEFINE FIELD OVERWRITE keep_days ON recruitment_settings TYPE int DEFAULT 30
    ASSERT $value >= 1 AND $value <= 30;
DEFINE FIELD OVERWRITE version ON recruitment_settings TYPE int DEFAULT 1;
DEFINE EVENT OVERWRITE recruitment_settings_version_moves ON TABLE recruitment_settings
    WHEN $event = "UPDATE" AND $after.version != $before.version + 1
    THEN { THROW '{"code":"recruitment.stale","field":"version"}' };

-- ────────────────────────────── skills ──────────────────────────────
--
-- What an applicant can do (spec 178), drawn from the employees module's
-- own skill catalogue. A hire's skills are entered again on their card;
-- this is the candidate's answer at the time they applied.
DEFINE TABLE OVERWRITE applicant_skill SCHEMAFULL PERMISSIONS FOR select, create, update, delete WHERE (company ?? type::record('company', 'the')) IN $auth.companies;
DEFINE FIELD OVERWRITE company ON applicant_skill TYPE record<company>
    DEFAULT type::record('company', 'the')
    VALUE $before.company ?? $value ?? type::record('company', 'the');
DEFINE FIELD OVERWRITE applicant ON applicant_skill TYPE record<applicant> READONLY
    ASSERT record::exists($value);
DEFINE FIELD OVERWRITE skill ON applicant_skill TYPE record<skill> READONLY
    ASSERT record::exists($value);
DEFINE FIELD OVERWRITE level ON applicant_skill TYPE int DEFAULT 3
    ASSERT $value >= 1 AND $value <= 5;
DEFINE FIELD OVERWRITE note ON applicant_skill TYPE option<string>
    ASSERT $value = NONE OR string::len($value) <= 1000;
DEFINE FIELD OVERWRITE created_at ON applicant_skill TYPE datetime DEFAULT time::now() READONLY;
DEFINE FIELD OVERWRITE version ON applicant_skill TYPE int DEFAULT 1;
DEFINE FIELD OVERWRITE held ON applicant_skill
    VALUE string::concat(record::id(applicant), ':', record::id(skill));
DEFINE INDEX OVERWRITE applicant_skill_held ON applicant_skill FIELDS held UNIQUE;
DEFINE INDEX OVERWRITE applicant_skill_applicant ON applicant_skill FIELDS applicant;
DEFINE EVENT OVERWRITE applicant_skill_version_moves ON TABLE applicant_skill
    WHEN $event = "UPDATE" AND $after.version != $before.version + 1
    THEN { THROW '{"code":"recruitment.stale","field":"version"}' };

-- ───────────────────────── depth (spec 178, C46) ─────────────────────────
--
-- A source, a tag and a degree are catalogues. An opening names the people
-- who interview for it. An interview is a time on the calendar. Each of
-- those people rates one interview once. Money is whole minor currency units.

DEFINE TABLE OVERWRITE applicant_source SCHEMAFULL PERMISSIONS FOR select, create, update, delete WHERE (company ?? type::record('company', 'the')) IN $auth.companies;
DEFINE FIELD OVERWRITE company ON applicant_source TYPE record<company>
    DEFAULT type::record('company', 'the')
    VALUE $before.company ?? $value ?? type::record('company', 'the');
DEFINE FIELD OVERWRITE name ON applicant_source TYPE string
    VALUE string::trim($value)
    ASSERT string::len($value) > 0 AND string::len($value) <= 80;
DEFINE FIELD OVERWRITE name_key ON applicant_source VALUE fn::fold_key(name);
DEFINE INDEX OVERWRITE applicant_source_name ON applicant_source FIELDS company, name_key UNIQUE;
DEFINE FIELD OVERWRITE archived ON applicant_source TYPE bool DEFAULT false;
DEFINE FIELD OVERWRITE version ON applicant_source TYPE int DEFAULT 1;
DEFINE EVENT OVERWRITE applicant_source_version_moves ON TABLE applicant_source
    WHEN $event = "UPDATE" AND $after.version != $before.version + 1
    THEN { THROW '{"code":"recruitment.stale","field":"version"}' };
DEFINE EVENT OVERWRITE applicant_source_is_kept ON TABLE applicant_source
    WHEN $event = "DELETE"
    THEN { THROW '{"code":"recruitment.kept"}' };

DEFINE TABLE OVERWRITE applicant_tag SCHEMAFULL PERMISSIONS FOR select, create, update, delete WHERE (company ?? type::record('company', 'the')) IN $auth.companies;
DEFINE FIELD OVERWRITE company ON applicant_tag TYPE record<company>
    DEFAULT type::record('company', 'the')
    VALUE $before.company ?? $value ?? type::record('company', 'the');
DEFINE FIELD OVERWRITE name ON applicant_tag TYPE string
    VALUE string::trim($value)
    ASSERT string::len($value) > 0 AND string::len($value) <= 80;
DEFINE FIELD OVERWRITE name_key ON applicant_tag VALUE fn::fold_key(name);
DEFINE INDEX OVERWRITE applicant_tag_name ON applicant_tag FIELDS company, name_key UNIQUE;
DEFINE FIELD OVERWRITE archived ON applicant_tag TYPE bool DEFAULT false;
DEFINE FIELD OVERWRITE version ON applicant_tag TYPE int DEFAULT 1;
DEFINE EVENT OVERWRITE applicant_tag_version_moves ON TABLE applicant_tag
    WHEN $event = "UPDATE" AND $after.version != $before.version + 1
    THEN { THROW '{"code":"recruitment.stale","field":"version"}' };
DEFINE EVENT OVERWRITE applicant_tag_is_kept ON TABLE applicant_tag
    WHEN $event = "DELETE"
    THEN { THROW '{"code":"recruitment.kept"}' };

DEFINE TABLE OVERWRITE applicant_degree SCHEMAFULL PERMISSIONS FOR select, create, update, delete WHERE (company ?? type::record('company', 'the')) IN $auth.companies;
DEFINE FIELD OVERWRITE company ON applicant_degree TYPE record<company>
    DEFAULT type::record('company', 'the')
    VALUE $before.company ?? $value ?? type::record('company', 'the');
DEFINE FIELD OVERWRITE name ON applicant_degree TYPE string
    VALUE string::trim($value)
    ASSERT string::len($value) > 0 AND string::len($value) <= 80;
DEFINE FIELD OVERWRITE name_key ON applicant_degree VALUE fn::fold_key(name);
DEFINE INDEX OVERWRITE applicant_degree_name ON applicant_degree FIELDS company, name_key UNIQUE;
DEFINE FIELD OVERWRITE archived ON applicant_degree TYPE bool DEFAULT false;
DEFINE FIELD OVERWRITE version ON applicant_degree TYPE int DEFAULT 1;
DEFINE EVENT OVERWRITE applicant_degree_version_moves ON TABLE applicant_degree
    WHEN $event = "UPDATE" AND $after.version != $before.version + 1
    THEN { THROW '{"code":"recruitment.stale","field":"version"}' };
DEFINE EVENT OVERWRITE applicant_degree_is_kept ON TABLE applicant_degree
    WHEN $event = "DELETE"
    THEN { THROW '{"code":"recruitment.kept"}' };

DEFINE FIELD OVERWRITE source ON applicant TYPE option<record<applicant_source>>
    ASSERT $value = NONE OR record::exists($value);
DEFINE FIELD OVERWRITE degree ON applicant TYPE option<record<applicant_degree>>
    ASSERT $value = NONE OR record::exists($value);
DEFINE FIELD OVERWRITE expected_kurus ON applicant TYPE option<int>
    ASSERT $value = NONE OR $value >= 0;
DEFINE FIELD OVERWRITE offered_kurus ON applicant TYPE option<int>
    ASSERT $value = NONE OR $value >= 0;

DEFINE TABLE OVERWRITE applicant_tag_link SCHEMAFULL PERMISSIONS FOR select, create, update, delete WHERE (company ?? type::record('company', 'the')) IN $auth.companies;
DEFINE FIELD OVERWRITE company ON applicant_tag_link TYPE record<company>
    DEFAULT type::record('company', 'the')
    VALUE $before.company ?? $value ?? type::record('company', 'the');
DEFINE FIELD OVERWRITE applicant ON applicant_tag_link TYPE record<applicant>
    ASSERT record::exists($value);
DEFINE FIELD OVERWRITE tag ON applicant_tag_link TYPE record<applicant_tag>
    ASSERT record::exists($value) AND $value.archived = false;
DEFINE INDEX OVERWRITE applicant_tag_link_once ON applicant_tag_link FIELDS applicant, tag UNIQUE;

DEFINE TABLE OVERWRITE job_interviewer SCHEMAFULL PERMISSIONS FOR select, create, update, delete WHERE (company ?? type::record('company', 'the')) IN $auth.companies;
DEFINE FIELD OVERWRITE company ON job_interviewer TYPE record<company>
    DEFAULT type::record('company', 'the')
    VALUE $before.company ?? $value ?? type::record('company', 'the');
DEFINE FIELD OVERWRITE opening ON job_interviewer TYPE record<job_opening>
    ASSERT record::exists($value);
DEFINE FIELD OVERWRITE employee ON job_interviewer TYPE record<employees>
    ASSERT record::exists($value);
DEFINE INDEX OVERWRITE job_interviewer_once ON job_interviewer FIELDS opening, employee UNIQUE;

DEFINE TABLE OVERWRITE interview SCHEMAFULL PERMISSIONS FOR select, create, update, delete WHERE (company ?? type::record('company', 'the')) IN $auth.companies;
DEFINE FIELD OVERWRITE company ON interview TYPE record<company>
    DEFAULT type::record('company', 'the')
    VALUE $before.company ?? $value ?? type::record('company', 'the');
DEFINE FIELD OVERWRITE applicant ON interview TYPE record<applicant>
    ASSERT record::exists($value);
DEFINE FIELD OVERWRITE opening ON interview TYPE record<job_opening>
    ASSERT record::exists($value);
DEFINE FIELD OVERWRITE day ON interview TYPE string ASSERT string::len($value) = 10;
DEFINE FIELD OVERWRITE starts_at ON interview TYPE datetime;
DEFINE FIELD OVERWRITE ends_at ON interview TYPE datetime;
DEFINE FIELD OVERWRITE note ON interview TYPE option<string>
    ASSERT $value = NONE OR string::len($value) <= 2000;
DEFINE FIELD OVERWRITE version ON interview TYPE int DEFAULT 1;
DEFINE INDEX OVERWRITE interview_day ON interview FIELDS day;
DEFINE EVENT OVERWRITE interview_version_moves ON TABLE interview
    WHEN $event = "UPDATE" AND $after.version != $before.version + 1
    THEN { THROW '{"code":"recruitment.stale","field":"version"}' };
DEFINE EVENT OVERWRITE interview_ends_after_it_starts ON TABLE interview
    WHEN $event IN ["CREATE", "UPDATE"] AND $after.ends_at <= $after.starts_at
    THEN { THROW '{"code":"recruitment.interview_span","field":"ends"}' };
DEFINE EVENT OVERWRITE interview_is_kept ON TABLE interview
    WHEN $event = "DELETE"
    THEN { THROW '{"code":"recruitment.kept"}' };

DEFINE TABLE OVERWRITE interview_rating SCHEMAFULL PERMISSIONS FOR select, create, update, delete WHERE (company ?? type::record('company', 'the')) IN $auth.companies;
DEFINE FIELD OVERWRITE company ON interview_rating TYPE record<company>
    DEFAULT type::record('company', 'the')
    VALUE $before.company ?? $value ?? type::record('company', 'the');
DEFINE FIELD OVERWRITE interview ON interview_rating TYPE record<interview>
    ASSERT record::exists($value);
DEFINE FIELD OVERWRITE employee ON interview_rating TYPE record<employees>
    ASSERT record::exists($value);
DEFINE FIELD OVERWRITE rating ON interview_rating TYPE int
    ASSERT $value >= 1 AND $value <= 5;
DEFINE FIELD OVERWRITE note ON interview_rating TYPE option<string>
    ASSERT $value = NONE OR string::len($value) <= 1000;
DEFINE FIELD OVERWRITE version ON interview_rating TYPE int DEFAULT 1;
DEFINE INDEX OVERWRITE interview_rating_once ON interview_rating FIELDS interview, employee UNIQUE;
DEFINE EVENT OVERWRITE interview_rating_version_moves ON TABLE interview_rating
    WHEN $event = "UPDATE" AND $after.version != $before.version + 1
    THEN { THROW '{"code":"recruitment.stale","field":"version"}' };
DEFINE EVENT OVERWRITE interview_rating_is_kept ON TABLE interview_rating
    WHEN $event = "DELETE"
    THEN { THROW '{"code":"recruitment.kept"}' };

-- recruitment, schema version 6 (spec 178, C46/B38): a survey on an
-- opening, tied to the stage entering which it is sent, its answers scored
-- and the score kept on the applicant. A link is one per applicant and
-- opening; only its digest is kept, and a survey may be answered once.

DEFINE TABLE OVERWRITE opening_survey SCHEMAFULL PERMISSIONS FOR select, create, update, delete WHERE (company ?? type::record('company', 'the')) IN $auth.companies;
DEFINE FIELD OVERWRITE company ON opening_survey TYPE record<company>
    DEFAULT type::record('company', 'the')
    VALUE $before.company ?? $value ?? type::record('company', 'the');
DEFINE FIELD OVERWRITE opening ON opening_survey TYPE record<job_opening> READONLY
    ASSERT record::exists($value);
DEFINE FIELD OVERWRITE title ON opening_survey TYPE string
    VALUE string::trim($value) ASSERT string::len($value) > 0;
-- The stage entering which the survey is sent to that applicant; none means
-- it is only sent by hand.
DEFINE FIELD OVERWRITE stage ON opening_survey TYPE option<record<recruitment_stage>>
    ASSERT $value = NONE OR record::exists($value);
DEFINE FIELD OVERWRITE questions ON opening_survey TYPE array<object> DEFAULT [];
DEFINE FIELD OVERWRITE questions.* ON opening_survey TYPE object;
DEFINE FIELD OVERWRITE questions.*.id ON opening_survey TYPE string;
DEFINE FIELD OVERWRITE questions.*.text ON opening_survey TYPE string;
DEFINE FIELD OVERWRITE questions.*.kind ON opening_survey TYPE string
    ASSERT $value IN ['choice', 'text'];
DEFINE FIELD OVERWRITE questions.*.options ON opening_survey TYPE array<string> DEFAULT [];
DEFINE FIELD OVERWRITE questions.*.after ON opening_survey TYPE string DEFAULT '';
DEFINE FIELD OVERWRITE questions.*.when ON opening_survey TYPE string DEFAULT '';
DEFINE FIELD OVERWRITE questions.*.points ON opening_survey TYPE int DEFAULT 0;
DEFINE FIELD OVERWRITE questions.*.correct ON opening_survey TYPE string DEFAULT '';
DEFINE FIELD OVERWRITE pass_score ON opening_survey TYPE int DEFAULT 0 ASSERT $value >= 0;
DEFINE FIELD OVERWRITE created_by ON opening_survey TYPE option<record<app_user>> READONLY
    ASSERT $value = NONE OR record::exists($value);
DEFINE FIELD OVERWRITE created_at ON opening_survey TYPE datetime DEFAULT time::now() READONLY;
DEFINE FIELD OVERWRITE version ON opening_survey TYPE int DEFAULT 1;
DEFINE INDEX OVERWRITE opening_survey_of ON opening_survey FIELDS opening UNIQUE;
DEFINE EVENT OVERWRITE opening_survey_version_moves ON TABLE opening_survey
    WHEN $event = "UPDATE" AND $after.version != $before.version + 1
    THEN { THROW '{"code":"recruitment.stale","field":"version"}' };
DEFINE EVENT OVERWRITE opening_survey_is_kept ON TABLE opening_survey
    WHEN $event = "DELETE" THEN { THROW '{"code":"recruitment.kept"}' };

DEFINE TABLE OVERWRITE applicant_survey SCHEMAFULL PERMISSIONS FOR select, create, update, delete WHERE (company ?? type::record('company', 'the')) IN $auth.companies;
DEFINE FIELD OVERWRITE company ON applicant_survey TYPE record<company>
    DEFAULT type::record('company', 'the')
    VALUE $before.company ?? $value ?? type::record('company', 'the');
DEFINE FIELD OVERWRITE applicant ON applicant_survey TYPE record<applicant> READONLY
    ASSERT record::exists($value);
DEFINE FIELD OVERWRITE survey ON applicant_survey TYPE record<opening_survey> READONLY
    ASSERT record::exists($value);
-- The stage the survey was tied to when this link was sent.
DEFINE FIELD OVERWRITE stage ON applicant_survey TYPE option<record<recruitment_stage>>
    ASSERT $value = NONE OR record::exists($value);
DEFINE FIELD OVERWRITE link_hash ON applicant_survey TYPE string
    ASSERT string::len($value) > 0;
DEFINE FIELD OVERWRITE sent_at ON applicant_survey TYPE datetime DEFAULT time::now();
DEFINE FIELD OVERWRITE expires_at ON applicant_survey TYPE datetime;
DEFINE FIELD OVERWRITE sent_to ON applicant_survey TYPE option<string>
    VALUE IF $value = NONE OR string::len(string::trim($value)) = 0 THEN NONE
          ELSE string::trim($value) END;
-- The questions and the pass score as they were when this link was sent
-- (schema version 8). A later edit of the opening's survey does not change
-- an open link. A link sent before this field has none, and is scored from
-- the survey it still points at. No row is rewritten.
DEFINE FIELD OVERWRITE asked ON applicant_survey TYPE option<array<object>>;
DEFINE FIELD OVERWRITE asked.* ON applicant_survey TYPE object;
DEFINE FIELD OVERWRITE asked.*.id ON applicant_survey TYPE string;
DEFINE FIELD OVERWRITE asked.*.text ON applicant_survey TYPE string;
DEFINE FIELD OVERWRITE asked.*.kind ON applicant_survey TYPE string
    ASSERT $value IN ['choice', 'text'];
DEFINE FIELD OVERWRITE asked.*.options ON applicant_survey TYPE array<string> DEFAULT [];
DEFINE FIELD OVERWRITE asked.*.after ON applicant_survey TYPE string DEFAULT '';
DEFINE FIELD OVERWRITE asked.*.when ON applicant_survey TYPE string DEFAULT '';
DEFINE FIELD OVERWRITE asked.*.points ON applicant_survey TYPE int DEFAULT 0;
DEFINE FIELD OVERWRITE asked.*.correct ON applicant_survey TYPE string DEFAULT '';
DEFINE FIELD OVERWRITE pass_asked ON applicant_survey TYPE option<int>
    ASSERT $value = NONE OR $value >= 0;
DEFINE FIELD OVERWRITE answered_at ON applicant_survey TYPE option<datetime>;
DEFINE FIELD OVERWRITE score ON applicant_survey TYPE option<int> ASSERT $value = NONE OR $value >= 0;
DEFINE FIELD OVERWRITE passed ON applicant_survey TYPE option<bool>;
DEFINE FIELD OVERWRITE version ON applicant_survey TYPE int DEFAULT 1;
DEFINE INDEX OVERWRITE applicant_survey_token ON applicant_survey FIELDS link_hash UNIQUE;
DEFINE INDEX OVERWRITE applicant_survey_once ON applicant_survey FIELDS applicant, survey UNIQUE;
DEFINE EVENT OVERWRITE applicant_survey_version_moves ON TABLE applicant_survey
    WHEN $event = "UPDATE" AND $after.version != $before.version + 1
    THEN { THROW '{"code":"recruitment.stale","field":"version"}' };
DEFINE EVENT OVERWRITE applicant_survey_is_kept ON TABLE applicant_survey
    WHEN $event = "DELETE" THEN { THROW '{"code":"recruitment.kept"}' };

DEFINE FIELD OVERWRITE survey_score ON applicant TYPE option<int>
    ASSERT $value = NONE OR $value >= 0;
DEFINE FIELD OVERWRITE survey_passed ON applicant TYPE option<bool>;
DEFINE FIELD OVERWRITE survey_answered_at ON applicant TYPE option<datetime>;

-- A reply written on an applicant and sent back to the address they wrote
-- from. Its history stays for anonymous counts; erasure alone clears the body.
DEFINE TABLE OVERWRITE applicant_reply SCHEMAFULL PERMISSIONS FOR select, create, update, delete WHERE (company ?? type::record('company', 'the')) IN $auth.companies;
DEFINE FIELD OVERWRITE company ON applicant_reply TYPE record<company>
    DEFAULT type::record('company', 'the')
    VALUE $before.company ?? $value ?? type::record('company', 'the');
DEFINE FIELD OVERWRITE applicant ON applicant_reply TYPE record<applicant> READONLY
    ASSERT record::exists($value);
DEFINE FIELD OVERWRITE body ON applicant_reply TYPE option<string>
    ASSERT $value = NONE OR (string::len($value) > 0 AND string::len($value) <= 8000);
DEFINE FIELD OVERWRITE by ON applicant_reply TYPE record<app_user> READONLY;
DEFINE FIELD OVERWRITE at ON applicant_reply TYPE datetime DEFAULT time::now() READONLY;
DEFINE INDEX OVERWRITE applicant_reply_applicant ON applicant_reply FIELDS applicant;
DEFINE EVENT OVERWRITE applicant_reply_is_kept ON TABLE applicant_reply
    WHEN $event = "DELETE" OR ($event = "UPDATE" AND (
         ($before.company != NONE AND $after.company != $before.company)
         OR ($before.company = NONE AND $after.company != type::record('company', 'the'))
         OR $after.applicant != $before.applicant
         OR ($after.body != $before.body AND $after.body != NONE)
         OR $after.by != $before.by OR $after.at != $before.at))
    THEN { THROW '{"code":"recruitment.kept"}' };

-- spec 199: rows written before the company wall belong to the first company.
UPDATE job_opening SET company = type::record('company', 'the'), version = version + 1 WHERE company = NONE;
UPDATE recruitment_stage SET company = type::record('company', 'the'), version = version + 1 WHERE company = NONE;
UPDATE applicant SET company = type::record('company', 'the'), version = version + 1 WHERE company = NONE;
UPDATE applicant_move SET company = type::record('company', 'the') WHERE company = NONE;
UPDATE recruitment_settings SET company = type::record('company', 'the'), version = version + 1 WHERE company = NONE;
UPDATE applicant_skill SET company = type::record('company', 'the'), version = version + 1 WHERE company = NONE;
UPDATE applicant_source SET company = type::record('company', 'the'), version = version + 1 WHERE company = NONE;
UPDATE applicant_tag SET company = type::record('company', 'the'), version = version + 1 WHERE company = NONE;
UPDATE applicant_degree SET company = type::record('company', 'the'), version = version + 1 WHERE company = NONE;
UPDATE applicant_tag_link SET company = type::record('company', 'the') WHERE company = NONE;
UPDATE job_interviewer SET company = type::record('company', 'the') WHERE company = NONE;
UPDATE interview SET company = type::record('company', 'the'), version = version + 1 WHERE company = NONE;
UPDATE interview_rating SET company = type::record('company', 'the'), version = version + 1 WHERE company = NONE;
UPDATE opening_survey SET company = type::record('company', 'the'), version = version + 1 WHERE company = NONE;
UPDATE applicant_survey SET company = type::record('company', 'the'), version = version + 1 WHERE company = NONE;
UPDATE applicant_reply SET company = type::record('company', 'the') WHERE company = NONE;
