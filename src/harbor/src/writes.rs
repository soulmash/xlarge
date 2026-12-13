//! Writes across the servers in the fleet file (spec 172, task 4).
//!
//! A backup runs on the selection at the same time, at most eight. An update
//! runs one server at a time: the canaries first, then a pause, then the rest,
//! and the first failure stops the run so the rest are not touched. A restore
//! runs on one server. Nothing runs until the caller has accepted the plan.
//! Each attempt appends one JSON line to the fleet log the caller names. The
//! server's own Harbor writes the same shape of line when it performs the write.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex};
use std::thread;
use std::time::{Duration, SystemTime};

use chrono::{DateTime, SecondsFormat, Utc};
use serde::Serialize;
use serde_json::Value;

use crate::Error;
use crate::fleet::{self, Server};
use crate::transport::{self, Transport};

/// How long the command line waits after the canary when `--pause` is left out.
pub const DEFAULT_PAUSE: Duration = Duration::from_secs(5 * 60);

/// One server and the Harbor it is asked through.
#[derive(Clone)]
pub struct Target {
    /// The server in the fleet file.
    pub server: Server,
    /// How that server is asked. The command line passes [`crate::Ssh`].
    pub transport: Arc<dyn Transport + Send + Sync>,
}

/// What a write would do. Printed before anything is sent.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct WritePlan {
    /// `backup`, `update` or `restore`.
    pub action: String,
    /// The servers, in the order they would run.
    pub order: Vec<String>,
    /// The servers marked canary, when the action is an update.
    pub canary: Vec<String>,
    /// The pause after the canary, as `5m`, when an update has one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pause: Option<String>,
    /// What happens, in one sentence.
    pub what: String,
}

/// What one server's attempt did.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct WriteResult {
    /// The server's name in the fleet file.
    pub server: String,
    /// Whether the attempt did what was asked.
    pub ok: bool,
    /// `ok`, or why it did not.
    pub detail: String,
}

/// What a write did, in the fleet file's run order.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct WriteReport {
    /// `backup`, `update` or `restore`.
    pub action: String,
    /// An update stopped because one server failed.
    pub stopped: bool,
    /// One line per server that was asked.
    pub results: Vec<WriteResult>,
    /// Servers an update did not reach.
    pub skipped: Vec<String>,
}

impl WriteReport {
    /// Every asked server succeeded and none were left out.
    pub fn succeeded(&self) -> bool {
        !self.stopped && self.skipped.is_empty() && self.results.iter().all(|result| result.ok)
    }
}

/// Who is writing, and where the laptop's line goes.
pub struct Writer<'a> {
    /// The operator's local user.
    pub operator: &'a str,
    /// `~/.local/state/xlarge/fleet.log`, or a test's file.
    pub log: &'a Path,
    /// The clock the line is stamped with.
    pub now: SystemTime,
    /// How many backups may be inside a transport call at once.
    pub at_once: usize,
}

/// `~/.local/state/xlarge/fleet.log`. macOS uses this path too.
pub fn log_path() -> Result<PathBuf, Error> {
    let home = std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .ok_or_else(|| {
            Error::Usage("there is no home directory, so the fleet log has nowhere to go".into())
        })?;
    Ok(PathBuf::from(home)
        .join(".local")
        .join("state")
        .join("xlarge")
        .join("fleet.log"))
}

/// The name this process is running as.
pub fn operator_name() -> String {
    for key in ["USER", "USERNAME", "LOGNAME"] {
        if let Ok(value) = std::env::var(key)
            && !value.is_empty()
        {
            return value;
        }
    }
    "unknown".to_string()
}

/// `5m`, `30s` or `1h`.
pub fn parse_pause(text: &str) -> Result<Duration, Error> {
    let Some(unit) = text.chars().last() else {
        return Err(Error::Usage("the pause is missing".into()));
    };
    if !matches!(unit, 's' | 'm' | 'h') {
        return Err(Error::Usage(format!(
            "the pause is a number and s, m or h, not {text}"
        )));
    }
    let number = &text[..text.len() - unit.len_utf8()];
    if number.is_empty() || !number.chars().all(|character| character.is_ascii_digit()) {
        return Err(Error::Usage(format!(
            "the pause is a number and s, m or h, not {text}"
        )));
    }
    let count: u64 = number
        .parse()
        .map_err(|_| Error::Usage(format!("the pause is a number and s, m or h, not {text}")))?;
    let seconds = match unit {
        's' => count,
        'm' => count.saturating_mul(60),
        'h' => count.saturating_mul(3_600),
        _ => {
            return Err(Error::Usage(format!(
                "the pause is a number and s, m or h, not {text}"
            )));
        }
    };
    Ok(Duration::from_secs(seconds))
}

/// `pause` the way [`parse_pause`] reads it.
pub fn format_pause(pause: Duration) -> String {
    let seconds = pause.as_secs();
    if seconds >= 3_600 && seconds.is_multiple_of(3_600) {
        format!("{}h", seconds / 3_600)
    } else if seconds >= 60 && seconds.is_multiple_of(60) {
        format!("{}m", seconds / 60)
    } else {
        format!("{seconds}s")
    }
}

/// `time` as a UTC timestamp with a `Z`.
pub fn stamp(time: SystemTime) -> String {
    let utc: DateTime<Utc> = time.into();
    utc.to_rfc3339_opts(SecondsFormat::Secs, true)
}

/// Append one JSON line: time, operator, server, action, result.
pub fn note(
    path: &Path,
    operator: &str,
    server: &str,
    action: &str,
    result: &str,
    now: SystemTime,
) -> Result<(), Error> {
    let _guard = AUDIT.lock().unwrap_or_else(|error| error.into_inner());
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent).map_err(|source| Error::Io {
            path: parent.to_path_buf(),
            source,
        })?;
    }
    let line = AuditLine {
        time: stamp(now),
        operator: operator.to_string(),
        server: server.to_string(),
        action: action.to_string(),
        result: one_line(result),
    };
    let mut text = serde_json::to_string(&line)?;
    text.push('\n');
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .map_err(|source| Error::Io {
            path: path.to_path_buf(),
            source,
        })?;
    std::io::Write::write_all(&mut file, text.as_bytes()).map_err(|source| Error::Io {
        path: path.to_path_buf(),
        source,
    })
}

/// The servers the write is about.
///
/// `names` empty and `group` unset is every server. A name that is not in the
/// file, or not in the group, is an error: a typo must not look like a plan
/// that left someone out.
pub fn choose(
    servers: &[Server],
    transports: &[Arc<dyn Transport + Send + Sync>],
    group: Option<&str>,
    names: &[String],
) -> Result<Vec<Target>, Error> {
    if servers.len() != transports.len() {
        return Err(Error::Usage(
            "the fleet was given the wrong number of connections".into(),
        ));
    }
    let mut picked = Vec::new();
    for (server, transport) in servers.iter().zip(transports) {
        if let Some(group) = group
            && server.group.as_deref() != Some(group)
        {
            continue;
        }
        if !names.is_empty() && !names.iter().any(|name| name == &server.name) {
            continue;
        }
        picked.push(Target {
            server: server.clone(),
            transport: Arc::clone(transport),
        });
    }
    for name in names {
        if !picked.iter().any(|target| target.server.name == *name) {
            return Err(Error::Usage(format!(
                "there is no server named {name} in this selection"
            )));
        }
    }
    if picked.is_empty() {
        return Err(Error::Usage("no server matches".into()));
    }
    Ok(picked)
}

/// The plan for a parallel backup. The order is the fleet file's order.
pub fn backup_plan(targets: &[Target]) -> WritePlan {
    WritePlan {
        action: "backup".to_string(),
        order: names_of(targets),
        canary: Vec::new(),
        pause: None,
        what: "each server is backed up at the same time".to_string(),
    }
}

/// The plan for a rolling update.
///
/// The manifest is a name the remote Harbor already has. A slash, a space or
/// a semicolon cannot be sent, so a path or an address is refused here and
/// never reaches ssh.
pub fn update_plan(
    targets: &[Target],
    manifest: &str,
    pause: Duration,
) -> Result<WritePlan, Error> {
    transport::check_argument(manifest)
        .map_err(|_| Error::Usage(format!("the manifest name is not safe to send: {manifest}")))?;
    let (ordered, pause_after) = order_targets(targets.to_vec());
    let canary = ordered
        .iter()
        .filter(|target| target.server.canary)
        .map(|target| target.server.name.clone())
        .collect::<Vec<_>>();
    let pause_text = pause_after.map(|_| format_pause(pause));
    let what = match &pause_text {
        Some(pause) => format!(
            "manifest {manifest}; the canary is updated first, then a pause of {pause}, then the rest; the first failure stops the run"
        ),
        None => {
            format!("manifest {manifest}; one server at a time; the first failure stops the run")
        }
    };
    Ok(WritePlan {
        action: "update".to_string(),
        order: names_of(&ordered),
        canary,
        pause: pause_text,
        what,
    })
}

/// The plan for putting one backup back. More than one server is refused.
pub fn restore_plan(targets: &[Target], id: &str) -> Result<WritePlan, Error> {
    transport::check_argument(id)
        .map_err(|_| Error::Usage(format!("the backup's name is not safe to send: {id}")))?;
    let Some(only) = one_target(targets) else {
        return Err(Error::Usage("restore runs on one server".into()));
    };
    Ok(WritePlan {
        action: "restore".to_string(),
        order: vec![only.server.name.clone()],
        canary: Vec::new(),
        pause: None,
        what: format!(
            "backup {id} is put back on this one server, after a backup of the stack as it is now"
        ),
    })
}

/// The plan as a person reads it. Nothing has been sent.
pub fn render_plan(plan: &WritePlan) -> String {
    let mut out = format!("{}\nservers: {}\n", plan.action, plan.order.join(", "));
    if !plan.canary.is_empty() {
        out.push_str("canary: ");
        out.push_str(&plan.canary.join(", "));
        out.push('\n');
    }
    if let Some(pause) = &plan.pause {
        out.push_str(&format!("pause: {pause}\n"));
    }
    out.push_str(&plan.what);
    out.push('\n');
    out.push_str("nothing is changed yet: run again with --yes\n");
    out
}

/// The second ask, before a restore is sent.
pub fn render_restore_again(server: &str, id: &str) -> String {
    format!(
        "restore {id} on {server}\nthis overwrites that server, after a backup of it as it is now\nrun again with --yes --confirm\n"
    )
}

/// The report as a person reads it.
pub fn render_report(report: &WriteReport) -> String {
    let mut out = String::new();
    for result in &report.results {
        if result.ok {
            out.push_str(&format!("{}  ok\n", result.server));
        } else {
            out.push_str(&format!("{}  {}\n", result.server, result.detail));
        }
    }
    for name in &report.skipped {
        out.push_str(&format!("{name}  not started\n"));
    }
    if report.stopped {
        out.push_str("stopped\n");
    }
    out
}

/// Back up every server at once, at most `ctx.at_once` inside a call.
pub fn run_backup(targets: &[Target], ctx: &Writer) -> WriteReport {
    if targets.is_empty() {
        return WriteReport {
            action: "backup".to_string(),
            stopped: false,
            results: Vec::new(),
            skipped: Vec::new(),
        };
    }
    let gate = Arc::new(Gate::new(ctx.at_once.max(1)));
    let mut handles = Vec::with_capacity(targets.len());
    for target in targets {
        let target = target.clone();
        let gate = Arc::clone(&gate);
        let operator = ctx.operator.to_string();
        let log = ctx.log.to_path_buf();
        let now = ctx.now;
        let name = target.server.name.clone();
        let handle = thread::spawn(move || {
            gate.acquire();
            let _hold = Hold(Arc::clone(&gate));
            let ctx = Writer {
                operator: &operator,
                log: &log,
                now,
                at_once: 1,
            };
            run_action("backup", &target, &[], &ctx)
        });
        handles.push((name, handle));
    }
    let mut results = Vec::with_capacity(handles.len());
    for (name, handle) in handles {
        match handle.join() {
            Ok(result) => results.push(result),
            Err(_) => results.push(WriteResult {
                server: name,
                ok: false,
                detail: "the backup stopped".to_string(),
            }),
        }
    }
    WriteReport {
        action: "backup".to_string(),
        stopped: false,
        results,
        skipped: Vec::new(),
    }
}

/// Put one backup back. The caller has already asked twice.
pub fn run_restore(targets: &[Target], id: &str, ctx: &Writer) -> Result<WriteReport, Error> {
    let _plan = restore_plan(targets, id)?;
    let Some(target) = one_target(targets) else {
        return Err(Error::Usage("restore runs on one server".into()));
    };
    let extra = vec![id.to_string(), "--yes".to_string()];
    let result = run_action("restore", target, &extra, ctx);
    Ok(WriteReport {
        action: "restore".to_string(),
        stopped: false,
        results: vec![result],
        skipped: Vec::new(),
    })
}

/// One rolling update. [`UpdateRun::step`] runs a single server or asks the
/// caller to pause, so the terminal can show the pause instead of sleeping
/// inside the library.
pub struct UpdateRun {
    targets: Vec<Target>,
    manifest: String,
    pause: Duration,
    /// The last canary, when a server follows the canary group.
    pause_after: Option<usize>,
    index: usize,
    paused: bool,
    results: Vec<WriteResult>,
    skipped: Vec<String>,
    stopped: bool,
    done: bool,
}

/// What [`UpdateRun::step`] did.
pub enum Step {
    /// One server was updated and another is waiting.
    Ran,
    /// The canary group finished. Wait, then step again.
    Wait(Duration),
    /// Nothing left to ask.
    Done,
}

impl UpdateRun {
    /// Order the selection: canaries first, in the fleet file's order.
    pub fn start(targets: Vec<Target>, manifest: String, pause: Duration) -> Self {
        let (targets, pause_after) = order_targets(targets);
        Self {
            targets,
            manifest,
            pause,
            pause_after,
            index: 0,
            paused: false,
            results: Vec::new(),
            skipped: Vec::new(),
            stopped: false,
            done: false,
        }
    }

    /// Run the next server, or ask for the pause after the canary.
    pub fn step(&mut self, ctx: &Writer) -> Step {
        if self.done {
            return Step::Done;
        }
        if self.index >= self.targets.len() {
            self.done = true;
            return Step::Done;
        }
        if self.should_pause() {
            self.paused = true;
            return Step::Wait(self.pause);
        }
        let extra = vec!["--manifest".to_string(), self.manifest.clone()];
        let result = run_action("update", &self.targets[self.index], &extra, ctx);
        let ok = result.ok;
        self.results.push(result);
        self.index += 1;
        if !ok {
            self.stopped = true;
            self.skip_rest();
            self.done = true;
            return Step::Done;
        }
        if self.index >= self.targets.len() {
            self.done = true;
            return Step::Done;
        }
        if self.should_pause() {
            self.paused = true;
            return Step::Wait(self.pause);
        }
        Step::Ran
    }

    /// Leave the servers that have not been asked. The pause is a place the
    /// person can still stop.
    pub fn cancel(&mut self) {
        if self.done {
            return;
        }
        self.stopped = true;
        self.skip_rest();
        self.done = true;
    }

    /// The server the pause follows.
    pub fn paused_after(&self) -> String {
        self.pause_after
            .and_then(|index| self.targets.get(index))
            .map(|target| target.server.name.clone())
            .unwrap_or_default()
    }

    /// The report so far.
    pub fn report(&self) -> WriteReport {
        WriteReport {
            action: "update".to_string(),
            stopped: self.stopped,
            results: self.results.clone(),
            skipped: self.skipped.clone(),
        }
    }

    fn should_pause(&self) -> bool {
        self.pause_after == Some(self.index.wrapping_sub(1)) && !self.paused && self.index > 0
    }

    fn skip_rest(&mut self) {
        for target in self.targets.iter().skip(self.index) {
            self.skipped.push(target.server.name.clone());
        }
        self.index = self.targets.len();
    }
}

/// Step until the run is done. `sleeper` is the pause; a test records it.
pub fn run_to_end(
    run: &mut UpdateRun,
    ctx: &Writer,
    sleeper: &mut dyn FnMut(Duration),
) -> WriteReport {
    loop {
        match run.step(ctx) {
            Step::Wait(pause) => sleeper(pause),
            Step::Ran => {}
            Step::Done => return run.report(),
        }
    }
}

#[derive(Serialize)]
struct AuditLine {
    time: String,
    operator: String,
    server: String,
    action: String,
    result: String,
}

fn names_of(targets: &[Target]) -> Vec<String> {
    targets
        .iter()
        .map(|target| target.server.name.clone())
        .collect()
}

fn one_target(targets: &[Target]) -> Option<&Target> {
    if targets.len() == 1 {
        targets.first()
    } else {
        None
    }
}

/// Canaries first. The pause sits after the last canary when something follows.
fn order_targets(targets: Vec<Target>) -> (Vec<Target>, Option<usize>) {
    let mut canaries = Vec::new();
    let mut rest = Vec::new();
    for target in targets {
        if target.server.canary {
            canaries.push(target);
        } else {
            rest.push(target);
        }
    }
    let pause_after = if !canaries.is_empty() && !rest.is_empty() {
        Some(canaries.len() - 1)
    } else {
        None
    };
    canaries.extend(rest);
    (canaries, pause_after)
}

fn run_action(action: &str, target: &Target, extra: &[String], ctx: &Writer) -> WriteResult {
    let (ok, detail) = match allow(action, target) {
        Err(detail) => (false, detail),
        Ok(()) => {
            let args = remote_args(&target.server.name, ctx.operator, extra);
            let refs: Vec<&str> = args.iter().map(String::as_str).collect();
            match target.transport.run(action, &refs) {
                Err(error) => (false, error.to_string()),
                Ok(value) => match judge(action, &value) {
                    Ok(detail) => (true, detail),
                    Err(detail) => (false, detail),
                },
            }
        }
    };
    let (ok, detail) = match note(
        ctx.log,
        ctx.operator,
        &target.server.name,
        action,
        &detail,
        ctx.now,
    ) {
        Ok(()) => (ok, detail),
        Err(error) => (
            false,
            format!("{detail}; the fleet log was not written: {error}"),
        ),
    };
    WriteResult {
        server: target.server.name.clone(),
        ok,
        detail,
    }
}

/// Backup and restore need the same Harbor year and month. Update is allowed
/// on an older one, because that is how it is brought forward.
fn allow(action: &str, target: &Target) -> Result<(), String> {
    if action == "update" {
        return Ok(());
    }
    let status = target
        .transport
        .run("status", &[])
        .map_err(|error| error.to_string())?;
    let version = status.get("harbor").and_then(Value::as_str).unwrap_or("");
    if fleet::action_allowed(version, action) {
        Ok(())
    } else {
        Err(fleet::UPDATE_HARBOR.to_string())
    }
}

fn remote_args(server: &str, operator: &str, extra: &[String]) -> Vec<String> {
    let mut args = extra.to_vec();
    // A name that would be read by the remote shell is left off the command.
    // The laptop's own log still records it.
    if transport::check_argument(operator).is_ok() {
        args.push("--operator".to_string());
        args.push(operator.to_string());
    }
    if transport::check_argument(server).is_ok() {
        args.push("--server".to_string());
        args.push(server.to_string());
    }
    args
}

fn judge(action: &str, value: &Value) -> Result<String, String> {
    match action {
        "backup" => {
            if value.get("id").and_then(Value::as_str).is_some() {
                Ok("ok".to_string())
            } else {
                Err("the backup was not taken".to_string())
            }
        }
        "restore" => {
            if value.get("safety").and_then(Value::as_str).is_some() {
                Ok("ok".to_string())
            } else {
                Err("the restore was not done".to_string())
            }
        }
        "update" => {
            if value.get("rolled_back").and_then(Value::as_bool) == Some(true) {
                Err(value
                    .get("detail")
                    .and_then(Value::as_str)
                    .unwrap_or("rolled back")
                    .to_string())
            } else if value.get("to").is_some() {
                Ok("ok".to_string())
            } else {
                Err("the update was not done".to_string())
            }
        }
        other => Err(format!("unexpected action {other}")),
    }
}

fn one_line(text: &str) -> String {
    text.replace(['\n', '\r'], " ")
}

static AUDIT: Mutex<()> = Mutex::new(());

struct Gate {
    left: Mutex<usize>,
    cv: Condvar,
}

impl Gate {
    fn new(slots: usize) -> Self {
        Self {
            left: Mutex::new(slots.max(1)),
            cv: Condvar::new(),
        }
    }

    fn acquire(&self) {
        let mut left = self.left.lock().unwrap_or_else(|error| error.into_inner());
        while *left == 0 {
            left = self
                .cv
                .wait(left)
                .unwrap_or_else(|error| error.into_inner());
        }
        *left -= 1;
    }

    fn release(&self) {
        let mut left = self.left.lock().unwrap_or_else(|error| error.into_inner());
        *left += 1;
        self.cv.notify_one();
    }
}

struct Hold(Arc<Gate>);

impl Drop for Hold {
    fn drop(&mut self) {
        self.0.release();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::transport::VERSION;
    use serde_json::json;
    use std::collections::VecDeque;
    use std::sync::atomic::{AtomicUsize, Ordering};

    fn fixed() -> SystemTime {
        SystemTime::UNIX_EPOCH + Duration::from_secs(1_762_214_400)
    }

    fn server(name: &str) -> Server {
        Server::new(name, name)
    }

    fn canary(name: &str) -> Server {
        let mut server = Server::new(name, name);
        server.canary = true;
        server
    }

    fn status_of(version: &str) -> Value {
        json!({
            "harbor": version,
            "install_dir": "/opt/yerly-xl",
            "services": [],
            "disk": {"total_bytes": 100, "available_bytes": 50},
            "memory": {"total_bytes": 8, "available_bytes": 4},
            "error": null
        })
    }

    fn backed() -> Value {
        json!({"id": "20260601T120000Z", "harbor": VERSION})
    }

    fn updated(rolled_back: bool) -> Value {
        json!({
            "from": "0.1.0",
            "to": "0.2.0",
            "rolled_back": rolled_back,
            "detail": if rolled_back { Value::String("not healthy: server".into()) } else { Value::Null },
            "harbor": VERSION
        })
    }

    fn restored() -> Value {
        json!({"from": "20260601T120000Z", "safety": "20260602T120000Z", "harbor": VERSION})
    }

    enum Answer {
        Ok(Value),
    }

    struct Script {
        steps: Mutex<VecDeque<Answer>>,
        calls: Mutex<Vec<(String, Vec<String>)>>,
        entered: Arc<AtomicUsize>,
        max: Arc<AtomicUsize>,
        hold: Duration,
    }

    impl Script {
        fn new(steps: Vec<Answer>) -> Self {
            Self {
                steps: Mutex::new(steps.into()),
                calls: Mutex::new(Vec::new()),
                entered: Arc::new(AtomicUsize::new(0)),
                max: Arc::new(AtomicUsize::new(0)),
                hold: Duration::ZERO,
            }
        }

        fn calls(&self) -> Vec<(String, Vec<String>)> {
            self.calls
                .lock()
                .unwrap_or_else(|error| error.into_inner())
                .clone()
        }
    }

    impl Transport for Script {
        fn run(&self, action: &str, args: &[&str]) -> Result<Value, Error> {
            self.calls
                .lock()
                .unwrap_or_else(|error| error.into_inner())
                .push((
                    action.to_string(),
                    args.iter().map(|arg| (*arg).to_string()).collect(),
                ));
            if action != "status" && !self.hold.is_zero() {
                let now = self.entered.fetch_add(1, Ordering::SeqCst) + 1;
                self.max.fetch_max(now, Ordering::SeqCst);
                thread::sleep(self.hold);
                self.entered.fetch_sub(1, Ordering::SeqCst);
            }
            match self
                .steps
                .lock()
                .unwrap_or_else(|error| error.into_inner())
                .pop_front()
            {
                Some(Answer::Ok(value)) => Ok(value),
                None => Err(Error::Usage(format!("no answer was recorded for {action}"))),
            }
        }
    }

    fn arc(script: Script) -> Arc<Script> {
        Arc::new(script)
    }

    fn target(server: Server, script: &Arc<Script>) -> Target {
        Target {
            server,
            transport: Arc::clone(script) as Arc<dyn Transport + Send + Sync>,
        }
    }

    struct Log {
        path: PathBuf,
    }

    impl Log {
        fn new(name: &str) -> Self {
            let path = std::env::temp_dir().join(format!(
                "xlarge-writes-{name}-{}-{:?}",
                std::process::id(),
                std::thread::current().id()
            ));
            let _ = std::fs::remove_dir_all(&path);
            std::fs::create_dir_all(&path).expect("folder");
            Self {
                path: path.join("fleet.log"),
            }
        }

        fn lines(&self) -> Vec<Value> {
            let text = std::fs::read_to_string(&self.path).unwrap_or_default();
            text.lines()
                .map(|line| serde_json::from_str(line).expect("a json line"))
                .collect()
        }
    }

    impl Drop for Log {
        fn drop(&mut self) {
            if let Some(parent) = self.path.parent() {
                let _ = std::fs::remove_dir_all(parent);
            }
        }
    }

    fn writer<'a>(log: &'a Log, operator: &'a str) -> Writer<'a> {
        Writer {
            operator,
            log: &log.path,
            now: fixed(),
            at_once: fleet::AT_ONCE,
        }
    }

    fn args_are_safe(args: &[String]) {
        let refs: Vec<&str> = args.iter().map(String::as_str).collect();
        let argv = transport::ssh_argv("lab", "update", &refs).expect("argv");
        assert!(
            argv.iter()
                .all(|word| !word.contains(' ') && !word.contains(';') && !word.contains("$(")),
            "{argv:?}"
        );
    }

    #[test]
    fn a_pause_is_a_number_of_seconds_minutes_or_hours() {
        assert_eq!(parse_pause("0s").expect("0s"), Duration::ZERO);
        assert_eq!(parse_pause("5m").expect("5m"), Duration::from_secs(300));
        assert_eq!(parse_pause("1h").expect("1h"), Duration::from_secs(3_600));
        assert_eq!(format_pause(DEFAULT_PAUSE), "5m");
        assert!(parse_pause("5").is_err());
        assert!(parse_pause("5d").is_err());
        assert!(parse_pause("").is_err());
    }

    #[test]
    fn the_selection_is_the_group_the_names_or_the_file() {
        let mut live = server("live");
        live.group = Some("live".to_string());
        let mut test = server("test");
        test.group = Some("test".to_string());
        let servers = [live, test.clone(), server("spare")];
        let transports: Vec<Arc<dyn Transport + Send + Sync>> = (0..3)
            .map(|_| Arc::clone(&arc(Script::new(vec![]))) as Arc<dyn Transport + Send + Sync>)
            .collect();
        let all = choose(&servers, &transports, None, &[]).expect("all");
        assert_eq!(names_of(&all), vec!["live", "test", "spare"]);
        let group = choose(&servers, &transports, Some("test"), &[]).expect("group");
        assert_eq!(names_of(&group), vec!["test"]);
        let named = choose(&servers, &transports, None, &["spare".to_string()]).expect("name");
        assert_eq!(names_of(&named), vec!["spare"]);
        assert!(choose(&servers, &transports, None, &["missing".to_string()]).is_err());
        assert!(choose(&servers, &transports, Some("live"), &["test".to_string()]).is_err());
    }

    #[test]
    fn an_unsafe_manifest_or_backup_name_is_refused_before_a_call() {
        let script = arc(Script::new(vec![]));
        let targets = vec![target(server("lab"), &script)];
        assert!(update_plan(&targets, "release.json;rm", DEFAULT_PAUSE).is_err());
        assert!(update_plan(&targets, "a b", DEFAULT_PAUSE).is_err());
        assert!(update_plan(&targets, "$(x)", DEFAULT_PAUSE).is_err());
        assert!(restore_plan(&targets, "id;rm").is_err());
        assert!(script.calls().is_empty());
        let two = vec![
            target(server("lab"), &script),
            target(server("other"), &script),
        ];
        assert!(restore_plan(&two, "20260601T120000Z").is_err());
    }

    #[test]
    fn the_update_plan_puts_the_canary_first_and_names_the_pause() {
        let script = arc(Script::new(vec![]));
        let targets = vec![
            target(server("demo"), &script),
            target(canary("lab"), &script),
            target(server("rest"), &script),
        ];
        let plan = update_plan(&targets, "release.json", DEFAULT_PAUSE).expect("plan");
        assert_eq!(plan.order, vec!["lab", "demo", "rest"]);
        assert_eq!(plan.canary, vec!["lab"]);
        assert_eq!(plan.pause.as_deref(), Some("5m"));
        let text = render_plan(&plan);
        assert!(text.contains("canary: lab"), "{text}");
        assert!(text.contains("--yes"), "{text}");
        let straight = update_plan(
            &[target(server("demo"), &script)],
            "release.json",
            DEFAULT_PAUSE,
        )
        .expect("one");
        assert!(straight.pause.is_none());
    }

    #[test]
    fn backups_run_together_and_each_one_leaves_a_line() {
        let log = Log::new("backup");
        let entered = Arc::new(AtomicUsize::new(0));
        let max = Arc::new(AtomicUsize::new(0));
        let mut targets = Vec::new();
        let mut scripts = Vec::new();
        for name in ["one", "two"] {
            let mut script =
                Script::new(vec![Answer::Ok(status_of(VERSION)), Answer::Ok(backed())]);
            script.hold = Duration::from_millis(80);
            script.entered = Arc::clone(&entered);
            script.max = Arc::clone(&max);
            let script = arc(script);
            scripts.push(Arc::clone(&script));
            targets.push(target(server(name), &script));
        }
        let ctx = writer(&log, "ada");
        let report = run_backup(&targets, &ctx);
        assert!(report.succeeded(), "{report:?}");
        let peak = max.load(Ordering::SeqCst);
        assert!(peak >= 2, "the two backups did not overlap: {peak}");
        let lines = log.lines();
        assert_eq!(lines.len(), 2);
        let mut servers = Vec::new();
        for line in &lines {
            assert_eq!(line["operator"], "ada");
            assert_eq!(line["action"], "backup");
            assert_eq!(line["result"], "ok");
            assert_eq!(line["time"], stamp(fixed()));
            servers.push(line["server"].as_str().expect("server").to_string());
        }
        servers.sort();
        assert_eq!(servers, ["one".to_string(), "two".to_string()]);
        let calls = scripts[0].calls();
        assert_eq!(calls[0].0, "status");
        assert_eq!(calls[1].0, "backup");
        args_are_safe(&calls[1].1);
        assert!(calls[1].1.contains(&"--operator".to_string()));
        assert!(calls[1].1.contains(&"ada".to_string()));
    }

    #[test]
    fn at_most_the_cap_run_a_backup_at_once() {
        let log = Log::new("cap");
        let max = Arc::new(AtomicUsize::new(0));
        let entered = Arc::new(AtomicUsize::new(0));
        let mut targets = Vec::new();
        for name in ["a", "b"] {
            let mut script =
                Script::new(vec![Answer::Ok(status_of(VERSION)), Answer::Ok(backed())]);
            script.hold = Duration::from_millis(80);
            script.entered = Arc::clone(&entered);
            script.max = Arc::clone(&max);
            targets.push(target(server(name), &arc(script)));
        }
        let mut ctx = writer(&log, "ada");
        ctx.at_once = 1;
        let report = run_backup(&targets, &ctx);
        assert!(report.succeeded(), "{report:?}");
        assert_eq!(max.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn a_skewed_server_is_not_sent_a_backup() {
        let log = Log::new("skew");
        let script = arc(Script::new(vec![Answer::Ok(status_of("2026.10.0"))]));
        let targets = vec![target(server("old"), &script)];
        let report = run_backup(&targets, &writer(&log, "ada"));
        assert!(!report.succeeded());
        assert_eq!(report.results[0].detail, fleet::UPDATE_HARBOR);
        assert_eq!(
            script
                .calls()
                .iter()
                .map(|(action, _)| action.as_str())
                .collect::<Vec<_>>(),
            vec!["status"]
        );
        assert_eq!(log.lines()[0]["result"], fleet::UPDATE_HARBOR);
    }

    #[test]
    fn a_rolling_update_stops_at_the_second_server() {
        let log = Log::new("roll");
        let canary_script = arc(Script::new(vec![Answer::Ok(updated(false))]));
        let failed = arc(Script::new(vec![Answer::Ok(updated(true))]));
        let spared = arc(Script::new(vec![Answer::Ok(updated(false))]));
        let targets = vec![
            target(canary("lab"), &canary_script),
            target(server("demo"), &failed),
            target(server("rest"), &spared),
        ];
        let mut pauses = Vec::new();
        let mut run = UpdateRun::start(targets, "release.json".to_string(), DEFAULT_PAUSE);
        let report = run_to_end(&mut run, &writer(&log, "ada"), &mut |pause| {
            pauses.push(pause)
        });
        assert!(report.stopped, "{report:?}");
        assert_eq!(
            report
                .results
                .iter()
                .map(|result| result.server.as_str())
                .collect::<Vec<_>>(),
            vec!["lab", "demo"]
        );
        assert!(report.results[0].ok);
        assert!(!report.results[1].ok);
        assert!(report.results[1].detail.contains("not healthy"));
        assert_eq!(report.skipped, vec!["rest".to_string()]);
        assert_eq!(pauses, vec![DEFAULT_PAUSE]);
        assert!(spared.calls().is_empty(), "the third server was asked");
        assert_eq!(canary_script.calls().len(), 1);
        assert_eq!(failed.calls().len(), 1);
        args_are_safe(&canary_script.calls()[0].1);
        assert!(
            canary_script.calls()[0]
                .1
                .windows(2)
                .any(|pair| { pair[0] == "--manifest" && pair[1] == "release.json" })
        );
        let lines = log.lines();
        assert_eq!(lines.len(), 2, "a skipped server is not a write");
        assert_eq!(lines[0]["server"], "lab");
        assert_eq!(lines[0]["result"], "ok");
        assert_eq!(lines[1]["server"], "demo");
        assert_eq!(lines[1]["action"], "update");
        let text = render_report(&report);
        assert!(text.contains("rest  not started"), "{text}");
        assert!(text.contains("stopped"), "{text}");
    }

    #[test]
    fn the_canary_failing_does_not_pause_or_touch_the_next() {
        let log = Log::new("canary-fail");
        let failed = arc(Script::new(vec![Answer::Ok(updated(true))]));
        let spared = arc(Script::new(vec![]));
        let targets = vec![
            target(canary("lab"), &failed),
            target(server("demo"), &spared),
        ];
        let mut pauses = Vec::new();
        let mut run = UpdateRun::start(targets, "release.json".to_string(), DEFAULT_PAUSE);
        let report = run_to_end(&mut run, &writer(&log, "ada"), &mut |pause| {
            pauses.push(pause)
        });
        assert!(pauses.is_empty(), "{pauses:?}");
        assert_eq!(report.skipped, vec!["demo".to_string()]);
        assert!(spared.calls().is_empty());
        assert_eq!(log.lines().len(), 1);
    }

    #[test]
    fn a_restore_is_one_server_and_sends_yes_only_after_the_plan() {
        let log = Log::new("restore");
        let script = arc(Script::new(vec![
            Answer::Ok(status_of(VERSION)),
            Answer::Ok(restored()),
        ]));
        let targets = vec![target(server("lab"), &script)];
        let plan = restore_plan(&targets, "20260601T120000Z").expect("plan");
        assert!(render_plan(&plan).contains("--yes"));
        assert!(render_restore_again("lab", "20260601T120000Z").contains("--confirm"));
        assert!(script.calls().is_empty(), "the plan sent nothing");
        let report = run_restore(&targets, "20260601T120000Z", &writer(&log, "ada")).expect("run");
        assert!(report.succeeded(), "{report:?}");
        let calls = script.calls();
        assert_eq!(calls[1].0, "restore");
        assert!(calls[1].1.contains(&"--yes".to_string()));
        assert!(calls[1].1.contains(&"20260601T120000Z".to_string()));
        args_are_safe(&calls[1].1);
        assert_eq!(log.lines()[0]["action"], "restore");
        assert_eq!(log.lines()[0]["server"], "lab");
    }

    #[test]
    fn an_operator_name_with_a_space_stays_in_the_log_and_off_the_command() {
        let log = Log::new("space");
        let script = arc(Script::new(vec![Answer::Ok(updated(false))]));
        let targets = vec![target(server("lab"), &script)];
        let mut run = UpdateRun::start(targets, "release.json".to_string(), Duration::ZERO);
        let _report = run_to_end(&mut run, &writer(&log, "ada bee"), &mut |_| {});
        let args = &script.calls()[0].1;
        assert!(!args.iter().any(|arg| arg.contains(' ')), "{args:?}");
        assert!(
            transport::ssh_argv(
                "lab",
                "update",
                &args.iter().map(String::as_str).collect::<Vec<_>>()
            )
            .is_ok()
        );
        assert_eq!(log.lines()[0]["operator"], "ada bee");
    }

    #[test]
    fn the_server_line_is_the_same_shape() {
        let log = Log::new("server");
        note(&log.path, "ada", "lab", "backup", "ok", fixed()).expect("line");
        let line = &log.lines()[0];
        assert_eq!(line["time"], stamp(fixed()));
        assert_eq!(line["operator"], "ada");
        assert_eq!(line["server"], "lab");
        assert_eq!(line["action"], "backup");
        assert_eq!(line["result"], "ok");
    }

    #[test]
    fn escaping_during_the_pause_leaves_the_rest_unasked() {
        let log = Log::new("cancel");
        let canary_script = arc(Script::new(vec![Answer::Ok(updated(false))]));
        let spared = arc(Script::new(vec![]));
        let targets = vec![
            target(canary("lab"), &canary_script),
            target(server("demo"), &spared),
        ];
        let mut run = UpdateRun::start(targets, "release.json".to_string(), DEFAULT_PAUSE);
        let ctx = writer(&log, "ada");
        assert!(matches!(run.step(&ctx), Step::Wait(_)));
        assert_eq!(run.paused_after(), "lab");
        run.cancel();
        let report = run.report();
        assert_eq!(report.skipped, vec!["demo".to_string()]);
        assert!(matches!(run.step(&ctx), Step::Done));
        assert!(spared.calls().is_empty());
    }
}
