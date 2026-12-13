# src/verticals

A vertical is a preset rather than a module: which modules a kind of business
is given beyond what every workspace has, and the rows it starts with, made
through the modules that own them.

The fifteen kinds of business, the solution bundles and the modules still to
come they name are declarations only, in one crate, `presets` (spec 081): none
sows starting rows. A workspace made as a kind is given the modules it wants
and what they depend on; the owner applies more from the Modules screen, which
only adds.

A kind that sows its own rows and brings its own modules is a vertical's, and
lives in the vertical's own repository (spec 207). The first, the laboratory,
arrived here in phase 3 and left for the private `xlarge-lims` in spec 207 step
2.5, with its four modules. Such a vertical reaches the core through the seams
`docs/module-contract.md` lists under "Building a vertical outside this
repository": its kind through `xlarge::kinds::install`, its modules through
`xlarge::extras`, then `serve_with`. `fixtures/outside-vertical` is the
template.
