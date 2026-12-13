# Mutation run: xlarge-module-tax, November 2026

Two runs. The first, on 2026-11-28, found 18 mutants that no test in the
crate killed. The second, on 2026-11-29, ran after a test was written for
each of them, and none survived.

## First run, 2026-11-28

Run with the command the roadmap asks for, on an otherwise idle machine:

```
cargo mutants -p xlarge-module-tax --timeout 120 -j 2 --gitignore true --output target/mutants-tax
```

The extra `--gitignore true` keeps the untracked `.env` file, which holds the
dev database's password, out of the scratch copy; `--output` keeps the logs
under `target/`. The tested source is the tree as it was on that day, after
the property tests of the money and tax arithmetic landed.

### Result

| Outcome | Count |
|---|---:|
| caught | 41 |
| missed | 18 |
| unviable | 24 |
| timeout | 0 |
| **total** | **83** |

The new property tests caught the formula arithmetic mutants in
`src/modules/tax/src/formula.rs`; the missed mutants were the paths no test in
this crate reached.

### The 18 missed mutants, and the test that now catches each

Every row is a mutant that survived the first run. The last column is the test
added on 2026-11-29; each one fails when its mutant is applied.

| File:line | Mutation | Test that now catches it |
|---|---|---|
| `src/modules/tax/src/lib.rs:54:5` | replace `dictionary` with `"xyzzy"` | `a_language_gets_its_own_dictionary_and_an_unknown_one_gets_english` |
| `src/modules/tax/src/lib.rs:54:5` | replace `dictionary` with `""` | same dictionary test: every language returns its non-empty dictionary, with `EN` as the fallback |
| `src/modules/tax/src/lib.rs:55:9` | delete the `"tr"` arm | same dictionary test: `dictionary("tr")` is `TR`, distinct from `EN` |
| `src/modules/tax/src/lib.rs:56:9` | delete the `"de"` arm | same dictionary test: `dictionary("de")` is `DE`, distinct from `EN` |
| `src/modules/tax/src/lib.rs:68:5` | `seed` returns `Ok(None)` | `the_module_seed_sows_the_turkish_rates_once` |
| `src/modules/tax/src/lib.rs:68:5` | `seed` returns `Ok(Some(0))` | same module seed test: the first call reports the eight rates it sowed |
| `src/modules/tax/src/lib.rs:68:5` | `seed` returns `Ok(Some(1))` | same module seed test: the count is eight, not one |
| `src/modules/tax/src/lib.rs:92:5` | `extend` returns `Ok(true)` | `the_extends_schema_is_applied_once` |
| `src/modules/tax/src/lib.rs:92:5` | `extend` returns `Ok(false)` | same extends test: the first application must say it applied |
| `src/modules/tax/src/actions.rs:22:28` | replace `>` with `>=` in `tidy_tag` | `a_declaration_tag_of_forty_characters_is_kept` |
| `src/modules/tax/src/actions.rs:51:35` | replace `&&` with `||` in `duplicate_code` | `only_a_tax_code_duplicate_is_the_code_taken` |
| `src/modules/tax/src/actions.rs:324:5` | `out` returns `Ok(Default::default())` | `an_action_answer_reaches_the_wire` |
| `src/modules/tax/src/published.rs:55:5` | `by_id` returns `Ok(None)` | `a_published_rate_is_found_by_its_id` |
| `src/modules/tax/src/published.rs:68:5` | `for_purchase_at` returns `Ok(None)` | `a_purchase_receipt_finds_the_buying_rate_at_its_per_cent` |
| `src/modules/tax/src/published.rs:74:5` | `for_sale_at` returns `Ok(None)` | `a_load_finds_the_first_selling_rate_at_its_per_cent` |
| `src/modules/tax/src/published.rs:78:5` | `rate_at` returns `Ok(None)` | `a_load_finds_the_first_selling_rate_at_its_per_cent` and the purchase test |
| `src/modules/tax/src/published.rs:105:5` | `seed_rates` returns `Ok(0)` | `the_published_seed_sows_eight_rates_once` |
| `src/modules/tax/src/published.rs:105:5` | `seed_rates` returns `Ok(1)` | same published seed test: the count is eight, not one |

## Second run, 2026-11-29

The same command, with the tests above in `src/modules/tax/tests/rules.rs`:

```
cargo mutants -p xlarge-module-tax --timeout 120 -j 2 --gitignore true --output target/mutants-tax
```

The real output, pasted from the run:

```
Found 83 mutants to test
ok       Unmutated baseline in 359s build + 3s test
83 mutants tested in 15m: 59 caught, 24 unviable
```

### Result

| Outcome | Count |
|---|---:|
| caught | 59 |
| missed | 0 |
| unviable | 24 |
| timeout | 0 |
| **total** | **83** |

No mutant survived: `missed.txt` and `timeout.txt` are both empty. The 18
rows above are the difference between the first count (41 caught) and this
one (59 caught); the 24 unviable mutants are the same count in both runs.

The test binary ran 27 tests, all passing:

```
test result: ok. 27 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.10s
```

## Reproducing

The full output, including per-mutant build and test times and the diffs, is
under `target/mutants-tax/mutants.out/` (`missed.txt`, `caught.txt`,
`unviable.txt`, `timeout.txt`, `outcomes.json`). `target/` is not committed.
