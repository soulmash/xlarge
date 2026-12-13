# src/verticals/presets

The fifteen kinds of business beside the laboratory, the core's ten solution
bundles, and the modules still to come that they name (spec 081): what a
workspace made as one is given, and what an owner switches on together. Each
is a list of modules; the server adds what those depend on, and gives a
module still to come the day a build brings it. None sows starting rows: only
the laboratory does, in `../laboratory`.

- `kinds.toml`: the kinds, by key, with the modules each wants.
- `bundles.toml`: the core's bundles, naming core modules only (spec 207
  step 2.2). A vertical brings its own bundles, and its modules for one of
  these under the same key, in its `vertical.toml`; the server merges them
  through the kind registry (`OwnKind::bundles`, `merged` here). The
  laboratory brings `lims` and adds its four modules to `ebr` and `elogs`, so
  without it those two give only their core half.
  `the_core_s_bundles_name_no_laboratory_module` holds the line.
- `coming.toml`: the modules no build carries yet, each with the spec that
  brings it. A module the build carries is refused here.
- `i18n/`: their names in English, Turkish and German.
