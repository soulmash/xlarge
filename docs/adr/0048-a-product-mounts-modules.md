# 0048 — a product mounts modules

**Status:** accepted
**Date:** 2026-11-01
**Relates to:** 0009 (a module is a folder), 0031 (the door as a crate). A module is still one folder, and the door still owns `Product`. 0009's note of 2026-11-08 points here. This adds the way a product outside this workspace names a module and mounts it.
**Measured on:** this repository, 2026-11-08 (`src/door/src/mount.rs`, `ask_product_gate` in `src/door/src/lib.rs`, `may_open` in `src/door/src/shell.rs`, `start_jobs` in `src/door/src/jobs.rs`; xlarge's own wiring still `src/apps/server/src/modules.rs` and `src/apps/server/src/background.rs`). The first consumer, read the same day: Yerly Tech's support console, a product in another repository, which mounts the accounting modules.

## Context

A product outside the xlarge workspace wanted xlarge's own modules: Yerly Tech's
support console wanted the company's books in its own process. The module
contract named xlarge's server as the one crate that depends on a module, and the
wiring that turns a module crate into a product — manifests, registry,
subscribers, `events.drain`, migrations and `seed` — was a macro inside that
server binary. Copying it would keep a second module list in step with every pin
move, which is the failure the two-line contract exists to prevent.

Cargo already accepts a git dependency on a workspace member at a rev, and the
modules are ordinary members whose dependencies resolve inside the same checkout.
What was missing was a promise and a tested path, not a Cargo feature.

## Decision

**A product outside this workspace may depend on `xlarge-module-*` by git at the
same commit as `xlarge-platform` and `xlarge-door`.** The modules stay
`publish = false`; no registry release and no version of their own is needed.

**The door owns the mount helper.** `xlarge_door::mount` takes a named set of
module crates and builds their manifests, registry pieces, subscribers, the
`events.drain` action, migrations, `enable` and `seed`, and applies one
`group_as` overlay to their navigation. The product adds its own actions on top;
it does not copy the server. A set that leaves out a declared dependency is
refused.

**The product gates the mounted set, and starts the work.** `Mount::with_gate`
names one permission of the product's own. The product answers `Product::mount`
with the set. The door asks that gate after the normal role check, in the
registry (`ask_product_gate`) and in the menu (`shell::may_open`). The helper
registers `events.drain`. The product calls `xlarge_door::jobs::start_jobs`
once in `main` when it mounts a set, so a product with no modules never starts
a job loop.

## Consequences

A pin move in the console is one commit: the git rev moves, the module list does
not. xlarge's own server and module list are untouched; its macro stays as the
server's wiring.

Yerly-tech's company console is that product, in `src/console`. `books` mounts
expense, partners, currency, tax, accounting and bank, and carries invoice,
products, sales and uom. The gate is `books.see`. The heading is `Muhasebe`,
which `Product::groups` names on the company edition. `main` starts
`xlarge_door::jobs::start_jobs` when `books_mounted()` is set. The games
edition mounts nothing and starts no loop. The ten module crates sit in
`src/console/Cargo.toml` at the same rev as `xlarge-platform` and
`xlarge-door`.

A mounted set compiles every crate its modules path-depend on, so a product that
mounts accounting also builds invoice, sales and products even when their
manifests are not mounted. Those carried crates' tables are applied and they
are not sown: the posting run reads invoice's tables, and invoice still has no
screen, no action and no job. The books set therefore mounts the smaller set and
uses `accounting.add_entry` for a supplier bill; a typed supplier bill is its own
spec.

The group overlay is presentation only: the module files and their manifests are
unchanged, and `Product::groups` names the heading the product shows. A product
that mounts nothing answers none of this and behaves as before.
