# 0025 — A slot in a screen: the tenth extension point

**Status:** accepted
**Date:** 2026-09-23
**Relates to:** 0005 (an enterprise module may only add), 0009 (a module is a
folder; "a slot in a screen" was on its first list of extension points and was
never built), 0024 (the platform adds a tenth extension point only through an
ADR of its own).

## Context

Phase 5 puts an accreditation mark and signatures on a laboratory's report.
Both are enterprise; the report is community. ADR 0005 says an enterprise
module may only add, so the report cannot name the mark, and the mark's module
cannot edit the report's screen. Nine extension points exist and none of them
puts something **on another module's screen**: a hook runs around an action, a
schema field sits in a table, a navigation entry is a line in a menu.

ADR 0009 listed "a slot in a screen" among the first extension points. It was
never built, because until the report nothing needed it.

## Decision

1. **A screen names a slot.** Any component of a surface may carry
   `slot = "<name>"`. That component is a place other modules may hang
   components from; the screen says nothing about who will.

2. **A module fills one.** `[[extends.slots]]` in `module.toml` names the
   screen, the slot and a fill: a TOML file of `[[components]]` in the
   module's own `surfaces/`, shipped in its `SLOTS` like a surface. Every
   component of a fill hangs from the slot or from another component of the
   same fill. Its ids are prefixed with the filling module's key when it is
   merged, so two modules cannot collide and a reader can see whose it is.

3. **Only a granted module fills.** The server merges a fill into the screen
   when the workspace has been granted the module that ships it — the same
   entitlement that decides whether its actions run. Revoke the module, and its
   mark leaves every screen it was on, with nothing to clean up.

4. **A fill is held to the screen's own rules.** Its components come from the
   catalog, its buttons name actions or screens that exist
   (`every_screen_in_this_build_is_drawable_and_points_at_real_work` reads
   fills too), and its forms are checked against what their buttons would do.

5. **A printed page carries what a slot says.** When a screen is taken away as
   a PDF, the `Text` components of its fills are printed above the table, in
   the reader's language. That is what a mark on a report is on paper; a
   signature block in phase 5 is the same line with more in it.

6. **The manifest says so.** `slots` is the tenth list in `[extends]`, declared
   even where empty like the other nine, and `docs/examples/module-hello` fills
   one — the report's `marks` — with a test that shows the mark present with
   the module granted and absent without it.

## What this does not do

- **It does not let a fill change the screen it is on.** A fill adds
  components; it cannot remove, reorder or restyle the screen's own.
- **It does not give a fill data of its own.** A screen reads one list; a fill
  shows what the dictionary and its own properties say. A mark that needs rows
  of its own module is a later decision, when phase 5 has one.
- **It is not a template language.** A slot is a named place and nothing more.
