# 0009 — A module is a folder, and a screen is a file

**Status:** accepted
**Date:** 2026-09-15

## Context

The previous system had forty-six modules whose pieces lived in five flat
directories and a list compiled into the binary. Extracting one meant finding
six unrelated files by naming convention and hoping you had found them all.
Three separate module vocabularies existed, of forty-six, forty-five and
fifty-five keys, and they disagreed. Adding a screen required editing two files
with nothing checking that they agreed; that it was consistent across a hundred
and thirty screens was luck, not structure.

A proposal kept with the maintainer suggested a vertical slice in one
folder. ADR 0003 said it would be tested against a real module before being
accepted. Phase 0 built `partners` and this records the result.

## Decision

**A module is a folder, and the folder is a crate.** `module.toml` declares it,
`schema.surql` holds its tables and every rule the database keeps for them,
`src/` holds the entity and the actions, `surfaces/` holds the screens as data,
`i18n/` holds the dictionaries, `tests/` holds a test per rule, and `README.md`
states the rules in plain words. Delete the folder and the module is gone.

**One declaration produces four things.** An action is written once; from it
come the HTTP endpoint, the entry in the API document, the tool an agent may
call, and the action name a button carries. The consequence that matters is not
the saved typing: an agent is exactly as powerful as the person it acts for (**narrowed by ADR 0013**: from phase 6 an agent is given a named subset of that authority, never more),
because it calls the same action through the same checks into the same audit
trail. There is no wider door for a model.

**Opening a screen is an action.** The client asks by name and does not need to
know whether the name is a screen or a record; both travel the same road. The
web client therefore has no router and no route table, and adding a screen is
adding a file.

**Screens are data, validated before they are served.** A definition names
components from the catalog, and the server refuses one that names a component
that does not exist, hangs a component from a parent that does not exist, or has
more than one root. Where a form leads after it saves is written in the screen,
not in the client.

**Extension, never modification.** A module reaches another only through the
eight points the manifest declares: a schema field, an action or a hook, a
domain event, a slot in a screen, a navigation entry, a seed, a dictionary, a
permission. Every module declares all eight even where empty, so a reader never
has to wonder whether a module reaches into something. An enterprise module may
only add; a change a vertical needs inside a community module is made in the
community module (ADR 0005).

**The manifest is the single vocabulary.** The catalog, the navigation, the
permission list and the schema order are read from it. Tests refuse a manifest
that promises an action, a screen or a navigation entry that nobody wrote, and
refuse code that exists without being declared. The three disagreeing
vocabularies cannot recur.

**Screens are TOML files, not Rust.** The argument for code was type safety; the
argument for files is that a contributor and their agent can add a screen
without touching a crate, and that validation catches what a type would have.
The fallback stands recorded: if files prove too limiting, a Rust builder
produces the same messages and nothing else changes.

**Scaffolding produces a working module.** `just module new <key>` copies a
template that compiles, has two actions, one screen, both dictionaries and four
tests, one of which attempts an illegal write. A template that produced an empty
shell taught the next module to be an empty shell.

## Consequences

- One hand-written line per module remains: its dependency in the server crate.
  Everything else is read from the manifest. Rust cannot generate a dependency,
  so this is the floor, and it is one line in one file.
- Migrations are not numbered files. A module owns one idempotent schema with a
  version, and the server brings a tenant up to date on its own. Ordering
  problems across forty-six modules disappear with the ordering.
- The module contract in `docs/module-contract.md` is the enforceable form of
  this decision, and it fits on a page. If something in it is unclear, that is a
  bug in the page.
- A module that needs something the platform does not offer is a signal about
  the platform, not a reason for the module to improvise. That is how the
  extension points are meant to grow.

## Amended 2026-10-12: `uses`

Beside `depends_on`, a manifest may list `uses`: modules it reaches only where
the workspace has them, never granted with it (spec 081,
[ADR 0037](0037-the-owner-switches-the-modules.md)). Sales uses the
laboratory's methods for a test panel on a quote, and a shop has sales without
them.

## Amended 2026-11-08: a product outside this workspace

The server's dependency line is still how xlarge itself names a module.
A product outside this workspace names `xlarge-module-*` by git at the same
pin as the platform and the door, and mounts that set through the door
(spec 166, [ADR 0048](0048-a-product-mounts-modules.md),
`docs/module-contract.md`). Yerly-tech's console does this in `src/console`.
