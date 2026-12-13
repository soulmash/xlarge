# 0013 — What an agent may do

**Status:** accepted
**Date:** 2026-09-16
**Relates to:** 0009 (which said an agent is exactly as powerful as the person
it acts for; this narrows that), 0007 (how much a model may be shown, and that it
never reaches for data), 0010 (who is asking), 0011 (one door, one check, one
chain).

## Context

An agent acts for a person. Phase 1 built that literally: `issue_agent_session`
opens a session for a named user, and the agent then has exactly what that
person has — every action their role allows, for as long as the session lives.
The audit chain records who the authority belonged to and that an agent was
holding the token.

That was the right first answer, and it is not enough. A person never exercises
their whole permission surface: a laboratory manager who may also invite staff,
change prices and export the workspace spends the day entering and approving
results. An agent holding that person's token has all of it, and will use it at
a rate no person could. The difference shows up only when something goes wrong,
which is exactly when it matters:

- **A mistake.** A loop that deletes five rows is a bad afternoon. The same loop
  at machine speed empties a register before anybody reads the first alert.
- **An instruction hidden in data.** In September 2025 an attacker put text in
  the description field of a public web form; Salesforce's agent read it as an
  instruction and sent customer data to an address the attacker controlled
  (ForcedLeak, CVSS 9.4). The fix shipped was an address allowlist, not a change
  to what the agent was allowed to do. A model that can be talked into asking
  for something will eventually be talked into asking; the only durable answer
  is that the thing it asks for is not on its list.

ADR 0007 already says a model never reaches for data: it asks for a tool, and a
tool is an action of the registry. This decides how much of the registry one
agent gets.

## Decision

**An agent receives a named subset of one person's rights, chosen by that
person, bounded by a rate, and revocable in one act.**

- **Never more than the person.** The subset is a narrowing, never a widening.
  Everything ADR 0007 and 0011 say still holds: the agent goes through the same
  registry, meets the same permission check, and is refused whatever the person
  is refused.
- **The person chooses.** Granting is an act with an audit entry, made by the
  person whose authority is being lent, from ready-made sets — a result-entry
  assistant, a reporting assistant — that they may narrow further. Nobody grants
  themselves an agent wider than they are, and nobody grants on somebody else's
  behalf except an owner, who is already the authority over authority.
- **A ceiling, not only a list.** A grant carries how many actions an hour it
  may spend and when it expires. Rate is the property that distinguishes an
  agent from a person, so it is a property of the grant rather than a global
  setting.
- **Revocable, and visible.** The person sees what they have lent and takes it
  back in one act; revoking an agent's grant never disturbs the person's own
  session.
- **Two facts in every entry, and a third when grants exist.** The chain already
  records whose authority was used and that an agent held the token. When grants
  are built in phase 6 it gains a third: which grant was spent. "The agent did
  it" is worth nothing without "under whose authority, and with what
  permission". The hash covers the entry's fields, so adding one changes what is
  hashed: it happens once, with the phase that needs it, not twice.
- **A refusal for the right reason.** When a grant does not cover an action, the
  refusal says so with its own code, distinct from the refusal a person would
  get. An operator reading the log must be able to tell "this agent was not lent
  that" from "that person may not do that".

Phase 1's whole-authority session is the degenerate case of this: a grant
covering everything the person has. It stays as the developer default and stops
being the only option when the agent layer is built in phase 6. What is decided
now is the shape, not the code: nothing in phases 2 to 5 may make a narrower
grant harder to add, and a reviewer who sees an agent path that assumes the whole
surface should refuse it on this ADR.

One word to be careful with: `Grant` already names the object a sign-in returns
(`identity::Grant`) and the row that lets a workspace use a module
(`entitlement::grant`). The thing this ADR describes needs its own name in code —
`Lending`, `Mandate`, whatever reads plainly — decided when it is built.

## Consequences

**Easier.** The blast radius of any agent is a list somebody chose, not a role
somebody inherited. An injected instruction asking for an export is refused by
the product rather than by the model's judgment, and the refusal is a line in
the chain rather than an incident. A customer asking "what can your AI do in my
system?" gets a screen as the answer.

**Harder.** One more concept in the permission model, one more screen, and every
action must say which set it belongs to, which is a column in the registry and a
question at review time for every new action. Ready-made sets have to be good,
or people will grant everything to avoid thinking, and the decision will have
cost us the work without buying the safety.

**Watch for.** A set that quietly grows until it is the whole surface again.
Review the sets when the registry grows, and print what each one covers where
the person grants it. Watch also for the second door: a grant checked in the
agent's entry path rather than in the registry would be exactly the mistake
ADR 0011 exists to prevent, so the check belongs where every other permission
check is, and a test proves an agent session is refused there and not earlier.
