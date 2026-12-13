//! What an agent may do: a set of one person's rights, lent (spec 033, ADR
//! 0013).
//!
//! A module names sets of its actions a person may lend an agent
//! (`[[lends]]` in its `module.toml`): the first is the sales module's
//! *drafting quotes*. A person lends one for a time and at a rate, so many
//! actions an hour, and takes it back in one act. The lending narrows and never
//! widens: every call the agent makes is the person's own, through the same
//! registry, refused whatever they are refused, and refused with its own code
//! (`agent.not_lent`) whatever the set does not name.
//!
//! The registry asks this module, on every call an agent makes, whether the
//! lending still holds and has calls left this hour: a lending taken back stops
//! the agent at its next call, whatever it was doing. The chain names the
//! person, that an agent held the authority, and the lending it spent.

use chrono::{DateTime, Timelike, Utc};
use serde::{Deserialize, Serialize};
use surrealdb::types::SurrealValue;

use crate::context::Ctx;
use crate::db::Handle;
use crate::error::{AppError, Result};
use crate::registry::{ActionDef, ActionKind};

/// The lending an agent's call spends: its id, and the set it lends.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Lent {
    pub id: String,
    pub rights: String,
}

/// The word a module's generated set of writes is named by (spec 211):
/// `<module>.agent_writes`, what a connector's `xl.write.<module>` lends.
pub const AGENT_WRITES: &str = "agent_writes";

/// The name of a module's generated set of writes.
pub fn agent_writes_of(module: &str) -> String {
    format!("{module}.{AGENT_WRITES}")
}

/// Whether a set is a module's generated writes, made for connectors (spec
/// 211). The in-app assistant neither offers one nor drafts under one: its
/// sets are the ones a module declares.
pub fn is_agent_writes(name: &str) -> bool {
    name.strip_suffix(AGENT_WRITES)
        .is_some_and(|module| module.len() > 1 && module.ends_with('.'))
}

/// A set of rights a module lets a person lend: its name, the actions it
/// names, how many an hour and for how many days.
#[derive(Debug, Clone, Serialize)]
pub struct Rights {
    pub name: String,
    pub summary: String,
    pub actions: Vec<String>,
    pub rate: i64,
    pub days: i64,
}

/// A lending, as its person is shown it.
#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct Lending {
    pub id: String,
    pub person: String,
    pub rights: String,
    pub rate: i64,
    pub lent_at: DateTime<Utc>,
    pub until: DateTime<Utc>,
    pub taken_back_at: Option<DateTime<Utc>>,
}

impl Lending {
    /// Neither taken back nor past its end, at this instant.
    pub fn holds_at(&self, now: DateTime<Utc>) -> bool {
        self.taken_back_at.is_none() && self.until > now
    }
}

const FIELDS: &str = "record::id(id) AS id, person, rights, rate, lent_at, until, taken_back_at";

/// The status a refusal of this module answers with: not lent and ended are
/// forbidden, over the rate is too many. A `THROW` carries only the code.
fn with_status(mut err: AppError) -> AppError {
    err.status = match err.code.as_str() {
        "agent.over_rate" => 429,
        "agent.not_lent" | "agent.lending_ended" => 403,
        _ => err.status,
    };
    err
}

/// The hour a call is counted in, as the record key's tail: `2026100614`.
fn hour_of(at: DateTime<Utc>) -> (String, DateTime<Utc>) {
    let start = at
        .with_minute(0)
        .and_then(|at| at.with_second(0))
        .and_then(|at| at.with_nanosecond(0))
        .unwrap_or(at);
    (start.format("%Y%m%d%H").to_string(), start)
}

/// Spend one call of the lending this context carries, or say why not: the
/// lending is not this person's or this set's, was taken back, has ended, or
/// has no calls left this hour. A refused call spends nothing.
pub async fn spend(ctx: &Ctx, lent: &Lent) -> Result<()> {
    let now = ctx.now();
    let (hour, starts) = hour_of(now);
    ctx.handle()
        .guarded(
            "LET $l = (SELECT person, rights, rate, until, taken_back_at
                        FROM ONLY type::record('lending', $id));
             IF $l = NONE OR $l.person != $person OR $l.rights != $rights {
                 THROW '{\"code\":\"agent.not_lent\"}'
             };
             IF $l.taken_back_at OR $l.until <= <datetime> $now {
                 THROW '{\"code\":\"agent.lending_ended\"}'
             };
             LET $used = (UPSERT type::record('lending_use', $tally)
                 SET lending = $id, hour = <datetime> $hour, calls += 1
                 RETURN VALUE calls);
             IF $used[0] > $l.rate {
                 THROW '{\"code\":\"agent.over_rate\"}'
             };",
        )
        .bind("id", &lent.id)
        .bind("person", ctx.actor())
        .bind("rights", &lent.rights)
        .bind("now", now)
        .bind("hour", starts)
        .bind("tally", format!("{}_{hour}", lent.id))
        .run()
        .await
        .map_err(with_status)?;
    Ok(())
}

/// Whether the lending this context carries still holds, without spending a
/// call: what a run asks before it puts a reference back (spec 033).
pub async fn still_lent(ctx: &Ctx, lent: &Lent) -> Result<()> {
    let found = one(ctx.handle(), &lent.id).await?;
    match found {
        Some(lending) if lending.person == ctx.actor() && lending.rights == lent.rights => {
            if lending.holds_at(ctx.now()) {
                Ok(())
            } else {
                Err(AppError::forbidden("agent.lending_ended"))
            }
        }
        _ => Err(AppError::forbidden("agent.not_lent")),
    }
}

async fn one(handle: &Handle, id: &str) -> Result<Option<Lending>> {
    let mut found = handle
        .conn()
        .query(format!(
            "SELECT {FIELDS} FROM ONLY type::record('lending', $id)"
        ))
        .bind(("id", id.to_string()))
        .await
        .map_err(AppError::from)?;
    found.take(0).map_err(AppError::from)
}

/// The person's lending of this set that holds now, if there is one.
pub async fn live(ctx: &Ctx, rights: &str) -> Result<Option<Lending>> {
    let mut found = ctx
        .handle()
        .conn()
        .query(format!(
            "SELECT {FIELDS} FROM lending
             WHERE person = $person AND rights = $rights
               AND taken_back_at = NONE AND until > <datetime> $now
             ORDER BY lent_at DESC LIMIT 1"
        ))
        .bind(("person", ctx.actor().to_string()))
        .bind(("rights", rights.to_string()))
        .bind(("now", ctx.now()))
        .await
        .map_err(AppError::from)?;
    let rows: Vec<Lending> = found.take(0).map_err(AppError::from)?;
    Ok(rows.into_iter().next())
}

/// The person's lendings, newest first; an owner's, everybody's. One page,
/// so a workspace with more than a page still has a next one.
async fn lendings(ctx: &Ctx, page: &crate::page::Page) -> Result<serde_json::Value> {
    let owner = ctx.role() == crate::identity::Role::Owner;
    let filter: &[&str] = if owner { &[] } else { &["person = $person"] };
    let mut binds = Vec::new();
    if !owner {
        binds.push(("person", serde_json::Value::String(ctx.actor().to_string())));
    }
    let listing = crate::page::read(
        ctx.handle(),
        crate::page::Source {
            table: "lending",
            fields: FIELDS,
            order_by: "lent_at",
            sort_key: crate::page::SortKey::Time,
            newest_first: true,
            filter,
        },
        page,
        binds,
        |row: &Lending| crate::page::Cursor::at(row.lent_at.to_rfc3339(), row.id.clone()),
    )
    .await?;
    crate::page::answer(listing).await
}

/// The person's own lendings that hold now.
async fn lent_now(ctx: &Ctx) -> Result<Vec<Lending>> {
    let mut found = ctx
        .handle()
        .conn()
        .query(format!(
            "SELECT {FIELDS} FROM lending
             WHERE person = $person AND taken_back_at = NONE AND until > <datetime> $now
             ORDER BY lent_at DESC LIMIT 200"
        ))
        .bind(("person", ctx.actor().to_string()))
        .bind(("now", ctx.now()))
        .await
        .map_err(AppError::from)?;
    found.take(0).map_err(AppError::from)
}

#[derive(Debug, Deserialize)]
struct Lend {
    rights: String,
}

/// Lend a set of one's own rights, or lend it again: a lending that holds is
/// renewed for the set's days from now, at the set's rate.
///
/// One lending of a set holds for a person at a time, guarded by a write to
/// the same record (the company's rule, 2026-10-06): every lending
/// of a person's set goes through their slot for it, so two at once collide
/// there, and the one run again finds the other's lending and renews it rather
/// than making a second. Reading first and then deciding would let both make
/// one.
pub(crate) async fn lend(ctx: &Ctx, rights: &Rights) -> Result<Lending> {
    let now = ctx.now();
    let until = now + chrono::TimeDelta::days(rights.days);
    if let Some(before) = live(ctx, &rights.name).await? {
        ctx.remember(&before);
    }
    let slot = format!("{}_{}", ctx.actor(), rights.name);
    ctx.handle()
        .guarded(
            "LET $held = (SELECT VALUE record::id(id) FROM lending
                 WHERE id = type::record('lending', type::record('lending_slot', $slot).current ?? '-')
                   AND taken_back_at = NONE AND until > <datetime> $now)[0];
             LET $id = $held ?? $fresh;
             UPSERT type::record('lending', $id) SET
                 person = $person, rights = $rights, rate = $rate,
                 lent_at = lent_at ?? <datetime> $now, until = <datetime> $until,
                 taken_back_at = NONE;
             UPSERT type::record('lending_slot', $slot) SET current = $id, at = <datetime> $now;",
        )
        .bind("slot", &slot)
        .bind("fresh", crate::ids::new_id())
        .bind("person", ctx.actor())
        .bind("rights", &rights.name)
        .bind("rate", rights.rate)
        .bind("now", now)
        .bind("until", until)
        .run()
        .await?;
    live(ctx, &rights.name)
        .await?
        .ok_or_else(|| AppError::internal("agent.lending_not_written"))
}

#[derive(Debug, Deserialize)]
struct ById {
    id: String,
}

/// Take a lending back: the person's own, or anybody's for an owner. Its agent
/// is stopped at its next call; the row stays, saying when.
async fn take_back(ctx: &Ctx, id: &str) -> Result<Lending> {
    let before = one(ctx.handle(), id)
        .await?
        .ok_or_else(|| AppError::not_found("agent.no_such_lending"))?;
    if before.person != ctx.actor() && ctx.role() != crate::identity::Role::Owner {
        return Err(AppError::not_found("agent.no_such_lending"));
    }
    ctx.remember(&before);
    ctx.handle()
        .guarded(
            "UPDATE type::record('lending', $id)
                 SET taken_back_at = taken_back_at ?? <datetime> $now;",
        )
        .bind("id", id)
        .bind("now", ctx.now())
        .run()
        .await?;
    one(ctx.handle(), id)
        .await?
        .ok_or_else(|| AppError::internal("agent.lending_not_written"))
}

/// A person's own act: an agent lends nothing, not even to itself, and a
/// script holding a key lends nothing for the person behind it.
pub(crate) fn the_person_s_own(ctx: &Ctx) -> Result<()> {
    if ctx.principal().kind != "person" {
        return Err(
            AppError::forbidden("agent.person_only").with("kind", ctx.principal().kind.clone())
        );
    }
    Ok(())
}

fn read<T: serde::de::DeserializeOwned>(input: serde_json::Value) -> Result<T> {
    serde_json::from_value(input).map_err(|err| {
        tracing::debug!(error = %err, "a lending call was not shaped as expected");
        AppError::new("action.bad_input")
    })
}

fn out<T: Serialize>(value: &T) -> Result<serde_json::Value> {
    serde_json::to_value(value).map_err(|_| AppError::internal("action.bad_output"))
}

/// What everybody may do with their own rights: see the sets, lend one, see
/// what they lent, take it back.
pub fn definitions() -> Vec<ActionDef> {
    vec![
        ActionDef {
            name: "agents.lendings",
            permission: "agents.own",
            kind: ActionKind::Read,
            confirm: false,
            script_safe: false,
            summary: "What this person has lent an agent, newest first; an owner sees everybody's",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let page = if input.is_null() {
                        crate::page::Page::default()
                    } else {
                        crate::wire::read(input)?
                    };
                    lendings(&ctx, &page).await
                })
            },
        },
        ActionDef {
            name: "agents.lent",
            permission: "agents.own",
            kind: ActionKind::Read,
            confirm: false,
            script_safe: false,
            summary: "This person's lendings that hold now: what a request in words may be made under",
            personal: &[],
            handler: |ctx, _input| Box::pin(async move { out(&lent_now(&ctx).await?) }),
        },
        ActionDef {
            name: "agents.take_back",
            permission: "agents.own",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "Take a lending back; its agent stops at its next call",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let asked: ById = read(input)?;
                    out(&take_back(&ctx, &asked.id).await?)
                })
            },
        },
        ActionDef {
            name: "agents.rights",
            permission: "agents.own",
            kind: ActionKind::Read,
            confirm: false,
            script_safe: false,
            summary: "The sets of rights a person may lend an agent, and what each covers",
            personal: &[],
            handler: |_ctx, _input| {
                Box::pin(async move {
                    out(&catalog()
                        .into_values()
                        .filter(|set| !is_agent_writes(&set.name))
                        .collect::<Vec<_>>())
                })
            },
        },
        ActionDef {
            name: "agents.lend",
            permission: "agents.own",
            kind: ActionKind::Write,
            confirm: true,
            script_safe: false,
            summary: "Lend an agent one set of one's own rights, for the set's days at its rate, or lend it again",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    the_person_s_own(&ctx)?;
                    let asked: Lend = read(input)?;
                    let rights = catalog().remove(&asked.rights).ok_or_else(|| {
                        AppError::new("agent.no_such_rights")
                            .with("rights", &asked.rights)
                            .on_field("rights")
                    })?;
                    out(&lend(&ctx, &rights).await?)
                })
            },
        },
    ]
}

/// The sets every registry built in this process checked, by name. A handler
/// is a plain function and cannot hold the registry, so the registry tells
/// this module what it checked, as `agents::configure` is told the server's
/// settings; a set named twice is the same set.
static CATALOG: std::sync::LazyLock<std::sync::Mutex<std::collections::BTreeMap<String, Rights>>> =
    std::sync::LazyLock::new(|| std::sync::Mutex::new(std::collections::BTreeMap::new()));

/// The sets this build names, as the registry checked them.
pub fn catalog() -> std::collections::BTreeMap<String, Rights> {
    CATALOG.lock().map(|sets| sets.clone()).unwrap_or_default()
}

/// Keep a set a registry checked.
pub(crate) fn know(rights: &Rights) {
    if let Ok(mut sets) = CATALOG.lock() {
        sets.insert(rights.name.clone(), rights.clone());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_call_is_counted_in_the_hour_it_falls_in() {
        let at = "2026-10-06T14:59:59.900Z"
            .parse::<DateTime<Utc>>()
            .expect("an instant");
        let (key, starts) = hour_of(at);
        assert_eq!(key, "2026100614");
        assert_eq!(starts.to_rfc3339(), "2026-10-06T14:00:00+00:00");
        let (next, _) = hour_of(at + chrono::TimeDelta::milliseconds(100));
        assert_eq!(next, "2026100615");
    }
}
