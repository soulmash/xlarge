# Rules that wait, and what for

`docs/invariants.md` holds every rule the previous system enforced. A module
declares which of them it holds; `just module check` refuses a rule this edition
owes that no module has claimed. That check would be empty comfort if a rule
could be dropped by leaving a table out of a declaration, so the tables nobody
has claimed are **parked** here instead — each with the phase that opens it and
one line saying why it waits.

A table in this list is not forgotten. It is scheduled.

Parking is by table: a rule is accounted for when a module claims one of its
tables, or when every table it names is parked. Moving a table out of a module's
`legacy_tables` does not make its rules disappear — it moves them here, or the
build fails.

The phases are the roadmap's. `never` means a decision recorded elsewhere
says this rewrite does not rebuild that thing; the reason names it.

**Owes** counts the rules of this list that name the table, are community
edition and are in year one. A table with a large number is one to open
carefully.


## P2 — opened in phase 2 (closed)

| Table | Phase | Module | Why it waits | Owes |
|---|---|---|---|---|
| `sessions` | P2 | platform | Already open: the signed-in session row (token hash, expiry, last-used, revoked, and the portal/agent `kind`) is the `session` table in the platform crate's tenant schema, shipped in P1 auth, so its revoke, list-own-only and expiry rules are enforced today rather than waiting for anything. | 15 |
| `data_export_requests` | P2 * | platform | Already open: the tenant takeout runs in the platform crate since P1 (tenant export walks every table and every stored file, and the Exports screen is placed in P1); the ask-approve-download-once workflow is platform work on top of what exists. | 5 |
| `sensitive_action_rules` | P6 | platform | The opt-in gate that says which sensitive actions need a second pair of eyes and at what minimum role. Its policy half was built in P2 as the platform's `approval_policy`, which stock adjustments use; a workspace choosing its own sensitive actions is the roadmap's P6 item "four eyes on chosen sensitive actions" (moved there from the closed P2 on 2026-09-28). | 4 |
| `alert_settings` | P2 | platform | Already open: the per-tenant record-retention and escalation defaults read by the alert engine, which the platform crate built in P1 as the alert rules table plus its locked job. | 2 |
| `customer_portal_sessions` | P2 | platform | Already open: a customer's portal login is an ordinary session row with kind "portal" in the platform crate (src/platform/schema/tenant.surql), built in P1 as the partner-scoped token principal precisely so the P3 portal does not have to reopen auth, so the expire-and-resolve rule is enforced today. | 2 |
| `login_codes` | P2 | platform | Already open: the one-time e-mail sign-in code is the `login_code` table in the platform crate (src/platform/schema/tenant.surql), built in P1 with its attempt count, expiry and lockout, and it is also the path a forgotten password takes, so no separate reset table is owed. | 1 |
| `alerts` | P2 | platform | Already open: the alert engine is P1 platform work (roadmap cross-cutting 2.7), and the rules table lives today as `alert_rule` with the locked job and the UNIQUE (rule, about) index that makes an alert fire once; P2 only adds its first two rules, lot expiry and calibration due. | 0 |
| `attachments` | P2 | platform | Already open: the object-storage attachment table lives in the platform crate (src/platform/schema/tenant.surql, table `attachment`) since P1, and tenant export, delete and backup already walk it. | 0 |
| `audit_trail` | P2 | platform | Not parked: the audit trail is already open and running — the platform crate holds it as the hash-chained `audit` table in src/platform/schema/tenant.surql with src/platform/src/audit.rs behind it, built in P1 (roadmap: "Audit: append-only, diff, hash chain; xlarge-server admin audit verify; audit log viewer surface"), so every module that opens later writes into it rather than waiting for it. | 0 |
| `files` | P2 | platform | Already open: attachments and the object-storage seam, built in P1 as the `attachment` table in the platform crate, which tenant export, delete and backup all walk to reach the bytes. | 0 |
| `job_runs` | P2 * | platform | Already open: one row per execution of a background job, part of P1's job machinery in the platform crate that holds the lock record and the run outcome. | 0 |
| `jobs` | P2 | platform | Already open: background work with lock records so two workers never run the same job, built in P1 as the `job` table in the platform crate. | 0 |
| `login_attempts` | P2 | platform | Already open: brute-force counting is built today as failed_attempts and locked_until on app_user in the platform crate (src/platform/schema/tenant.surql), which is the P1 auth lockout the roadmap promises. | 0 |
| `module_entitlements` | P2 | platform | Already open: what a tenant is allowed to use, built in P1 as the `entitlement` table in the platform database, where no row means denied and the module vanishes from the menu and the API alike. | 0 |
| `notification_preferences` | P2 * | platform | Already open in the module that owns it: this is the legacy alert_settings row (how long notifications are kept, how many days before one escalates), which belongs to the P1 notification engine in the platform crate; the settings row is added there when the engine needs it, and nothing later depends on it. | 0 |
| `number_series` | P2 | platform | Already open: `number_series` is in the platform crate's tenant schema since P1, issuing gapless numbers on SEQUENCE inside the caller's own transaction, with prefix, format, reset rule and preview. | 0 |
| `outbox_events` | P2 | platform | Already open: domain events written inside the same transaction as the business change, built in P1 in the platform crate and read by the notification bell, live screens and email; webhook delivery is added on top in P4. | 0 |
| `password_resets` | P2 * | platform | Already open: a forgotten password is handled by the one-time e-mail code table login_code in the platform crate, so there is no separate reset-token table to wait for. | 0 |
| `permissions` | P2 | platform | Already open: a permission is <module>.<verb> declared in the module manifest and checked inside the action registry (ADR 0011), so the legacy permission catalogue is code in the platform crate, not rows. | 0 |
| `portal_sessions` | P2 | platform | Already open: a customer's portal session is an ordinary session row with kind "portal" in the platform's tenant schema (src/platform/schema/tenant.surql), shipped in phase 1, so the expiry and revocation rules are enforced today rather than waiting for the portal module. | 0 |
| `reminders` | P2 * | platform | Already open: the old system had no reminders table - a reminder is a scheduled notification the alert engine writes, and its once-only behaviour is the same UNIQUE index in platform, so the lab and document reminders of P3 and P4 register an alert rule instead of opening a table of their own. | 0 |
| `role_permissions` | P2 | platform | Already open: which role may call what is declared by the action itself and checked in one place, which is what P1 tests when the five roles call partners.create and partners.delete. | 0 |
| `roles` | P2 | platform | Already open: the five roles (owner, manager, operator, accountant, staff) are a fixed field on app_user enforced by the schema, decided in ADR 0007 and carried in the platform crate, so no role table is rebuilt. | 0 |
| `settings` | P2 | platform | Already open: the tenant's own choices — timezone, currency, language and branding — held in P1 by the platform crate on the tenant record and its settings surface, and read by every report template. | 0 |
| `tenants` | P2 | platform | Already open: the rewrite's own name for the customer record, the `tenant` table the platform crate created in P1, born by one command with its database, schema and seeds. | 0 |
| `workflow_definitions` | P2 * | platform | The named approval chain — which steps a document passes through and which role decides each — rebuilt as a policy row of the P2 primitive; the roadmap drops the legacy Workflows designer screen, not the chain behind it. | 0 |

## P3 — laboratory daily work

| Table | Phase | Module | Why it waits | Owes |
|---|---|---|---|---|
| `custody_events` | P3 | lab-samples | The append-only chain of who held the sample and when - a P3 exit criterion is that these rows refuse edit and delete, so they open with the samples they track. | 0 |
| `method_authorisations` | P3 | lab-methods | Records which analyst is allowed to run which method and is the gate that blocks an unauthorised employee at result entry; it opens with `lab-methods` in P3 and needs employees from P2 first. | 0 |
| `method_versions` | P3 * | lab-methods | The version of a method that is frozen onto an analysis request so a later revision can never change a result already issued; P3's `lab-methods` is where that version snapshot is built. | 0 |
| `portal_tokens` | P3 | customer-portal | The read-only capability token a lab hands a customer so they can see their own samples and reports; the customer-portal module built it in phase 3 (spec 004) and claims it as `customer_portal_tokens`. This row owes no rule of its own; the one-time e-mail code on top of the link (859, 860, 861, 872) waits in P4 in that module's manifest. | 0 |
| `portal_views` | P3 * | customer-portal | What a portal token is allowed to see — the read surface over that customer's own samples and reports — so it is born with the portal module in phase 3; its commercial side (quotes and orders) only has anything to show once sales opens in P4. | 0 |
| `reagents` | P3 | lab-results | Reagent use at result entry, with the expiry gate that refuses a lot whose date has passed; it opens inside `lab-results` in P3 and sits on top of the stock lots delivered in P2. | 0 |
| `result_revisions` | P3 * | lab-results | A corrected result is never overwritten, it becomes a new revision; that correction trail is part of ordinary result entry, so it opens with lab-results in the month-6 lab slice rather than with the enterprise CoA revisions in P5. | 0 |
| `results` | P3 | lab-results | The measured values themselves, with the analyst/verifier/approver rule, the calibration lock and the formula engine; this is the heart of the P3 laboratory slice and the roadmap opens `lab-results` there by name. | 0 |
| `sample_panels` | P3 | lab-samples | Opened in the shape of its successors rather than under this name: a panel is `test_panel` with its lines in `test_panel_line`, held by lab-methods since 2026-09-23, and booking one onto a sample writes `sample_test` rows in lab-samples, each with its own frozen copy. No rule names this table, so no module can claim it; it stays listed so that nobody goes looking for it. | 0 |
| `solution_standardisations` | P3 | lab-results | Standardising a prepared solution against a product and a stock lot before it is used in a test; named in P3's `lab-results` with the same expiry gate, and it needs products and lots from P2 first. | 0 |
| `specifications` | P3 | lab-methods | Opened in the shape of its successors rather than under this name: the versioned specification set is `spec_set` and its lines `spec_limit`, both held by lab-methods since 2026-09-23, and the snapshot onto the sample is `sample_test`'s frozen copy in lab-samples. No rule names this table, so no module can claim it; it stays listed so that nobody goes looking for it. | 0 |
| `worklist_runs` | P3 | lab-samples | The analytical run that groups a day's tests into one batch the bench works through; the roadmap builds the worklist — sample tests, panels and runs — inside lab-samples in P3. | 0 |

## P4 — commercial modules

| Table | Phase | Module | Why it waits | Owes |
|---|---|---|---|---|
| `sales_orders` | P4 | sales | The confirmed order the lab ships and invoices against; sales is the first module of P4, and until then a laboratory cannot sell from the system at all, the accepted cost of the first slice. | 12 |
| `stock_counts` | P4 | stock | Physical stocktaking with its snapshot, its states and its posting; the roadmap explicitly holds counts back to the stock second pass so the ledger is proven before counts start writing adjustment moves into it. | 10 |
| `api_keys` | P4 | platform | Machine credentials so another system can call the API; the roadmap puts API keys in the P4 security baseline next to the rate limit and SSRF guard, alongside the webhooks that create the need for them. | 7 |
| `stock_transfers` | P4 | stock | The document for moving stock between your own locations, with its dispatch and receive states and its TRF numbering; named in the roadmap as deferred from the first pass to the stock second pass. | 7 |
| `sales_order_lines` | P4 | sales | What was ordered and at what price, the rows every order total, delivery and invoice is derived from; they open with sales_orders in P4 and have no use before it. | 6 |
| `stock_count_lines` | P4 | stock | The per-product lines of a stocktake, carrying the expected-versus-counted difference that decides whether an adjustment move is created; it opens with its parent count in the stock second pass. | 6 |
| `stock_transfer_lines` | P4 | stock | The lines a transfer dispatches, each checked against what is actually on hand at the source location; it opens with its parent transfer in the stock second pass. | 2 |
| `webhooks` | P4 | platform | The registered endpoints for outgoing events; the roadmap holds HTTP webhook delivery — retry, dead letter and egress control on top of the P1 outbox — until P4, when there are finally documents worth sending. | 2 |
| `contract_versions` | P4 * | documents | Opened by `documents` in spec 021 as `contract_amendment`, the terms a contract had before each change, written by the database; no rule of the old list names the table, so it stays listed here rather than claimed. | 0 |
| `delivery_note_lines` | P4 * | stock | The despatched items on a delivery note, kept as a snapshot inside the note in the old system; they open with the note itself in the P4 stock second pass. | 0 |
| `delivery_notes` | P4 | stock | The despatch document that says what physically left the warehouse; the roadmap holds it back to the stock second pass in P4 because it points at a sales order, which does not exist until sales opens. | 0 |
| `document_shares` | P4 * | documents | Opened by `documents` in spec 021 as required reading (`document_reading`) and signature requests; no rule of the old list names the table, so it stays listed here rather than claimed. | 0 |
| `ecm_folders` | P4 * | documents | Opened by `documents` in spec 021 as `document_folder` and `document_in_folder`; no rule of the old list names the table, so it stays listed here rather than claimed. | 0 |
| `einvoice_submissions` | P4 | invoice | The record of each invoice handed to the tax authority (the UBL output and the e-invoice job); it opens with the invoice in P4, with live GIB sending still stubbed because that needs an external account the company does not yet have. | 0 |
| `integration_endpoints` | P4 * | platform | Where an outbound integration's address, secret and event list are kept; nothing can be delivered before the P4 webhook dispatcher and the security baseline (API keys, SSRF guard) exist, so it opens with them. | 0 |
| `payments` | P4 | invoice | The receipts recorded against an invoice, which is what lets the receivables list show an open balance instead of the gross amount; the roadmap puts payments inside the P4 invoice module, ahead of the P6 bank module that will reconcile them. | 0 |
| `policies` | P4 * | documents | Opened by `documents` in spec 021: a policy is a document handed out as required reading; no rule of the old list names the table, so it stays listed here rather than claimed. | 0 |
| `policy_acknowledgements` | P4 * | documents | Opened by `documents` in spec 021 as a reading acknowledged once by its own reader; no rule of the old list names the table, so it stays listed here rather than claimed. | 0 |
| `shipments` | P4 * | stock | The act of shipping an order, which this rewrite gives no table of its own: P4 delivers it as delivery note plus reservation plus stock move, so any rule named for it is answered by the stock second pass in P4. | 0 |
| `stock_reservations` | P4 | stock | Soft holds that make available stock equal on-hand minus reserved; it waits for sales in P4 because a reservation with no sales order to reserve against has nothing to point at. | 0 |
| `subscriptions` | P4 | sales | Recurring orders: a draft-active-cancelled subscription that generates exactly one sales order per period and never early; the roadmap folds subscription into sales, which opens in P4. | 0 |
| `supplier_prices` | P4 * | purchase | Agreed prices per supplier and product, used to price a purchase order line and compare offers, so it opens with `purchase` in P4 - no rule in invariants.md names this table, so it is a purchase-side price list inferred from the domain, not a table the roadmap counted. | 0 |
| `tenant_keys` | P4 * | platform | Key material the server holds on a tenant's behalf; nothing in the roadmap or the rule list names this table yet, and the first phase that issues and checks tenant credentials is P4's security baseline with API keys and egress control. | 0 |

## P5 — accredited reporting (enterprise)

| Table | Phase | Module | Why it waits | Owes |
|---|---|---|---|---|
| `signatures` | P5 | esignature | The signed record itself: append-only, one per record per key, anchored to the P1 audit chain — listed as one of esignature's three tables in P5, alongside CoA and accreditation marks. | 1 |
| `accreditation_scope_items` | P5 | accreditation | One accredited line of that certificate (which method, which range) bound to a quality check point so a measured value inside the range prints as in-scope and one outside does not; it is the second of the two tables the roadmap gives the P5 `accreditation` module. | 0 |
| `accreditation_scopes` | P5 | accreditation | The accreditation certificate a lab holds — its validity window and status — which decides whether a result may carry the accredited mark; P5 opens the `accreditation` module (scopes + scope items) as the first enterprise build, because there is no point marking certificates before CoA exists. | 0 |
| `coa_issuances` | P5 | coa | The certificate of analysis itself — frozen snapshot, sequential CoA-YYYY-NNNN number, revisions and the public QR verification page; it waits for the first enterprise build in P5, which is when accreditation scopes and marks exist to put on a certificate, and it extends the P3 lab report through its slot rather than replacing it. | 0 |
| `esign_authorisations` | P5 | esignature | The grant list that says who may sign which document type and until when — the gate that closes when a grant expires; it opens with the esignature module in P5, the first enterprise build, because nothing is signed before then. | 0 |
| `reauthentications` | P5 * | esignature | The proof that the signer re-entered their credentials at the moment of signing — a P5 exit criterion ('signing needs re-authentication'), so it opens with esignature, not with P1 sign-in. | 0 |
| `signature_authorizations` | P5 | esignature | The grant list saying who may sign which document type and until when — the gate that fails closed when every grant expires; the roadmap names it as one of esignature's three tables in P5, the first enterprise build, and nothing in the product is signed under Part 11 before then. | 0 |
| `signature_meanings` | P5 * | esignature | The 'approved by' / 'reviewed by' meaning a signer must pick, which is what makes a signature count under Part 11; the roadmap gives meaning to esignature in P5, so it waits for that module. | 0 |
| `signing_certificates` | P5 | esignature | The tenant's signing key pair, one active at a time and only ever public half exposed; the roadmap's 'signing keys' table of esignature, so it waits for P5 with everything else that signs. | 0 |

## P6 — finance ledger and agents

| Table | Phase | Module | Why it waits | Owes |
|---|---|---|---|---|
| `assistant_settings` | P6 * | agents | The one-row-per-tenant switchboard for the assistant — on or off, which model, which system prompt — and the P6 agent layer needs exactly that row: the model registry with privacy classes, the three-level data policy and the encrypted BYOK key are per-tenant settings, and the roadmap's promise that "the product is complete without any agent configured" is the same rule as "no settings row means disabled", so these four rules wait for the agent layer rather than dying with the old assistant. | 7 |
| `reconciliation_findings` | P6 * | accounting | The saved list of mismatches a reconciliation run finds between an issued invoice and the journal entry that should carry it (wrong amount, no posting at all), which a person then acknowledges; there is nothing to compare against until P6 opens the ledger and posts the P4 invoices into it, so the check and its findings open with accounting. | 6 |
| `account_balances` | P6 * | accounting | An account's balance is never stored in this rewrite — it is added up from that account's journal lines when someone asks — so it opens with the ledger in P6 as a read, not as a table anyone maintains. | 0 |
| `bank_reconciliations` | P6 | bank | The record of a reconciliation run tying the bank account back to the ledger; there is nothing to reconcile against until P6 posts the P4 invoices into balanced journal entries. | 0 |
| `bank_transactions` | P6 | bank | The statement lines imported from the bank and matched against open invoices; it waits for P6 because confirming a match posts a settlement journal entry, and the ledger is not built until then. | 0 |
| `fiscal_periods` | P6 | accounting | Built as `fiscal_period` by spec 027: a month closed by the owner takes no posting, and is reopened only by the owner with a reason. No rule of the old list names this table, so no module can claim it; it stays listed so that nobody goes looking for it. | 0 |
| `trial_balances` | P6 | accounting | One of the four statements P6 must export (with balance sheet, income statement and partner statement); it is computed from the posted journal rather than kept as rows, and the phase is not done until it balances on the demo seed. | 0 |

## P7 — QC and measurement depth (enterprise)

| Table | Phase | Module | Why it waits | Owes |
|---|---|---|---|---|
| `calibration_certificates` | P7 * | calibration-certificates | The issued, numbered and revisable calibration certificate is accredited-metrology depth, not the core's daily work (paid, hosted-only); phase 2 deliberately leaves it out (and tests that the columns are absent), so it waits for the phase 7 metrology modules alongside reference standards. | 0 |
| `control_charts` | P7 * | qc | The Levey-Jennings chart configuration for a control; the roadmap puts Levey-Jennings in the P7 qc module, and the chart has nothing to draw until control results exist. | 0 |
| `method_validations` | P7 | method-validation | The linearity, precision and LOD record that proves a method fit for purpose; last module of P7 and the phase's declared cut line, so it slips to the buffer weeks or year two if P7 runs long. | 0 |
| `pt_records` | P7 | qc | Proficiency-testing rounds and their z-scores (ISO 13528) — third of the three qc tables the roadmap names for P7. | 0 |
| `qc_control_results` | P7 | qc | Each control run measured against its control; the Westgard evaluation that locks result release reads these rows, so it opens with qc in P7. | 0 |
| `qc_controls` | P7 | qc | The QC control definition itself (target, SD, which Westgard rules apply) — it waits for the enterprise QC module in P7, the ISO 17025 measurement-depth phase. | 0 |
| `reference_standards` | P7 | reference-standards | Certified reference materials and etalons with their validity; P7 opens it as a one-table module and adds the standard field to calibrations so measurements on an expired standard are refused. | 0 |
| `uncertainty_budgets` | P7 | uncertainty | GUM measurement-uncertainty budgets — the roadmap's one-table uncertainty module in P7, which must reproduce the JCGM 100 worked example before a lab can quote uncertainty on a report. | 0 |
| `westgard_rules` | P7 * | qc | Which Westgard rules a control enforces; the roadmap opens Westgard rules with qc in P7 (legacy kept them as a column on qc_controls, all five on by default), so it moves with that module. | 0 |

## P8 — after P7 (what was year two)

| Table | Phase | Module | Why it waits | Owes |
|---|---|---|---|---|
| `logbook_entries` | P8 | eln | The individual readings written into a logbook — never editable, flagged when out of spec, refused once the logbook is switched off; they open with their logbook in the year-two eln module and nothing in the lab slice (P3) or QC depth (P7) reads them. | 10 |
| `production_runs` | P8 * | manufacturing | The shop-floor run of a production order — its planned/running/paused/done state, its good and scrap counts, and the OEE derived from them; shop-floor execution is the deepest part of manufacturing and opens last, with the module in year two. | 7 |
| `logbooks` | P8 | eln | An equipment logbook with a numeric min/max spec that locks once entries exist (fridge temperatures, balance checks); the roadmap's decision 17 places logbooks with the electronic lab notebook, and eln is on the year-two list, so P2's equipment module covers the instrument and its maintenance but not its daily log sheet. | 6 |
| `patron_notes` | P8 * | platform | A free-form note anyone can pin to a module's screen and its author can edit; the old system reached it only from the iOS app (zero hits in the web client) and year one is web only, so it waits for the year-two customisation work next to saved filters and dashboard layouts. | 5 |
| `capa` | P8 | qms | Corrective and preventive actions; the roadmap's P3 risk says outright that a lab expecting deviations to open CAPAs at month 6 will not get them until QMS is built in year two. | 4 |
| `break_logs` | P8 * | hr | Tea, meal and personal breaks with one open break per employee at a time; nothing in year one clocks working time, so it waits for the workforce half of year-two hr alongside attendances, which is already parked there. | 3 |
| `instrument_channels` | P8 | instruments | The register of a measuring device's named data feeds — the year-two instruments module opens it so instruments can send their own numbers; until then P2's equipment and calibration cover the device itself and analysts type results in by hand. | 3 |
| `machine_states` | P8 * | manufacturing | The append-only ledger of machine running, idle and stopped events that the availability half of OEE is computed from; it has no meaning without production runs, so it waits with shop-floor execution in year two. | 3 |
| `org_group_members` | P8 * | accounting | Which organizations belong to a consolidation group; it is only ever read together with the group, so it waits for the same year-two decision about reporting across separate tenants. | 3 |
| `org_groups` | P8 * | accounting | Groups of organizations whose figures are added up into one consolidated statement; year one gives every tenant its own database and forbids reading across them, and no phase schedules a consolidated statement, so this waits for year two. | 3 |
| `sales_targets` | P8 * | crm | A salesperson's revenue quota for a period, which attainment and commission are worked out from; year one never measures sales people — P4's sales module is quote, order, invoice only — so quotas wait for the crm and campaign work in year two. | 3 |
| `duty_assignments` | P8 * | hr | The on-call duty roster, from the same legacy shift-planning group as handovers; no year-one module schedules staff, so it waits for the workforce side of year-two hr with the rest of that group. | 2 |
| `procedure_executions` | P8 | procedures | One run of a written procedure by an operator, moving in-progress to completed to reviewed to approved with a second pair of eyes; the roadmap's Decided list (item 21) says procedures are not scheduled in year one and their edition is still undecided, so they wait for year two. | 2 |
| `sso_configs` | P8 | sso | A workspace's single OIDC identity-provider setup (issuer, client secret, on/off switch); the roadmap puts SSO outside year one and decision 17 records it as "community but not built", so sign-in stays password plus e-mail code until a year-two sso module is added. | 2 |
| `audit_findings` | P8 | qms | The findings an internal audit raises, each walking open to resolved to verified to closed and able to open one CAPA; it arrives with the qms module in year two, which the roadmap books as P8. | 1 |
| `capa_actions` | P8 | qms | The individual action items under a CAPA, each markable done exactly once; it cannot open before the CAPA record it hangs from, and that is year two. | 1 |
| `internal_audits` | P8 | qms | Planned internal audits moving planned to in-progress to completed to closed, frozen once closed; one of the 16 qms tables the roadmap books for year two. | 1 |
| `quality_objectives` | P8 | qms | The quality objectives a tenant sets and tracks, created active; among the 16 qms tables that wait for year two, with nothing in year one reading them. | 1 |
| `risks` | P8 | qms | The risk register, ranked at read time by likelihood times severity with closed risks last; it is qms material that the management review reads, and the roadmap schedules the whole qms module, management-review depth included, as P8. | 1 |
| `sso_login_flows` | P8 | sso | The one-shot state token that carries a login out to the identity provider and back exactly once; it cannot exist before the SSO configuration it belongs to, and the roadmap holds all of SSO for year two, so nothing in P2 to P7 ever issues or redeems one. | 1 |
| `audits` | P8 * | qms | The audit programme above the individual internal audits; no legacy table carries this bare name, so it parks with qms in year two — it is not the platform audit log, which is already open in P1. | 0 |
| `budget_lines` | P8 * | accounting | Budget detail lines; the old system never had such a table and no year-one phase plans budgeting, so the earliest it could open is year two, on top of the P6 ledger. | 0 |
| `budgets` | P8 * | accounting | Budget headers to compare plan against the ledger; nothing in the roadmap schedules budgeting and the legacy schema has no such table, so it waits for year two and the P6 chart of accounts. | 0 |
| `capability_studies` | P8 * | msa | Process-capability studies (Cp, Cpk, Pp, Ppk) recomputed from the raw sample series on every read; P7's qc module is scoped to just controls, control results and proficiency tests, so capability sits with the year-two measurement-statistics work alongside MSA. | 0 |
| `certifications` | P8 * | hr | The list of certificate types behind staff certificates; no legacy table and no invariant row names it on its own, so it waits for the year-two hr module together with employee_certifications. | 0 |
| `change_requests` | P8 * | qms | Change control — a proposed change reviewed and approved before it takes effect; no legacy table of this name exists, so it waits with qms in year two rather than being treated as dropped. | 0 |
| `cost_centers` | P8 * | accounting | Posting costs against a cost centre is management-accounting depth the old system never had and nobody has asked for; year one's ledger carries one account plus a partner tag, and departments (P2) already answer who spent it. | 0 |
| `crm_opportunities` | P8 | crm | Pipeline opportunities, which the old system kept on `crm_leads` and `crm_stages` rather than in a table of this name, as this edition's crm does (spec 091); no rule names it, so it stays here rather than claimed. | 0 |
| `customer_portal_requests` | P8 * | customer-portal | Requests a customer submits back through the portal; year one's portal is deliberately read-only (a customer reads results, they do not write into the lab), so the write path waits for the portal's second pass in year two. | 0 |
| `dealer_orders` | P8 | dealers | Orders a dealer places through the dealer portal (legacy `dealer_catalog` and `dealer_order_keys`); the dealers module is year two, and P4 sales serves direct customers only. | 0 |
| `deviations` | P8 | qms | Opened by `quality` in spec 022: a laboratory result out of specification opens a nonconformity through `lab_results.out_of_spec`, once; no rule of the old list names the table, so it stays listed here rather than claimed. | 0 |
| `doe_studies` | P8 * | msa | Design-of-experiments studies whose main and interaction effects are recomputed on every read; P7's enterprise depth is scoped to QC controls, uncertainty, reference standards and method validation, so DOE waits for the year-two measurement-statistics module alongside capability studies — nothing in year one reads it. | 0 |
| `eln_entries` | P8 | eln | The dated notebook entry that freezes — title and body immutable — the moment it is signed; it opens with its notebook in the year-two `eln` module, and until then no year-one module writes free-form lab records. | 0 |
| `eln_notebooks` | P8 | eln | The electronic lab notebook a lab keeps its working records in, one notebook per study or instrument; the roadmap puts `eln` in the year-two backlog (with logbooks folded into it), so nothing in year one creates or reads a notebook. | 0 |
| `execution_step_records` | P8 * | procedures | One recorded and independently verified step of a procedure run, frozen with its in-or-out-of-spec verdict the moment it is verified; it cannot open before the runs it belongs to, which the roadmap puts in year two. | 0 |
| `management_reviews` | P8 | qms | The periodic management review that freezes once finalised; the roadmap names management-review depth as an explicit addition on top of the year-two qms module. | 0 |
| `manufacturing_order_components` | P8 * | manufacturing | The component lines an order consumes, and the rules that say consumption is charged to the named lot and its cost is absorbed into the finished good; they cannot open before the order they hang off does. | 0 |
| `msa_studies` | P8 | msa | Gauge R&R studies that tell you how much of the variation you measure is the instrument and the operator rather than the product; the roadmap names `msa` in the year-two backlog, so it opens after the year-one QC depth in P7. | 0 |
| `ohs_trainings` | P8 * | trainings | Mandatory safety training, which the old system kept as ordinary training definitions and completion records rather than a table of this name; trainings and ohs are both year two. | 0 |
| `operations` | P8 * | manufacturing | The standard operation each routing step names, with its duration and cost-per-hour used to price conversion; it is part of the recipe side of manufacturing and waits with it. | 0 |
| `procedure_template_steps` | P8 | procedures | The numbered steps a procedure template is made of, frozen once the template goes active; it waits for the same year-two decision as procedures themselves. | 0 |
| `procedure_templates` | P8 | procedures | The written procedure itself, frozen to further steps once it goes active and snapshotted onto every run; it waits for the same year-two decision as the runs it issues, and already has a sibling parked here (procedure_template_steps). | 0 |
| `procedures` | P8 | procedures | Runnable procedures — a template is issued, an operator records each step, a second person verifies it; the roadmap decided (Decided 21) that procedures are not scheduled in year one and their edition is still undecided. | 0 |
| `production_plans` | P8 * | manufacturing | The plan that says what to make and when, and the replenishment suggestions derived from reorder points and lot rules; planning depth has no customer in year one and rides in with manufacturing. | 0 |
| `repair_parts` | P8 * | repair | The part lines of a repair order (the old system called them repair_lines); they cannot open before the repair order they hang from, which is year two. | 0 |
| `report_templates` | P8 * | lab-reports | The legacy drag-and-drop report builder (a per-tenant block tree a customer edits to design their own CoA or test report); year one ships one fixed Typst report carrying the tenant's own logo and header instead, and the roadmap puts per-tenant report template overrides in the year-two backlog, so this table waits for that. | 0 |
| `risk_assessments` | P8 * | qms | The risk register, ranked at read time by likelihood times severity with closed risks last; legacy calls it risks and it sits inside qms, which the roadmap schedules as P8. | 0 |
| `routings` | P8 * | manufacturing | The sequence of steps a product goes through and the work centres that perform them; equipment carries only a nullable work-centre field from P2, and the routing behind it arrives with manufacturing in year two. | 0 |
| `satisfaction_entries` | P8 * | qms | The individual customer satisfaction ratings that the satisfaction trend and the annual quality report are computed from at read time, alongside complaints; both live in qms, which is year two, and nothing in year one reads them. | 0 |
| `saved_filters` | P8 * | platform | A per-user named filter on a list; the P1 shell already gives paged, filtered lists and favourites, and making a filter stick is part of the year-two customisation work (custom fields, layouts, rule tables). | 0 |
| `scan_events` | P8 * | stock | A log of barcode and QR scans; year one prints sample labels (P3) and serves a public QR verification page (P5) but keeps no scan record, and the handheld or mobile client that would produce one is out of scope for year one. | 0 |
| `scrap_records` | P8 * | manufacturing | The counted waste on an order or run, deliberately a non-financial count that moves no stock and posts no journal entry; it only exists once orders and runs exist in year two. | 0 |
| `shop_floor_logs` | P8 * | manufacturing | The append-only machine and run events the floor records, from which availability, performance and OEE are computed; shop-floor execution is the deepest part of manufacturing and is last to open. | 0 |
| `sops` | P8 * | procedures | The standard operating procedures the runnable templates are written from; they wait with procedures and with QMS, both of which the roadmap puts in year two. | 0 |
| `spare_parts` | P8 * | repair | Spare parts were never their own table in the old system - they are ordinary stock products consumed by a repair order - so the rules naming them ride with the repair module in year two, and the stock half of those rules is already claimed by stock in P2. | 0 |
| `stability_studies` | P8 | stability | Shelf-life and stability trending; the roadmap's Decided list (item 21) says procedures and stability studies have no edition chosen and are not scheduled in year one, so they wait for year two. | 0 |
| `tax_returns` | P8 * | accounting | Filing a VAT declaration to the revenue authority is not in year one: the P4 tax module is only the VAT rate table, and a return needs a closed period sitting on top of the P6 ledger before it can be produced. | 0 |
| `warehouse_zones` | P8 * | stock | Zone or bin structure inside a warehouse: no rule in the invariant list names it and the old system got the same effect from the location tree, so it is warehouse depth that waits for year two rather than blocking the first pass. | 0 |
| `widget_layouts` | P8 * | platform | Each user's own arrangement of dashboard widgets; P2 gives one dashboard built from the metric component, and letting people rearrange it waits for the year-two customisation ladder. | 0 |
| `wms_tasks` | P8 * | wms | A directed pick-and-put-away work queue for warehouse staff; neither the rule list nor the old schema has one, so it is new warehouse-execution depth beyond the year-one stock passes and sits in the year-two backlog. | 0 |
| `work_order_operations` | P8 * | work-orders | The step list copied onto a released work order and driven start-to-done on the floor; the roadmap schedules the work-orders module in year two, so its step rules wait there. | 0 |
| `work_shifts` | P8 * | hr | The shift definition itself, planned to published to done, that assignments and handovers hang from; staff scheduling is not in year one and waits for the workforce half of year-two hr. | 0 |

## lims — held in `xlarge-lims` since spec 207 step 2.5

The laboratory's four modules claimed these tables and held their rules until
they left the community core for the private `xlarge-lims` (spec 207 step
2.5), with their tests and their `// invariant` markers. They are held there,
not waiting; they are listed here because this checkout no longer has the
manifests that claim them. The count of owed rules per table was not
recomputed for this move; `docs/invariants.md` names them under the `lims_*`
domains.

| Table | Phase | Module | Why it waits | Owes |
|---|---|---|---|---|
| `test_methods` | lims | lab-methods | Held by `lab_methods` in `xlarge-lims` (spec 207 step 2.5). | — |
| `spec_sets` | lims | lab-methods | Held by `lab_methods` in `xlarge-lims` (spec 207 step 2.5). | — |
| `spec_limits` | lims | lab-methods | Held by `lab_methods` in `xlarge-lims` (spec 207 step 2.5). | — |
| `test_panels` | lims | lab-methods | Held by `lab_methods` in `xlarge-lims` (spec 207 step 2.5). | — |
| `test_method_formulas` | lims | lab-methods | Held by `lab_methods` in `xlarge-lims` (spec 207 step 2.5). | — |
| `formula_inputs` | lims | lab-methods | Held by `lab_methods` in `xlarge-lims` (spec 207 step 2.5). | — |
| `analysis_requests` | lims | lab-samples | Held by `lab_samples` in `xlarge-lims` (spec 207 step 2.5). | — |
| `samples` | lims | lab-samples | Held by `lab_samples` in `xlarge-lims` (spec 207 step 2.5). | — |
| `sample_custody_events` | lims | lab-samples | Held by `lab_samples` in `xlarge-lims` (spec 207 step 2.5). | — |
| `sample_tests` | lims | lab-samples | Held by `lab_samples` and `lab_results` in `xlarge-lims` (spec 207 step 2.5). | — |
| `sample_acceptance_rules` | lims | lab-samples | Held by `lab_samples` in `xlarge-lims` (spec 207 step 2.5). | — |
| `analytical_runs` | lims | lab-samples | Held by `lab_samples` in `xlarge-lims` (spec 207 step 2.5). | — |
| `analytical_run_lines` | lims | lab-samples | Held by `lab_samples` in `xlarge-lims` (spec 207 step 2.5). | — |
| `sample_test_reagents` | lims | lab-results | Held by `lab_results` in `xlarge-lims` (spec 207 step 2.5). | — |
| `calculated_results` | lims | lab-results | Held by `lab_results` in `xlarge-lims` (spec 207 step 2.5). | — |
| `instrument_readings` | lims | lab-results | Held by `lab_results` in `xlarge-lims` (spec 207 step 2.5). | — |

## never — this rewrite has decided not to rebuild it

| Table | Phase | Module | Why it waits | Owes |
|---|---|---|---|---|
| `assistant_conversations` | never | agents | The chat history of the old in-app assistant (one row per conversation, title derived from the opening question); the roadmap drops the `assistant` module by name in "Out of scope for year one — Dropped: assistant … replaced by the agent layer", and the P6 agent layer deliberately keeps no chat store: an agent acts as a user with a role and what it does is recorded in the audit trail, so nothing rebuilds a per-user conversation list. | 10 |
| `report_requests` | never * | platform | "Ask the owner for a report", with a daily/weekly/monthly recurrence for the automatic ones; the roadmap's legacy-screens table drops Scheduled reports outright and answers the Reports screen with exportable list surfaces (P1) plus the four P6 statements, so in this rewrite people export what they need themselves instead of queueing a request for someone to fulfil. | 8 |
| `assistant_messages` | never | agents | The old in-app chat assistant's message log; the roadmap drops the `assistant` module by name ("Out of scope for year one — Dropped: assistant … replaced by the agent layer") and the P6 agent layer keeps no chat store of its own: an agent acts as a user with a role and everything it does lands in the audit log. | 6 |
| `kpi_definitions` | never | platform | A KPI target with a direction; the roadmap's out-of-scope list names kpi among the ghost and dormant tables — in the old system it had no menu entry and no owning module, and the dashboard metric component replaces it. | 6 |
| `report_schedules` | never | platform | The recurring "send me this report every Monday" setup: the roadmap's legacy-screens table drops the Scheduled reports screen outright, and its out-of-scope section folds the dropped screens into the Dropped list, so no phase rebuilds it - reporting in the rewrite is exportable list surfaces (P1) plus the four P6 statements, the same decision that already parked report_definitions and report_runs as never. | 5 |
| `kpi_values` | never | platform | The measured values behind those KPI targets; they fall with kpi_definitions under the same ghost-and-dormant decision, and every figure they held is computed live from the operational tables instead. | 4 |
| `courses` | never | none (legacy elearning, dormant) | Superseded by spec 168 (2026-11-01): the previous system's dormant course catalogue is not migrated. The LMS keeps singular `course` rows inside `trainings`, with different rules. Nothing is copied from these rows. | 1 |
| `engineering_change_orders` | never | manufacturing | Change orders that supersede a bill of materials with a new revision: the roadmap lists engineering change orders by name among the ghost and dormant tables, and the BoM they act on is itself parked for year-two manufacturing, so nothing would read them even then. | 1 |
| `enrollments` | never * | none (legacy elearning, dormant) | Superseded by spec 168 (2026-11-01): who finished a legacy course is not migrated. Enrolment in the LMS is `course_enrolment`, a snapshot taken when a course is assigned, and it does not read these rows. | 1 |
| `report_deliveries` | never * | platform | The per-run "it went out to these people and this is how it went" log of a report schedule; it exists only to serve the dropped Scheduled reports screen, so it falls with report_schedules - a one-off export is recorded by the platform's own Exports page (P1) instead. | 1 |
| `ai_insights` | never | assistant | The old AI answer cache keyed by kind, entity and content hash; the roadmap's Dropped list retires the whole assistant module, and the P6 agent layer that replaces it caches nothing, so no module will ever claim this table. | 0 |
| `assistant_contexts` | never * | agents | What business data the old assistant was allowed to pull into a conversation; that job is taken over by the per-tenant agent data policy decided in Decided item 25 (data-blind, masked, full) which ships with the agent layer in P6, so the table itself is not rebuilt. | 0 |
| `assistant_sessions` | never * | agents | The conversation/session header the old chat assistant hung its messages on; it dies with the `assistant` module the roadmap drops, and nothing in year one or in the year-two backlog rebuilds a conversation history — the audit trail is the record instead. | 0 |
| `assistant_tools` | never * | platform | The old assistant's hand-kept catalogue of callable tools; in the rewrite every module's action registry already generates HTTP, OpenAPI, MCP and agent tools (roadmap, stack line), so the tool list is derived from code and never stored in a table. | 0 |
| `lessons` | never * | none (legacy elearning, dormant) | Superseded by spec 168 (2026-11-01): the previous system's lesson rows are not migrated. A course's lessons are singular `lesson` rows on a frozen revision, and they do not read these rows. | 0 |
| `report_definitions` | never * | platform | A saved user-built report; the rewrite declines a report builder — reporting is exportable list surfaces (P1) plus the four P6 statements, and the Reports, Scheduled reports and PDF designer screens are dropped. | 0 |
| `report_runs` | never * | platform | The run history of that report builder; with no builder to run, one-off exports are recorded by the platform's own exports page instead. | 0 |
| `web_listings` | never | none (legacy ecommerce, dormant) | The storefront listing that publishes a product and its price to a public catalogue; the roadmap names web listings among the ghost and dormant tables, and year one sells through quotes, orders and invoices in P4, not a shop. | 0 |

---

330 tables, of which 93 are marked `*`: the roadmap does not name that table
or its module in that phase, and the placement is a reading rather than a
citation. Those are the ones to check first when a phase opens and something is
missing.

Written 2026-09-16 from the roadmap, one reader per domain. Edit it by hand
from here: it is a decision record, not an output.
