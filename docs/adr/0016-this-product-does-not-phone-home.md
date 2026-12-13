# 0016 — This product does not phone home

**Status:** accepted
**Date:** 2026-09-17
**Relates to:** 0007 (a tenant is a database; nothing crosses that boundary),
0015 (how an agent asks a question), 0005 (community and enterprise), 0011 (one
door, one check, one chain).

## Context

The agent layer would be easier to build with field data. People will ask badly
at first — wrong words, questions no tool answers, sentences that do not parse —
and knowing which ones would tell us what to fix. The ordinary answer is to send
the questions to a server we run.

Three things make that the wrong trade here.

**It puts a hole in the one property this product is built on.** Today there is
no path out of a workspace. None. That is a sentence a customer's security
reviewer can check against the source, and a test measures the boundary on every
run. A telemetry channel turns *nothing leaves* into *nothing leaves except* —
and it is the one thing the boundary test cannot protect, because the channel
would exist in order to send data out. Every audit then has a place to inspect,
and the code has a place where one bug leaks everything.

**In this product the question is the data.** *Which customers who bought
caustic soda have not ordered since the price rise* names a product, a
commercial event and a customer segment. *Which samples came back over the lead
limit* is a regulated finding. These cannot be usefully anonymised, because the
entities are the meaning.

**The community edition's source is public.** Telemetry in a self-hosted, source-
available ERP is found, and it is the first thing written about.

## Decision

**No edition of this product sends anything anywhere.** Community, self-hosted
or enterprise: there is no outbound telemetry, no usage reporting, no error
reporting, no model of "anonymous statistics".

What replaces it:

1. **The workspace already records what an agent did.** The audit chain names
   every action called, for whom, and when. Which tools are used, which fail and
   which are never touched is a question a workspace can answer about itself
   today, with nothing collected.

2. **How well the agent answered is kept in the workspace's own database**, with
   a retention the customer sets. The question text, whether a tool matched, and
   whether the person corrected the conditions on the screen. It is the
   customer's row in the customer's database, like every other row.

3. **The product writes the report; a person sends it.** `just agent-report`
   runs on their machine, reads their own records, and produces a file they can
   open and redact: *these forty questions matched no tool, these had their
   conditions corrected, this tool was never used.* If they want to help, they
   attach it to a GitHub issue. That is a human action in public, **not a code
   path** — the distinction this whole decision turns on.

4. **Regression comes from questions we write.** Hundreds of realistic Turkish
   ERP and laboratory questions, ours, in the repository. Field data would tell
   us the distribution; written questions tell us whether a change broke
   something, and they are repeatable. The distribution can be learned by asking
   the first ten customers once, in person.

5. **A test keeps it true.** The same shape as the tenant-boundary scan: the
   product opens a connection to the configured database and the configured
   model endpoint, and to nothing else. Then *XLarge does not phone home* is not
   a promise in a README; it is a fact a customer can check.

## Consequences

**Improving the agent is slower, and we accept that.** We will be guessing about
vocabulary and about the shape of questions nobody could answer. That is the
price, it is named here, and it was accepted knowingly.

**We cannot answer "how many workspaces run this".** No install count, no
version spread, no feature usage. Support and release notes have to work without
it.

**A crash in the field is a customer telling us about it.** No stack trace
arrives on its own. The logs have to be good enough that a person can read one
and send the part that matters — which is a reason to keep writing refusals with
a code, a field and words, rather than a 500.

**This will be proposed again.** Somebody will suggest a small, harmless,
anonymous counter, and they will be right that it is small. The answer is that
its size is not the point: the first outbound path is the expensive one, and
every one after it is an argument about degree. That is why this is written down
with its cost admitted rather than left as a habit.

## Amended 2026-10-01: a destination the customer names

The company asked whether the customer's own endpoints break
this. They do not. **A destination the customer types in is the customer's own
send**: their mail server for sign-in codes, their e-document integrator, their
payment provider, a webhook they register. The customer chose where it goes and
can read the setting; it carries their data to a party of their choosing, and
none of it reaches us. What this record forbids is a destination *we* chose,
built in. The test for a new outbound path is therefore one question: is its
address a setting the customer fills in, empty by default? If yes, it is a
feature; if the product would send anything with the setting empty, it is a
phone home.

The dealer network (ADR 0041) keeps the direction this record
needs: Yerly's server calls this product's dealer endpoints, and this product
calls nobody.

## Amended 2026-10-02: support, and the company's door

The company decided how a customer asks for help.
Community's support is GitHub (Issues and Discussions) and e-mail: a person
writes to us, and the product sends nothing. In the hosted service, which is
the company's own and the only place enterprise runs (ADR 0005), support is an
enterprise module, `yerly-destek`, and the company's console reads it through
a **door the enterprise build opens**: the console calls in with a key, the
authority stays in this product, every act is in the workspace's audit chain,
and a workspace's own business data is read only with that workspace's
permission. The direction this record needs is kept: the product calls nobody,
and Community has no such door at all. The door's details are written with the
console's spec.

## Amended 2026-10-08: the company door is Community's

The door was built in Community, not in the enterprise build (spec 036, ADR
0034), and the maintainer kept it there: the paragraph above
no longer holds where it puts the door in the enterprise build and says
Community has none. The door is closed by default and of no use without the
console's key, which only the company's servers hold (the demo, and `xl-N` as
they join the edge network), so a self-hosted Community has help and no
messages, and its support stays GitHub and e-mail. What was called
`yerly-destek` is the help bubble's Write to the team. The direction this
record needs is unchanged: the console comes to the door, and the product
calls nobody.
