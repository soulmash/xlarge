# 0018 — The shell: what a person sees, and what they choose

**Status:** accepted
**Date:** 2026-09-17
**Relates to:** 0012 (a screen is not an action), 0015 (how an agent asks a
question), 0016 (this product does not phone home), 0009 (a module is a folder),
0013 (what an agent may do).

## Context

The shell is the part of the product a person is inside all day: the menu, the
palette, the place they ask a question, and the place they ask for help. Three
decisions were taken about it together, because they pull against each other.

The starting point was a widget in the shape of the one on surrealdb.com — a
floating panel with Home, Messages and Help. It looks right, and two of its
three tabs are answering a different question from ours: that panel exists to
help a **visitor** decide whether to use a product. Ours is for somebody who has
signed in to spend a working day.

The second question was density. An ERP menu grows until nobody can find
anything; the previous system had 193 list screens. The proposal was a slider
with "agent-heavy" at one end and "human-heavy" at the other: towards the agent,
the menu shows only the few screens a person opens constantly; towards the
human, everything. Nothing would change behind it — a visual choice.

## Decision

### The conversation is a surface, shown in whichever profile the person wants

The chat with the agent is `agent.chat`, a surface like every other: defined as
data, drawn by the catalog's renderer, validated by the same checks. It is not a
component written into the client.

That matters more here than anywhere: the whole product is built on *screens are
data, the client ships no components*, and writing the single most-used screen by
hand would break contract rule 9 in our own shell. It also means the chat is
translated, checked, and permissioned like everything else.

**The floating panel is a presentation of that surface, not a second one.**
Every surface already carries a `profile`, declared from phase 0 and defaulting
to `full`; `partners.list` has carried the note "the compact profile is declared
from the start, switched on later" since it was written. A panel is
`profile = "compact"`, drawn by the same renderer from the same definition. The
person expands it to full and shrinks it back, and there is one implementation
underneath.

The catalog gains a `Conversation` component the way rule 9 requires: with a
renderer that draws it and a screen that uses it. A streaming answer is
something the catalog does not know how to draw today, and that is the honest
cost of this decision.

**Which model answers is chosen in two steps.** The workspace declares which
models it allows; the person picks among them. A person choosing any endpoint
they liked would put a hole in ADR 0016's rule that the product connects to the
configured database and the configured model endpoint and nothing else — which
is a claim we decided to make checkable.

### Help never connects to us

The Help tab composes a message — a `mailto:` or a prefilled issue — **shows the
person exactly what it contains**, and hands it to their own mail client or
browser. The product opens no connection.

This is ADR 0016's own distinction, applied: the product may write something; a
person sends it. Working without internet is not a fallback here, it is what the
design is. Help articles ship with the build rather than being fetched.

### Home is what needs you today, not a feed

Approvals waiting, alerts raised, lots near expiry, calibrations overdue. It is
built from machinery this product has anyway, it works offline, and it is what
somebody who just signed in actually came for.

Not a news feed. A blog panel would be an outbound request that is dead in a
laboratory with no internet, and it answers a visitor's question rather than a
user's. If Yerly news is ever wanted there it is off by default and clearly
marked, and the entry that adds it says that it weakens the claim in 0016.

### The menu is ordered, never hidden — and there is no agent/human slider

Three reasons the slider is the wrong shape for a right instinct:

1. **It is a continuous control for a discrete choice.** What is thirty-seven per
   cent agent-heavy? A person moves it a notch, something disappears, and they
   move it back. A slider works when its effect can be predicted.
2. **The two ends are not opposites.** Somebody who leans on the agent may want
   *more* in the menu, not less — the agent handles the long tail while the menu
   holds the daily five. How much one uses the agent and how much menu one wants
   are two axes, and folding them into one means one of them is wrong for
   somebody.
3. **In an ERP, hiding a function is indistinguishable from not having
   permission.** A person who cannot find "stock adjustment" concludes they are
   not allowed to do it — and calls support, or works around it, which is worse.
   In a product where *no row means denied* is a real rule, a permitted item that
   is hidden is a lie about authority. This is the decisive one.

So:

- **The menu is ordered by what this person uses**, which the audit chain already
  records. Ordering is not a lie; hiding is.
- **The palette is the complete path.** `shell.palette` already answers
  "everything this person may do can be found by typing", and a browser test says
  so by that name. The menu does not have to carry everything, because the
  palette does.
- **If a person wants a shorter menu, it is a two-state switch** — Basit /
  Gelişmiş (spec 153). Basit is Favourites, a short list for the kind, and
  Tümünü göster. Gelişmiş is today's groups. Nothing is hidden: search and
  Tümünü göster still reach every screen this person may open. The laboratory
  walk in spec 153 counts the clicks.
- **How prominent the agent is, is its own setting**, not the other end of
  somebody else's.

### Built in spec 153

The two-state switch, the kind's short list, and a count per person per screen
are in the product. The count is one number in the workspace, not a row in the
audit chain, and it never leaves the server. A person who already works here
keeps Gelişmiş until they tap.

## Consequences

**One renderer, two profiles.** The compact profile has to be designed, and
every surface has to be drawable in it or say that it is not. That is a real
piece of work and it is the price of not having two implementations of the most
important screen.

**A streaming component is new ground for the catalog.** Everything it draws
today arrives complete. A conversation does not.

**Support is slower than a chat that reaches us.** Somebody writes an email
instead of a message appearing in our inbox. That is accepted for the same
reason as 0016: the first outbound path is the expensive one. *Since 2026-10-07
(ADR 0034) a workspace on the company's servers has Write to the team in the
help bubble: the message stays in the workspace and the company console comes
to read it, so no outbound path was made. A self-hosted server still has
e-mail.*

**"Order by use" is one number per person per screen** (spec 153), in the
workspace, never in the audit chain and never sent anywhere, by 0016.

**Somebody will ask for the slider again**, because it is a nice idea and it
demos well. The answer is not that it is ugly — it is that a hidden menu item
teaches a person something untrue about what they are allowed to do.
