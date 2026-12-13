---
status: accepted
date: 2026-10-22
---

# 0042 — Own scripts: Rhai in the binary, and how far it reaches

## Context

The roadmap's decision 23 and the company's plan put a workspace's own
scripts on the customisation ladder, Community, as the rung after formulas
(ADR 0020). A business writes a small program; an AI may draft it; a person
approves it; it runs inside this server with the authority of the grants on
that script, never the owner's, and every write lands in the chain as
`script:<id>`. Specs 135 and 136 build it. The formula engine stays what it
is: decimals, no statements, no Rhai.

**Why a crate in the binary** (the Rust-first rule, ADR 0008). A second
process for scripts would be a second door, a second chain, and a network
hop for every `call`. The product is one binary. The engine is a crate of
its own (`xlarge-scripts`, `src/scripts`) so that no module compiles Rhai,
the same reason search-by-meaning is `xlarge-meaning` and not the platform.

**Why Rhai.** The company's plan names it. It is Rust, embeddable, and its engine can be
built with no file, no network, no clock and no randomness: `Engine::new_raw`
loads none of those packages, `eval` and `import` are disabled by symbol, and
there is no module resolver. Licence MIT OR Apache-2.0, which a crate in this
FSL-1.1-ALv2 binary may take. Measured on rhai 1.27.0.

**What was ruled out.**

- **A second language.** The plan names Rhai; one language is enough to keep safe.
- **A sidecar or WASM guest.** Another process, another chain, another
  attack surface; WASM still needs a host ABI for `call`.
- **Putting Rhai in the platform crate.** Every module would compile it.
- **`Engine::new()`.** It loads the standard package: files, time, random,
  `eval`.

## Decision

1. **Rhai 1.27.0**, pinned exactly (`=1.27.0` in `[workspace.dependencies]`),
   `default-features = false`, features `std`, `sync` and `no_closure`.
   Watched in `docs/upstream.toml`. No `unchecked`. Licence MIT OR Apache-2.0,
   recorded here; RustSec is the repository's advisory check (`just doctor`).

2. **Limits**, the ceiling the owner may lower and never raise (spec 135):
   100,000 operations, two seconds of wall time, 16 MiB for a string, 1,048,576
   array elements, 65,536 map entries, a call depth of 32, 50 registry calls a
   run. A run past any is stopped and named: `scripts.too_many_operations`,
   `scripts.too_long`, `scripts.too_much_memory`, `scripts.too_deep`,
   `scripts.too_many_calls`. The operation count is every progress report,
   not the counter Rhai keeps on the run. Measured on rhai 1.27.0: a closure
   given to `map` runs against a copy of that counter (`func/native.rs`,
   `_call_fn_raw`), and the copy is written back only when `atomic_ops_count`
   is set, which this build does not set. A million small closures therefore
   used to finish under the cap. A limit that comes back wrapped as that
   `map` call is unwrapped and still named by its kind, operations or time,
   not `scripts.error`. Two runs of one workspace, and eight in the process,
   evaluate at once; another waits. The cap of two counts a run that is
   waiting as well as one that is running: the waiter takes its workspace
   seat first, so one workspace's queue cannot hold every process seat and
   another workspace still gets one. A run that a script starts does not take a
   second seat, or it would wait for the seat it is sitting in. A value
   nested deeper than the call-depth cap is
   `scripts.too_deep`, and that check happens before the value is turned into
   JSON. The grant on a `call` is read before either, so an action the script
   was not given never walks the input. A script cannot build a value that
   contains itself: capturing closures are off and `curry` is disabled. Rhai
   1.27.0 has no limit on how deep an array or a map built at run time may
   nest (`set_max_array_size` counts elements; `set_max_expr_depths` is how
   deep an expression parses). Measured on rhai 1.27.0, an indexer for an
   array or a map cannot be registered, and a literal is built in the
   evaluator, so those two writes cannot be capped at the call. Every other
   write the engine replaces — `push`, `insert`, `set`, `pad`, `splice`,
   `append`, `+=`, `+`, and for a map `set`, `mixin`, `+=`, `+` and
   `fill_with` — refuses when the value placed would nest past the cap.
   Rhai calls `on_var` before every variable read, and a value can only grow
   by being read: a literal or an index write is fed from one. The engine
   therefore checks the value read, with a walk that stops at the cap, and
   refuses a value past it before it can be wrapped again. So a nested value
   is never built past one level beyond the cap: `a = [a]` six thousand times
   is `scripts.too_deep` at the thirty-fourth step. That matters for time as
   well as depth, measured on rhai 1.27.0: each step of `a = [a]` deep-cloned
   the value (`Dynamic` holds an array as a `Box`, `types/dynamic.rs`) and
   re-walked it for the size limits (`calc_data_sizes`, `eval/expr.rs`), so
   the step cost a time proportional to the depth, and a 6000-deep nest took
   4.06 s, past the two-second wall and reported as `scripts.too_long`.
   Refused while it is built, the same nest ends `scripts.too_deep` in under
   2 ms. A value left in a variable and never read again is caught at the
   end of the run, before its result is measured.
   `==` and `!=` for an array or a map walk in the engine and stop at the
   same cap. Rhai's own compare calls itself once per level
   (`array_basic.rs` equals, `map_basic.rs` equals) and `!=` calls that
   function directly, so replacing only `==` would leave `!=` uncapped.
   That frame overflowed the 2 MiB the script's thread had then (`thread 'script'
   has overflowed its stack`) on a few thousand levels, in a debug build and a
   release build. The read guard refuses a value past the cap before a
   compare can walk it, so the compare's own depth is bounded too, and the
   process stays up. The run is a thread of its own with a 16 MiB stack, and only the
   interpreter runs on it. Amended 2026-12-12: it was 2 MiB, and an action a
   script called was driven on it too. Neither held. A function that calls
   itself to the cap, each call inside an expression nested as deep as the
   parser takes, needs 2,316 KiB in a release build and 4,836 KiB in a debug
   build (the deepest found, Linux aarch64, rhai 1.27.0), and an action's own
   frames have no cap here at all. An action now runs as a task of the server's
   runtime, where a request's action runs, and the script's thread waits for its
   answer. The stack is what the interpreter was measured to need, seven times
   over in a server's build and three times in a debug build, and a test runs
   such a script on half of it. The size of a value counts its
   strings, its array elements, its map entries, the text of map keys, and a
   function pointer's name plus every curried argument, recursively. Rhai's
   own check counts none of the last two (measured on rhai 1.27.0,
   `calc_data_sizes`, the `_` arm returns `(0, 0, 0)` for a function pointer).
   A script therefore cannot curry a function and cannot capture a value in a
   closure. `no_closure` stops the capture (`make_curry_from_externals` is
   not compiled). It does not remove the `curry` keyword (`func/call.rs`
   still handles `Fn("x").curry(...)`), so the engine disables that symbol
   too. Sixty copies of one curried million-element array were about a
   gigabyte, on `push`, on an array literal and on a map insert, because each
   copy of the pointer copied the capture and the size check never saw it.
   Copying with `pad`, and `print` / `debug` / `to_string` / interpolation of
   an array or a map, measure first and stop before allocating. `print` and
   `debug` write the run's log, not the server's output. That log keeps
   8,000 lines or one mebibyte, then one line `log truncated`. `debug` stops
   sooner: 64 KiB of its own text in one run, then one line `debug truncated`,
   and a `print` after that still lands. A function
   pointer in an answer is a small record of its name and its curried
   arguments, not a dump of its text. The answer kept for a run is that value as JSON, and only up
   to 64 KiB. Past that the row stores `{"value": "answer too large"}`. The
   digest of a version is the SHA-256 of one JSON object, `{text, grants}`,
   so a null in the text is not the boundary between the text and a grant.
   The approval screen shows that text and those grants; the owner approves
   what is on the screen.

3. **The door is one function**, `call(action, input)`, reaching the registry
   as `script:<id>` with exactly the actions granted to that version. A
   permission ending in `.public` answers a stranger and does not answer a
   script: the grant is read first. `coa.verify`, `esign.public_key`,
   `esign.verify` and `refstd.verify` are `scripts.not_granted` for a script
   that was not given them. Nothing else of the server is in the engine. A script is not granted `events.*` or
   `imports.*`: draining the outbox and loading a file run the next piece of
   work on another task. Every outbox row sets `script_depth` from the run
   that is writing it: `statement()`, a books entry and an erasure all name
   `$script_depth`, and `Handle::guarded` binds it when the caller did not.
   A script subscribes only to an event this build raises (`event::RAISED`
   on the registry). A name nobody raises is `scripts.no_such_event`. A
   spawned import and a spawned subscriber keep that depth, so a run cannot
   shed it by leaving its task. A script may be granted only an action whose
   definition sets `script_safe`. The field is opt-in and defaults to false.
   Nothing about the action's name turns it on. Marked actions are the plain
   record reads and writes of the daily-work modules, one line each:

   - accounting: the books as records and statements, not a payment.
   - appointment: appointments, types and the slots a day is made of.
   - assets: an asset card and its category.
   - attendance: the roster, leave and a correction of a clocking.
   - bank: accounts, lines and cheques as records. Confirming a match is not marked.
   - calibration: an instrument's record, its due date and a reading.
   - campaigns: a campaign card. Recording consent is not marked.
   - communication: a notice on the board.
   - company_events: an event on the company calendar.
   - content_templates: the text a document is filled from.
   - crm: a lead and the stages of the pipeline.
   - currency: rates as records. Fetching them from outside is not marked.
   - customer_portal: what a customer may read of their own quotes, samples and invoices.
   - dealers: a dealer card and its catalogue. A price change is not marked.
   - departments: a department card.
   - documents: folders, documents and contracts. A signature and a file download are not marked.
   - emergency: plans and the board.
   - employees: a person card and a position. Linking a login is not marked,
     and neither is the list of accounts that can sign in and have no card.
   - equipment: a machine, a booking, a fault and a plan.
   - expense: a claim and its lines. Paying one, and downloading a receipt, are not marked.
   - feedback: a survey and a suggestion.
   - helpdesk: a ticket and an article.
   - invoice: an invoice card. Recording a payment, and the printed or UBL file, are not marked.
   - lab_methods: a method, a panel and its limits.
   - lab_reports: which samples a report covers and where it is addressed. Sending mail is not marked.
   - lab_results: the worklist and readings. Changing a channel or correcting a reading is not marked.
   - lab_samples: a sample, a request and receiving one.
   - manufacturing: bills, orders, centres and a batch step.
   - meetings: a meeting and its actions. Inviting someone is not marked.
   - ohs: an incident and a risk.
   - okr: an objective and a recorded value.
   - partners: a partner card.
   - personnel: the card a person keeps of their own.
   - pos: tills and sales as records. Completing a sale, and its printed receipt, are not marked.
   - products: a product card.
   - project: a project, its tasks and a timesheet line.
   - purchase: an order, a receipt and a supplier invoice. Recording a payment is not marked.
   - quality: a complaint, a nonconformity and a check.
   - recruitment: an opening and an applicant.
   - repair: a repair order.
   - sales: a quote, an order and a subscription. The printed quote is not marked.
   - service: a job on the calendar.
   - stock: places, batches and a receipt (`stock.receive`). Issuing, transferring, scrapping, and a delivery note or batch label, are not marked.
   - subcontracting: an order sent to a subcontractor, as a record.
   - talk: a note on a record (`talk.write`, `talk.on`, `talk.one`). Writing to one colleague (`talk.write_to`) is not marked.
   - tax: a tax code.
   - teams: a team card. Adding or removing a member is not marked.
   - trainings: a course and a badge.
   - uom: a unit and a conversion.
   - vehicles: a vehicle card.
   - visitors: a visit.
   - weighbridge: a weighing.
   - work_orders: a work order.
   - workplace: an area, a cleaning task and a menu.

   Not marked, on purpose: approvals and policy, fields and their personal
   marks, rule tables, report schedules and files sent out, mail, webhooks,
   payroll, signatures (including `eln.write`), consent, roles, and the
   workspace itself. This build has no `tenant.rename`; the workspace
   actions are unmarked all the same. A grant of anything unmarked is
   refused, and so is the call, even when a row still names it. A confirm
   that a row still names is refused as
   `scripts.needs_the_person`. An error inside a script function or a
   closure is classified by the inner kind, so that refusal stays a
   refusal there too. An index past the end of an array is an error, not
   memory. A run that stops is still a row on the script. A claim that
   still has no run after ten minutes is listed as did not finish.

4. **Off until the server says.** `XLARGE_SCRIPTS=on` opens it. Off, the
   default, there is no scripts route, no MCP tool, no screen. Production
   turns it on only by the owner's word.

## Consequences

A script cannot open a file, reach the network, read the clock, draw a random
number, `eval` a string or `import` a module: each of those is a test on the
crate. Formulas stay ADR 0020. Spec 136 runs approved scripts from the
outbox and drafts them through MCP; this ADR does not.

## What this cannot do yet

Scheduling beyond events; a script drawing a screen; raising the ceilings.
