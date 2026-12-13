-- feedback, schema version 2 (spec 129, spec 178 B38): the suggestion box, a
-- suggestion with its writer's name or with none at all; staff surveys
-- answered once by each person, with no answer ever linked to anybody; and
-- an open survey, a link anybody answers without an account. An open answer
-- keeps the survey, the answers, the score and whether it passed: no
-- account, no name, no moment. A question with `after` and `when` is shown
-- only when that earlier answer is `when`. Forty answers a day, counted on
-- `open_survey_day`, with nothing about who sent them.
--
-- Applying this twice must change nothing. Every definition is OVERWRITE.

-- ───────────────────────────── suggestions ─────────────────────────────
--
-- Its id the database's own, random: a time-sortable one would say when it
-- was sent. One sent without a name keeps no account and only its day.
DEFINE TABLE OVERWRITE suggestion SCHEMAFULL PERMISSIONS FOR select FULL;
-- Its words as sent: nobody edits them, so no edit ever moves its state.
DEFINE FIELD OVERWRITE text ON suggestion TYPE string READONLY
    ASSERT string::len($value) > 0 AND string::len($value) <= 5000;
DEFINE FIELD OVERWRITE writer ON suggestion TYPE option<record<app_user>> READONLY;
DEFINE FIELD OVERWRITE received_on ON suggestion TYPE string READONLY
    ASSERT string::matches($value, '^[0-9]{4}-[0-9]{2}-[0-9]{2}$');
DEFINE FIELD OVERWRITE state ON suggestion TYPE string DEFAULT 'received'
    ASSERT $value IN ['received', 'under_review', 'accepted', 'declined'];
-- The reviewer's words: a decline's reason, or a note on the way; a move
-- that brings none keeps the one before.
DEFINE FIELD OVERWRITE reason ON suggestion TYPE option<string>
    ASSERT $value = NONE OR string::len($value) <= 2000;
-- Who moved it last, and on which day: a reviewer is named, its writer
-- never has to be.
DEFINE FIELD OVERWRITE reviewed_by ON suggestion TYPE option<record<app_user>>;
DEFINE FIELD OVERWRITE reviewed_on ON suggestion TYPE option<string>;
DEFINE FIELD OVERWRITE version ON suggestion TYPE int DEFAULT 1;
DEFINE EVENT OVERWRITE suggestion_a_move_is_one_of_its_ways ON TABLE suggestion
    WHEN $event = "UPDATE" AND $before.state != $after.state
         AND [$before.state, $after.state] NOTINSIDE [
             ['received', 'under_review'], ['under_review', 'accepted'], ['under_review', 'declined']]
    THEN { THROW '{"code":"feedback.not_now","field":"state"}' };
DEFINE EVENT OVERWRITE suggestion_declined_says_why ON TABLE suggestion
    WHEN $event != "DELETE" AND $after.state = 'declined' AND string::len($after.reason ?? '') = 0
    THEN { THROW '{"code":"feedback.say_why","field":"reason"}' };
DEFINE EVENT OVERWRITE suggestion_version_moves ON TABLE suggestion
    WHEN $event = "UPDATE" AND $after.version != $before.version + 1
    THEN { THROW '{"code":"feedback.stale","field":"version"}' };

-- ───────────────────────────── surveys ─────────────────────────────
DEFINE TABLE OVERWRITE survey SCHEMAFULL PERMISSIONS FOR select FULL;
DEFINE FIELD OVERWRITE title ON survey TYPE string
    VALUE string::trim($value)
    ASSERT string::len($value) > 0 AND string::len($value) <= 200;
-- Its questions: an id, a kind (a scale of one to five, a choice, a text),
-- the question and, for a choice, its options.
DEFINE FIELD OVERWRITE questions ON survey TYPE array<object> DEFAULT []
    ASSERT array::len($value) > 0 AND array::len($value) <= 12;
DEFINE FIELD OVERWRITE questions.*.id ON survey TYPE string;
DEFINE FIELD OVERWRITE questions.*.kind ON survey TYPE string
    ASSERT $value IN ['scale', 'choice', 'text'];
DEFINE FIELD OVERWRITE questions.*.text ON survey TYPE string
    ASSERT string::len($value) > 0 AND string::len($value) <= 500;
DEFINE FIELD OVERWRITE questions.*.options ON survey TYPE array<string> DEFAULT [];
DEFINE FIELD OVERWRITE opens_on ON survey TYPE string
    ASSERT string::matches($value, '^[0-9]{4}-[0-9]{2}-[0-9]{2}$');
DEFINE FIELD OVERWRITE closes_on ON survey TYPE string
    ASSERT string::matches($value, '^[0-9]{4}-[0-9]{2}-[0-9]{2}$');
DEFINE FIELD OVERWRITE created_by ON survey TYPE record<app_user> READONLY;
DEFINE FIELD OVERWRITE version ON survey TYPE int DEFAULT 1;
DEFINE EVENT OVERWRITE survey_closes_after_it_opens ON TABLE survey
    WHEN $event != "DELETE" AND $after.closes_on < $after.opens_on
    THEN { THROW '{"code":"feedback.closes_before_it_opens","field":"closesOn"}' };
DEFINE EVENT OVERWRITE survey_version_moves ON TABLE survey
    WHEN $event = "UPDATE" AND $after.version != $before.version + 1
    THEN { THROW '{"code":"feedback.stale","field":"version"}' };

-- An answer: the survey and what was answered, its id random, no account
-- and no moment.
DEFINE TABLE OVERWRITE survey_answer SCHEMAFULL PERMISSIONS FOR select FULL;
DEFINE FIELD OVERWRITE survey ON survey_answer TYPE record<survey> READONLY;
DEFINE FIELD OVERWRITE answers ON survey_answer TYPE object FLEXIBLE READONLY;
DEFINE INDEX OVERWRITE survey_answer_of ON survey_answer FIELDS survey;
DEFINE EVENT OVERWRITE survey_answer_is_as_given ON TABLE survey_answer
    WHEN $event IN ["UPDATE", "DELETE"]
    THEN { THROW '{"code":"feedback.as_given"}' };

-- That somebody answered a survey: its id a digest of the survey and the
-- account, which says nothing of either, written with the answer so a second
-- one is refused; never linked to the answer.
DEFINE TABLE OVERWRITE survey_answered SCHEMAFULL PERMISSIONS FOR select FULL;
DEFINE FIELD OVERWRITE survey ON survey_answered TYPE record<survey> READONLY;

-- Who reviews suggestions: the owner names them.
DEFINE TABLE OVERWRITE feedback_settings SCHEMAFULL PERMISSIONS FOR select FULL;
DEFINE FIELD OVERWRITE reviewers ON feedback_settings TYPE array<record<app_user>> DEFAULT []
    VALUE array::distinct($value);
DEFINE FIELD OVERWRITE version ON feedback_settings TYPE int DEFAULT 1;

-- ───────────────────────────── open surveys ─────────────────────────────
-- A link, not a staff survey. Its id is the token in the link.
DEFINE TABLE OVERWRITE open_survey SCHEMAFULL PERMISSIONS FOR select FULL;
DEFINE FIELD OVERWRITE title ON open_survey TYPE string
    VALUE string::trim($value)
    ASSERT string::len($value) > 0 AND string::len($value) <= 200;
DEFINE FIELD OVERWRITE questions ON open_survey TYPE array<object>
    ASSERT array::len($value) > 0 AND array::len($value) <= 12;
DEFINE FIELD OVERWRITE questions.*.id ON open_survey TYPE string
    ASSERT string::len($value) > 0 AND string::len($value) <= 20;
DEFINE FIELD OVERWRITE questions.*.text ON open_survey TYPE string
    ASSERT string::len($value) > 0 AND string::len($value) <= 500;
DEFINE FIELD OVERWRITE questions.*.kind ON open_survey TYPE string
    ASSERT $value IN ['choice', 'text'];
DEFINE FIELD OVERWRITE questions.*.options ON open_survey TYPE array<string> DEFAULT [];
-- Empty when the question is always shown. Otherwise the earlier question's
-- id, and `when` the answer that shows this one.
DEFINE FIELD OVERWRITE questions.*.after ON open_survey TYPE string DEFAULT ''
    ASSERT string::len($value) <= 20;
DEFINE FIELD OVERWRITE questions.*.when ON open_survey TYPE string DEFAULT ''
    ASSERT string::len($value) <= 200;
DEFINE FIELD OVERWRITE questions.*.points ON open_survey TYPE int DEFAULT 0
    ASSERT $value >= 0 AND $value <= 100;
DEFINE FIELD OVERWRITE questions.*.correct ON open_survey TYPE string DEFAULT ''
    ASSERT string::len($value) <= 200;
DEFINE FIELD OVERWRITE pass_score ON open_survey TYPE int DEFAULT 0
    ASSERT $value >= 0;
DEFINE FIELD OVERWRITE created_by ON open_survey TYPE record<app_user> READONLY;
DEFINE FIELD OVERWRITE version ON open_survey TYPE int DEFAULT 1;
DEFINE EVENT OVERWRITE open_survey_version_moves ON TABLE open_survey
    WHEN $event = "UPDATE" AND $after.version != $before.version + 1
    THEN { THROW '{"code":"feedback.stale","field":"version"}' };

-- What was answered. No account and no moment: the id is the database's own.
DEFINE TABLE OVERWRITE open_answer SCHEMAFULL PERMISSIONS FOR select FULL;
DEFINE FIELD OVERWRITE survey ON open_answer TYPE record<open_survey> READONLY;
DEFINE FIELD OVERWRITE answers ON open_answer TYPE object FLEXIBLE READONLY;
DEFINE FIELD OVERWRITE score ON open_answer TYPE int READONLY
    ASSERT $value >= 0;
DEFINE FIELD OVERWRITE passed ON open_answer TYPE bool READONLY;
DEFINE INDEX OVERWRITE open_answer_of ON open_answer FIELDS survey;
DEFINE EVENT OVERWRITE open_answer_is_as_given ON TABLE open_answer
    WHEN $event IN ["UPDATE", "DELETE"]
    THEN { THROW '{"code":"feedback.as_given"}' };

-- How many answers one open survey took on one day. The id is the survey
-- and the day. Nothing about who answered.
DEFINE TABLE OVERWRITE open_survey_day SCHEMAFULL PERMISSIONS FOR select FULL;
DEFINE FIELD OVERWRITE taken ON open_survey_day TYPE int DEFAULT 0
    ASSERT $value >= 0 AND $value <= 40;
