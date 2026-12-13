//! The amounts from which a gated subject asks for somebody's yes, and who
//! decides, set by the owner on a screen (spec 009).
//!
//! The approval primitive (`approval.rs`) reads a policy. Until spec 009 a
//! policy was a module's seeded default or a row somebody wrote by hand, so a
//! workspace could not raise the amount at which a second pair of eyes is
//! asked for without a script. These are the actions behind the screen: the
//! tiers listed, added, corrected in place and removed.
//!
//! - The owner changes them; the owner and the managers see them (decided
//!   2026-09-29). `approvals.configure` is a verb nobody
//!   has given a meaning to, which is what keeps it the owner's alone
//!   (`permission::Verb::Unknown`).
//! - One tier per subject, transition and amount (`docs/invariants.md` 157):
//!   the schema's unique index, answered in words.
//! - A tier removed is gone, so the same amount can be defined again
//!   (`docs/invariants.md` 156). Nothing points at a tier: a request copies the
//!   steps it was asked under onto its own rows when it is asked, so a request
//!   already waiting keeps the decision it was made under.
//! - A tier is read at a version and changed and removed at that version
//!   (contract rule 5).
//! - The roles decide in order, one box each, because a form has no box that
//!   holds a list: a first step always, a second and a third when they are
//!   wanted. `none`, or nothing, is no step.

use std::sync::OnceLock;

use rust_decimal::Decimal;
use surrealdb::types::SurrealValue;

use crate::approval::EffectDef;
use crate::db::Handle;
use crate::error::{AppError, Result};
use crate::page::{Cursor, Listing, Page, SortKey, Source};
use crate::registry::{ActionDef, ActionKind};
use crate::wire::tidy;

/// Who reads the tiers: the owner and the managers.
pub const READ: &str = "approvals.admin";

/// Who changes them: the owner alone. The day somebody gives `configure` a
/// meaning, `the_tiers_are_the_owners_to_change` goes red and the question is
/// asked again on purpose.
pub const CONFIGURE: &str = "approvals.configure";

/// The roles that may decide a step. Staff decide nothing: the permission to
/// decide (`approvals.approve`) does not reach them, so a step for staff would
/// wait for ever.
pub const DECIDERS: [&str; 4] = ["owner", "manager", "operator", "accountant"];

/// The word a screen sends for "no step here".
pub const NO_STEP: &str = "none";

/// One tier, as the screen that sets them shows it.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct Tier {
    pub id: String,
    /// What kind of thing it gates: `stock.adjustment`.
    pub subject: String,
    /// One transition of it, or absent for the whole subject.
    pub transition: Option<String>,
    /// The amount it starts at.
    pub from_amount: Decimal,
    /// The roles that decide, in order.
    pub steps: Vec<String>,
    /// The same steps, one box each, as the screen reads and corrects them:
    /// the second and the third are `none` when they are not there.
    pub first_step: Option<String>,
    pub second_step: Option<String>,
    pub third_step: Option<String>,
    /// Whether one person may hold two of the steps.
    pub one_person_may_repeat: bool,
    /// A rule table whose answer is the first step's role (spec 134).
    pub first_step_from: Option<String>,
    pub version: i64,
}

/// A step that is not there reads as `none`, the word a screen sends for it,
/// so a box shows what the tier says and a form's answer says what was sent.
const FIELDS: &str = "record::id(id) AS id, subject, transition, from_amount, steps, \
     steps[0] AS first_step, steps[1] ?? 'none' AS second_step, \
     steps[2] ?? 'none' AS third_step, one_person_may_repeat, first_step_from, version";

/// A subject this build can gate, for the picker that adds a tier.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Gated {
    pub subject: String,
}

/// A new tier.
#[derive(Debug, Clone, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewTier {
    pub subject: String,
    #[serde(default)]
    pub transition: Option<String>,
    /// Zero when left out: the tier that always applies.
    #[serde(default)]
    pub from_amount: Option<Decimal>,
    pub first_step: String,
    #[serde(default)]
    pub second_step: Option<String>,
    #[serde(default)]
    pub third_step: Option<String>,
    #[serde(default)]
    pub one_person_may_repeat: bool,
    /// A rule table's key, whose answer is the first step's role.
    #[serde(default)]
    pub first_step_from: Option<String>,
}

/// What may change of a tier, and which of those the caller mentioned
/// (contract rule 17). The subject and the transition are what the tier is;
/// a tier for something else is another tier.
#[derive(Debug, Clone, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TierChange {
    pub id: String,
    pub version: i64,
    #[serde(default, deserialize_with = "crate::wire::mentioned")]
    pub from_amount: Option<Option<Decimal>>,
    #[serde(default, deserialize_with = "crate::wire::mentioned")]
    pub first_step: Option<String>,
    #[serde(default, deserialize_with = "crate::wire::mentioned")]
    pub second_step: Option<Option<String>>,
    #[serde(default, deserialize_with = "crate::wire::mentioned")]
    pub third_step: Option<Option<String>>,
    #[serde(default, deserialize_with = "crate::wire::mentioned")]
    pub one_person_may_repeat: Option<bool>,
    #[serde(default, deserialize_with = "crate::wire::mentioned")]
    pub first_step_from: Option<Option<String>>,
}

/// One tier, at the version it was read at.
#[derive(Debug, Clone, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TierAt {
    pub id: String,
    pub version: i64,
}

#[derive(Debug, Clone, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct ById {
    id: String,
}

/// The subjects this build can gate: the ones its modules' approved work is
/// bound to (`EffectDef::subject`), set when the registry is built.
static GATED: OnceLock<Vec<(&'static str, &'static str)>> = OnceLock::new();

/// The writes of this build the owner may gate as themselves (spec 134),
/// each with its module, set once every action is in the registry.
static WRITES: OnceLock<Vec<(&'static str, String)>> = OnceLock::new();

/// Say which writes of this build may be gated as themselves
/// (`Registry::gateable_writes`): the server does, once its registry is
/// built. The first build of a process is the one kept.
pub fn know_writes(writes: Vec<(&'static str, &'static str)>) {
    let _ = WRITES.set(
        writes
            .into_iter()
            .map(|(module, action)| (module, crate::approval::any_write(action)))
            .collect(),
    );
}

/// The subjects of the writes that may be gated as themselves, once known.
pub fn known_writes() -> Vec<String> {
    WRITES
        .get()
        .into_iter()
        .flatten()
        .map(|(_, subject)| subject.clone())
        .collect()
}

/// A rule table named for the first step must be one there is.
async fn table_exists(handle: &Handle, table: Option<&str>) -> Result<()> {
    if let Some(table) = table
        && crate::rules::by_key(handle, table).await?.is_none()
    {
        return Err(AppError::new("rules.no_such_table")
            .with("key", table)
            .on_field("firstStepFrom"));
    }
    Ok(())
}

/// The steps, as the roles that decide in order: each a deciding role, none
/// after a gap, and at least one.
fn steps(
    first: Option<String>,
    second: Option<String>,
    third: Option<String>,
) -> Result<Vec<String>> {
    let given = [
        ("firstStep", first),
        ("secondStep", second),
        ("thirdStep", third),
    ];
    let mut steps = Vec::new();
    let mut gap = false;
    for (field, step) in given {
        let step = tidy(step).filter(|step| step != NO_STEP);
        match step {
            None => gap = true,
            Some(role) => {
                if !DECIDERS.contains(&role.as_str()) {
                    return Err(AppError::new("approvals.not_a_deciding_role")
                        .with("role", role)
                        .on_field(field));
                }
                if gap {
                    return Err(AppError::new("approvals.step_skipped").on_field(field));
                }
                steps.push(role);
            }
        }
    }
    if steps.is_empty() {
        return Err(AppError::new("approvals.no_step").on_field("firstStep"));
    }
    Ok(steps)
}

fn amount(given: Option<Decimal>) -> Result<Decimal> {
    let amount = given.unwrap_or(Decimal::ZERO);
    if amount < Decimal::ZERO {
        return Err(AppError::new("approvals.amount_below_zero").on_field("fromAmount"));
    }
    Ok(amount)
}

/// The same subject, transition and amount twice is one tier too many
/// (`docs/invariants.md` 157).
fn taken(err: AppError) -> AppError {
    if err.code == "db.duplicate" {
        AppError::new("approvals.tier_taken").on_field("fromAmount")
    } else {
        err
    }
}

/// A page of the tiers, by the amount each starts at: a subject's tiers read
/// as the steps they are, from nought upwards, and the subject stands beside
/// each.
pub async fn list(handle: &Handle, page: &Page) -> Result<Listing<Tier>> {
    crate::page::read(
        handle,
        Source {
            table: "approval_policy",
            fields: FIELDS,
            order_by: "from_amount",
            sort_key: SortKey::Number,
            newest_first: false,
            filter: &[],
        },
        page,
        Vec::new(),
        |row: &Tier| Cursor::at(row.from_amount.to_string(), row.id.clone()),
    )
    .await
}

/// One tier by id, or `approvals.no_such_tier`.
pub async fn get(handle: &Handle, id: &str) -> Result<Tier> {
    let mut response = handle
        .conn()
        .query(format!(
            "SELECT {FIELDS} FROM type::record('approval_policy', $id)"
        ))
        .bind(("id", id.to_string()))
        .await
        .map_err(AppError::from)?;
    let found: Option<Tier> = response.take(0).map_err(AppError::from)?;
    found.ok_or_else(|| AppError::not_found("approvals.no_such_tier").with("id", id))
}

/// Add a tier for a subject this workspace can gate.
pub async fn add(handle: &Handle, gated: &[String], input: NewTier) -> Result<Tier> {
    let subject = input.subject.trim().to_string();
    if !gated.contains(&subject) {
        return Err(AppError::new("approvals.no_such_subject")
            .with("subject", &subject)
            .on_field("subject"));
    }
    let steps = steps(Some(input.first_step), input.second_step, input.third_step)?;
    let from_amount = amount(input.from_amount)?;
    let first_step_from = tidy(input.first_step_from);
    table_exists(handle, first_step_from.as_deref()).await?;
    let id = crate::ids::new_id();
    handle
        .guarded(
            "CREATE type::record('approval_policy', $id) SET
                 subject = $subject,
                 transition = $transition ?? NONE,
                 from_amount = <decimal> $from_amount,
                 steps = $steps,
                 one_person_may_repeat = $repeat,
                 first_step_from = $first_step_from ?? NONE",
        )
        .bind("first_step_from", first_step_from)
        .bind("id", &id)
        .bind("subject", &subject)
        .bind("transition", tidy(input.transition))
        .bind("from_amount", from_amount.to_string())
        .bind("steps", &steps)
        .bind("repeat", input.one_person_may_repeat)
        .run()
        .await
        .map_err(taken)?;
    get(handle, &id).await
}

/// Change what was named, and only that, at the version it was read at.
pub async fn update(handle: &Handle, change: TierChange) -> Result<Tier> {
    let now = get(handle, &change.id).await?;
    let steps = steps(
        change.first_step.or(now.first_step),
        change.second_step.unwrap_or(now.second_step),
        change.third_step.unwrap_or(now.third_step),
    )?;
    let from_amount = match change.from_amount {
        Some(given) => amount(given)?,
        None => now.from_amount,
    };
    let repeat = change
        .one_person_may_repeat
        .unwrap_or(now.one_person_may_repeat);
    let first_step_from = match change.first_step_from {
        Some(given) => tidy(given),
        None => now.first_step_from,
    };
    table_exists(handle, first_step_from.as_deref()).await?;
    let mut committed = handle
        .guarded(
            "UPDATE type::record('approval_policy', $id) SET
                 from_amount = <decimal> $from_amount,
                 steps = $steps,
                 one_person_may_repeat = $repeat,
                 first_step_from = $first_step_from ?? NONE,
                 version = version + 1
             WHERE version = $version
             RETURN VALUE record::id(id)",
        )
        .bind("id", &change.id)
        .bind("version", change.version)
        .bind("from_amount", from_amount.to_string())
        .bind("steps", &steps)
        .bind("repeat", repeat)
        .bind("first_step_from", first_step_from)
        .run()
        .await
        .map_err(taken)?;
    let wrote: Vec<String> = committed.answer()?;
    if wrote.is_empty() {
        return Err(stale(&change.id));
    }
    get(handle, &change.id).await
}

/// Remove a tier for good, at the version it was read at, so the same amount
/// can be defined again (`docs/invariants.md` 156). Answers what was removed.
pub async fn remove(handle: &Handle, at: TierAt) -> Result<Tier> {
    let was = get(handle, &at.id).await?;
    let mut committed = handle
        .guarded(
            "LET $gone = (DELETE type::record('approval_policy', $id)
                 WHERE version = $version
                 RETURN BEFORE);
             RETURN array::len($gone);",
        )
        .bind("id", &at.id)
        .bind("version", at.version)
        .run()
        .await?;
    let removed: Option<i64> = committed.answer()?;
    if removed.unwrap_or(0) == 0 {
        return Err(stale(&at.id));
    }
    Ok(was)
}

fn stale(id: &str) -> AppError {
    AppError::new("approvals.tier_stale")
        .with("id", id)
        .on_field("version")
}

/// The subjects this workspace can gate: those of the build whose module it
/// has, and each write of those modules as itself (spec 134).
fn gated_here(ctx: &crate::context::Ctx) -> Vec<String> {
    let here =
        |module: &str| ctx.entitled().contains(module) || crate::entitlement::is_platform(module);
    let mut gated: Vec<String> = GATED
        .get()
        .into_iter()
        .flatten()
        .filter(|(module, _)| here(module))
        .map(|(_, subject)| (*subject).to_string())
        .collect();
    gated.extend(
        WRITES
            .get()
            .into_iter()
            .flatten()
            .filter(|(module, _)| here(module))
            .map(|(_, subject)| subject.clone()),
    );
    gated
}

fn answer<T: serde::Serialize>(value: T) -> Result<serde_json::Value> {
    serde_json::to_value(value).map_err(|_| AppError::internal("action.bad_output"))
}

/// The tiers' actions. The build's approved work comes in so the screen can
/// offer the subjects it is bound to, and nothing else.
pub fn definitions(effects: &'static [EffectDef]) -> Vec<ActionDef> {
    let _ = GATED.set({
        let mut gated: Vec<(&'static str, &'static str)> = effects
            .iter()
            .map(|effect| (crate::entitlement::module_of(effect.action), effect.subject))
            .collect();
        gated.sort_unstable();
        gated.dedup();
        gated
    });
    vec![
        ActionDef {
            name: "approvals.policies",
            permission: READ,
            kind: ActionKind::Read,
            confirm: false,
            script_safe: false,
            summary: "A page of the approval tiers: from which amount a subject asks whom",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let page: Page = crate::wire::read(input)?;
                    answer(list(ctx.handle(), &page).await?)
                })
            },
        },
        ActionDef {
            name: "approvals.policy",
            permission: READ,
            kind: ActionKind::Read,
            confirm: false,
            script_safe: false,
            summary: "One approval tier by id",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let asked: ById = crate::wire::read(input)?;
                    answer(get(ctx.handle(), &asked.id).await?)
                })
            },
        },
        ActionDef {
            name: "approvals.subjects",
            permission: READ,
            kind: ActionKind::Read,
            confirm: false,
            script_safe: false,
            summary: "What this workspace can gate, for a new tier: the subjects its modules \
                      offer, and any of its writes as itself",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    // Typed into, as a picker is: every write of the build is
                    // a long list, and a few letters of its name find one.
                    let page: Page = crate::wire::read(input)?;
                    let typed = page.searched().map(str::to_lowercase);
                    let rows: Vec<Gated> = gated_here(&ctx)
                        .into_iter()
                        .filter(|subject| {
                            typed
                                .as_deref()
                                .is_none_or(|typed| subject.to_lowercase().contains(typed))
                        })
                        .map(|subject| Gated { subject })
                        .collect();
                    answer(serde_json::json!({ "rows": rows, "nextCursor": null }))
                })
            },
        },
        ActionDef {
            name: "approvals.add_policy",
            permission: CONFIGURE,
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "Add an approval tier: from which amount a subject asks whom, in order",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let tier: NewTier = crate::wire::read(input)?;
                    answer(add(ctx.handle(), &gated_here(&ctx), tier).await?)
                })
            },
        },
        ActionDef {
            name: "approvals.update_policy",
            permission: CONFIGURE,
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "Change an approval tier's amount, steps or repeat rule, at a version",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let change: TierChange = crate::wire::read(input)?;
                    ctx.remember(&get(ctx.handle(), &change.id).await?);
                    answer(update(ctx.handle(), change).await?)
                })
            },
        },
        ActionDef {
            name: "approvals.remove_policy",
            permission: CONFIGURE,
            kind: ActionKind::Write,
            confirm: true,
            script_safe: false,
            summary: "Remove an approval tier for good, at a version",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let at: TierAt = crate::wire::read(input)?;
                    ctx.remember(&get(ctx.handle(), &at.id).await?);
                    answer(remove(ctx.handle(), at).await?)
                })
            },
        },
    ]
}
