//! Scripts as rows, drafts, approvals and runs (spec 135 and 136).

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use surrealdb::types::SurrealValue;
use xlarge_platform::context::Ctx;
use xlarge_platform::db::Handle;
use xlarge_platform::error::{AppError, Result};
use xlarge_platform::event::{self, Event, SubscriberDef};
use xlarge_platform::identity::Role;
use xlarge_platform::notify::{self, Message, To};
use xlarge_platform::page::{Listing, Page};
use xlarge_platform::registry::{ActionDef, ActionKind, Registry, SubjectDef};
use xlarge_platform::wire::{self, tidy};

use crate::engine::{
    Call, Ended, Limits, MOST_CALLS, MOST_OPERATIONS, Now, Outcome, WALL_SECS, run, version_digest,
};
use crate::runs::{admit, inside_a_run};

const ADMIN: &str = "scripts.admin";
const WRITE: &str = "scripts.write";
const CONFIGURE: &str = "scripts.configure";

const FIELDS: &str = "record::id(id) AS id, name, created_by, version";
const VERSION_FIELDS: &str = "record::id(id) AS id, script, n, text, digest, grants, status, \
     operations, wall_ms, calls, approved_by";

static OFFERED: AtomicBool = AtomicBool::new(false);
static BUILD: OnceLock<Build> = OnceLock::new();

/// Whether this server offers scripts: `XLARGE_SCRIPTS=on`. Off by default.
pub fn offered() -> bool {
    OFFERED.load(Ordering::Relaxed)
}

pub fn set_offered(on: bool) {
    OFFERED.store(on, Ordering::Relaxed);
}

fn here() -> Result<()> {
    if offered() {
        Ok(())
    } else {
        Err(AppError::not_found("scripts.off"))
    }
}

/// The registry of this build, so a script's `call` reaches the same door.
pub struct Build {
    pub registry: fn() -> Result<Registry>,
    /// What a run's two seconds are read from: `Instant::now` on a server,
    /// `stopped_clock` in a test that is not about them.
    pub now: Now,
}

/// Remember the registry even when scripts are switched off. The stage robot
/// (spec 174) runs through this door whether or not the owner may write
/// scripts. The first call wins; a later one with the same registry is a no-op.
pub fn know(build: Build) -> bool {
    BUILD.set(build).is_ok()
}

fn build() -> Result<&'static Build> {
    BUILD
        .get()
        .ok_or_else(|| AppError::internal("scripts.no_build"))
}

fn registry() -> Result<Registry> {
    (build()?.registry)()
}

fn owner(ctx: &Ctx) -> Result<()> {
    if ctx.role() == Role::Owner {
        Ok(())
    } else {
        Err(AppError::forbidden("scripts.not_the_owner"))
    }
}

fn out<T: Serialize>(value: T) -> Result<serde_json::Value> {
    serde_json::to_value(value).map_err(|_| AppError::internal("action.bad_output"))
}

#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
struct Script {
    pub id: String,
    pub name: String,
    pub created_by: String,
    pub version: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
struct Version {
    pub id: String,
    pub script: String,
    pub n: i64,
    pub text: String,
    pub digest: String,
    pub grants: Vec<String>,
    pub status: String,
    pub operations: i64,
    pub wall_ms: i64,
    pub calls: i64,
    pub approved_by: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct NewScript {
    name: String,
    text: String,
    #[serde(default)]
    grants: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Edit {
    id: String,
    text: String,
    #[serde(default)]
    grants: Option<String>,
    #[serde(default)]
    version: i64,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ById {
    id: String,
}

/// What the owner approves: the draft, and the digest the screen showed.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Approving {
    id: String,
    digest: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Running {
    id: String,
    #[serde(default)]
    input: serde_json::Value,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Subscribing {
    id: String,
    event: String,
}

/// A script may be granted only an action this build marks `script_safe`.
/// A name this build does not have is not safe. The call refuses a stored
/// grant of anything else the same way, apart from a confirm, which is
/// answered `scripts.needs_the_person`.
fn grants_of(registry: &Registry, raw: &str) -> Result<Vec<String>> {
    let mut grants = Vec::new();
    for part in raw.split([',', ' ', '\n']) {
        let name = part.trim();
        if name.is_empty() {
            continue;
        }
        if !name.contains('.')
            || !name
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '.' || c == '_')
        {
            return Err(AppError::new("scripts.grant_not_an_action")
                .with("action", name)
                .on_field("grants"));
        }
        let safe = registry.get(name).is_ok_and(|def| def.script_safe);
        if !safe {
            return Err(AppError::new("scripts.not_for_a_script")
                .with("action", name)
                .on_field("grants"));
        }
        grants.push(name.to_string());
    }
    Ok(grants)
}

fn limits_of(row: &Version) -> Limits {
    Limits {
        operations: u64::try_from(row.operations).unwrap_or(MOST_OPERATIONS),
        wall: Duration::from_millis(u64::try_from(row.wall_ms).unwrap_or(WALL_SECS * 1000)),
        calls: u32::try_from(row.calls).unwrap_or(MOST_CALLS),
        ..Limits::default()
    }
}

async fn get(handle: &Handle, id: &str) -> Result<Script> {
    let mut found = handle
        .conn()
        .query(format!("SELECT {FIELDS} FROM type::record('script', $id)"))
        .bind(("id", id.to_string()))
        .await
        .map_err(AppError::from)?;
    let row: Option<Script> = found.take(0).map_err(AppError::from)?;
    row.ok_or_else(|| AppError::not_found("scripts.no_such_script").on_field("id"))
}

async fn versions(handle: &Handle, script: &str) -> Result<Vec<Version>> {
    let mut found = handle
        .conn()
        .query(format!(
            "SELECT {VERSION_FIELDS} FROM script_version WHERE script = $script ORDER BY n DESC"
        ))
        .bind(("script", script.to_string()))
        .await
        .map_err(AppError::from)?;
    found.take(0).map_err(AppError::from)
}

async fn approved(handle: &Handle, script: &str) -> Result<Version> {
    let mut found = handle
        .conn()
        .query(format!(
            "SELECT {VERSION_FIELDS} FROM script_version
             WHERE script = $script AND status = 'approved' ORDER BY n DESC LIMIT 1"
        ))
        .bind(("script", script.to_string()))
        .await
        .map_err(AppError::from)?;
    let row: Option<Version> = found.take(0).map_err(AppError::from)?;
    row.ok_or_else(|| AppError::new("scripts.not_approved").on_field("id"))
}

async fn latest_draft(handle: &Handle, script: &str) -> Result<Option<Version>> {
    let mut found = handle
        .conn()
        .query(format!(
            "SELECT {VERSION_FIELDS} FROM script_version
             WHERE script = $script AND status = 'draft' ORDER BY n DESC LIMIT 1"
        ))
        .bind(("script", script.to_string()))
        .await
        .map_err(AppError::from)?;
    found.take(0).map_err(AppError::from)
}

async fn create(ctx: &Ctx, new: NewScript) -> Result<serde_json::Value> {
    here()?;
    let name = tidy(Some(new.name))
        .ok_or_else(|| AppError::new("scripts.name_required").on_field("name"))?;
    let text = new.text.trim();
    if text.is_empty() {
        return Err(AppError::new("scripts.text_required").on_field("text"));
    }
    let grants = grants_of(&registry()?, &new.grants)?;
    let id = xlarge_platform::ids::new_id();
    let digest = version_digest(text, &grants);
    ctx.handle()
        .guarded(
            "CREATE type::record('script', $id) SET
                 name = $name, created_by = $who, version = 1;
             CREATE type::record('script_version', $vid) SET
                 script = $id, n = 1, text = $text, digest = $digest,
                 grants = $grants, status = 'draft',
                 operations = 100000, wall_ms = 2000, calls = 50;",
        )
        .bind("id", &id)
        .bind("vid", xlarge_platform::ids::new_id())
        .bind("name", &name)
        .bind("who", ctx.actor())
        .bind("text", text)
        .bind("digest", &digest)
        .bind("grants", &grants)
        .run()
        .await?;
    shown(ctx.handle(), &id).await
}

async fn edit(ctx: &Ctx, change: Edit) -> Result<serde_json::Value> {
    here()?;
    let script = get(ctx.handle(), &change.id).await?;
    let version = if change.version == 0 {
        script.version
    } else {
        change.version
    };
    let text = change.text.trim();
    if text.is_empty() {
        return Err(AppError::new("scripts.text_required").on_field("text"));
    }
    let grants = match change.grants {
        Some(raw) => grants_of(&registry()?, &raw)?,
        None => latest_draft(ctx.handle(), &script.id)
            .await?
            .or(approved(ctx.handle(), &script.id).await.ok())
            .map(|v| v.grants)
            .unwrap_or_default(),
    };
    if let Some(draft) = latest_draft(ctx.handle(), &script.id).await? {
        ctx.handle()
            .guarded(
                "UPDATE type::record('script_version', $id) SET
                     text = $text, digest = $digest, grants = $grants
                 WHERE status = 'draft';
                 LET $x = (UPDATE type::record('script', $script) SET version = version + 1
                     WHERE version = $version RETURN VALUE id);
                 IF array::len($x) = 0 { THROW '{\"code\":\"scripts.stale\",\"field\":\"version\"}' };",
            )
            .bind("id", &draft.id)
            .bind("script", &script.id)
            .bind("version", version)
            .bind("text", text)
            .bind("digest", version_digest(text, &grants))
            .bind("grants", &grants)
            .run()
            .await?;
    } else {
        ctx.handle()
            .guarded(
                "LET $n = (SELECT VALUE n FROM script_version WHERE script = $script
                     ORDER BY n DESC LIMIT 1)[0] ?? 0;
                 CREATE type::record('script_version', $vid) SET
                     script = $script, n = $n + 1, text = $text, digest = $digest,
                     grants = $grants, status = 'draft',
                     operations = 100000, wall_ms = 2000, calls = 50;
                 LET $x = (UPDATE type::record('script', $script) SET version = version + 1
                     WHERE version = $version RETURN VALUE id);
                 IF array::len($x) = 0 { THROW '{\"code\":\"scripts.stale\",\"field\":\"version\"}' };",
            )
            .bind("script", &script.id)
            .bind("vid", xlarge_platform::ids::new_id())
            .bind("version", version)
            .bind("text", text)
            .bind("digest", version_digest(text, &grants))
            .bind("grants", &grants)
            .run()
            .await?;
    }
    shown(ctx.handle(), &script.id).await
}

async fn approve(ctx: &Ctx, asked: Approving) -> Result<serde_json::Value> {
    here()?;
    owner(ctx)?;
    let draft = latest_draft(ctx.handle(), &asked.id)
        .await?
        .ok_or_else(|| AppError::new("scripts.no_draft").on_field("id"))?;
    if version_digest(&draft.text, &draft.grants) != draft.digest {
        return Err(AppError::new("scripts.digest_mismatch"));
    }
    // The screen sends the digest it showed. A draft edited after that is a
    // different version, and the update repeats the check so the two cannot
    // pass each other.
    if asked.digest != draft.digest {
        return Err(AppError::new("scripts.stale").on_field("digest"));
    }
    ctx.handle()
        .guarded(
            "LET $x = (UPDATE type::record('script_version', $id) SET
                 status = 'approved', approved_by = $who, approved_at = time::now()
             WHERE status = 'draft' AND digest = $digest RETURN VALUE id);
             IF array::len($x) = 0 { THROW '{\"code\":\"scripts.stale\",\"field\":\"digest\"}' };
             UPDATE script_version SET status = 'retired'
             WHERE script = $script AND status = 'approved'
                 AND id != type::record('script_version', $id);",
        )
        .bind("script", &asked.id)
        .bind("id", &draft.id)
        .bind("digest", &asked.digest)
        .bind("who", ctx.actor())
        .run()
        .await?;
    shown(ctx.handle(), &asked.id).await
}

/// What a script's `call` reaches. The action runs as a task of the server's
/// runtime, where a request's action runs, and the script's thread only waits
/// for it. Driven on that thread, the action's own frames sat on the
/// interpreter's stack, and how deep they go is the action's affair: no cap of
/// the engine bounds it. In a plain debug build with the database in the
/// process they went past the 2 MiB that thread had then, and a thread that
/// runs out of stack takes the whole process with it.
struct Door {
    handle: tokio::runtime::Handle,
    ctx: Ctx,
    registry: Registry,
    depth: u32,
}

impl Call for Door {
    fn allowed(&self, action: &str) -> std::result::Result<(), String> {
        match self.registry.authorize(&self.ctx, action) {
            Ok(def) if self.ctx.principal().is_script() && def.confirm => {
                Err("scripts.needs_the_person".into())
            }
            Ok(_) => Ok(()),
            Err(err) => Err(match err.code.as_str() {
                "scripts.not_granted" | "action.not_allowed" => "scripts.not_granted".into(),
                "scripts.needs_the_person" => "scripts.needs_the_person".into(),
                other => other.to_string(),
            }),
        }
    }

    fn call(
        &self,
        action: &str,
        input: serde_json::Value,
    ) -> std::result::Result<serde_json::Value, String> {
        let ctx = self.ctx.clone();
        let registry = self.registry.clone();
        let depth = self.depth;
        let action = action.to_string();
        let running = self.handle.spawn(inside_a_run(async move {
            event::as_script_depth(depth, registry.call(&ctx, &action, input)).await
        }));
        let answer = match self.handle.block_on(running) {
            Ok(answer) => answer,
            // An action that panics ends the run, as it did on this thread.
            Err(join) if join.is_panic() => std::panic::resume_unwind(join.into_panic()),
            // The server is going down under the run.
            Err(_) => return Err("scripts.stopped".to_string()),
        };
        answer.map_err(|err| match err.code.as_str() {
            // The engine classifies these two by kind. A script that
            // throws the same words stays an error. A confirm is its own
            // refusal, not "not granted" and not a script error.
            "scripts.not_granted" | "action.not_allowed" => "scripts.not_granted".to_string(),
            "scripts.needs_the_person" => "scripts.needs_the_person".to_string(),
            _ => err.code,
        })
    }
}

fn ended_name(ended: Ended) -> &'static str {
    match ended {
        Ended::Ok => "ok",
        Ended::Operations => "operations",
        Ended::Time => "time",
        Ended::Memory => "memory",
        Ended::Depth => "depth",
        Ended::Calls => "calls",
        Ended::Refused => "refused",
        Ended::Error => "error",
    }
}

async fn execute(
    ctx: &Ctx,
    script_id: &str,
    version: &Version,
    input: serde_json::Value,
    depth: u32,
    event: Option<&str>,
) -> Result<(Outcome, String)> {
    if version_digest(&version.text, &version.grants) != version.digest {
        return Err(AppError::new("scripts.digest_mismatch"));
    }
    let registry = registry()?;
    let script_ctx = ctx.as_script(script_id, version.grants.clone());
    let handle = tokio::runtime::Handle::current();
    let door = Door {
        handle: handle.clone(),
        ctx: script_ctx,
        registry,
        depth,
    };
    let text = version.text.clone();
    let limits = limits_of(version);
    let now = build()?.now;
    let given = input.clone();
    // Two seats a workspace, eight in the process. Past that, this run waits.
    // The seat is held for the whole evaluation, then returned.
    let _seat = admit(ctx.tenant().as_str()).await;
    // The row is written for a run that stops, not only for one that returns
    // an answer. A crash before this still leaves the claim, which the screen
    // lists once it is old.
    let started = std::time::Instant::now();
    let outcome =
        match tokio::task::spawn_blocking(move || run(limits, now, &text, given, Arc::new(door)))
            .await
        {
            Ok(Ok(outcome)) => outcome,
            Ok(Err(err)) => Outcome {
                answer: serde_json::json!({ "code": err.code }),
                log: vec![err.code],
                ended: Ended::Error,
                elapsed: started.elapsed(),
            },
            Err(_) => Outcome {
                answer: serde_json::json!({ "code": "scripts.stopped" }),
                log: vec!["scripts.stopped".to_string()],
                ended: Ended::Error,
                elapsed: started.elapsed(),
            },
        };
    let run_id = xlarge_platform::ids::new_id();
    let event_id = event.unwrap_or("");
    write_run(
        ctx,
        &Recorded {
            id: &run_id,
            script: script_id,
            n: version.n,
            input: as_object(input),
            answer: as_object(outcome.answer.clone()),
            log: &outcome.log,
            elapsed: i64::try_from(outcome.elapsed.as_millis()).unwrap_or(0),
            ended: ended_name(outcome.ended),
            event: event_id,
        },
    )
    .await?;
    Ok((outcome, run_id))
}

struct Recorded<'a> {
    id: &'a str,
    script: &'a str,
    n: i64,
    input: serde_json::Value,
    answer: serde_json::Value,
    log: &'a [String],
    elapsed: i64,
    ended: &'a str,
    event: &'a str,
}

async fn write_run(ctx: &Ctx, row: &Recorded<'_>) -> Result<()> {
    ctx.handle()
        .guarded(
            "CREATE type::record('script_run', $id) SET
                 script = $script, n = $n, who = $who, input = $input,
                 answer = $answer, log = $log, elapsed_ms = $elapsed,
                 ended = $ended,
                 event = IF $event = '' THEN NONE ELSE $event END;",
        )
        .bind("id", row.id)
        .bind("script", row.script)
        .bind("n", row.n)
        .bind("who", ctx.actor())
        .bind("input", &row.input)
        .bind("answer", &row.answer)
        .bind("log", row.log)
        .bind("elapsed", row.elapsed)
        .bind("ended", row.ended)
        .bind("event", row.event)
        .run()
        .await?;
    Ok(())
}

fn as_object(value: serde_json::Value) -> serde_json::Value {
    if value.is_object() {
        value
    } else {
        serde_json::json!({ "value": value })
    }
}

/// Run `source` as `script:<name>`, granted exactly `grants`, through the
/// same door an owner's script uses. Does not ask that scripts be switched
/// on, and does not ask for an approved version: this is the product's own
/// robot, not a program the owner wrote (spec 174). A grant that is not
/// script-safe, or that waits on a person, is refused before it runs.
pub async fn run_narrow(
    ctx: &Ctx,
    name: &str,
    grants: Vec<String>,
    source: &str,
    input: serde_json::Value,
) -> Result<Outcome> {
    let registry = registry()?;
    for grant in &grants {
        let def = registry.get(grant)?;
        if !def.script_safe || def.confirm {
            return Err(AppError::new("scripts.not_for_a_script").with("action", grant.as_str()));
        }
    }
    let current = event::script_depth();
    if current >= 3 {
        return Err(AppError::new("scripts.too_deep"));
    }
    let script_ctx = ctx.as_script(name, grants);
    let handle = tokio::runtime::Handle::current();
    let door = Door {
        handle,
        ctx: script_ctx,
        registry,
        depth: current + 1,
    };
    let text = source.to_string();
    let given = input.clone();
    let limits = Limits::default();
    let now = build()?.now;
    let _seat = admit(ctx.tenant().as_str()).await;
    let started = std::time::Instant::now();
    let outcome =
        match tokio::task::spawn_blocking(move || run(limits, now, &text, given, Arc::new(door)))
            .await
        {
            Ok(Ok(outcome)) => outcome,
            Ok(Err(err)) => Outcome {
                answer: serde_json::json!({ "code": err.code }),
                log: vec![err.code],
                ended: Ended::Error,
                elapsed: started.elapsed(),
            },
            Err(_) => Outcome {
                answer: serde_json::json!({ "code": "scripts.stopped" }),
                log: vec!["scripts.stopped".to_string()],
                ended: Ended::Error,
                elapsed: started.elapsed(),
            },
        };
    let run_id = xlarge_platform::ids::new_id();
    write_run(
        ctx,
        &Recorded {
            id: &run_id,
            script: name,
            n: 0,
            input: as_object(input),
            answer: as_object(outcome.answer.clone()),
            log: &outcome.log,
            elapsed: i64::try_from(outcome.elapsed.as_millis()).unwrap_or(0),
            ended: ended_name(outcome.ended),
            event: "",
        },
    )
    .await?;
    Ok(outcome)
}

async fn run_now(ctx: &Ctx, asked: Running) -> Result<serde_json::Value> {
    here()?;
    let version = approved(ctx.handle(), &asked.id).await?;
    let input = if asked.input.is_null() {
        serde_json::json!({})
    } else {
        asked.input
    };
    // A person is at depth 0 and this run is 1. A script that got here is
    // already at some depth, and the next one is one deeper. Three is the
    // last that runs; a fourth is refused before it takes a thread.
    let current = event::script_depth();
    if current >= 3 {
        return Err(AppError::new("scripts.too_deep"));
    }
    let (outcome, _) = execute(ctx, &asked.id, &version, input.clone(), current + 1, None).await?;
    out(serde_json::json!({
        "ended": format!("{:?}", outcome.ended).to_lowercase(),
        "answer": outcome.answer,
        "log": outcome.log,
        "elapsedMs": outcome.elapsed.as_millis(),
    }))
}

async fn list(handle: &Handle, page: &Page) -> Result<Listing<Script>> {
    let mut found = handle
        .conn()
        .query(format!(
            "SELECT {FIELDS} FROM script ORDER BY name LIMIT 500"
        ))
        .await
        .map_err(AppError::from)?;
    let rows: Vec<Script> = found.take(0).map_err(AppError::from)?;
    Ok(Listing::of_all(rows, page))
}

async fn shown(handle: &Handle, id: &str) -> Result<serde_json::Value> {
    let script = get(handle, id).await?;
    let versions = versions(handle, id).await?;
    let approved = versions.iter().find(|v| v.status == "approved");
    let draft = versions.iter().find(|v| v.status == "draft");
    let mut runs = handle
        .conn()
        .query(
            "SELECT record::id(id) AS id, n, who, at, ended, elapsed_ms FROM script_run
             WHERE script = $script ORDER BY at DESC LIMIT 50",
        )
        .bind(("script", id.to_string()))
        .await
        .map_err(AppError::from)?;
    let mut runs: Vec<serde_json::Value> = runs.take(0).map_err(AppError::from)?;
    // A claim that never grew a run is a crash, or a run that stopped before
    // the row was written. Ten minutes is long enough that a live run, whose
    // wall is two seconds, is not listed while it is still going.
    let mut lost = handle
        .conn()
        .query(
            "SELECT record::id(id) AS id, at FROM script_claim
             WHERE script = $script AND run = NONE AND at < time::now() - 10m
             ORDER BY at DESC LIMIT 50",
        )
        .bind(("script", id.to_string()))
        .await
        .map_err(AppError::from)?;
    let lost: Vec<serde_json::Value> = lost.take(0).map_err(AppError::from)?;
    for claim in lost {
        runs.push(serde_json::json!({
            "id": claim["id"],
            "at": claim["at"],
            "ended": "unfinished",
            "who": "",
            "elapsed_ms": 0,
        }));
    }
    let mut subs = handle
        .conn()
        .query("SELECT record::id(id) AS id, event FROM script_subscription WHERE script = $script")
        .bind(("script", id.to_string()))
        .await
        .map_err(AppError::from)?;
    let subscriptions: Vec<serde_json::Value> = subs.take(0).map_err(AppError::from)?;
    let diff = match (approved, draft) {
        (Some(a), Some(d)) if a.text != d.text => Some(serde_json::json!({
            "approved": a.text,
            "draft": d.text,
        })),
        _ => None,
    };
    let current = draft.or(approved);
    let text = current.map(|v| v.text.clone()).unwrap_or_default();
    let grants = current.map(|v| v.grants.join(", ")).unwrap_or_default();
    Ok(serde_json::json!({
        "id": script.id,
        "name": script.name,
        "text": text,
        "grants": grants,
        "version": script.version,
        "digest": current.map(|v| v.digest.clone()).unwrap_or_default(),
        "script": script,
        "versions": versions,
        "runs": runs,
        "subscriptions": subscriptions,
        "diff": diff,
    }))
}

async fn subscribe(ctx: &Ctx, asked: Subscribing) -> Result<serde_json::Value> {
    here()?;
    owner(ctx)?;
    let _ = approved(ctx.handle(), &asked.id).await?;
    let event = asked.event.trim();
    // A dotted name is not enough. Only an event this build raises is one a
    // script may listen for; anything else would be a subscription that never
    // runs, or a name a later raise could start by accident.
    if !registry()?.event_declared(event) {
        return Err(AppError::new("scripts.no_such_event").on_field("event"));
    }
    ctx.handle()
        .guarded(
            "CREATE type::record('script_subscription', $id) SET
                 script = $script, event = $event;",
        )
        .bind("id", xlarge_platform::ids::new_id())
        .bind("script", &asked.id)
        .bind("event", event)
        .run()
        .await?;
    shown(ctx.handle(), &asked.id).await
}

/// The claim is the run. Inserted before the script starts, under a unique
/// index on `(script, event)`, so two deliveries cannot both pass this and
/// a retry that finds the row does not run the side effects again.
async fn claim(handle: &Handle, script: &str, event: &str) -> Result<bool> {
    let inserted = handle
        .guarded("CREATE type::record('script_claim', $id) SET script = $script, event = $event;")
        .bind("id", xlarge_platform::ids::new_id())
        .bind("script", script)
        .bind("event", event)
        .run()
        .await;
    match inserted {
        Ok(_) => Ok(true),
        Err(err) if err.code == "db.duplicate" => Ok(false),
        Err(err) => Err(err),
    }
}

async fn fill_claim(
    handle: &Handle,
    script: &str,
    event: &str,
    run: &str,
    ended: &str,
) -> Result<()> {
    handle
        .guarded(
            "UPDATE script_claim SET
                 run = IF $run = '' THEN NONE ELSE $run END,
                 ended = $ended
             WHERE script = $script AND event = $event;",
        )
        .bind("script", script)
        .bind("event", event)
        .bind("run", run)
        .bind("ended", ended)
        .run()
        .await?;
    Ok(())
}

async fn deliver(ctx: &Ctx, event: Event) -> Result<()> {
    if !offered() {
        return Ok(());
    }
    let mut found = ctx
        .handle()
        .conn()
        .query("SELECT script FROM script_subscription WHERE event = $event")
        .bind(("event", event.name.clone()))
        .await
        .map_err(AppError::from)?;
    let rows: Vec<serde_json::Value> = found.take(0).map_err(AppError::from)?;
    let too_deep = event.script_depth >= 3;
    if too_deep {
        tracing::warn!(
            event = event.name.as_str(),
            depth = event.script_depth,
            "a script run past depth three was refused"
        );
    }
    let depth = u32::try_from(event.script_depth + 1).unwrap_or(3);
    for row in rows {
        let Some(script) = row.get("script").and_then(serde_json::Value::as_str) else {
            continue;
        };
        let Ok(version) = approved(ctx.handle(), script).await else {
            continue;
        };
        if !claim(ctx.handle(), script, &event.id).await? {
            continue;
        }
        if too_deep {
            let run_id = xlarge_platform::ids::new_id();
            write_run(
                ctx,
                &Recorded {
                    id: &run_id,
                    script,
                    n: version.n,
                    input: as_object(event.payload.clone()),
                    answer: serde_json::json!({}),
                    log: &[],
                    elapsed: 0,
                    ended: "depth",
                    event: &event.id,
                },
            )
            .await?;
            fill_claim(ctx.handle(), script, &event.id, &run_id, "depth").await?;
            continue;
        }
        match execute(
            ctx,
            script,
            &version,
            event.payload.clone(),
            depth,
            Some(&event.id),
        )
        .await
        {
            Ok((outcome, run_id)) => {
                fill_claim(
                    ctx.handle(),
                    script,
                    &event.id,
                    &run_id,
                    ended_name(outcome.ended),
                )
                .await?;
            }
            Err(_) => {
                fill_claim(ctx.handle(), script, &event.id, "", "error").await?;
            }
        }
    }
    Ok(())
}

pub fn subscriber() -> SubscriberDef {
    SubscriberDef {
        name: "scripts.on_event",
        event: "*",
        summary: "Run an approved script subscribed to this event, once, as the script",
        handler: |ctx, event| Box::pin(async move { deliver(&ctx, event).await }),
    }
}

pub const SUBJECTS: &[SubjectDef] = &[
    SubjectDef {
        action: "scripts.create",
        kind: "script",
        id: "id",
    },
    SubjectDef {
        action: "scripts.edit",
        kind: "script",
        id: "id",
    },
    SubjectDef {
        action: "scripts.approve",
        kind: "script",
        id: "id",
    },
    SubjectDef {
        action: "scripts.run",
        kind: "script",
        id: "id",
    },
    SubjectDef {
        action: "scripts.propose",
        kind: "script",
        id: "id",
    },
    SubjectDef {
        action: "scripts.subscribe",
        kind: "script",
        id: "id",
    },
];

pub fn definitions(build: Build) -> Vec<ActionDef> {
    let _ = know(build);
    vec![
        ActionDef {
            name: "scripts.defined",
            permission: ADMIN,
            kind: ActionKind::Read,
            confirm: false,
            script_safe: false,
            summary: "The workspace's own scripts",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    here()?;
                    let page: Page = wire::read(input)?;
                    out(list(ctx.handle(), &page).await?)
                })
            },
        },
        ActionDef {
            name: "scripts.script",
            permission: ADMIN,
            kind: ActionKind::Read,
            confirm: false,
            script_safe: false,
            summary: "One script, its versions side by side, and its runs",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    here()?;
                    let asked: ById = wire::read(input)?;
                    shown(ctx.handle(), &asked.id).await
                })
            },
        },
        ActionDef {
            name: "scripts.create",
            permission: WRITE,
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "Start a script as a draft",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let new: NewScript = wire::read(input)?;
                    create(&ctx, new).await
                })
            },
        },
        ActionDef {
            name: "scripts.propose",
            permission: WRITE,
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "Propose a script draft through MCP or the assistant; the owner approves it",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let new: NewScript = wire::read(input)?;
                    let made = create(&ctx, new).await?;
                    if let Err(err) = notify::raise(
                        ctx.handle(),
                        Message::to(To::Role(Role::Owner), "scripts.proposed")
                            .pointing_at("scripts.list"),
                    )
                    .await
                    {
                        tracing::warn!(kind = %err.code, "the owner was not told of a proposed script");
                    }
                    Ok(made)
                })
            },
        },
        ActionDef {
            name: "scripts.edit",
            permission: WRITE,
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "Change a draft, or start a new draft of an approved script",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let asked: Edit = wire::read(input)?;
                    ctx.remember(&get(ctx.handle(), &asked.id).await?);
                    edit(&ctx, asked).await
                })
            },
        },
        ActionDef {
            name: "scripts.approve",
            permission: CONFIGURE,
            kind: ActionKind::Write,
            confirm: true,
            script_safe: false,
            summary: "Approve this version of a script; only the owner, and only this digest",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let asked: Approving = wire::read(input)?;
                    approve(&ctx, asked).await
                })
            },
        },
        ActionDef {
            name: "scripts.run",
            permission: ADMIN,
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "Run the approved version by hand with an input",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let asked: Running = wire::read(input)?;
                    run_now(&ctx, asked).await
                })
            },
        },
        ActionDef {
            name: "scripts.subscribe",
            permission: CONFIGURE,
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "Run the approved script once for each event of this name",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let asked: Subscribing = wire::read(input)?;
                    subscribe(&ctx, asked).await
                })
            },
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    use xlarge_platform::db::Db;
    use xlarge_platform::entitlement;
    use xlarge_platform::files::Store;
    use xlarge_platform::tenant::{self, NewTenant};

    fn nothing(_: Ctx, _: serde_json::Value) -> xlarge_platform::registry::ActionResult {
        Box::pin(async { Ok(serde_json::Value::Null) })
    }

    fn demo(name: &'static str, kind: ActionKind, confirm: bool) -> ActionDef {
        ActionDef {
            name,
            permission: "demo.read",
            kind,
            confirm,
            script_safe: name == "products.get" || name == "talk.write",
            summary: "demo",
            personal: &[],
            handler: nothing,
        }
    }

    fn actions() -> Registry {
        let mut registry = Registry::new();
        registry
            .add([
                demo("products.get", ActionKind::Read, false),
                demo("talk.write", ActionKind::Write, false),
                demo("scripts.run", ActionKind::Write, false),
                demo("scripts.subscribe", ActionKind::Write, false),
                demo("teams.add_member", ActionKind::Write, false),
                demo("teams.remove_member", ActionKind::Write, false),
                demo("meetings.invite", ActionKind::Write, false),
                demo("meetings.uninvite", ActionKind::Write, false),
                demo("workspace.takeout_file", ActionKind::Read, false),
                demo("events.drain", ActionKind::Write, false),
                demo("events.list", ActionKind::Read, false),
                demo("imports.commit", ActionKind::Write, false),
                demo("imports.start", ActionKind::Write, false),
                demo("apikeys.add", ActionKind::Write, false),
                demo("identity.invite", ActionKind::Write, false),
                demo("auth.change_password", ActionKind::Write, false),
                demo("webhooks.add", ActionKind::Write, false),
                demo("agents.lend", ActionKind::Write, true),
                demo("employees.link_user", ActionKind::Write, false),
                demo("auth.passkey_register", ActionKind::Write, true),
                demo("approvals.decide", ActionKind::Write, true),
            ])
            .expect("demo actions");
        registry
    }

    #[test]
    fn off_by_default() {
        assert!(!offered());
    }

    /// `scripts.*` is an action name, and still not one a script may hold.
    /// Granting it is how a script runs itself until the blocking pool stops.
    #[test]
    fn a_grant_of_scripts_is_refused() {
        let registry = actions();
        let err = grants_of(&registry, "scripts.run").expect_err("scripts.run");
        assert_eq!(err.code, "scripts.not_for_a_script");
        let err = grants_of(&registry, "products.get, scripts.subscribe").expect_err("one of them");
        assert_eq!(err.code, "scripts.not_for_a_script");
        assert_eq!(
            grants_of(&registry, "products.get, talk.write").expect("ordinary grants"),
            vec!["products.get".to_string(), "talk.write".to_string()]
        );
    }

    /// A membership, an invitation and a takeout are not plain record writes.
    /// A script may hold only what an action marks safe.
    #[test]
    fn a_grant_of_a_membership_or_a_takeout_is_refused() {
        let registry = actions();
        for name in [
            "teams.add_member",
            "teams.remove_member",
            "meetings.invite",
            "meetings.uninvite",
            "workspace.takeout_file",
        ] {
            let err = grants_of(&registry, name).expect_err(name);
            assert_eq!(err.code, "scripts.not_for_a_script", "{name}");
            assert!(
                !registry.get(name).expect(name).script_safe,
                "{name} is marked safe"
            );
        }
    }

    /// Draining the outbox or loading a file would run more work off this
    /// run's task, where the depth is not carried unless the product carries
    /// it. A script is not granted either.
    #[test]
    fn a_grant_of_events_or_imports_is_refused() {
        let registry = actions();
        for name in [
            "events.drain",
            "imports.commit",
            "events.list",
            "imports.start",
        ] {
            let err = grants_of(&registry, name).expect_err(name);
            assert_eq!(err.code, "scripts.not_for_a_script", "{name}");
        }
    }

    /// Identity, keys, and the other actions whose handlers assume a person
    /// are not grantable. `apikeys.add` is not even a confirm: a script that
    /// held it would mint a key.
    #[test]
    fn a_grant_that_manages_people_or_keys_is_refused() {
        let registry = actions();
        for name in [
            "apikeys.add",
            "identity.invite",
            "auth.change_password",
            "webhooks.add",
            "agents.lend",
            "employees.link_user",
            "auth.passkey_register",
            "approvals.decide",
        ] {
            let err = grants_of(&registry, name).expect_err(name);
            assert_eq!(err.code, "scripts.not_for_a_script", "{name}");
        }
    }

    /// More stack than the script's thread has, so an action that ran there
    /// would end the process.
    const MORE_THAN_A_SCRIPT_HAS: usize = crate::engine::SCRIPT_STACK + 1024 * 1024;

    /// Take at least `left` bytes of the stack this is called on.
    fn deep(left: usize) {
        let frame = [1u8; 4096];
        std::hint::black_box(&frame);
        if left > frame.len() {
            deep(left - frame.len());
        }
        // Read after the call, so the frame is still there during it.
        std::hint::black_box(&frame);
    }

    /// Names the thread it runs on. It stops there when that is the script's,
    /// so the test below fails with a word instead of ending the process.
    fn goes_deep(_: Ctx, _: serde_json::Value) -> xlarge_platform::registry::ActionResult {
        Box::pin(async {
            let thread = std::thread::current().name().unwrap_or("").to_string();
            if thread != "script" {
                deep(MORE_THAN_A_SCRIPT_HAS);
            }
            Ok(serde_json::json!({ "thread": thread }))
        })
    }

    /// What an action takes of the stack is the action's affair, and no cap
    /// of the engine bounds it. So it is not the script's thread that runs it:
    /// it runs where a request's action runs, and one that needs more than the
    /// script's thread has does not end the process.
    #[test]
    fn an_action_a_script_calls_does_not_run_on_the_scripts_stack() {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .thread_name("server")
            .thread_stack_size(4 * crate::engine::SCRIPT_STACK)
            .enable_all()
            .build()
            .expect("a runtime");
        let outcome = runtime.block_on(async {
            tokio::spawn(async {
                let db = Db::in_memory().await.expect("a database");
                tenant::create(
                    &db,
                    NewTenant {
                        key: "acme".into(),
                        name: "acme".into(),
                        timezone: None,
                        base_currency: None,
                        state: None,
                    },
                )
                .await
                .expect("a workspace");
                entitlement::grant(&db, "acme", "demo", None, None)
                    .await
                    .expect("its module");
                let ctx = Ctx::system(&db, &Store::in_memory(), "acme")
                    .await
                    .expect("a context")
                    .as_script("s1", vec!["demo.deep".to_string()]);
                let mut registry = Registry::new();
                registry
                    .add([ActionDef {
                        handler: goes_deep,
                        script_safe: true,
                        ..demo("demo.deep", ActionKind::Read, false)
                    }])
                    .expect("the action");
                let door = Door {
                    handle: tokio::runtime::Handle::current(),
                    ctx,
                    registry,
                    depth: 1,
                };
                tokio::task::spawn_blocking(move || {
                    run(
                        Limits::default(),
                        crate::stopped_clock,
                        r#"call("demo.deep", #{})"#,
                        serde_json::json!({}),
                        Arc::new(door),
                    )
                })
                .await
                .expect("the run")
                .expect("an outcome")
            })
            .await
            .expect("the server's task")
        });
        assert_eq!(outcome.ended, Ended::Ok, "{outcome:?}");
        assert_eq!(outcome.answer["thread"], "server", "{outcome:?}");
    }

    /// A null in the text must not be readable as the end of the text and the
    /// start of the grants. The two versions below are one string when the
    /// parts are only joined.
    #[test]
    fn the_version_digest_is_not_ambiguous() {
        let joined = version_digest("a\u{0}b", &["c".to_string()]);
        let split = version_digest("a", &["b".to_string(), "c".to_string()]);
        assert_ne!(joined, split);
    }

    /// The same text with different grants is a different version.
    #[test]
    fn the_version_digest_covers_the_text_and_the_grants() {
        let text = "1 + 1";
        let products = version_digest(text, &["products.get".to_string()]);
        let talk = version_digest(text, &["talk.write".to_string()]);
        assert_ne!(products, talk);
        assert_ne!(products, crate::digest(text));
        assert_eq!(
            products,
            version_digest(text, &["products.get".to_string()])
        );
    }
}
