# feedback

The suggestion box and staff surveys (spec 129): a suggestion sent with a
name or without one, moved received -> under review -> accepted or
declined by a reviewer the owner names; a survey of up to twelve questions
(a scale of one to five, a choice, a text), open between two days,
answered once by each person, its results counted without names and shown
once five have answered.

| | |
|---|---|
| Edition | community |
| Group | organisation |
| Depends on | none; people are read through the platform's identity module |
| Schema version | 2 |

## Without a name

A suggestion without a name and a survey's answer are sent as
`feedback.suggest_unnamed` and `feedback.answer_unnamed`. An action whose
name ends in `_unnamed` (`xlarge_platform::registry::UNNAMED`) is kept
nowhere as anybody's: the door writes no account into the request's trace
and keeps neither its address, a retry key nor its traffic; the chain names
nobody and keeps neither its input nor its answer; and the handler writes
no account.

- A suggestion without a name has no writer, only the day it came, and an
  id the database draws at random.
- An answer (`survey_answer`) keeps the survey and what was answered: no
  account, no moment, a random id. That one account answered is a row of
  its own (`survey_answered`), its id an HMAC of the survey and the account
  under the server's secret (`Handle::keyed_digest`), written in the same
  statement: a second answer meets it and is refused, and nobody holding
  the database can try every account to see whose it is. It changes when
  the server's database password does, so a survey open across that change
  could be answered twice by one person.

## The rules the database keeps

- A suggestion's words are as sent; it moves received -> under review ->
  accepted or declined, a decline with its reason; every move at the
  version read.
- A survey has one to twelve questions and closes on or after it opens; an
  answer is never changed nor deleted.

## The rules the code keeps

- Reviewers are the owner and whom the owner names (`feedback_settings`):
  a `review` verb would reach the owner alone (`permission::Verb`).
- Results are worked out when read, never kept, and shown to a manager only
  once five have answered.

## An open link

`feedback.create_open` makes a survey whose id is a public link
(`/survey/{id}`). Anybody answers it without an account. The page asks
nothing but the answers. A question with `after` and `when` is shown only
when that earlier answer is `when`; an answer to a hidden question is
dropped and scores nothing. Forty finished answers a day are kept
(`open_survey_day`); an unfinished page does not spend one. A score at or
above `pass_score` comes back as a certificate PDF that names the survey
and the score, and nobody else. The answer row keeps the survey, the
answers, the score and whether it passed: no account and no moment.
