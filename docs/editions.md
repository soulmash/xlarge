# Editions, repositories and the compatibility manifest

How the product's editions are built since spec 207 (2026-11-23: one community core, and each sector in a
private repository pinned to a core release):
which repository builds what, the build this one proves on its own, and the
manifest that names a composed build. The decision is
[ADR 0005](adr/0005-editions-and-the-boundary-rule.md) with its spec 207
amendment; the module-by-module destinations are pinned in
[`module-map.toml`](../src/platform/tests/fixtures/module-map.toml).

## Which repository builds what

| Repository | What it holds | Where it builds |
|---|---|---|
| `xlarge` (this one) | The FSL-1.1-ALv2 community core: `src/platform`, `src/door`, `src/catalog`, `src/modules` (with every module two or more verticals can use), `src/verticals`, `src/apps`, `src/harbor`. | Here: `just build`, `just test`, `just clean-core`. |
| `xlarge-cloud` | The hosted operation only, never opened: the hosted composition, metering and billing, entitlements, the contracted adapters (`einvoice`, also the self-hosted e-document add-on) and abuse rules. | In its own repository, from a compatibility manifest. |
| `xlarge-lims` | The laboratory vertical: its daily work, its ISO 17025 depth and its glue to the core's shared modules. Private and hosted-only until the owner opens it. | In its own repository, from a compatibility manifest. |
| `xlarge-port`, `xlarge-clinic` | Placeholders: a README saying "not yet available" and a pinned core. | Nothing to build yet; each has its own `just check`. |

Amendment 1 of spec 207 moves what two or more verticals can use into the
core. Since step 3.B, `esign`, `procedures` and `stats` are community modules
in `src/modules/`, and since step 3.C `qms` and `recall` too; the boundary map (spec 219) says where every module of spec
207's map goes (`einvoice` to `xlarge-cloud`, the laboratory's to
`xlarge-lims`, `filing` to the core when it is built), and
`src/platform/tests/fixtures/module-map.toml` pins it. The repository
`xlarge-enterprise` was renamed to `xlarge-cloud` on 2026-11-25. The acceptance walk of the
split, with the four build shapes (spec 220), was finished on 2026-11-25:
the core alone and every shape built; only the hosted image's digest was left
open.

This tree builds the community core and nothing else. The tier and the
verticals are their own Cargo workspaces that depend on `xlarge-platform`,
`xlarge-door`, the community server library and the community modules they
need as git dependencies on one immutable core release tag, never a branch, a
path to a sibling checkout or a copied tree. They add their modules through
the declared extension points only; a core change they need is released here
first and reaches them as a pin bump.

`just enterprise` and `just sweep-enterprise`, which built a private checkout
at `src/enterprise/`, were removed on 2026-11-25 (spec 207 step 3.0). There is
no recipe here that builds the tier or a vertical, and none will come back:
each builds and sweeps in its own repository.

## The core-only build: `just clean-core`

`just clean-core` proves spec 207's acceptance line "a clean community checkout
passes its build and tests with no private checkout". It:

1. clones this checkout's `HEAD` with `git clone --no-local` into
   `target/clean-core`, so the copy has only what git tracks: no untracked
   file, no `src/enterprise/` checkout, no remote;
2. refuses to go on if that copy is not clean;
3. runs `cargo build --locked --workspace` and `cargo test --locked --workspace`
   there (and the outside vertical's tests, as `just test` does), in the
   shared build folder under a profile of its own, `core-only` (a copy of
   `dev`, in `target/core-only/`). Under `dev` the clone's crates would take
   the names of this checkout's, and the next `just test` here would run the
   clone's code without rebuilding;
4. prints the commit and how many tests passed. The whole log is
   `target/clean-core.log`.

`--locked` means `Cargo.lock` is used as committed: a build that would change
it fails. The web client's packages are installed with `npm ci` from its
lockfile, because one platform test runs the web client under Node.

## The compatibility manifest

A composed build (amendment 1's four shapes: core alone, core + LIMS, core +
LIMS + cloud, or the self-hosted core + e-document add-on) is named by one
TOML file. Its `[cloud]` part is `xlarge-cloud`'s,
`yerlytech/xlarge-cloud`. The release
gate writes it; the hosted image and the company console's pin name the same
file and its image digest. What it accepts can be rebuilt exactly; nothing
else is accepted.

A manifest written before the rename may call the hosted part `[tier]`: the
reader still accepts it and says so in a warning, for one release.

```toml
format = 1

[core]                                   # required
repository = "yerly-tech/xlarge"
tag = "v26.11.0"
commit = "1111111111111111111111111111111111111111"

[cloud]                                  # absent in the core-only image
repository = "yerlytech/xlarge-cloud"
tag = "v26.11.1"
commit = "2222222222222222222222222222222222222222"

[[vertical]]                             # zero or more
name = "lims"
repository = "yerlytech/xlarge-lims"
tag = "v26.11.0"
commit = "3333333333333333333333333333333333333333"

[image]                                  # once the image is built
digest = "sha256:4444444444444444444444444444444444444444444444444444444444444444"
```

The rules, each refused with its own message:

- `format` is `1`.
- Every part (core, cloud, each vertical) has a `repository`, a `tag` and a
  `commit`.
- A `tag` is either a release tag `vYY.M.PATCH` (a two-digit year, a month
  from 1 to 12, a patch, no leading zeros) or, until the first public
  release, the semver pre-release form
  `vMAJOR.MINOR.PATCH-<lowercase word>.<number>` (for example
  `v0.1.0-core.2`), which is how spec 207's local, unpublished tags are
  written. `main`, `master`, `latest`, `HEAD` and any other branch name are
  refused. There is no `branch` field; a manifest that has one is not read.
- A `commit` is the full 40-character lowercase commit the tag resolved to. A
  missing or short commit is refused.
- A vertical's `name` is lowercase letters, digits and dashes, named once.
- The image `digest` is `sha256:` and 64 lowercase hex.

The core's reader is the `xlarge-release` crate (`src/release`, which neither
server builds). Its examples are in `fixtures/compat-manifest/`:
`core-only.toml` (the self-host image) and `core-cloud-lims.toml` (a hosted
image). `src/release/tests/compat_manifest.rs` reads every example there,
accepts it, and refuses it again with a branch in place of any tag or without
any commit. That folder and that test are the format check every repository
of the build copies, so the cloud and each vertical refuse the same manifests
the core does.
