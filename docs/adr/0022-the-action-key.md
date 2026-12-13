# 0022 — The action key

**Status:** accepted
**Date:** 2026-09-18
**Relates to:** 0009 (a module is a folder), 0011 (one door, one check, one
chain), 0012 (a screen is not an action). Decided with about 120 actions in the
build, before there are two hundred.

## Context

Every action has a key: the name a button carries, an agent's tool is called,
the HTTP body names, the audit chain records and a permission is read from.
Today it is a string, `module.verb` — `stock.issue`, `employees.link_user`.

A string cannot be matched exhaustively. A typo in a button's action is not a
compile error; an action renamed in one crate is not a compile error in the
crate that calls it. The nearest Rust ERP in the reference research withdrew an
ADR over exactly this and moved to an enum. The question was put to this phase
so that the answer comes before the count makes it expensive.

## Decision

**The key stays a string, `module.verb` in lower case, and the build checks
every string instead of the compiler.**

An enum is refused for three reasons:

- **It inverts the dependency.** An enum of every action has to live in a crate
  every module depends on, so the platform would have to know every module. A
  module is a folder that the build adds with two lines (ADR 0009); an enum
  would be a third line in somebody else's crate, and the edition boundary
  (ADR 0005) would leak into it — community would compile enterprise's names.
- **Every door parses a string anyway.** HTTP, MCP, the command line and a
  screen's button all arrive as text. An enum moves the typo from the
  registry to the parser at each door; it does not remove it.
- **Exhaustive matching buys nothing here.** Nothing dispatches by `match`:
  the registry looks the name up in a table. Adding a case to an enum would
  change no `match` anywhere.

What the compiler would have caught, the build catches instead:

| A string that is wrong | Caught by |
|---|---|
| Declared in `module.toml`, not written | `every_action_a_module_declares_exists_when_the_registry_is_built`, and each module's own manifest test |
| Written, not declared | the same test, the other way |
| Not `module.verb` in lower case | the same test |
| Two actions with one name | `Registry::add`, refused at boot |
| A permission from another part of the product | `every_action_here_belongs_to_the_platform_rather_than_to_a_module` and the grant check |
| A hook on an action nobody registered | `Registry::add_hooks`, refused at boot |
| A screen, a button or a picker naming an action that is not there | `every_screen_in_this_build_is_drawable_and_points_at_real_work` |
| A rename nobody meant | `the_committed_api_description_matches_a_fresh_build`: the diff of `docs/api/openapi.json` is in the review |

## Consequences

- A key is part of the contract with every client and every agent. Renaming
  one is a breaking change and shows as one, in the committed API document.
- The `verb` half carries meaning twice: once as the action's name, once
  through its permission's last word (`read`, `write`, `admin`, `approve`,
  `own`, anything else is the owner's alone). The two are declared separately
  on purpose, and the permission is the one that decides.
- If a day comes when the build cannot check a string it relies on — a key
  built at run time, say — that is the day this is reopened. Nothing does that
  today, and the boundary scan of contract rule 10 refuses a name built around
  a template hole in a query for the same reason.
