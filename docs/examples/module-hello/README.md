# module-hello

The module contract's fixture: all ten extension points, used, with a test that
asks each one to take effect.

It is **not a module of the product**. It is a workspace member, so it compiles
and `just test` runs it; nothing depends on it, so it is in neither build. That
is the point — everything it declares is present when a test asks for it and
absent from the server, which is what "a module adds without editing anything"
has to mean if it means anything. `nothing_the_fixture_declares_is_in_the_product`
is the test that keeps it that way.

## Why it exists

Six of the nine points were typed on the manifest and dispatched by nothing, for
a phase and a half. Nobody noticed, because nothing asked. `uom` declared
`seeds = ["uom.defaults"]` with a `seed` function no code path called, and every
check stayed green.

So this file asks. Fourteen tests over ten points, and **eight of the ten do
the thing**
rather than checking that it is declared — a declaration is what went stale last
time.

Two do not, and saying so is the point of this paragraph. `nav` and
`permissions` compare one declaration against another: the menu entry against
the module's own list of screens, and the declared permissions against the
strings its actions ask for. Neither calls anything, and neither would notice a
menu entry that draws nothing or a permission no role is ever granted. They are
the weakest two here, they are marked in the table, and closing them means a
test that opens the screen and one that is refused for want of the permission.

## What it demonstrates

| Point | Here | The test |
|---|---|---|
| `schema` | `extends.surql` puts `hello_greeted_at` on partners' table | `the_field_this_module_adds_to_another_module_s_table_is_there` |
| `actions` | `hello.create`, `hello.list`, `hello.greet` | `the_actions_this_module_publishes_can_be_called` |
| `hooks` | a before-hook that refuses a partner code with a space in it, and one on an **approval step** | `the_hook_this_module_declares_refuses_another_module_s_write`, `module_hello_attaches_a_hook_to_an_approval_step_from_outside` |
| `events` | a subscriber that stamps a partner when one is created | `the_subscriber_this_module_declares_hears_what_another_module_published` |
| `surfaces` | `hello.list` | `the_screen_this_module_ships_is_drawable` |
| `nav` | an entry in the master-data group | `the_nav_entry_this_module_adds_names_a_screen_it_ships` — **compares two declarations**, does not open the screen |
| `seeds` | one greeting, sown once ever | `the_seed_this_module_brings_arrives_once_and_only_once` |
| `i18n` | English and Turkish, labels and codes | `every_word_this_module_can_show_or_say_is_in_both_languages` |
| `slots` | a mark hung in the partner card's `work` slot, the way a vertical's accreditation mark hangs on its report (ADR 0025) | `module_hello_hangs_a_mark_on_the_partner_card_from_outside`; the server's own tests show a fill present with its module granted and absent without it |
| `permissions` | `hello.read` and `hello.write` | `the_permissions_this_module_declares_are_the_ones_its_actions_ask_for` — **compares two declarations**, nothing is refused |

## The two halves of `seed`

Not a tenth point — `module.toml` says nothing about a job — but the line
`seed` draws is the one a module author crosses without noticing, so the
fixture draws it.

Inside `seed::once` is **starting data**: sown once per workspace ever, and
then the workspace's own, which is why a greeting somebody deleted stays
deleted. Outside it is a **declaration**: `hello.greet_the_workspace` is
applied again every time `seed` is called, which is at a grant and at every
boot, so a later build can retime the job on the workspaces that already run it.

`equipment` declared its hourly run inside the once for a phase, which froze it
at the moment each workspace was first granted the module. Nothing said so:
every development database is new, so the job was always written fresh.
`no_module_declares_a_job_inside_its_seed`, in the server, is what keeps the
declaration on the right side of the line.

## The two that are easiest to confuse

A **hook** runs inside another module's call and may refuse it. A **subscriber**
runs afterwards, from the outbox, and cannot refuse anything: by the time it
runs, the write is committed and its caller has been answered.

So a rule that must stop a write is a hook. Work that must not make the write
wait is a subscriber. `a_hook_can_refuse_and_a_subscriber_cannot` is that
sentence as a test.

## Reading it

```bash
cargo test -p xlarge-module-hello
just module check          # includes this fixture, by name
```

Start at `module.toml` — every point is declared there, and nothing in this crate
is declared in one place only. Then `tests/rules.rs`, which is the part worth
copying: a test that does the forbidden thing and asserts the refusal, once per
rule.
