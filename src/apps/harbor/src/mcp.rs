//! The MCP face: JSON-RPC 2.0 over stdio (spec 147, task 6).
//!
//! An agent starts `xlarge mcp` and writes one JSON object per line to it;
//! the answer is one JSON object per line on the other side. The tools are the
//! core's own [`ACTIONS`], named the same, so a face cannot offer a word the
//! other two do not have (ADR 0044).
//!
//! A reading is open: `check`, `status`, `logs` and `backup_list` change
//! nothing. A tool that changes the machine returns a plan and changes
//! nothing (spec 182, task 10). `apply` with that plan's id changes the
//! machine, and only with an approval (`yes`, or the token the person gave
//! for that one plan) on a server started with `--allow-writes`. A plan
//! expires after 15 minutes and is bound to the status it was made on.
//!
//! The fleet tools sit beside that list (spec 172, task 5). A reading
//! (`fleet_status`, `fleet_check`, `server_logs`, `server_backup_list`) is
//! open. A write (`fleet_backup`, `fleet_update`, `server_restore`) is a
//! refusal without `--allow-writes`. With the flag it answers with the plan
//! the command line would print, and does not run the write: a person
//! confirms that plan before anything is sent.

use std::collections::BTreeMap;
use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::SystemTime;

use serde_json::{Map, Value, json};
use xlarge_harbor::actions::ACTIONS;
use xlarge_harbor::approval::{self, Offer};
use xlarge_harbor::backup::{self, BackupPlan, BackupRequest, RestorePlan};
use xlarge_harbor::check::{self, CheckRequest};
use xlarge_harbor::firewall::SystemFirewall;
use xlarge_harbor::fleet::{self, FleetFile};
use xlarge_harbor::install;
use xlarge_harbor::office;
use xlarge_harbor::signature::ReleaseKeys;
use xlarge_harbor::update::{self, HealthCheck, ReleaseSource, UpdatePlan, UpdateRequest};
use xlarge_harbor::writes;
use xlarge_harbor::{Answers, Docker, InstallPlan, Language, System, Transport};

/// Fleet tools, in the order a person meets them. The core's actions stay
/// [`tools`]; these are ways into the fleet file, the way `xlarge fleet` is.
const FLEET_NAMES: &[&str] = &[
    "fleet_status",
    "fleet_check",
    "server_logs",
    "server_backup_list",
    "fleet_backup",
    "fleet_update",
    "server_restore",
];

/// The version of the protocol this face speaks.
pub const PROTOCOL_VERSION: &str = "2025-06-18";

/// Serve MCP on this process's standard input and output.
pub fn serve(
    system: Box<dyn System>,
    docker: Box<dyn Docker>,
    install_dir: PathBuf,
    allow_writes: bool,
) -> std::io::Result<()> {
    let stdin = std::io::stdin();
    let stdout = std::io::stdout();
    Server::new(system, docker, install_dir, allow_writes).run(stdin.lock(), stdout.lock())
}

/// One fleet file and the transports that reach its servers, in the same order.
///
/// The command line does not pass one: each call reads
/// `~/.config/xlarge/fleet.toml` and reaches the servers with `ssh`. A test
/// passes the file and fake transports, so the fleet tools are proven with no
/// SSH and no Docker.
pub struct FleetDesk {
    /// The thresholds and the servers.
    pub file: FleetFile,
    /// `transports[i]` is how `file.servers[i]` is asked.
    pub transports: Vec<Arc<dyn Transport + Send + Sync>>,
    /// The clock the overview's ages are measured from.
    pub now: SystemTime,
}

/// One connection: the machine it acts on, the folder, and what it may do.
pub struct Server {
    system: Box<dyn System>,
    docker: Box<dyn Docker>,
    install_dir: PathBuf,
    backup_dir: PathBuf,
    allow_writes: bool,
    fleet: Option<FleetDesk>,
    /// Plans waiting for `apply`. A plan lives in this process.
    desk: approval::Desk,
    /// The arguments a plan will run with. They are not part of the plan an
    /// agent reads.
    pending: BTreeMap<String, Map<String, Value>>,
    /// The Odoo door. A call counts. `apply` is the only commit.
    import_door: Box<dyn office::ImportDoor>,
    /// The public keys a release manifest's two signatures are checked
    /// against, for install and update alike: the ones this binary carries. A
    /// test passes its own.
    release_keys: ReleaseKeys,
}

/// The fleet a call is reading, either the injected desk or the file on disk.
struct OpenedFleet {
    file: FleetFile,
    transports: Vec<Arc<dyn Transport + Send + Sync>>,
    now: SystemTime,
}

impl Server {
    /// A server over one install folder. `allow_writes` is `--allow-writes`.
    pub fn new(
        system: Box<dyn System>,
        docker: Box<dyn Docker>,
        install_dir: PathBuf,
        allow_writes: bool,
    ) -> Self {
        let answers = Answers {
            install_dir: install_dir.clone(),
            ..Answers::default()
        };
        Self {
            system,
            docker,
            backup_dir: answers.backup_dir,
            install_dir,
            allow_writes,
            fleet: None,
            desk: approval::Desk::default(),
            pending: BTreeMap::new(),
            import_door: Box::new(office::FolderDoor::default()),
            release_keys: ReleaseKeys::built_in(),
        }
    }

    /// Check releases against a test's own keys instead of the built-in ones.
    #[cfg(test)]
    fn set_release_keys(&mut self, keys: ReleaseKeys) {
        self.release_keys = keys;
    }

    /// Swap the Docker a test's status is read from, so a plan can be shown
    /// to go stale when the status changes.
    #[cfg(test)]
    fn replace_docker(&mut self, docker: Box<dyn Docker>) {
        self.docker = docker;
    }

    /// Read `desk` instead of the fleet file. See [`FleetDesk`].
    #[must_use]
    pub fn with_fleet(mut self, desk: FleetDesk) -> Self {
        self.fleet = Some(desk);
        self
    }

    /// Read one request per line and answer each on its own line.
    pub fn run(&mut self, input: impl BufRead, mut output: impl Write) -> std::io::Result<()> {
        for line in input.lines() {
            let line = line?;
            if line.trim().is_empty() {
                continue;
            }
            if let Some(answer) = self.handle_line(&line) {
                writeln!(output, "{answer}")?;
                output.flush()?;
            }
        }
        Ok(())
    }

    /// Answer one line of input, or nothing when it is a notification.
    pub fn handle_line(&mut self, line: &str) -> Option<Value> {
        let request: Value = match serde_json::from_str(line) {
            Ok(request) => request,
            Err(error) => {
                return Some(failure(Value::Null, -32700, &format!("not JSON: {error}")));
            }
        };
        self.handle(&request)
    }

    /// Answer one parsed request. `None` means the request was a notification,
    /// which gets no answer at all.
    pub fn handle(&mut self, request: &Value) -> Option<Value> {
        let id = request.get("id").cloned();
        let Some(method) = request.get("method").and_then(Value::as_str) else {
            return id.map(|id| failure(id, -32600, "a request needs a method"));
        };
        // A notification carries no `id` and is answered by silence, including
        // `notifications/initialized`, which every client sends after
        // `initialize`.
        let id = id?;
        let answer = match method {
            "initialize" => Ok(json!({
                "protocolVersion": PROTOCOL_VERSION,
                "capabilities": { "tools": { "listChanged": false } },
                "serverInfo": {
                    "name": "xlarge",
                    "version": env!("CARGO_PKG_VERSION"),
                },
            })),
            "ping" => Ok(json!({})),
            "tools/list" => Ok(json!({ "tools": listed_tools() })),
            "tools/call" => self.call_tool(request.get("params")),
            other => Err((-32601, format!("no method {other}"))),
        };
        Some(match answer {
            Ok(result) => success(id, result),
            Err((code, message)) => failure(id, code, &message),
        })
    }

    /// `tools/call`: the tool's own answer, or a protocol error when there is
    /// no such tool. A tool that fails after it was found answers with
    /// `isError` in its result, as the protocol asks.
    fn call_tool(&mut self, params: Option<&Value>) -> Result<Value, (i64, String)> {
        let Some(params) = params else {
            return Err((-32602, "tools/call needs params".into()));
        };
        let Some(name) = params.get("name").and_then(Value::as_str) else {
            return Err((-32602, "tools/call needs a name".into()));
        };
        let empty = Map::new();
        let arguments = match params.get("arguments") {
            Some(Value::Object(arguments)) => arguments,
            Some(Value::Null) | None => &empty,
            Some(_) => return Err((-32602, "arguments must be an object".into())),
        };
        if name == "apply" {
            return tool_text(self.apply_plan(arguments));
        }
        if name == "import" {
            return tool_text(self.plan_import(arguments));
        }
        let Some(action) = ACTIONS.iter().find(|action| action.name == name) else {
            if is_fleet(name) {
                return self.call_fleet(name, arguments);
            }
            return Err((-32602, format!("no tool named {name}")));
        };
        if action.writes {
            return tool_text(self.remember_plan(name, arguments));
        }
        tool_text(self.perform(name, arguments))
    }

    /// Do one action. Each is the same function the command line calls.
    fn perform(&self, name: &str, arguments: &Map<String, Value>) -> Result<String, String> {
        match name {
            "check" => {
                let mut request = CheckRequest::new(self.install_dir.clone());
                if let Some(domain) = text(arguments, "domain") {
                    request = request.with_domain(domain);
                }
                let report = check::run(self.system.as_ref(), self.docker.as_ref(), &request);
                pretty(&report)
            }
            "status" => {
                let report = xlarge_harbor::status::run(
                    self.docker.as_ref(),
                    self.system.as_ref(),
                    &self.install_dir,
                );
                pretty(&report)
            }
            "logs" => {
                let service = required(arguments, "service")?;
                let lines = arguments
                    .get("lines")
                    .and_then(Value::as_u64)
                    .unwrap_or(200) as usize;
                let logs = self
                    .docker
                    .logs(&self.install_dir, &service, lines)
                    .map_err(|error| error.to_string())?;
                pretty(&serde_json::json!({
                    "service": service,
                    "logs": logs,
                }))
            }
            "backup_list" => {
                let backups =
                    backup::list(&self.backup_dir(arguments)).map_err(|error| error.to_string())?;
                pretty(&backups)
            }
            "install" => {
                let plan = self.install_plan(arguments)?;
                let installed = xlarge_harbor::install(
                    &plan,
                    self.docker.as_ref(),
                    self.system.as_ref(),
                    &SystemFirewall,
                    true,
                )
                .map_err(|error| error.to_string())?;
                pretty(&installed)
            }
            "backup" => {
                let plan = self.backup_plan(arguments)?;
                let taken = backup::backup(&plan, self.docker.as_ref())
                    .map_err(|error| error.to_string())?;
                pretty(&taken)
            }
            "restore" => {
                let plan = self.restore_plan(arguments)?;
                let restored = backup::restore(&plan, self.docker.as_ref(), self.system.as_ref())
                    .map_err(|error| error.to_string())?;
                pretty(&restored)
            }
            "update" => {
                let plan = self.update_plan(arguments)?;
                let updated = update::update(
                    &plan,
                    self.docker.as_ref(),
                    self.system.as_ref(),
                    HealthCheck::default(),
                )
                .map_err(|error| error.to_string())?;
                pretty(&updated)
            }
            "rollback" => {
                let request = update::RollbackRequest {
                    install_dir: self.install_dir.clone(),
                    backup_dir: self.backup_dir(arguments),
                    id: text(arguments, "id"),
                };
                let updated = update::rollback(
                    &request,
                    self.docker.as_ref(),
                    self.system.as_ref(),
                    HealthCheck::default(),
                )
                .map_err(|error| error.to_string())?;
                pretty(&updated)
            }
            other => Err(format!("no tool named {other}")),
        }
    }

    /// Remember a plan and return it. The machine is not changed.
    fn remember_plan(
        &mut self,
        name: &str,
        arguments: &Map<String, Value>,
    ) -> Result<String, String> {
        let draft = self.draft(name, arguments)?;
        let fingerprint = self.status_fingerprint()?;
        let plan = self
            .desk
            .offer(
                Offer {
                    action: name.to_string(),
                    steps: draft.steps,
                    changes: draft.changes,
                    undo: draft.undo,
                    risk: draft.risk,
                    fingerprint,
                    token: text(arguments, "token"),
                },
                self.system.clock(),
            )
            .map_err(|error| error.to_string())?;
        self.pending.insert(plan.id.clone(), arguments.clone());
        pretty(&plan)
    }

    /// Dry-run an Odoo export and remember the plan. The folder is counted.
    /// Nothing is committed.
    fn plan_import(&mut self, arguments: &Map<String, Value>) -> Result<String, String> {
        let folder = required(arguments, "folder")?;
        let counts = self
            .import_door
            .call(&office::Call {
                action: office::PREVIEW_ACTION.into(),
                folder: PathBuf::from(&folder),
                digest: None,
            })
            .map_err(|error| error.to_string())?;
        let mut stored = arguments.clone();
        stored.insert("digest".into(), Value::String(counts.digest.clone()));
        let fingerprint = self.status_fingerprint()?;
        let plan = self
            .desk
            .offer(
                Offer {
                    action: "import".into(),
                    steps: vec![
                        "count the export with odoo.preview and write nothing".into(),
                        "commit those counts only when apply repeats this plan".into(),
                    ],
                    changes: format!(
                        "{} partners, {} products, {} invoices",
                        counts.partners, counts.products, counts.invoices
                    ),
                    undo: "a dry run writes no row".into(),
                    risk: "apply commits the rows the dry run counted".into(),
                    fingerprint,
                    token: text(arguments, "token"),
                },
                self.system.clock(),
            )
            .map_err(|error| error.to_string())?;
        self.pending.insert(plan.id.clone(), stored);
        pretty(&plan)
    }

    /// Commit the dry run this plan counted. The digest is the one stored
    /// with the plan, not one the agent sends at apply time.
    fn commit_import(&mut self, arguments: &Map<String, Value>) -> Result<String, String> {
        let folder = required(arguments, "folder")?;
        let digest = required(arguments, "digest")?;
        let counts = self
            .import_door
            .call(&office::Call {
                action: office::COMMIT_ACTION.into(),
                folder: PathBuf::from(folder),
                digest: Some(digest),
            })
            .map_err(|error| error.to_string())?;
        pretty(&office::ImportOutcome {
            committed: true,
            counts,
        })
    }

    /// `apply`: run the plan when the approval, the age and the status hold.
    fn apply_plan(&mut self, arguments: &Map<String, Value>) -> Result<String, String> {
        let id = required(arguments, "plan_id")?;
        let approval_word = text(arguments, "approval");
        let token_word = text(arguments, "token");
        let approval = approval::presented(approval_word.as_deref(), token_word.as_deref());
        if approval.is_none() {
            return Err(approval::Refusal::NoApproval.say(xlarge_harbor::Language::En));
        }
        if !self.allow_writes {
            return Err(xlarge_harbor::strings::say(
                xlarge_harbor::Language::En,
                "harbor.plan.writes_off",
                &[],
            ));
        }
        let who = text(arguments, "who").unwrap_or_else(|| "agent".to_string());
        if who.trim().is_empty() || who.len() > 128 || who.chars().any(|letter| letter.is_control())
        {
            return Err("who is one line of at most 128 characters".into());
        }
        let fingerprint = self.status_fingerprint()?;
        let plan = match self
            .desk
            .take(&id, self.system.clock(), &fingerprint, approval)
        {
            Ok(plan) => plan,
            Err(refusal) => {
                if matches!(
                    refusal,
                    approval::Refusal::Expired | approval::Refusal::Stale
                ) {
                    self.pending.remove(&id);
                }
                return Err(refusal.say(xlarge_harbor::Language::En));
            }
        };
        let stored = self
            .pending
            .remove(&plan.id)
            .ok_or_else(|| approval::Refusal::Missing.say(xlarge_harbor::Language::En))?;
        let outcome = if plan.action == "import" {
            self.commit_import(&stored)
        } else {
            self.perform(&plan.action, &stored)
        };
        let result = match &outcome {
            Ok(_) => "ok".to_string(),
            Err(error) => error.replace(['\n', '\r'], " "),
        };
        let line = approval::HistoryLine {
            who,
            when: approval::stamp_time(self.system.clock()),
            result,
            plan_id: plan.id,
        };
        approval::append_history(&approval::history_path(&self.install_dir), &line)
            .map_err(|error| error.to_string())?;
        outcome
    }

    fn status_fingerprint(&self) -> Result<String, String> {
        let report = xlarge_harbor::status::run(
            self.docker.as_ref(),
            self.system.as_ref(),
            &self.install_dir,
        );
        let bytes = serde_json::to_vec(&report).map_err(|error| error.to_string())?;
        Ok(approval::fingerprint(&bytes))
    }

    /// What a write would do. The core's planning functions read and change
    /// nothing.
    fn draft(&self, name: &str, arguments: &Map<String, Value>) -> Result<Draft, String> {
        match name {
            "install" => {
                let plan = self.install_plan(arguments)?;
                let mut steps = Vec::new();
                if unsigned_manifest(arguments) {
                    let manifest = required(arguments, "manifest")?;
                    steps.push(install::unsigned_notice(Path::new(&manifest)));
                }
                steps.extend([
                    "write compose.yml, release.json and the secrets below the install folder"
                        .to_string(),
                    "bring the three services up and wait for them to be healthy".into(),
                    "offer the firewall rules on 80 and 443".into(),
                ]);
                Ok(Draft {
                    steps,
                    changes: format!(
                        "version {} is written under {}",
                        plan.manifest.version,
                        plan.answers.install_dir.display()
                    ),
                    undo: "uninstall keeps the data unless purge is asked".into(),
                    risk: "files in the install folder are replaced".into(),
                })
            }
            "backup" => {
                let plan = self.backup_plan(arguments)?;
                Ok(Draft {
                    steps: vec![
                        "export the database into the backup folder".into(),
                        "copy the data folder beside the export".into(),
                        "move the folder into place only when both parts are there".into(),
                    ],
                    changes: format!("a new folder at {}", plan.folder.display()),
                    undo:
                        "deleting that folder removes the backup; the running stack is not changed"
                            .into(),
                    risk: "the database and the data folder are read".into(),
                })
            }
            "restore" => {
                let plan = self.restore_plan(arguments)?;
                Ok(Draft {
                    steps: plan.steps(),
                    changes: format!("the stack is replaced by backup {}", plan.backup.id),
                    undo: "a backup of the stack as it is is taken first".into(),
                    risk: "rows written after that backup are not in it".into(),
                })
            }
            "update" => {
                let plan = self.update_plan(arguments)?;
                Ok(Draft {
                    steps: plan.steps(),
                    changes: format!(
                        "the images move from {} to {}",
                        plan.from.version, plan.to.version
                    ),
                    undo: "rollback restores the pre-update backup".into(),
                    risk: "the stack is in maintenance while it runs".into(),
                })
            }
            "rollback" => {
                let id = text(arguments, "id");
                let plan = update::plan_rollback(&self.install_dir, id.as_deref())
                    .map_err(|error| error.to_string())?;
                Ok(Draft {
                    steps: plan.steps,
                    changes: format!(
                        "the stack returns from {} to {}",
                        plan.from_version, plan.to_version
                    ),
                    undo: "the backup taken before the rollback".into(),
                    risk: "rows written since that backup are not in it".into(),
                })
            }
            other => Err(format!("no tool named {other}")),
        }
    }

    fn install_plan(&self, arguments: &Map<String, Value>) -> Result<InstallPlan, String> {
        let manifest = required(arguments, "manifest")?;
        let manifest = install::read_manifest(
            Path::new(&manifest),
            &self.release_keys,
            unsigned_manifest(arguments),
            self.system.as_ref(),
        )
        .map_err(|error| error.to_string())?;
        let defaults = Answers::default();
        let answers = Answers {
            domain: text(arguments, "domain").unwrap_or(defaults.domain),
            email: text(arguments, "email").unwrap_or(defaults.email),
            install_dir: self.install_dir.clone(),
            backup_dir: self.backup_dir(arguments),
            language: match text(arguments, "language") {
                Some(code) => Language::parse(&code)
                    .ok_or_else(|| format!("the language is `en` or `tr`, not `{code}`"))?,
                None => defaults.language,
            },
        };
        InstallPlan::new(answers, manifest).map_err(|error| error.to_string())
    }

    fn backup_plan(&self, arguments: &Map<String, Value>) -> Result<BackupPlan, String> {
        let mut request = BackupRequest::new(self.install_dir.clone(), self.backup_dir(arguments));
        if let Some(keep) = arguments.get("keep").and_then(Value::as_u64) {
            request.keep = keep as usize;
        }
        if let Some(tenant) = text(arguments, "tenant") {
            request.tenant = tenant;
        }
        BackupPlan::new(&request, self.system.as_ref()).map_err(|error| error.to_string())
    }

    fn restore_plan(&self, arguments: &Map<String, Value>) -> Result<RestorePlan, String> {
        let id = required(arguments, "id")?;
        let request = BackupRequest::new(self.install_dir.clone(), self.backup_dir(arguments));
        RestorePlan::new(&request, &id, self.system.as_ref()).map_err(|error| error.to_string())
    }

    fn update_plan(&self, arguments: &Map<String, Value>) -> Result<UpdatePlan, String> {
        let source = required(arguments, "manifest")?;
        let mut request = UpdateRequest::new(
            self.install_dir.clone(),
            self.backup_dir(arguments),
            ReleaseSource::parse(&source),
        );
        request.keys = self.release_keys.clone();
        UpdatePlan::new(&request, self.system.as_ref()).map_err(|error| error.to_string())
    }

    fn backup_dir(&self, arguments: &Map<String, Value>) -> PathBuf {
        arguments
            .get("backup_dir")
            .and_then(Value::as_str)
            .map(PathBuf::from)
            .unwrap_or_else(|| self.backup_dir.clone())
    }

    /// A fleet tool. A write without the flag is a refusal, before any
    /// argument is read, so nothing is asked of a server. With the flag the
    /// answer is the plan and the write is not run.
    fn call_fleet(
        &self,
        name: &str,
        arguments: &Map<String, Value>,
    ) -> Result<Value, (i64, String)> {
        match name {
            "fleet_status" | "fleet_check" => tool_text(self.fleet_overview_text()),
            "server_logs" => tool_text(self.server_logs(arguments)),
            "server_backup_list" => tool_text(self.server_backup_list(arguments)),
            "fleet_backup" | "fleet_update" | "server_restore" => self.fleet_write(name, arguments),
            other => Err((-32602, format!("no tool named {other}"))),
        }
    }

    fn fleet_write(
        &self,
        name: &str,
        arguments: &Map<String, Value>,
    ) -> Result<Value, (i64, String)> {
        if !self.allow_writes {
            return Ok(content(
                "refused: this server was started without --allow-writes",
                true,
            ));
        }
        tool_text(self.fleet_plan(name, arguments))
    }

    /// The overview `xlarge fleet status --json` prints. `fleet check --json`
    /// prints the same text; the command's exit code is the rows themselves.
    fn fleet_overview_text(&self) -> Result<String, String> {
        let opened = self.open_fleet()?;
        let overview = fleet::read_fleet(
            &opened.file.servers,
            &opened.transports,
            opened.file.thresholds,
            opened.now,
            fleet::ReadBudget::default(),
        );
        crate::cli::fleet_status_json(&overview).map_err(|error| error.to_string())
    }

    fn server_logs(&self, arguments: &Map<String, Value>) -> Result<String, String> {
        let name = server_name(arguments)?;
        let service = required(arguments, "service")?;
        safe(&service)?;
        let lines = match arguments.get("lines") {
            None | Some(Value::Null) => None,
            Some(value) => {
                let count = value
                    .as_u64()
                    .ok_or_else(|| "lines is a whole number".to_string())?;
                let count =
                    usize::try_from(count).map_err(|_| "lines is a whole number".to_string())?;
                Some(count)
            }
        };
        let opened = self.open_fleet()?;
        let transport = one(&opened, &name)?;
        allow_remote(transport.as_ref(), "logs")?;
        let value = match lines {
            None => transport.run("logs", &[&service]),
            Some(count) => {
                let text = count.to_string();
                safe(&text)?;
                transport.run("logs", &[&service, "--lines", &text])
            }
        }
        .map_err(|error| error.to_string())?;
        pretty_remote(&value)
    }

    fn server_backup_list(&self, arguments: &Map<String, Value>) -> Result<String, String> {
        let name = server_name(arguments)?;
        let opened = self.open_fleet()?;
        let transport = one(&opened, &name)?;
        allow_remote(transport.as_ref(), "backup_list")?;
        let value = transport
            .run("backup_list", &[])
            .map_err(|error| error.to_string())?;
        pretty_remote(&value)
    }

    fn fleet_plan(&self, name: &str, arguments: &Map<String, Value>) -> Result<String, String> {
        let plan = match name {
            "fleet_backup" => {
                let group = group_arg(arguments)?;
                let names = servers_arg(arguments)?;
                let targets = self.targets(group.as_deref(), &names)?;
                writes::backup_plan(&targets)
            }
            "fleet_update" => {
                let manifest = required(arguments, "manifest")?;
                let pause = text(arguments, "pause").unwrap_or_else(|| "5m".to_string());
                let group = group_arg(arguments)?;
                let names = servers_arg(arguments)?;
                let targets = self.targets(group.as_deref(), &names)?;
                let pause = writes::parse_pause(&pause).map_err(|error| error.to_string())?;
                writes::update_plan(&targets, &manifest, pause)
                    .map_err(|error| error.to_string())?
            }
            "server_restore" => {
                let server = server_name(arguments)?;
                let id = required(arguments, "id")?;
                let targets = self.targets(None, &[server])?;
                writes::restore_plan(&targets, &id).map_err(|error| error.to_string())?
            }
            other => return Err(format!("no tool named {other}")),
        };
        crate::cli::fleet_plan_json(&plan).map_err(|error| error.to_string())
    }

    fn targets(
        &self,
        group: Option<&str>,
        names: &[String],
    ) -> Result<Vec<writes::Target>, String> {
        let opened = self.open_fleet()?;
        writes::choose(&opened.file.servers, &opened.transports, group, names)
            .map_err(|error| error.to_string())
    }

    fn open_fleet(&self) -> Result<OpenedFleet, String> {
        if let Some(desk) = &self.fleet {
            if desk.file.servers.len() != desk.transports.len() {
                return Err("the fleet was given the wrong number of connections".into());
            }
            return Ok(OpenedFleet {
                file: desk.file.clone(),
                transports: desk.transports.clone(),
                now: desk.now,
            });
        }
        let path = fleet::fleet_path().map_err(|error| error.to_string())?;
        let file = fleet::load(&path).map_err(|error| error.to_string())?;
        let transports = file
            .servers
            .iter()
            .map(|server| {
                Arc::new(xlarge_harbor::Ssh::new(server.host.clone()))
                    as Arc<dyn Transport + Send + Sync>
            })
            .collect();
        Ok(OpenedFleet {
            file,
            transports,
            now: self.system.clock(),
        })
    }
}

/// What a write would change. Held until `apply`.
struct Draft {
    steps: Vec<String>,
    changes: String,
    undo: String,
    risk: String,
}

/// Every tool the core has, with the same name as its action.
pub fn tools() -> Vec<Value> {
    ACTIONS
        .iter()
        .filter_map(|action| tool(action.name, action.writes))
        .collect()
}

/// The core's tools, then `apply`, then `import`, then the fleet tools.
/// `tools/list` is this. [`tools`] stays the core list, so the 147 test that
/// the two faces share one list still has nothing extra in it. `import` is
/// the Odoo dry run (spec 182, task 11b): it returns a plan and writes nothing.
fn listed_tools() -> Vec<Value> {
    let mut all = tools();
    all.push(apply_tool());
    all.push(import_tool());
    all.extend(fleet_tools());
    all
}

/// `import` is the Odoo dry run, not one of the core's actions. `apply` commits it.
fn import_tool() -> Value {
    json!({
        "name": "import",
        "description": "Dry-run an Odoo export (odoo.preview). Returns a plan and changes nothing. apply with the plan id commits it (odoo.commit) when the preview digest still matches.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "folder": { "type": "string", "description": "The export folder." },
                "token": { "type": "string", "description": "A token the person gave for this one plan. apply must send the same token, or approval \"yes\"." }
            },
            "required": ["folder"],
            "additionalProperties": false
        },
        "annotations": {
            "readOnlyHint": false,
            "destructiveHint": true
        }
    })
}

/// `apply` is the protocol, not one of the core's actions.
fn apply_tool() -> Value {
    json!({
        "name": "apply",
        "description": "Run a plan. Nothing changes without the plan id and an approval: \"yes\", or the token the person gave for that one plan.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "plan_id": { "type": "string", "description": "The id the write tool returned." },
                "approval": { "type": "string", "description": "The word yes. The person's approval for this plan." },
                "token": { "type": "string", "description": "The token the person gave for this one plan, when the plan was bound to one." },
                "who": { "type": "string", "description": "Who asked. Recorded in the history log. An agent, when left out." }
            },
            "required": ["plan_id"],
            "additionalProperties": false
        },
        "annotations": {
            "readOnlyHint": false,
            "destructiveHint": true
        }
    })
}

/// The fleet tools (spec 172). A write tool has no `confirm`: the answer is
/// the plan, and the write runs from the command line on a yes.
pub fn fleet_tools() -> Vec<Value> {
    FLEET_NAMES
        .iter()
        .filter_map(|name| fleet_tool(name))
        .collect()
}

fn is_fleet(name: &str) -> bool {
    FLEET_NAMES.contains(&name)
}

fn fleet_tool(name: &str) -> Option<Value> {
    let writes = matches!(name, "fleet_backup" | "fleet_update" | "server_restore");
    let (description, properties, required) = describe_fleet(name)?;
    Some(json!({
        "name": name,
        "description": description,
        "inputSchema": {
            "type": "object",
            "properties": properties,
            "required": required,
            "additionalProperties": false,
        },
        "annotations": {
            "readOnlyHint": !writes,
            "destructiveHint": writes,
        },
    }))
}

/// A fleet tool's words and arguments. `None` is a name nobody wrote a tool for.
fn describe_fleet(name: &str) -> Option<(String, Map<String, Value>, Vec<&'static str>)> {
    let mut properties = Map::new();
    let mut required: Vec<&'static str> = Vec::new();
    let description = match name {
        "fleet_status" => {
            "Read every server in the fleet file: version, health, disk, backup, certificate and an update that is waiting."
        }
        "fleet_check" => {
            "The same overview as fleet_status. A red row or an unreachable server is in that overview; the command line exits 1 or 2 for those."
        }
        "server_logs" => {
            properties.insert(
                "server".into(),
                json!({ "type": "string", "description": "The server's name in the fleet file." }),
            );
            properties.insert(
                "service".into(),
                json!({ "type": "string", "description": "The service's name in compose.yml." }),
            );
            properties.insert(
                "lines".into(),
                json!({ "type": "integer", "minimum": 1, "description": "How many lines from the end. 200 when nothing is said." }),
            );
            required.push("server");
            required.push("service");
            "One server's log, through that server's Harbor."
        }
        "server_backup_list" => {
            properties.insert(
                "server".into(),
                json!({ "type": "string", "description": "The server's name in the fleet file." }),
            );
            required.push("server");
            "The backups on one server, newest first."
        }
        "fleet_backup" => {
            selection(&mut properties);
            "The plan for backing up the selection at the same time. Needs --allow-writes. Returns the plan and does not run it."
        }
        "fleet_update" => {
            selection(&mut properties);
            properties.insert(
                "manifest".into(),
                json!({ "type": "string", "description": "The release manifest's file name on the server, such as release.json." }),
            );
            properties.insert(
                "pause".into(),
                json!({ "type": "string", "description": "How long to wait after the canary, such as 5m. 5m when nothing is said." }),
            );
            required.push("manifest");
            "The plan for a rolling update: the canary first, then a pause, then the rest. The first failure stops the run. Needs --allow-writes. Returns the plan and does not run it."
        }
        "server_restore" => {
            properties.insert(
                "server".into(),
                json!({ "type": "string", "description": "The one server the backup is put back on." }),
            );
            properties.insert(
                "id".into(),
                json!({ "type": "string", "description": "The backup's name, as backup_list prints it." }),
            );
            required.push("server");
            required.push("id");
            "The plan for putting one backup back on one server. Needs --allow-writes. Returns the plan and does not run it."
        }
        _ => return None,
    };
    Some((description.to_string(), properties, required))
}

/// `group` and `servers`, the selection a fleet write takes.
fn selection(properties: &mut Map<String, Value>) {
    properties.insert(
        "group".into(),
        json!({ "type": "string", "description": "Only the servers in this group." }),
    );
    properties.insert(
        "servers".into(),
        json!({
            "type": "array",
            "items": { "type": "string" },
            "description": "The servers, when the selection is not the whole group or file.",
        }),
    );
}

/// One tool, or `None` when the core's action has no schema here, which the
/// test below turns red.
fn tool(name: &str, writes: bool) -> Option<Value> {
    let (description, mut properties, required) = describe(name)?;
    let description = if writes {
        format!(
            "{description} Returns a plan and changes nothing. apply with the plan id is what changes the machine."
        )
    } else {
        description
    };
    if writes {
        properties.insert(
            "token".into(),
            json!({
                "type": "string",
                "description": "A token the person gave for this one plan. apply must send the same token, or approval \"yes\".",
            }),
        );
    }
    Some(json!({
        "name": name,
        "description": description,
        "inputSchema": {
            "type": "object",
            "properties": properties,
            "required": required,
            "additionalProperties": false,
        },
        "annotations": {
            "readOnlyHint": !writes,
            "destructiveHint": writes,
        },
    }))
}

/// A tool's words and arguments. `None` is an action nobody wrote a tool for.
#[allow(clippy::type_complexity)]
fn describe(name: &str) -> Option<(String, Map<String, Value>, Vec<&'static str>)> {
    let mut properties = Map::new();
    let mut required: Vec<&'static str> = Vec::new();
    let description = match name {
        "check" => {
            properties.insert(
                "domain".into(),
                json!({ "type": "string", "description": "Also check this name's DNS." }),
            );
            "Check that this machine can run Yerly XL."
        }
        "status" => "Show every service's health, the disk and the memory.",
        "install" => {
            properties.insert(
                "manifest".into(),
                json!({ "type": "string", "description": "The release manifest: the version and three images by digest. Its signature, <manifest>.sig beside it, is checked as an update checks it." }),
            );
            properties.insert(
                "unsigned_manifest".into(),
                json!({ "type": "boolean", "description": "Install a manifest the person built themselves without checking its signature. Only when the person asks for it by name; the plan says what is skipped." }),
            );
            properties.insert(
                "domain".into(),
                json!({ "type": "string", "description": "The name people will reach the stack at." }),
            );
            properties.insert(
                "email".into(),
                json!({ "type": "string", "description": "The address the certificate is registered to." }),
            );
            properties.insert(
                "backup_dir".into(),
                json!({ "type": "string", "description": "Where backups go." }),
            );
            properties.insert(
                "language".into(),
                json!({ "type": "string", "enum": ["en", "tr"], "description": "The screens' language." }),
            );
            required.push("manifest");
            "Write the stack, bring it up, and offer the firewall rules."
        }
        "logs" => {
            properties.insert(
                "service".into(),
                json!({ "type": "string", "description": "The service's name in compose.yml." }),
            );
            properties.insert(
                "lines".into(),
                json!({ "type": "integer", "minimum": 1, "description": "How many lines from the end. 200 when nothing is said." }),
            );
            required.push("service");
            "Print a service's log."
        }
        "backup" => {
            properties.insert(
                "backup_dir".into(),
                json!({ "type": "string", "description": "Where backups go." }),
            );
            properties.insert(
                "keep".into(),
                json!({ "type": "integer", "minimum": 1, "description": "How many are kept, newest first." }),
            );
            properties.insert(
                "tenant".into(),
                json!({ "type": "string", "description": "The workspace whose database is exported." }),
            );
            "Take the database's export and the data folder into the backup folder."
        }
        "backup_list" => {
            properties.insert(
                "backup_dir".into(),
                json!({ "type": "string", "description": "Where backups go." }),
            );
            "The backups in the folder, newest first."
        }
        "restore" => {
            properties.insert(
                "id".into(),
                json!({ "type": "string", "description": "The backup's name, as backup_list prints it." }),
            );
            properties.insert(
                "backup_dir".into(),
                json!({ "type": "string", "description": "Where backups go." }),
            );
            required.push("id");
            "Put a backup back over the stack as it is, after backing it up."
        }
        "update" => {
            properties.insert(
                "manifest".into(),
                json!({ "type": "string", "description": "The release manifest, as a file or an https address." }),
            );
            properties.insert(
                "backup_dir".into(),
                json!({ "type": "string", "description": "Where the backup taken before the attempt goes." }),
            );
            required.push("manifest");
            "Check a signed release and install it. A backup is taken and checked first. If the new version does not come up healthy, that backup is restored and the previous version is started again."
        }
        "rollback" => {
            properties.insert(
                "id".into(),
                json!({ "type": "string", "description": "A backup from the last updates. The newest, when left out." }),
            );
            properties.insert(
                "backup_dir".into(),
                json!({ "type": "string", "description": "Where backups go." }),
            );
            "Put one of the last updates back: stop, restore its backup, and start the version it was taken from."
        }
        _ => return None,
    };
    Some((description.to_string(), properties, required))
}

/// A string argument that must be there.
fn required(arguments: &Map<String, Value>, name: &str) -> Result<String, String> {
    text(arguments, name).ok_or_else(|| format!("{name} is needed"))
}

/// A string argument, when the call gave one.
/// `unsigned_manifest: true`, the MCP form of `--unsigned-manifest`.
fn unsigned_manifest(arguments: &Map<String, Value>) -> bool {
    arguments
        .get("unsigned_manifest")
        .and_then(Value::as_bool)
        .unwrap_or(false)
}

fn text(arguments: &Map<String, Value>, name: &str) -> Option<String> {
    arguments
        .get(name)
        .and_then(Value::as_str)
        .map(str::to_string)
}

/// A tool result, or the reason as `isError`. A protocol error is not this:
/// the tool was found.
fn tool_text(text: Result<String, String>) -> Result<Value, (i64, String)> {
    match text {
        Ok(text) => Ok(content(&text, false)),
        Err(message) => Ok(content(&message, true)),
    }
}

/// An argument that may be sent. ssh joins the remote command into a shell
/// string, so a semicolon, a space or `$(` is refused here and never sent.
fn safe(argument: &str) -> Result<(), String> {
    xlarge_harbor::transport::check_argument(argument)
        .map_err(|_| format!("the argument is not safe to send: {argument}"))
}

fn server_name(arguments: &Map<String, Value>) -> Result<String, String> {
    let name = required(arguments, "server")?;
    safe(&name)?;
    Ok(name)
}

fn group_arg(arguments: &Map<String, Value>) -> Result<Option<String>, String> {
    match text(arguments, "group") {
        None => Ok(None),
        Some(group) => {
            safe(&group)?;
            Ok(Some(group))
        }
    }
}

fn servers_arg(arguments: &Map<String, Value>) -> Result<Vec<String>, String> {
    match arguments.get("servers") {
        None | Some(Value::Null) => Ok(Vec::new()),
        Some(Value::Array(items)) => {
            let mut names = Vec::with_capacity(items.len());
            for item in items {
                let name = item
                    .as_str()
                    .ok_or_else(|| "servers must be names".to_string())?;
                safe(name)?;
                names.push(name.to_string());
            }
            Ok(names)
        }
        Some(_) => Err("servers must be a list of names".into()),
    }
}

fn one<'a>(
    opened: &'a OpenedFleet,
    name: &str,
) -> Result<&'a Arc<dyn Transport + Send + Sync>, String> {
    let index = opened
        .file
        .servers
        .iter()
        .position(|server| server.name == name)
        .ok_or_else(|| format!("there is no server named {name} in this selection"))?;
    opened
        .transports
        .get(index)
        .ok_or_else(|| "the fleet was given the wrong number of connections".to_string())
}

/// Logs and the backup list need the same Harbor year and month. A skewed
/// server is told to update Harbor there, and the action is not sent.
fn allow_remote(transport: &dyn Transport, action: &str) -> Result<(), String> {
    let status = transport
        .run("status", &[])
        .map_err(|error| error.to_string())?;
    let version = status.get("harbor").and_then(Value::as_str).unwrap_or("");
    if fleet::action_allowed(version, action) {
        Ok(())
    } else {
        Err(fleet::UPDATE_HARBOR.to_string())
    }
}

/// The remote action's JSON, already stamped with that Harbor's version.
fn pretty_remote(value: &Value) -> Result<String, String> {
    serde_json::to_string_pretty(value).map_err(|error| error.to_string())
}

/// A value as the text of a tool's answer, with the `harbor` calendar version.
fn pretty<T: serde::Serialize>(value: &T) -> Result<String, String> {
    xlarge_harbor::action_json_pretty(value).map_err(|error| error.to_string())
}

/// A successful `tools/call` answer.
fn content(text: &str, is_error: bool) -> Value {
    json!({
        "content": [{ "type": "text", "text": text }],
        "isError": is_error,
    })
}

fn success(id: Value, result: Value) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "result": result })
}

fn failure(id: Value, code: i64, message: &str) -> Value {
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "error": { "code": code, "message": message },
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use xlarge_harbor::backup;
    use xlarge_harbor::docker::ContainerHealth;
    use xlarge_harbor::fake::{FakeDocker, FakeSystem};
    use xlarge_harbor::status;

    fn server(allow_writes: bool, folder: &Path) -> Server {
        Server::new(
            Box::new(FakeSystem::default()),
            Box::new(FakeDocker::default()),
            folder.join("install"),
            allow_writes,
        )
    }

    /// A folder no other test uses, emptied first.
    fn temp_folder(name: &str) -> PathBuf {
        let folder = std::env::temp_dir().join(format!(
            "harbor-mcp-{name}-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).expect("temp folder");
        folder
    }

    fn call(name: &str, arguments: Value) -> Value {
        json!({
            "jsonrpc": "2.0",
            "id": 7,
            "method": "tools/call",
            "params": { "name": name, "arguments": arguments },
        })
    }

    fn ask(server: &mut Server, request: Value) -> Value {
        server.handle(&request).expect("a request is answered")
    }

    fn text_of(answer: &Value) -> &str {
        answer["result"]["content"][0]["text"]
            .as_str()
            .expect("a tool answers with text")
    }

    /// The test the spec asks for: an action in the core with no command, or
    /// with no MCP tool, is red here rather than a gap a reader of three files
    /// would find.
    /// The install tool reads its manifest as update does. A forged or
    /// missing signature, or a build without a key, is refused at the plan
    /// and again at `apply`; `unsigned_manifest` is the one way past it, and
    /// the plan's first step says what it skips.
    #[test]
    fn install_plans_only_a_manifest_whose_signature_is_accepted() {
        use xlarge_harbor::fake::{SIGNED_MANIFEST, release_keys, write_signed_manifest};
        let folder = temp_folder("install-signature");
        let path = folder.join("release.json");
        let signature = folder.join("release.json.sig");
        let mut server = server(true, &folder);
        server.set_release_keys(release_keys());

        write_signed_manifest(&path).expect("signed");
        let good = ask(&mut server, call("install", json!({ "manifest": path })));
        assert_eq!(good["result"]["isError"], false, "{}", text_of(&good));
        let plan: Value = serde_json::from_str(text_of(&good)).expect("a plan");
        assert_eq!(plan["action"], "install");
        let id = plan["id"].as_str().expect("an id").to_string();

        std::fs::write(&path, SIGNED_MANIFEST.replace("0.1.0", "0.1.1")).expect("forged");
        let forged = ask(&mut server, call("install", json!({ "manifest": path })));
        assert_eq!(forged["result"]["isError"], true, "{}", text_of(&forged));
        assert!(
            text_of(&forged).contains("signature"),
            "{}",
            text_of(&forged)
        );
        let applied = ask(
            &mut server,
            call("apply", json!({ "plan_id": id, "approval": "yes" })),
        );
        assert_eq!(applied["result"]["isError"], true, "{}", text_of(&applied));
        assert!(
            !folder.join("install").join("compose.yml").exists(),
            "a manifest forged after the plan is refused at apply"
        );

        std::fs::write(&path, SIGNED_MANIFEST).expect("manifest");
        std::fs::remove_file(&signature).expect("no signature");
        let missing = ask(&mut server, call("install", json!({ "manifest": path })));
        assert_eq!(missing["result"]["isError"], true, "{}", text_of(&missing));
        assert!(
            text_of(&missing).contains("signature"),
            "{}",
            text_of(&missing)
        );

        write_signed_manifest(&path).expect("signed");
        let mut built_in = self::server(true, &folder);
        if ReleaseKeys::built_in().is_empty() {
            let keyless = ask(&mut built_in, call("install", json!({ "manifest": path })));
            assert_eq!(keyless["result"]["isError"], true, "{}", text_of(&keyless));
            assert!(
                text_of(&keyless).contains("--unsigned-manifest"),
                "{}",
                text_of(&keyless)
            );
        }

        std::fs::remove_file(&signature).expect("no signature");
        let unsigned = ask(
            &mut built_in,
            call(
                "install",
                json!({ "manifest": path, "unsigned_manifest": true }),
            ),
        );
        assert_eq!(
            unsigned["result"]["isError"],
            false,
            "{}",
            text_of(&unsigned)
        );
        let plan: Value = serde_json::from_str(text_of(&unsigned)).expect("a plan");
        let first = plan["steps"][0].as_str().expect("a step");
        assert!(first.contains("was not checked"), "{first}");
        assert!(
            !folder.join("install").join("compose.yml").exists(),
            "a plan writes nothing"
        );
    }

    #[test]
    fn every_action_in_the_core_has_a_tool() {
        let tools = tools();
        assert_eq!(
            tools.len(),
            ACTIONS.len(),
            "a tool is missing for one of the core's actions"
        );
        for action in ACTIONS {
            let tool = tools
                .iter()
                .find(|tool| tool["name"] == action.name)
                .unwrap_or_else(|| panic!("{} has no MCP tool", action.name));
            assert!(
                tool["inputSchema"]["properties"].get("confirm").is_none(),
                "{}: a write returns a plan; apply is the approval",
                action.name
            );
            let has_token = tool["inputSchema"]["properties"].get("token").is_some();
            assert_eq!(
                has_token, action.writes,
                "{}: a token belongs on a write tool and nowhere else",
                action.name
            );
            assert_eq!(tool["annotations"]["readOnlyHint"], !action.writes);
        }
    }

    #[test]
    fn initialize_names_the_protocol_and_this_server() {
        let mut server = server(false, &temp_folder("init"));
        let answer = ask(
            &mut server,
            json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize" }),
        );
        assert_eq!(answer["result"]["protocolVersion"], PROTOCOL_VERSION);
        assert_eq!(answer["result"]["serverInfo"]["name"], "xlarge");
        assert_eq!(
            answer["result"]["capabilities"]["tools"]["listChanged"],
            false
        );
    }

    #[test]
    fn a_notification_gets_no_answer() {
        let mut server = server(false, &temp_folder("notification"));
        assert!(
            server
                .handle(&json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }))
                .is_none()
        );
        assert!(
            server
                .handle_line("not a request at all")
                .is_some_and(|answer| answer["error"]["code"] == -32700)
        );
    }

    #[test]
    fn a_method_nobody_has_is_an_error() {
        let mut server = server(false, &temp_folder("method"));
        let answer = ask(
            &mut server,
            json!({ "jsonrpc": "2.0", "id": 2, "method": "resources/list" }),
        );
        assert_eq!(answer["error"]["code"], -32601);
        assert_eq!(answer["id"], 2);
    }

    #[test]
    fn a_tool_nobody_has_is_a_protocol_error() {
        let mut server = server(false, &temp_folder("tool"));
        let answer = ask(&mut server, call("nonesuch", json!({})));
        assert_eq!(answer["error"]["code"], -32602);
    }

    /// Spec 147: `xlarge status --json` and the MCP `status` tool say the same.
    /// Both print [`crate::cli::status_json`] of the one report the core reads.
    #[test]
    fn status_json_and_the_mcp_tool_say_the_same() {
        let cases = [
            FakeDocker::default(),
            FakeDocker {
                containers: Ok(vec![ContainerHealth {
                    service: "server".into(),
                    state: "exited".into(),
                    health: None,
                    image: "server@sha256:bb".into(),
                }]),
                ..FakeDocker::default()
            },
            FakeDocker {
                containers: Err("no such file: compose.yml".into()),
                ..FakeDocker::default()
            },
        ];
        for (n, docker) in cases.into_iter().enumerate() {
            let install = PathBuf::from("/opt/yerly-xl");
            let system = FakeSystem::default();
            let cli = crate::cli::status_json(&status::run(&docker, &system, &install))
                .expect("status is JSON");
            let mut server = Server::new(Box::new(system), Box::new(docker), install, false);
            let answer = ask(&mut server, call("status", json!({})));
            assert_eq!(answer["result"]["isError"], false, "case {n}");
            assert_eq!(text_of(&answer), cli, "case {n}: the two faces diverged");
        }
    }

    #[test]
    fn a_reading_is_open_and_answers_with_the_report() {
        let mut server = server(false, &temp_folder("reading"));
        let answer = ask(&mut server, call("status", json!({})));
        assert_eq!(answer["result"]["isError"], false);
        let status: serde_json::Value =
            serde_json::from_str(text_of(&answer)).expect("status is JSON");
        assert_eq!(status["services"].as_array().expect("services").len(), 3);

        let answer = ask(&mut server, call("check", json!({})));
        let check: serde_json::Value =
            serde_json::from_str(text_of(&answer)).expect("check is JSON");
        assert_eq!(check["checks"].as_array().expect("checks").len(), 7);

        let answer = ask(&mut server, call("backup_list", json!({})));
        assert_eq!(answer["result"]["isError"], false);
    }

    #[test]
    fn a_write_returns_a_plan_and_changes_nothing() {
        for allow_writes in [false, true] {
            let folder = temp_folder(&format!("plan-{allow_writes}"));
            let mut server = server(allow_writes, &folder);
            let answer = ask(
                &mut server,
                call("backup", json!({ "backup_dir": folder.join("backups") })),
            );
            assert_eq!(answer["result"]["isError"], false, "{}", text_of(&answer));
            let plan: serde_json::Value =
                serde_json::from_str(text_of(&answer)).expect("a plan is JSON");
            for field in [
                "id",
                "steps",
                "changes",
                "undo",
                "risk",
                "fingerprint",
                "expires",
            ] {
                assert!(plan.get(field).is_some(), "{field}");
            }
            assert_eq!(plan["action"], "backup");
            assert!(!folder.join("backups").exists(), "a plan takes no backup");
        }
    }

    /// `import` counts and returns a plan. The receipt appears only when
    /// `apply` is approved. Without `--allow-writes`, even `yes` writes nothing.
    #[test]
    fn an_import_returns_a_plan_and_apply_is_the_commit() {
        let folder = temp_folder("import");
        let export = folder.join("export");
        std::fs::create_dir_all(&export).expect("export");
        std::fs::write(export.join("partners.csv"), b"a").expect("csv");
        std::fs::write(export.join("products.csv"), b"b").expect("csv");
        std::fs::write(export.join("invoices.csv"), b"c").expect("csv");

        let mut quiet = server(false, &folder);
        let answer = ask(&mut quiet, call("import", json!({ "folder": export })));
        assert_eq!(answer["result"]["isError"], false, "{}", text_of(&answer));
        let plan: serde_json::Value = serde_json::from_str(text_of(&answer)).expect("a plan");
        assert_eq!(plan["action"], "import");
        let id = plan["id"].as_str().expect("an id").to_string();
        let refused = ask(
            &mut quiet,
            call("apply", json!({ "plan_id": id, "approval": "yes" })),
        );
        assert_eq!(refused["result"]["isError"], true);
        assert!(
            !export.join(".harbor-import").exists(),
            "without the flag, apply writes nothing"
        );

        let mut server = server(true, &folder);
        let answer = ask(&mut server, call("import", json!({ "folder": export })));
        assert_eq!(answer["result"]["isError"], false, "{}", text_of(&answer));
        assert!(
            !export.join(".harbor-import").exists(),
            "a plan writes nothing"
        );
        let plan: serde_json::Value = serde_json::from_str(text_of(&answer)).expect("a plan");
        let id = plan["id"].as_str().expect("an id").to_string();
        let waiting = ask(&mut server, call("apply", json!({ "plan_id": id })));
        assert_eq!(waiting["result"]["isError"], true);
        assert!(
            !export.join(".harbor-import").exists(),
            "no approval writes nothing"
        );
        let applied = ask(
            &mut server,
            call("apply", json!({ "plan_id": id, "approval": "yes" })),
        );
        assert_eq!(applied["result"]["isError"], false, "{}", text_of(&applied));
        assert!(export.join(".harbor-import").is_file());
        assert_eq!(
            std::fs::read(export.join("partners.csv")).expect("csv"),
            b"a"
        );
        let names: Vec<String> = tools()
            .iter()
            .map(|tool| tool["name"].as_str().expect("a name").to_string())
            .collect();
        assert!(!names.iter().any(|name| name == "import"));
    }

    /// `apply` without an approval is refused. With `yes`, the same core
    /// function the command line calls runs, against the fake machine.
    #[test]
    fn apply_without_an_approval_is_refused_and_yes_runs() {
        let folder = temp_folder("apply");
        let backups = folder.join("backups");
        let mut server = server(true, &folder);
        let answer = ask(
            &mut server,
            call("backup", json!({ "backup_dir": backups })),
        );
        let plan: serde_json::Value =
            serde_json::from_str(text_of(&answer)).expect("a plan is JSON");
        let id = plan["id"].as_str().expect("an id").to_string();

        let refused = ask(&mut server, call("apply", json!({ "plan_id": id })));
        assert_eq!(refused["result"]["isError"], true);
        assert!(
            text_of(&refused).contains("approval"),
            "{}",
            text_of(&refused)
        );
        assert!(!backups.exists(), "no approval takes no backup");

        server.replace_docker(Box::new(FakeDocker {
            containers: Ok(vec![ContainerHealth {
                service: "server".into(),
                state: "exited".into(),
                health: None,
                image: "server@sha256:bb".into(),
            }]),
            ..FakeDocker::default()
        }));
        let stale = ask(
            &mut server,
            call("apply", json!({ "plan_id": id, "approval": "yes" })),
        );
        assert_eq!(stale["result"]["isError"], true, "{}", text_of(&stale));
        assert!(text_of(&stale).contains("Status"), "{}", text_of(&stale));
        assert!(!backups.exists(), "a stale plan takes no backup");

        let answer = ask(
            &mut server,
            call("backup", json!({ "backup_dir": backups })),
        );
        let plan: serde_json::Value = serde_json::from_str(text_of(&answer)).expect("a fresh plan");
        let id = plan["id"].as_str().expect("an id");
        let ran = ask(
            &mut server,
            call(
                "apply",
                json!({ "plan_id": id, "approval": "yes", "who": "ada" }),
            ),
        );
        assert_eq!(ran["result"]["isError"], false, "{}", text_of(&ran));
        let taken: serde_json::Value =
            serde_json::from_str(text_of(&ran)).expect("a backup is JSON");
        let backup_id = taken["id"].as_str().expect("an id");
        assert!(
            backups.join(backup_id).is_dir(),
            "the backup is in the folder"
        );
        let listed = backup::list(&backups).expect("list");
        assert_eq!(listed.entries.len(), 1);
        let history = approval::read_history(&approval::history_path(&folder.join("install")))
            .expect("history");
        assert_eq!(history.len(), 1);
        assert_eq!(history[0].who, "ada");
        assert_eq!(history[0].plan_id, id);
        assert_eq!(history[0].result, "ok");
    }

    #[test]
    fn apply_with_the_persons_token_runs_and_another_token_does_not() {
        let folder = temp_folder("token");
        let backups = folder.join("backups");
        let mut server = server(true, &folder);
        let answer = ask(
            &mut server,
            call(
                "backup",
                json!({ "backup_dir": backups, "token": "office-7" }),
            ),
        );
        let plan: serde_json::Value = serde_json::from_str(text_of(&answer)).expect("a plan");
        let id = plan["id"].as_str().expect("an id").to_string();
        let wrong = ask(
            &mut server,
            call("apply", json!({ "plan_id": id, "token": "nope" })),
        );
        assert_eq!(wrong["result"]["isError"], true);
        assert!(!backups.exists());
        let ran = ask(
            &mut server,
            call("apply", json!({ "plan_id": id, "token": "office-7" })),
        );
        assert_eq!(ran["result"]["isError"], false, "{}", text_of(&ran));
        assert!(backups.exists(), "the token applied the backup");
    }

    #[test]
    fn apply_without_the_flag_is_refused() {
        let folder = temp_folder("flag");
        let mut server = server(false, &folder);
        let answer = ask(
            &mut server,
            call("backup", json!({ "backup_dir": folder.join("backups") })),
        );
        let plan: serde_json::Value = serde_json::from_str(text_of(&answer)).expect("a plan");
        let id = plan["id"].as_str().expect("an id");
        let refused = ask(
            &mut server,
            call("apply", json!({ "plan_id": id, "approval": "yes" })),
        );
        assert_eq!(refused["result"]["isError"], true);
        assert!(
            text_of(&refused).contains("--allow-writes"),
            "{}",
            text_of(&refused)
        );
        assert!(!folder.join("backups").exists());
    }

    #[test]
    fn a_tool_that_fails_says_so_in_its_result() {
        let folder = temp_folder("failing");
        let mut server = server(true, &folder);
        let answer = ask(
            &mut server,
            call(
                "restore",
                json!({
                    "id": "20260601T120000Z",
                    "confirm": true,
                    "backup_dir": folder.join("backups"),
                }),
            ),
        );
        assert_eq!(answer["result"]["isError"], true);
        assert!(text_of(&answer).contains("20260601T120000Z"));
    }

    #[test]
    fn the_line_loop_answers_each_request_and_stays_quiet_for_a_notification() {
        let folder = temp_folder("loop");
        let mut server = server(false, &folder);
        let input = [
            json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize" }).to_string(),
            json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }).to_string(),
            json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/list" }).to_string(),
            String::new(),
        ]
        .join("\n");
        let mut output: Vec<u8> = Vec::new();
        server
            .run(std::io::Cursor::new(input), &mut output)
            .expect("the loop runs");
        let answers: Vec<Value> = String::from_utf8(output)
            .expect("utf-8")
            .lines()
            .map(|line| serde_json::from_str(line).expect("each line is JSON"))
            .collect();
        assert_eq!(answers.len(), 2, "the notification has no answer");
        assert_eq!(answers[0]["id"], 1);
        let listed = answers[1]["result"]["tools"].as_array().expect("tools");
        assert_eq!(listed.len(), ACTIONS.len() + FLEET_NAMES.len() + 2);
        let names: Vec<&str> = listed
            .iter()
            .map(|tool| tool["name"].as_str().expect("a name"))
            .collect();
        assert!(names.contains(&"apply"));
        assert!(names.contains(&"import"));
        for action in ACTIONS {
            assert!(names.contains(&action.name), "{}", action.name);
        }
        for name in FLEET_NAMES {
            assert!(names.contains(name), "{name}");
        }
    }

    /// The core's tools stay exactly the core's actions. Each write tool's
    /// `confirm` is a boolean. The fleet tools are listed beside them.
    #[test]
    fn the_tool_list_is_the_core_list() {
        let names: Vec<String> = tools()
            .iter()
            .map(|tool| tool["name"].as_str().expect("a name").to_string())
            .collect();
        let core: Vec<&str> = ACTIONS.iter().map(|action| action.name).collect();
        assert_eq!(names, core);
        for tool in tools() {
            let confirm = &tool["inputSchema"]["properties"]["confirm"];
            if confirm.is_null() {
                continue;
            }
            assert_eq!(confirm["type"], "boolean", "{}", tool["name"]);
        }
    }

    /// Two servers and the fakes that answer for them. `lab` is the canary.
    struct Pair {
        lab: Arc<xlarge_harbor::Fake>,
        live: Arc<xlarge_harbor::Fake>,
        desk: FleetDesk,
    }

    fn pair_with(live: Arc<xlarge_harbor::Fake>) -> Pair {
        let mut lab_server = fleet::Server::new("lab", "lab");
        lab_server.canary = true;
        lab_server.group = Some("test".into());
        let mut live_server = fleet::Server::new("live", "live");
        live_server.group = Some("live".into());
        let lab = Arc::new(xlarge_harbor::Fake::golden().expect("golden"));
        let transports: Vec<Arc<dyn Transport + Send + Sync>> = vec![
            Arc::clone(&lab) as Arc<dyn Transport + Send + Sync>,
            Arc::clone(&live) as Arc<dyn Transport + Send + Sync>,
        ];
        let desk = FleetDesk {
            file: FleetFile {
                thresholds: fleet::Thresholds::default(),
                servers: vec![lab_server, live_server],
            },
            transports,
            now: SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1_700_000_000),
        };
        Pair { lab, live, desk }
    }

    fn pair() -> Pair {
        let live = Arc::new(xlarge_harbor::Fake::golden().expect("golden"));
        pair_with(live)
    }

    fn overview_of(desk: &FleetDesk) -> fleet::Overview {
        fleet::read_fleet(
            &desk.file.servers,
            &desk.transports,
            desk.file.thresholds,
            desk.now,
            fleet::ReadBudget::default(),
        )
    }

    /// Spec 172: `fleet_status` and `xlarge fleet status --json` say the same.
    /// `fleet check --json` prints that same overview.
    #[test]
    fn fleet_status_and_fleet_status_json_say_the_same() {
        let cases = [
            pair(),
            pair_with(Arc::new(xlarge_harbor::Fake::replaying(
                std::collections::BTreeMap::new(),
            ))),
        ];
        for (n, case) in cases.into_iter().enumerate() {
            let cli = crate::cli::fleet_status_json(&overview_of(&case.desk))
                .expect("the overview is JSON");
            let mut server =
                server(false, &temp_folder(&format!("fleet-status-{n}"))).with_fleet(case.desk);
            let answer = ask(&mut server, call("fleet_status", json!({})));
            assert_eq!(answer["result"]["isError"], false, "case {n}");
            assert_eq!(text_of(&answer), cli, "case {n}: the two faces diverged");
            let check = ask(&mut server, call("fleet_check", json!({})));
            assert_eq!(text_of(&check), cli, "case {n}: fleet_check diverged");
            assert!(text_of(&answer).contains("\"lab\""), "case {n}");
            assert!(text_of(&answer).contains("\"live\""), "case {n}");
        }
    }

    #[test]
    fn the_fleet_tools_are_the_ones_the_spec_names() {
        let listed = fleet_tools();
        let names: Vec<&str> = listed
            .iter()
            .map(|tool| tool["name"].as_str().expect("a name"))
            .collect();
        assert_eq!(names, FLEET_NAMES);
        for tool in fleet_tools() {
            assert!(
                tool["inputSchema"]["properties"].get("confirm").is_none(),
                "{} has no confirm: the answer is the plan",
                tool["name"]
            );
            let writes = tool["annotations"]["destructiveHint"]
                .as_bool()
                .expect("a hint");
            assert_eq!(tool["annotations"]["readOnlyHint"], !writes);
        }
    }

    /// A write tool without the flag is a refusal, and nothing is asked of a
    /// server. `confirm` does not override the missing flag.
    #[test]
    fn a_fleet_write_without_the_flag_is_a_refusal() {
        let case = pair();
        let mut server = server(false, &temp_folder("fleet-refuse")).with_fleet(case.desk);
        let calls = [
            (
                "fleet_backup",
                json!({ "confirm": true, "servers": ["lab"] }),
            ),
            (
                "fleet_update",
                json!({ "confirm": true, "manifest": "release.json" }),
            ),
            (
                "server_restore",
                json!({ "confirm": true, "server": "lab", "id": "20260601T120000Z" }),
            ),
        ];
        for (name, arguments) in calls {
            let answer = ask(&mut server, call(name, arguments));
            assert_eq!(answer["result"]["isError"], true, "{name}");
            let text = text_of(&answer);
            assert!(text.contains("refused"), "{name}: {text}");
            assert!(text.contains("--allow-writes"), "{name}: {text}");
            assert!(!text.contains("\"order\""), "{name} must not be a plan");
        }
        assert!(case.lab.calls().is_empty(), "a refusal sends nothing");
        assert!(case.live.calls().is_empty(), "a refusal sends nothing");
    }

    /// With the flag the answer is the plan the command line prints, and the
    /// write is not run.
    #[test]
    fn a_fleet_write_with_the_flag_is_the_plan() {
        let case = pair();
        let backup = writes::backup_plan(
            &writes::choose(&case.desk.file.servers, &case.desk.transports, None, &[])
                .expect("both servers"),
        );
        let update = writes::update_plan(
            &writes::choose(&case.desk.file.servers, &case.desk.transports, None, &[])
                .expect("both servers"),
            "release.json",
            writes::parse_pause("5m").expect("5m"),
        )
        .expect("the update plan");
        let restore = writes::restore_plan(
            &writes::choose(
                &case.desk.file.servers,
                &case.desk.transports,
                None,
                &["lab".to_string()],
            )
            .expect("lab"),
            "20260601T120000Z",
        )
        .expect("the restore plan");
        let grouped = writes::update_plan(
            &writes::choose(
                &case.desk.file.servers,
                &case.desk.transports,
                Some("test"),
                &[],
            )
            .expect("the test group"),
            "release.json",
            writes::parse_pause("5m").expect("5m"),
        )
        .expect("the grouped plan");
        let mut server = server(true, &temp_folder("fleet-plan")).with_fleet(case.desk);

        let answer = ask(&mut server, call("fleet_backup", json!({})));
        assert_eq!(answer["result"]["isError"], false, "{}", text_of(&answer));
        assert_eq!(
            text_of(&answer),
            crate::cli::fleet_plan_json(&backup).expect("plan JSON")
        );

        let answer = ask(
            &mut server,
            call("fleet_update", json!({ "manifest": "release.json" })),
        );
        assert_eq!(
            text_of(&answer),
            crate::cli::fleet_plan_json(&update).expect("plan JSON")
        );
        assert!(text_of(&answer).contains("\"lab\""));
        assert!(text_of(&answer).contains("\"live\""));
        assert!(text_of(&answer).contains("5m"));

        let answer = ask(
            &mut server,
            call(
                "server_restore",
                json!({ "server": "lab", "id": "20260601T120000Z" }),
            ),
        );
        assert_eq!(
            text_of(&answer),
            crate::cli::fleet_plan_json(&restore).expect("plan JSON")
        );

        let answer = ask(
            &mut server,
            call(
                "fleet_update",
                json!({ "manifest": "release.json", "group": "test" }),
            ),
        );
        assert_eq!(
            text_of(&answer),
            crate::cli::fleet_plan_json(&grouped).expect("plan JSON")
        );

        assert!(case.lab.calls().is_empty(), "a plan sends nothing");
        assert!(case.live.calls().is_empty(), "a plan sends nothing");
    }

    /// `;`, a space or `$(` never reaches a transport.
    #[test]
    fn an_unsafe_fleet_argument_never_reaches_the_transport() {
        let case = pair();
        let mut server = server(true, &temp_folder("fleet-unsafe")).with_fleet(case.desk);
        let calls = [
            ("server_logs", json!({ "server": "lab", "service": ";" })),
            ("server_logs", json!({ "server": "lab", "service": "a b" })),
            ("fleet_backup", json!({ "servers": ["a$(b)"] })),
            ("fleet_update", json!({ "manifest": "$(" })),
            ("server_restore", json!({ "server": "lab", "id": "a;b" })),
            (
                "server_logs",
                json!({ "server": "a b", "service": "server" }),
            ),
        ];
        for (name, arguments) in calls {
            let answer = ask(&mut server, call(name, arguments));
            assert_eq!(answer["result"]["isError"], true, "{name}");
            assert!(
                text_of(&answer).contains("not safe"),
                "{name}: {}",
                text_of(&answer)
            );
        }
        assert!(case.lab.calls().is_empty(), "{:?}", case.lab.calls());
        assert!(case.live.calls().is_empty(), "{:?}", case.live.calls());
    }

    #[test]
    fn server_logs_and_backup_list_read_that_server() {
        let case = pair();
        let mut server = server(false, &temp_folder("fleet-read")).with_fleet(case.desk);
        let answer = ask(
            &mut server,
            call(
                "server_logs",
                json!({ "server": "lab", "service": "server", "lines": 40 }),
            ),
        );
        assert_eq!(answer["result"]["isError"], false, "{}", text_of(&answer));
        let logs: Value = serde_json::from_str(text_of(&answer)).expect("logs are JSON");
        assert_eq!(logs["service"], "server");
        assert!(
            logs["logs"]
                .as_str()
                .expect("text")
                .contains("the server is ready")
        );
        assert_eq!(
            case.lab.calls(),
            vec![
                ("status".to_string(), vec![]),
                (
                    "logs".to_string(),
                    vec![
                        "server".to_string(),
                        "--lines".to_string(),
                        "40".to_string()
                    ]
                ),
            ]
        );
        assert!(
            case.live.calls().is_empty(),
            "the other server is not asked"
        );

        let answer = ask(
            &mut server,
            call("server_backup_list", json!({ "server": "live" })),
        );
        assert_eq!(answer["result"]["isError"], false, "{}", text_of(&answer));
        let backups: Value = serde_json::from_str(text_of(&answer)).expect("a list is JSON");
        assert!(backups["entries"].is_array());
        assert_eq!(case.live.calls()[0].0, "status");
        assert_eq!(case.live.calls()[1].0, "backup_list");
    }

    /// A server whose Harbor is another month is not asked for logs or a
    /// backup list. Only status (and update) may run there.
    #[test]
    fn a_skewed_server_is_not_asked_for_logs_or_backups() {
        let mut answers = std::collections::BTreeMap::new();
        answers.insert(
            "status".to_string(),
            json!({ "harbor": "2026.10.0", "services": [] }),
        );
        answers.insert(
            "logs".to_string(),
            json!({ "service": "server", "logs": "no", "harbor": "2026.10.0" }),
        );
        answers.insert(
            "backup_list".to_string(),
            json!({ "entries": [], "harbor": "2026.10.0" }),
        );
        let skewed = Arc::new(xlarge_harbor::Fake::replaying(answers));
        let mut only = fleet::Server::new("old", "old");
        only.canary = false;
        let transport = Arc::clone(&skewed) as Arc<dyn Transport + Send + Sync>;
        let desk = FleetDesk {
            file: FleetFile {
                thresholds: fleet::Thresholds::default(),
                servers: vec![only],
            },
            transports: vec![transport],
            now: SystemTime::UNIX_EPOCH,
        };
        let mut server = server(false, &temp_folder("fleet-skew")).with_fleet(desk);
        for (name, arguments) in [
            (
                "server_logs",
                json!({ "server": "old", "service": "server" }),
            ),
            ("server_backup_list", json!({ "server": "old" })),
        ] {
            let answer = ask(&mut server, call(name, arguments));
            assert_eq!(answer["result"]["isError"], true, "{name}");
            assert_eq!(text_of(&answer), fleet::UPDATE_HARBOR);
        }
        let actions: Vec<String> = skewed
            .calls()
            .into_iter()
            .map(|(action, _)| action)
            .collect();
        assert_eq!(actions, vec!["status".to_string(), "status".to_string()]);
    }
}
