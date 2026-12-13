# teams

Teams of people who sign in (spec 111): a name, a lead and members, each
once; an event, a job or a shift may be for a team.

| | |
|---|---|
| Edition | community |
| Group | organisation |
| Depends on | nothing |
| Schema version | 2 |

## The rules the database keeps

- A team's name is one, whatever its case and whichever Turkish i was typed
  (`fn::fold_key`, the same fold the search uses).
- A person is on a team once; at most two hundred.
- Every change moves the version by one; a team is never deleted.
