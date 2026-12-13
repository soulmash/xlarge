# 0015 — How an agent asks this product a question

**Status:** accepted
**Date:** 2026-09-17
**Relates to:** 0011 (one door, one check, one chain), 0013 (what an agent may
do), 0012 (a screen is not an action), 0007 (a model never reaches for data).

## Context

A person will ask this product questions in their own words: *which customers
who bought caustic soda have not ordered since the price rise*, *why is the
on-hand figure 43*, *where did this lot come from*. The product runs a model
already — `rig` is in the stack — and the model needs some way to turn that
sentence into an answer.

The obvious way is to let the model write the query. It is also the way that
takes every guarantee this product is built on and hands it to a program that
cannot be held to any of them.

Three things break, and we can name each from something already in this
repository:

- **The workspace boundary.** `a_query_body_can_leave_this_workspace` measures,
  on every run, that a single query body may carry `USE DB` and reach another
  workspace's rows. Letting a model compose a query body is letting it compose
  exactly that.
- **Permission and the audit chain.** A query does not go through
  `Registry::call`, so the entitlement gate, the permission check and the audit
  entry never happen. A number comes back with nobody's name on it and no record
  that it was read.
- **Silent wrongness.** A subtly wrong join returns a plausible number. In an
  accounting system that is worse than a refusal, because nobody knows to
  check it.

The same argument applies one layer out. A2UI draws whatever components it is
given; a component list composed by a model is a place to hide a button carrying
an action the person never asked for.

## Decision

**A model chooses a question. It never composes a query, and it never composes
a screen.**

1. **Every action is a tool.** The registry already is the tool list: a name, a
   permission, a one-line summary, a kind, and a `confirm` flag. `mcp.rs` serves
   it and routes every call through `Registry::call`, so an agent goes through
   the same door as a button — the same entitlement gate, the same permission
   check, the same audit entry naming the person it acts for. Forty-four tools
   today. This part is built.

2. **A question nobody wrote an action for is asked with a structured input, not
   a query string.** `report.run` takes an object — which table, which
   conditions, which grouping, which period — and the *server* builds the
   SurrealQL from it. The agent fills in a form. The boundary, the permissions,
   the paging and the audit stay ours.

3. **Three more kinds of tool widen what can be asked** without widening what can
   be done: semantic search (`<module>.similar`), graph traversal
   (`lots.trace`), and derivation (`<module>.explain` — *why is this number what
   it is*, which this product can answer for any figure because nothing
   derivable is stored).

4. **The product draws, not the agent.** The server composes a surface from the
   *shape* of the answer — these columns, these conditions, this period. A small
   generator, not a model.

5. **The screen shows the question, not only the answer.** The conditions the
   agent chose are on the screen where a person can read them and say "no, the
   price rise was in February". This is the point of item 4 and the reason it is
   not merely a safety measure.

## Consequences

**A small local model is safe here, and that is structural.** Gemma or Qwen can
call only the tools the person's role allows, in the workspace they are in, and
every write is audited like a button press. No fine-tuning is required: the tool
list and its summaries are the instruction.

**A small model can still ask the wrong question** — the right tool with a date
range a month out, the wrong grouping — and the answer comes back looking
correct. Safety does not depend on the model; correctness does. Item 5 is the
whole defence, and it is a different kind of defence: not a refusal, a person
reading what was asked.

**`report.run` is a query language we define.** It has to be narrow enough to be
safe and wide enough to be worth having, and that is a real design problem
rather than a free lunch. It will grow, and every widening is a decision.

**The tool summaries become load-bearing prose.** They are what the model reads
to choose. A summary that is vague costs an answer; a summary that is wrong
costs a wrong answer. They are reviewed like code.

**We are giving up the shortest path.** Text-to-query would take an afternoon and
demo well. What it cannot do is survive a customer's security review, an audit,
or the first cross-workspace leak. This decision is the difference between a
feature and a product somebody trusts with their accounts.
