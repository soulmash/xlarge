# 0040 — a group of workspaces, and the one door across

**Status:** accepted
**Date:** 2026-10-13
**Relates to:** amends [0023](0023-a-workspace-signs-in-as-itself.md) (another
workspace is unreachable by construction: now with one door, a group's);
builds on [0014](0014-how-a-rule-is-kept-in-the-database.md) (a rule over
several rows, kept in one statement).
**Measured on:** surrealdb 3.3.0, 2026-10-13: eight heads asking one workspace
at once left it in one group (`platform/tests/group.rs`, in memory); on
surrealkv, `just rehearse group`, four rounds of eight over two servers, one
taken and seven told `group.taken` in each.

## Context

A holding with several companies on one server read their figures one
workspace at a time. The previous system had a group view with a backend and
no screen, set up only from the platform's own organisation, adding members
without asking them and converting no currency. ADR 0023 made another
workspace's data unreachable by construction: a handler's `Ctx` holds its own
workspace and no way to open another.

## Decision

- **A group is the platform's**, two tables: `workspace_group`, keyed by its
  head's key, and `group_member`, one row a workspace, asked or a member. The
  head is a member of its own group. A workspace is in one group at most: the
  unique index on `group_member.tenant` refuses a second row in the statement
  that writes it.
- **Consent from inside.** The head's owner forms the group and asks; the
  member's owner agrees or turns it down from inside the member, and leaves
  by their own word; the head's owner takes an ask back or ends the group.
  Every step is a write of the workspace taking it, so it is in that
  workspace's chain. All of it is `tenant.admin`, the owner's.
- **The one door across** is `Ctx::in_a_member`: another workspace's context,
  opened as the machine, only when both are members of one group and the
  person asking is an active owner of the other one too, by the same address.
  Every other case is one refusal, `group.not_yours`, so a stranger learns
  nothing of a group. A handler still cannot open a workspace by name.
- **The figures** are each member's own: revenue, gross margin and what
  customers owe from its books (`accounting::profit::overview`), what its
  stock is worth (`stock::worth::overview`), for the head's period, turned
  into the head's currency at the rate the head holds for the period's last
  day (`currency::published::rate_on`). A member with no rate there is shown
  without figures and left out of the total, and the screen says so. One
  member not the reader's refuses the screen whole. Nothing between members
  is eliminated, and the screen says so.

## Consequences

- A group's head reads members only while it is a member itself and its
  owner owns them; a member that changes owner stops being readable at once,
  with nothing to revoke.
- Elimination between members and a group balance sheet are a spec of their
  own when a group exists to want them; groups across servers are not done.
- A workspace deleted leaves its group; a head deleted ends it.
