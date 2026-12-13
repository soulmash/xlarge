//! The fleet overview: every server on one screen, a drill-in to the status,
//! logs and backups that server already has, and writes on the selection
//! (spec 172, tasks 3 and 4).
//!
//! The readings and the writes come through a [`Transport`]. The command line
//! passes [`Ssh`]; a test passes [`Fake`]. A backup, an update or a restore
//! is a plan first, and it runs when enter is pressed. A restore asks a
//! second time. Only [`KeyEventKind::Press`] is acted on.

use std::collections::BTreeSet;
use std::io;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};

use crossterm::event::{self, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Paragraph, Wrap};
use xlarge_harbor::fleet::{self, Row, Server, Thresholds};
use xlarge_harbor::strings::say;
use xlarge_harbor::transport::{self, LogFollow, Transport};
use xlarge_harbor::writes::{self, UpdateRun};
use xlarge_harbor::{Backups, Language, StatusReport, human_bytes};

/// A write that is waiting for a yes, or for the pause after the canary.
enum Pending {
    /// The plan is on screen. Enter runs it. A restore asks twice.
    Confirm { names: Vec<String>, kind: Kind },
    /// The canary has finished. The rest wait until `until`.
    Pause { run: UpdateRun, until: Instant },
}

/// Which write the plan is for.
enum Kind {
    Backup,
    Update { manifest: String, pause: Duration },
    Restore { id: String, asked: bool },
}

const NAME: usize = 14;
const VERSION: usize = 11;
const HEALTH: usize = 8;
const DISK: usize = 5;
const BACKUP: usize = 6;
const CERTIFICATE: usize = 6;
const UPDATE: usize = 6;

/// Where the person is, and what they are typing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Input {
    Keys,
    Filter,
    Command,
    Help,
}

/// Which screen of one server is in front.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Drill {
    Status,
    Logs { service: String },
    Backups,
}

/// The overview, or one server's screens.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Place {
    Overview,
    Server { name: String, screen: Drill },
}

/// Whether the log on screen follows the stream.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tail {
    Live,
    Paused,
}

/// The fleet terminal. The servers and their transports stay in the file's
/// order: `transports[i]` is how `servers[i]` is asked.
pub struct FleetUi {
    language: Language,
    servers: Vec<Server>,
    transports: Vec<Arc<dyn Transport + Send + Sync>>,
    thresholds: Thresholds,
    rows: Vec<Row>,
    /// Index into the filtered list, not into `rows`.
    cursor: usize,
    /// Names marked with space. A write uses these, or the cursor when none
    /// are marked.
    selected: BTreeSet<String>,
    filter: String,
    command: String,
    input: Input,
    place: Place,
    /// The status of the server that is open, when it could be read.
    status: Option<StatusReport>,
    backups: Backups,
    backup_cursor: usize,
    /// The log text the screen shows. While the tail is paused this stays
    /// put, even though the stream behind it keeps reading.
    logs: String,
    tail: Tail,
    stream: Option<LogFollow>,
    notice: Option<String>,
    quit: bool,
    /// A plan or a pause. Enter runs the plan; escape drops it.
    pending: Option<Pending>,
    /// The laptop's fleet log. Unset uses [`writes::log_path`].
    log_path: Option<PathBuf>,
    /// The operator's local user, recorded on each write.
    operator: String,
}

impl FleetUi {
    /// Read every server once, so the first frame already has rows.
    pub fn new(
        language: Language,
        servers: Vec<Server>,
        transports: Vec<Arc<dyn Transport + Send + Sync>>,
        thresholds: Thresholds,
    ) -> Self {
        let mut ui = Self {
            language,
            servers,
            transports,
            thresholds,
            rows: Vec::new(),
            cursor: 0,
            selected: BTreeSet::new(),
            filter: String::new(),
            command: String::new(),
            input: Input::Keys,
            place: Place::Overview,
            status: None,
            backups: Backups::default(),
            backup_cursor: 0,
            logs: String::new(),
            tail: Tail::Live,
            stream: None,
            notice: None,
            quit: false,
            pending: None,
            log_path: None,
            operator: writes::operator_name(),
        };
        ui.refresh(SystemTime::now());
        ui
    }

    /// Ask every server again. The clock is the caller's: the red rules live
    /// in [`fleet::read_fleet`], which takes the time as a value.
    pub fn refresh(&mut self, now: SystemTime) {
        let keep = self.target_name();
        self.rows = fleet::read_fleet(
            &self.servers,
            &self.transports,
            self.thresholds,
            now,
            fleet::ReadBudget::default(),
        )
        .servers;
        if let Some(name) = keep
            && let Some(index) = self
                .visible()
                .iter()
                .position(|row| self.rows[*row].name == name)
        {
            self.cursor = index;
        }
        self.clamp();
    }

    /// Copy new log lines onto the screen, unless the tail is paused, and
    /// continue a rolling update whose pause has elapsed.
    pub fn tick(&mut self) {
        let due = matches!(
            &self.pending,
            Some(Pending::Pause { until, .. }) if *until <= Instant::now()
        );
        if due && let Some(Pending::Pause { run, .. }) = self.pending.take() {
            self.advance(run);
        }
        if self.tail != Tail::Live {
            return;
        }
        if let Some(stream) = &self.stream {
            self.logs = stream.snapshot();
        }
    }

    /// One key. Returns whether the loop should end.
    pub fn handle_key(&mut self, key: KeyEvent) -> bool {
        if key.kind != KeyEventKind::Press {
            return self.quit;
        }
        if key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('c') {
            self.quit = true;
            return true;
        }
        match self.input {
            Input::Help => self.help_key(key),
            Input::Filter => self.filter_key(key),
            Input::Command => self.command_key(key),
            Input::Keys => self.screen_key(key),
        }
        self.quit
    }

    fn help_key(&mut self, key: KeyEvent) {
        match key.code {
            KeyCode::Esc | KeyCode::Char('?') => self.input = Input::Keys,
            KeyCode::Char('q') => self.quit = true,
            _ => {}
        }
    }

    fn filter_key(&mut self, key: KeyEvent) {
        match key.code {
            KeyCode::Esc => {
                self.filter.clear();
                self.input = Input::Keys;
                self.cursor = 0;
            }
            KeyCode::Enter => {
                self.input = Input::Keys;
                self.cursor = 0;
            }
            KeyCode::Backspace => {
                self.filter.pop();
                self.cursor = 0;
            }
            KeyCode::Char(character) if self.filter.chars().count() < 128 && character != ' ' => {
                self.filter.push(character);
                self.cursor = 0;
            }
            _ => {}
        }
        self.clamp();
    }

    fn command_key(&mut self, key: KeyEvent) {
        match key.code {
            KeyCode::Esc => {
                self.command.clear();
                self.input = Input::Keys;
            }
            KeyCode::Enter => self.run_command(),
            KeyCode::Backspace => {
                self.command.pop();
            }
            KeyCode::Char(character) if self.command.chars().count() < 128 => {
                self.command.push(character);
            }
            _ => {}
        }
    }

    fn screen_key(&mut self, key: KeyEvent) {
        match key.code {
            KeyCode::Char('q') => self.quit = true,
            KeyCode::Char('?') => self.input = Input::Help,
            KeyCode::Char(':') => {
                self.command.clear();
                self.input = Input::Command;
            }
            KeyCode::Esc => {
                if self.pending.is_some() {
                    self.cancel_pending();
                } else {
                    self.escape();
                }
            }
            KeyCode::Char('/') if self.on_overview() => {
                self.filter.clear();
                self.input = Input::Filter;
                self.cursor = 0;
            }
            KeyCode::Char(' ') if self.on_overview() => self.toggle_select(),
            KeyCode::Char('r') => self.refresh_here(),
            KeyCode::Char('j') | KeyCode::Down => self.move_cursor(true),
            KeyCode::Char('k') | KeyCode::Up => self.move_cursor(false),
            KeyCode::Enter if self.on_overview() => {
                if self.pending.is_some() {
                    self.confirm_pending();
                } else {
                    self.open(Drill::Status);
                }
            }
            KeyCode::Char('s') => self.open(Drill::Status),
            KeyCode::Char('l') => self.open(Drill::Logs {
                service: "server".to_string(),
            }),
            KeyCode::Char('b') => self.open(Drill::Backups),
            KeyCode::Char('f') => self.toggle_pause(),
            _ => {}
        }
    }

    fn escape(&mut self) {
        if !self.on_overview() {
            self.back();
            return;
        }
        if !self.filter.is_empty() {
            self.filter.clear();
            self.cursor = 0;
            self.clamp();
        }
    }

    fn back(&mut self) {
        self.stream = None;
        self.place = Place::Overview;
        self.notice = None;
        self.clamp();
    }

    fn on_overview(&self) -> bool {
        matches!(self.place, Place::Overview)
    }

    fn refresh_here(&mut self) {
        match &self.place {
            Place::Overview => self.refresh(SystemTime::now()),
            Place::Server { screen, .. } => {
                let screen = screen.clone();
                self.open(screen);
            }
        }
    }

    fn toggle_pause(&mut self) {
        if !matches!(
            self.place,
            Place::Server {
                screen: Drill::Logs { .. },
                ..
            }
        ) {
            return;
        }
        self.tail = match self.tail {
            Tail::Live => Tail::Paused,
            Tail::Paused => Tail::Live,
        };
        if self.tail == Tail::Live {
            self.tick();
        }
    }

    fn toggle_select(&mut self) {
        let Some(name) = self.target_name() else {
            return;
        };
        if !self.selected.remove(&name) {
            self.selected.insert(name);
        }
    }

    fn move_cursor(&mut self, down: bool) {
        match &self.place {
            Place::Overview => {
                let len = self.visible().len();
                if len == 0 {
                    return;
                }
                if down && self.cursor + 1 < len {
                    self.cursor += 1;
                } else if !down && self.cursor > 0 {
                    self.cursor -= 1;
                }
            }
            Place::Server {
                screen: Drill::Backups,
                ..
            } => {
                let len = self.backups.entries.len();
                if down && self.backup_cursor + 1 < len {
                    self.backup_cursor += 1;
                } else if !down && self.backup_cursor > 0 {
                    self.backup_cursor -= 1;
                }
            }
            _ => {}
        }
    }

    fn run_command(&mut self) {
        let text = std::mem::take(&mut self.command);
        self.input = Input::Keys;
        let mut parts = text.split_whitespace();
        let Some(name) = parts.next() else {
            return;
        };
        let arg = parts.next();
        match name {
            "q" | "quit" => self.quit = true,
            "status" => self.open(Drill::Status),
            "logs" => self.open(Drill::Logs {
                service: arg.unwrap_or("server").to_string(),
            }),
            "backups" => self.open(Drill::Backups),
            "backup" => self.stage(Kind::Backup),
            "update" => {
                let Some(manifest) = arg else {
                    self.notice = Some(say(self.language, "harbor.fleet.need_manifest", &[]));
                    return;
                };
                if transport::check_argument(manifest).is_err() {
                    self.notice = Some(say(self.language, "harbor.fleet.unsafe", &[]));
                    return;
                }
                let pause = match parts.next() {
                    Some(text) => match writes::parse_pause(text) {
                        Ok(pause) => pause,
                        Err(error) => {
                            self.fail(&error.to_string());
                            return;
                        }
                    },
                    None => writes::DEFAULT_PAUSE,
                };
                self.stage(Kind::Update {
                    manifest: manifest.to_string(),
                    pause,
                });
            }
            "restore" => {
                let Some(id) = arg else {
                    self.notice = Some(say(self.language, "harbor.fleet.need_backup", &[]));
                    return;
                };
                if transport::check_argument(id).is_err() {
                    self.notice = Some(say(self.language, "harbor.fleet.unsafe", &[]));
                    return;
                }
                self.stage(Kind::Restore {
                    id: id.to_string(),
                    asked: false,
                });
            }
            other => {
                self.notice = Some(say(
                    self.language,
                    "harbor.fleet.unknown",
                    &[("command", other)],
                ));
            }
        }
    }

    /// The marked servers, in fleet-file order. The cursor's server when
    /// nothing is marked.
    fn selection_names(&self) -> Vec<String> {
        if self.selected.is_empty() {
            return self.target_name().into_iter().collect();
        }
        self.servers
            .iter()
            .filter(|server| self.selected.contains(&server.name))
            .map(|server| server.name.clone())
            .collect()
    }

    fn targets_for(&self, names: &[String]) -> Result<Vec<writes::Target>, xlarge_harbor::Error> {
        writes::choose(&self.servers, &self.transports, None, names)
    }

    fn audit_path(&self) -> Result<PathBuf, xlarge_harbor::Error> {
        match &self.log_path {
            Some(path) => Ok(path.clone()),
            None => writes::log_path(),
        }
    }

    fn stage(&mut self, kind: Kind) {
        let names = self.selection_names();
        if names.is_empty() {
            self.notice = Some(say(self.language, "harbor.fleet.no_match", &[]));
            return;
        }
        if matches!(kind, Kind::Restore { .. }) && names.len() != 1 {
            self.notice = Some(say(self.language, "harbor.fleet.one_server", &[]));
            return;
        }
        let targets = match self.targets_for(&names) {
            Ok(targets) => targets,
            Err(error) => {
                self.fail(&error.to_string());
                return;
            }
        };
        let plan = match &kind {
            Kind::Backup => writes::backup_plan(&targets),
            Kind::Update { manifest, pause } => {
                match writes::update_plan(&targets, manifest, *pause) {
                    Ok(plan) => plan,
                    Err(error) => {
                        self.fail(&error.to_string());
                        return;
                    }
                }
            }
            Kind::Restore { id, .. } => match writes::restore_plan(&targets, id) {
                Ok(plan) => plan,
                Err(error) => {
                    self.fail(&error.to_string());
                    return;
                }
            },
        };
        self.present(plan, kind);
    }

    fn present(&mut self, plan: writes::WritePlan, kind: Kind) {
        let order = plan.order.join(", ");
        let what = match &kind {
            Kind::Backup => say(self.language, "harbor.fleet.what.backup", &[]),
            Kind::Update { .. } => match &plan.pause {
                Some(pause) => say(
                    self.language,
                    "harbor.fleet.what.update",
                    &[("pause", pause)],
                ),
                None => say(self.language, "harbor.fleet.what.update_straight", &[]),
            },
            Kind::Restore { .. } => say(self.language, "harbor.fleet.what.restore", &[]),
        };
        self.notice = Some(say(
            self.language,
            "harbor.fleet.plan",
            &[("action", &plan.action), ("order", &order), ("what", &what)],
        ));
        self.pending = Some(Pending::Confirm {
            names: plan.order,
            kind,
        });
        self.stream = None;
        self.place = Place::Overview;
    }

    /// Enter on a plan. A pause is not skipped. A restore's first enter only
    /// asks again.
    fn confirm_pending(&mut self) {
        let Some(pending) = self.pending.take() else {
            return;
        };
        match pending {
            Pending::Pause { run, until } => {
                self.pending = Some(Pending::Pause { run, until });
            }
            Pending::Confirm {
                names,
                kind: Kind::Restore { id, asked: false },
            } => {
                let server = names.first().map(String::as_str).unwrap_or("");
                self.notice = Some(say(
                    self.language,
                    "harbor.fleet.restore_again",
                    &[("id", &id), ("server", server)],
                ));
                self.pending = Some(Pending::Confirm {
                    names,
                    kind: Kind::Restore { id, asked: true },
                });
            }
            Pending::Confirm {
                names,
                kind: Kind::Restore { id, asked: true },
            } => self.run_restore(&names, &id),
            Pending::Confirm {
                names,
                kind: Kind::Backup,
            } => self.run_backup(&names),
            Pending::Confirm {
                names,
                kind: Kind::Update { manifest, pause },
            } => self.start_update(&names, &manifest, pause),
        }
    }

    fn cancel_pending(&mut self) {
        match self.pending.take() {
            Some(Pending::Pause { mut run, .. }) => {
                run.cancel();
                let report = run.report();
                self.show_report(&report);
            }
            Some(Pending::Confirm { .. }) => self.notice = None,
            None => {}
        }
    }

    fn run_backup(&mut self, names: &[String]) {
        let targets = match self.targets_for(names) {
            Ok(targets) => targets,
            Err(error) => {
                self.fail(&error.to_string());
                return;
            }
        };
        let Some((operator, log)) = self.audit() else {
            return;
        };
        let ctx = writes::Writer {
            operator: &operator,
            log: &log,
            now: SystemTime::now(),
            at_once: fleet::AT_ONCE,
        };
        let report = writes::run_backup(&targets, &ctx);
        self.show_report(&report);
    }

    fn run_restore(&mut self, names: &[String], id: &str) {
        let targets = match self.targets_for(names) {
            Ok(targets) => targets,
            Err(error) => {
                self.fail(&error.to_string());
                return;
            }
        };
        let Some((operator, log)) = self.audit() else {
            return;
        };
        let ctx = writes::Writer {
            operator: &operator,
            log: &log,
            now: SystemTime::now(),
            at_once: fleet::AT_ONCE,
        };
        match writes::run_restore(&targets, id, &ctx) {
            Ok(report) => self.show_report(&report),
            Err(error) => self.fail(&error.to_string()),
        }
    }

    fn start_update(&mut self, names: &[String], manifest: &str, pause: Duration) {
        let targets = match self.targets_for(names) {
            Ok(targets) => targets,
            Err(error) => {
                self.fail(&error.to_string());
                return;
            }
        };
        self.advance(UpdateRun::start(targets, manifest.to_string(), pause));
    }

    /// Run servers until the pause or the end. The pause is drawn; this does
    /// not sleep.
    fn advance(&mut self, mut run: UpdateRun) {
        let Some((operator, log)) = self.audit() else {
            return;
        };
        let ctx = writes::Writer {
            operator: &operator,
            log: &log,
            now: SystemTime::now(),
            at_once: fleet::AT_ONCE,
        };
        loop {
            match run.step(&ctx) {
                writes::Step::Wait(pause) => {
                    let server = run.paused_after();
                    let pause_text = writes::format_pause(pause);
                    self.notice = Some(say(
                        self.language,
                        "harbor.fleet.pause",
                        &[("pause", &pause_text), ("server", &server)],
                    ));
                    self.pending = Some(Pending::Pause {
                        run,
                        until: Instant::now() + pause,
                    });
                    return;
                }
                writes::Step::Ran => {}
                writes::Step::Done => {
                    let report = run.report();
                    self.show_report(&report);
                    return;
                }
            }
        }
    }

    /// The operator and the laptop log. `None` means the path could not be
    /// chosen, and the screen already says so.
    fn audit(&mut self) -> Option<(String, PathBuf)> {
        let log = match self.audit_path() {
            Ok(path) => path,
            Err(error) => {
                self.fail(&error.to_string());
                return None;
            }
        };
        Some((self.operator.clone(), log))
    }

    fn show_report(&mut self, report: &writes::WriteReport) {
        let mut lines = Vec::new();
        for result in &report.results {
            if result.ok {
                lines.push(say(
                    self.language,
                    "harbor.fleet.result_ok",
                    &[("server", &result.server)],
                ));
            } else {
                lines.push(say(
                    self.language,
                    "harbor.fleet.result_bad",
                    &[("server", &result.server), ("detail", &result.detail)],
                ));
            }
        }
        for name in &report.skipped {
            lines.push(say(
                self.language,
                "harbor.fleet.result_skipped",
                &[("server", name)],
            ));
        }
        if report.stopped {
            lines.push(say(self.language, "harbor.fleet.stopped", &[]));
        }
        self.notice = Some(lines.join("\n"));
        self.pending = None;
        self.place = Place::Overview;
    }

    fn open(&mut self, screen: Drill) {
        let Some(name) = self.target_name() else {
            self.notice = Some(say(self.language, "harbor.fleet.no_match", &[]));
            return;
        };
        let reachable = self.row(&name).is_some_and(|row| row.reachable);
        if !reachable {
            let error = self
                .row(&name)
                .and_then(|row| row.error.clone())
                .unwrap_or_default();
            self.notice = Some(say(
                self.language,
                "harbor.fleet.unreachable",
                &[("error", &error)],
            ));
            return;
        }
        let skew = self.row(&name).is_some_and(|row| row.skew);
        if skew && !matches!(screen, Drill::Status) {
            let note = self
                .row(&name)
                .and_then(|row| row.note.clone())
                .unwrap_or_default();
            self.notice = Some(say(self.language, "harbor.fleet.skew", &[("note", &note)]));
            self.show(name, Drill::Status);
            return;
        }
        self.notice = None;
        self.show(name, screen);
    }

    fn show(&mut self, name: String, screen: Drill) {
        self.stream = None;
        match &screen {
            Drill::Status => self.load_status(&name),
            Drill::Logs { service } => {
                let service = service.clone();
                self.tail = Tail::Live;
                self.open_follow(&name, &service);
            }
            Drill::Backups => self.load_backups(&name),
        }
        self.place = Place::Server { name, screen };
    }

    fn load_status(&mut self, name: &str) {
        let Some(transport) = self.transport(name) else {
            return;
        };
        match transport.run("status", &[]) {
            Ok(value) => match serde_json::from_value::<StatusReport>(value) {
                Ok(report) => self.status = Some(report),
                Err(error) => self.fail(&error.to_string()),
            },
            Err(error) => self.fail(&error.to_string()),
        }
    }

    fn load_backups(&mut self, name: &str) {
        let Some(transport) = self.transport(name) else {
            return;
        };
        self.backup_cursor = 0;
        match transport.run("backup_list", &[]) {
            Ok(value) => match serde_json::from_value::<Backups>(value) {
                Ok(backups) => self.backups = backups,
                Err(error) => self.fail(&error.to_string()),
            },
            Err(error) => self.fail(&error.to_string()),
        }
    }

    fn open_follow(&mut self, name: &str, service: &str) {
        self.logs.clear();
        if transport::check_argument(service).is_err() {
            self.notice = Some(say(self.language, "harbor.fleet.unsafe", &[]));
            return;
        }
        let Some(transport) = self.transport(name) else {
            return;
        };
        match transport.open_logs(service) {
            Ok(stream) => {
                self.logs = stream.snapshot();
                self.stream = Some(stream);
            }
            Err(error) => self.fail(&error.to_string()),
        }
    }

    fn fail(&mut self, error: &str) {
        self.status = None;
        self.notice = Some(say(
            self.language,
            "harbor.fleet.error",
            &[("error", error)],
        ));
    }

    fn target_name(&self) -> Option<String> {
        match &self.place {
            Place::Server { name, .. } => Some(name.clone()),
            Place::Overview => self
                .visible()
                .get(self.cursor)
                .map(|index| self.rows[*index].name.clone()),
        }
    }

    fn row(&self, name: &str) -> Option<&Row> {
        self.rows.iter().find(|row| row.name == name)
    }

    fn transport(&self, name: &str) -> Option<Arc<dyn Transport + Send + Sync>> {
        let index = self.servers.iter().position(|server| server.name == name)?;
        self.transports.get(index).cloned()
    }

    fn visible(&self) -> Vec<usize> {
        self.rows
            .iter()
            .enumerate()
            .filter(|(_, row)| self.matches(row))
            .map(|(index, _)| index)
            .collect()
    }

    fn matches(&self, row: &Row) -> bool {
        let filter = self.filter.trim();
        if filter.is_empty() {
            return true;
        }
        let filter = filter.to_ascii_lowercase();
        row.name.to_ascii_lowercase().contains(&filter)
            || row.host.to_ascii_lowercase().contains(&filter)
            || row
                .group
                .as_deref()
                .unwrap_or("")
                .to_ascii_lowercase()
                .contains(&filter)
    }

    fn clamp(&mut self) {
        let len = self.visible().len();
        if len == 0 {
            self.cursor = 0;
        } else if self.cursor >= len {
            self.cursor = len - 1;
        }
    }
}

/// Run until the person quits. The terminal is restored either way.
pub fn run(ui: &mut FleetUi) -> io::Result<()> {
    let mut terminal = ratatui::init();
    let result = event_loop(&mut terminal, ui);
    ratatui::restore();
    // Leaving the screen drops the log stream, which closes ssh.
    ui.stream = None;
    result
}

fn event_loop(terminal: &mut ratatui::DefaultTerminal, ui: &mut FleetUi) -> io::Result<()> {
    loop {
        terminal.draw(|frame| draw(frame, ui))?;
        if event::poll(Duration::from_millis(200))? {
            match event::read()? {
                Event::Key(key) => {
                    if ui.handle_key(key) {
                        return Ok(());
                    }
                }
                Event::Resize(_, _) => {}
                _ => {}
            }
        } else {
            ui.tick();
        }
    }
}

fn draw(frame: &mut Frame, ui: &FleetUi) {
    let area = frame.area();
    let chunks = Layout::vertical([
        Constraint::Length(3),
        Constraint::Min(1),
        Constraint::Length(2),
    ])
    .split(area);
    draw_header(frame, ui, chunks[0]);
    if ui.input == Input::Help {
        draw_help(frame, ui, chunks[1]);
    } else {
        match &ui.place {
            Place::Overview => draw_overview(frame, ui, chunks[1]),
            Place::Server {
                screen: Drill::Status,
                ..
            } => draw_status(frame, ui, chunks[1]),
            Place::Server {
                screen: Drill::Logs { service },
                ..
            } => draw_logs(frame, ui, chunks[1], service),
            Place::Server {
                screen: Drill::Backups,
                ..
            } => draw_backups(frame, ui, chunks[1]),
        }
    }
    draw_footer(frame, ui, chunks[2]);
}

fn draw_header(frame: &mut Frame, ui: &FleetUi, area: Rect) {
    let language = ui.language;
    let mut spans = vec![Span::styled(
        format!(" {} ", say(language, "harbor.fleet.title", &[])),
        Style::new().add_modifier(Modifier::BOLD),
    )];
    if let Place::Server { name, screen } = &ui.place {
        spans.push(Span::raw(name.clone()));
        spans.push(Span::raw("  "));
        spans.push(tab(
            language,
            "harbor.status",
            matches!(screen, Drill::Status),
        ));
        spans.push(tab(
            language,
            "harbor.logs",
            matches!(screen, Drill::Logs { .. }),
        ));
        spans.push(tab(
            language,
            "harbor.backups",
            matches!(screen, Drill::Backups),
        ));
    } else if !ui.selected.is_empty() {
        spans.push(Span::raw(say(
            language,
            "harbor.fleet.selected",
            &[("count", &ui.selected.len().to_string())],
        )));
    }
    frame.render_widget(
        Paragraph::new(Line::from(spans)).block(Block::default().borders(Borders::ALL)),
        area,
    );
}

fn tab(language: Language, code: &str, on: bool) -> Span<'static> {
    let text = format!(" {} ", say(language, code, &[]));
    if on {
        Span::styled(
            text,
            Style::new()
                .fg(Color::Cyan)
                .add_modifier(Modifier::BOLD | Modifier::UNDERLINED),
        )
    } else {
        Span::styled(text, Style::new().fg(Color::DarkGray))
    }
}

fn draw_overview(frame: &mut Frame, ui: &FleetUi, area: Rect) {
    let block = Block::default().borders(Borders::ALL);
    let inner = block.inner(area);
    frame.render_widget(block, area);
    let mut lines = vec![Line::from(Span::styled(
        clip(&overview_header(ui.language), inner.width),
        Style::new().add_modifier(Modifier::BOLD),
    ))];
    let visible = ui.visible();
    if ui.rows.is_empty() {
        lines.push(Line::from(say(ui.language, "harbor.fleet.empty", &[])));
    } else if visible.is_empty() {
        lines.push(Line::from(say(ui.language, "harbor.fleet.no_match", &[])));
    }
    let room = inner.height.saturating_sub(1) as usize;
    let room = room.max(1);
    let start = scroll_start(visible.len(), ui.cursor, room);
    // `enumerate` runs before `skip`, so `offset` is the index in the full
    // filtered list, which is what the cursor counts.
    for (offset, index) in visible.iter().enumerate().skip(start).take(room) {
        let row = &ui.rows[*index];
        lines.push(overview_line(
            ui.language,
            row,
            offset == ui.cursor,
            ui.selected.contains(&row.name),
            inner.width,
        ));
    }
    if let Some(notice) = &ui.notice {
        for line in notice.split('\n') {
            lines.push(Line::from(Span::styled(
                clip(line, inner.width),
                Style::new().fg(Color::Yellow),
            )));
        }
    }
    frame.render_widget(Paragraph::new(lines), inner);
}

fn overview_header(language: Language) -> String {
    format!(
        "  {} {} {} {} {} {} {}",
        pad(&say(language, "harbor.fleet.column.name", &[]), NAME),
        pad(&say(language, "harbor.fleet.column.version", &[]), VERSION),
        pad(&say(language, "harbor.fleet.column.health", &[]), HEALTH),
        pad(&say(language, "harbor.fleet.column.disk", &[]), DISK),
        pad(&say(language, "harbor.fleet.column.backup", &[]), BACKUP),
        pad(
            &say(language, "harbor.fleet.column.certificate", &[]),
            CERTIFICATE
        ),
        pad(&say(language, "harbor.fleet.column.update", &[]), UPDATE),
    )
}

fn overview_line(
    language: Language,
    row: &Row,
    cursor: bool,
    selected: bool,
    width: u16,
) -> Line<'static> {
    let mark = format!(
        "{}{}",
        if selected { '*' } else { ' ' },
        if cursor { '›' } else { ' ' }
    );
    let text = if !row.reachable {
        let error = row.error.as_deref().unwrap_or("");
        format!(
            "{mark}{} {}",
            pad(&row.name, NAME),
            say(language, "harbor.fleet.unreachable", &[("error", error)])
        )
    } else {
        let health = match row.health.as_deref() {
            Some("green") => say(language, "harbor.fleet.green", &[]),
            Some(_) => say(language, "harbor.fleet.red_word", &[]),
            None => "-".to_string(),
        };
        let disk = match row.disk_percent {
            Some(percent) => say(
                language,
                "harbor.fleet.percent",
                &[("n", &percent.to_string())],
            ),
            None => "-".to_string(),
        };
        let backup = if row.skew {
            "-".to_string()
        } else if let Some(hours) = row.backup_age_hours {
            say(
                language,
                "harbor.fleet.age_hours",
                &[("n", &hours.to_string())],
            )
        } else if row.backup_missing {
            say(language, "harbor.fleet.backup_none", &[])
        } else {
            "-".to_string()
        };
        let certificate = match row.certificate_days {
            Some(days) => say(
                language,
                "harbor.fleet.age_days",
                &[("n", &days.to_string())],
            ),
            None => "-".to_string(),
        };
        let update = match row.update_waiting_days {
            Some(days) => say(
                language,
                "harbor.fleet.age_days",
                &[("n", &days.to_string())],
            ),
            None => "-".to_string(),
        };
        let mut reasons = String::new();
        if !row.red.is_empty() {
            reasons.push(' ');
            for rule in &row.red {
                reasons.push_str(&say(
                    language,
                    &format!("harbor.fleet.red.{}", rule.as_str()),
                    &[],
                ));
                reasons.push(' ');
            }
        }
        if let Some(note) = &row.note {
            reasons.push_str(note);
        }
        format!(
            "{mark}{} {} {} {} {} {} {}{}",
            pad(&row.name, NAME),
            pad(row.version.as_deref().unwrap_or("-"), VERSION),
            pad(&health, HEALTH),
            pad(&disk, DISK),
            pad(&backup, BACKUP),
            pad(&certificate, CERTIFICATE),
            pad(&update, UPDATE),
            reasons
        )
    };
    let style = if !row.reachable {
        Style::new().fg(Color::Yellow)
    } else if !row.red.is_empty() {
        Style::new().fg(Color::Red)
    } else {
        Style::new()
    };
    Line::from(Span::styled(clip(&text, width), style))
}

fn draw_status(frame: &mut Frame, ui: &FleetUi, area: Rect) {
    let language = ui.language;
    let block = Block::default().borders(Borders::ALL);
    let inner = block.inner(area);
    frame.render_widget(block, area);
    let mut lines = Vec::new();
    if let Some(report) = &ui.status {
        lines.push(Line::from(Span::styled(
            say(language, "harbor.status.services", &[]),
            Style::new().add_modifier(Modifier::BOLD),
        )));
        if let Some(error) = &report.error {
            lines.push(Line::from(Span::styled(
                say(language, "harbor.status.error", &[("error", error)]),
                Style::new().fg(Color::Red),
            )));
        } else if report.services.is_empty() {
            lines.push(Line::from(say(language, "harbor.status.empty", &[])));
        } else {
            for service in &report.services {
                let colour = if service.healthy {
                    Color::Green
                } else {
                    Color::Red
                };
                let label = say(
                    language,
                    &format!("harbor.service.{}", service.service),
                    &[],
                );
                let health = service.health.as_deref().unwrap_or(&service.state);
                lines.push(Line::from(vec![
                    Span::styled("  ● ", Style::new().fg(colour)),
                    Span::styled(format!("{label:<16}"), Style::new().fg(colour)),
                    Span::raw(format!("{} ({health})", service.state)),
                ]));
            }
            if report.all_healthy() {
                lines.push(Line::from(Span::styled(
                    say(language, "harbor.status.all_healthy", &[]),
                    Style::new().fg(Color::Green),
                )));
            } else {
                let names = report
                    .unhealthy()
                    .iter()
                    .map(|service| service.service.as_str())
                    .collect::<Vec<_>>()
                    .join(", ");
                lines.push(Line::from(Span::styled(
                    say(language, "harbor.status.unhealthy", &[("services", &names)]),
                    Style::new().fg(Color::Red),
                )));
            }
        }
        lines.push(Line::from(say(
            language,
            "harbor.status.disk",
            &[
                ("available", &human_bytes(report.disk.available_bytes)),
                ("total", &human_bytes(report.disk.total_bytes)),
            ],
        )));
        lines.push(Line::from(say(
            language,
            "harbor.status.memory",
            &[
                ("available", &human_bytes(report.memory.available_bytes)),
                ("total", &human_bytes(report.memory.total_bytes)),
            ],
        )));
    }
    push_notice(&mut lines, ui);
    frame.render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }), inner);
}

fn draw_logs(frame: &mut Frame, ui: &FleetUi, area: Rect, service: &str) {
    let language = ui.language;
    let state = say(
        language,
        if ui.tail == Tail::Paused {
            "harbor.fleet.paused"
        } else {
            "harbor.fleet.following"
        },
        &[],
    );
    let block = Block::default().borders(Borders::ALL).title(format!(
        " {} ({state}) ",
        say(language, "harbor.logs.title", &[("service", service)])
    ));
    let inner = block.inner(area);
    frame.render_widget(block, area);
    let mut lines = Vec::new();
    if ui.logs.trim().is_empty() {
        lines.push(Line::from(say(language, "harbor.logs.empty", &[])));
    } else {
        let room = inner.height as usize;
        let width = inner.width as usize;
        for line in last_lines(&ui.logs, room) {
            lines.push(Line::from(clip(&line, width as u16)));
        }
    }
    push_notice(&mut lines, ui);
    frame.render_widget(Paragraph::new(lines), inner);
}

fn draw_backups(frame: &mut Frame, ui: &FleetUi, area: Rect) {
    let language = ui.language;
    let block = Block::default().borders(Borders::ALL).title(format!(
        " {} ",
        say(
            language,
            "harbor.backups.title",
            &[("folder", &ui.backups.folder.display().to_string())]
        )
    ));
    let inner = block.inner(area);
    frame.render_widget(block, area);
    let mut lines = Vec::new();
    if ui.backups.is_empty() {
        lines.push(Line::from(say(language, "harbor.backups.empty", &[])));
    }
    for (index, backup) in ui.backups.entries.iter().enumerate() {
        let chosen = index == ui.backup_cursor;
        let style = if chosen {
            Style::new().fg(Color::Cyan).add_modifier(Modifier::BOLD)
        } else {
            Style::new()
        };
        lines.push(Line::from(Span::styled(
            format!(
                "{} {}",
                if chosen { "›" } else { " " },
                say(
                    language,
                    "harbor.backups.row",
                    &[
                        ("id", &backup.id),
                        ("version", backup.version.as_deref().unwrap_or("-")),
                        ("files", &backup.files.to_string()),
                        ("bytes", &human_bytes(backup.bytes)),
                    ],
                )
            ),
            style,
        )));
    }
    push_notice(&mut lines, ui);
    frame.render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }), inner);
}

fn draw_help(frame: &mut Frame, ui: &FleetUi, area: Rect) {
    let text = say(ui.language, "harbor.fleet.help", &[]);
    let lines: Vec<Line> = text.lines().map(Line::from).collect();
    frame.render_widget(
        Paragraph::new(lines)
            .block(Block::default().borders(Borders::ALL))
            .wrap(Wrap { trim: false }),
        area,
    );
}

fn draw_footer(frame: &mut Frame, ui: &FleetUi, area: Rect) {
    let language = ui.language;
    let text = match ui.input {
        Input::Help => say(language, "harbor.fleet.keys.help", &[]),
        Input::Filter => say(language, "harbor.fleet.filter", &[("text", &ui.filter)]),
        Input::Command => say(language, "harbor.fleet.command", &[("text", &ui.command)]),
        Input::Keys if matches!(ui.pending, Some(Pending::Pause { .. })) => {
            say(language, "harbor.fleet.keys.pause", &[])
        }
        Input::Keys if ui.pending.is_some() => say(language, "harbor.fleet.keys.plan", &[]),
        Input::Keys => match &ui.place {
            Place::Overview => say(language, "harbor.fleet.keys", &[]),
            Place::Server {
                screen: Drill::Status,
                ..
            } => say(language, "harbor.fleet.keys.server", &[]),
            Place::Server {
                screen: Drill::Logs { .. },
                ..
            } => say(language, "harbor.fleet.keys.logs", &[]),
            Place::Server {
                screen: Drill::Backups,
                ..
            } => say(language, "harbor.fleet.keys.backups", &[]),
        },
    };
    frame.render_widget(
        Paragraph::new(Line::from(Span::styled(
            text,
            Style::new().fg(Color::DarkGray),
        )))
        .wrap(Wrap { trim: false }),
        area,
    );
}

fn push_notice(lines: &mut Vec<Line<'static>>, ui: &FleetUi) {
    if let Some(notice) = &ui.notice {
        for line in notice.split('\n') {
            lines.push(Line::from(Span::styled(
                line.to_string(),
                Style::new().fg(Color::Yellow),
            )));
        }
    }
}

fn scroll_start(len: usize, cursor: usize, room: usize) -> usize {
    if room == 0 || len <= room {
        return 0;
    }
    let cursor = cursor.min(len.saturating_sub(1));
    (cursor + 1).saturating_sub(room)
}

fn pad(text: &str, width: usize) -> String {
    let count = text.chars().count();
    if count >= width {
        text.chars().take(width).collect()
    } else {
        let mut out = text.to_string();
        for _ in count..width {
            out.push(' ');
        }
        out
    }
}

fn clip(text: &str, width: u16) -> String {
    let width = width as usize;
    if width == 0 {
        return String::new();
    }
    if text.chars().count() <= width {
        return text.to_string();
    }
    if width <= 3 {
        return text.chars().take(width).collect();
    }
    let mut out: String = text.chars().take(width - 3).collect();
    out.push_str("...");
    out
}

fn last_lines(text: &str, max: usize) -> Vec<String> {
    if max == 0 {
        return Vec::new();
    }
    let lines: Vec<&str> = text.lines().collect();
    let start = lines.len().saturating_sub(max);
    lines[start..]
        .iter()
        .map(|line| (*line).to_string())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crossterm::event::KeyEventState;
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;
    use ratatui::buffer::Buffer;
    use serde_json::{Value, json};
    use std::collections::BTreeMap;
    use xlarge_harbor::Fake;

    fn press(code: KeyCode) -> KeyEvent {
        KeyEvent::new(code, KeyModifiers::NONE)
    }

    fn press_of(kind: KeyEventKind, code: KeyCode) -> KeyEvent {
        KeyEvent {
            code,
            modifiers: KeyModifiers::NONE,
            kind,
            state: KeyEventState::NONE,
        }
    }

    fn status(healthy: bool) -> Value {
        json!({
            "harbor": xlarge_harbor::VERSION,
            "install_dir": "/opt/yerly-xl",
            "services": [{
                "service": "server",
                "state": if healthy { "running" } else { "exited" },
                "health": if healthy { "healthy" } else { "unhealthy" },
                "image": "server",
                "healthy": healthy
            }],
            "disk": {"total_bytes": 100, "available_bytes": 50},
            "memory": {"total_bytes": 8, "available_bytes": 4},
            "error": null
        })
    }

    fn backups() -> Value {
        json!({
            "folder": "/var/backups/yerly-xl",
            "entries": [],
            "harbor": xlarge_harbor::VERSION
        })
    }

    fn logs() -> Value {
        json!({
            "service": "server",
            "logs": "the server is ready\n",
            "harbor": xlarge_harbor::VERSION
        })
    }

    fn answering(status: Value, backups: Value, logs: Value) -> Arc<Fake> {
        let mut answers = BTreeMap::new();
        answers.insert("status".to_string(), status);
        answers.insert("backup_list".to_string(), backups);
        answers.insert("logs".to_string(), logs);
        Arc::new(Fake::replaying(answers))
    }

    /// A red server and one that does not answer, each behind a fake transport.
    fn sample() -> (FleetUi, Arc<Fake>, Arc<Fake>) {
        let red = answering(status(false), backups(), logs());
        let down = Arc::new(Fake::replaying(BTreeMap::new()));
        let servers = vec![
            Server::new("redlab", "redlab"),
            Server::new("downhost", "downhost"),
        ];
        let transports: Vec<Arc<dyn Transport + Send + Sync>> = vec![
            Arc::clone(&red) as Arc<dyn Transport + Send + Sync>,
            Arc::clone(&down) as Arc<dyn Transport + Send + Sync>,
        ];
        let ui = FleetUi::new(Language::En, servers, transports, Thresholds::default());
        (ui, red, down)
    }

    fn drawn(ui: &FleetUi) -> Buffer {
        let backend = TestBackend::new(80, 24);
        let mut terminal = Terminal::new(backend).expect("terminal");
        terminal.draw(|frame| draw(frame, ui)).expect("draw");
        terminal.backend().buffer().clone()
    }

    fn text_of(buffer: &Buffer) -> String {
        let width = buffer.area.width;
        let mut out = String::new();
        for (index, cell) in buffer.content.iter().enumerate() {
            if index > 0 && index % width as usize == 0 {
                out.push('\n');
            }
            out.push_str(cell.symbol());
        }
        out
    }

    fn fg_of(buffer: &Buffer, word: &str) -> Option<Color> {
        let width = buffer.area.width;
        for y in 0..buffer.area.height {
            let mut row = String::new();
            let mut starts = Vec::new();
            for x in 0..width {
                starts.push((row.len(), x));
                row.push_str(buffer[(x, y)].symbol());
            }
            if let Some(found) = row.find(word) {
                let x = starts
                    .iter()
                    .rev()
                    .find(|(byte, _)| *byte <= found)
                    .map(|(_, x)| *x)
                    .expect("a cell");
                return Some(buffer[(x, y)].fg);
            }
        }
        None
    }

    #[test]
    fn a_red_row_is_red_and_an_unreachable_row_says_so() {
        let (mut ui, _, _) = sample();
        let buffer = drawn(&ui);
        let text = text_of(&buffer);
        assert!(text.contains("redlab"), "{text}");
        assert!(text.contains("downhost"), "{text}");
        assert!(text.contains("unreachable"), "{text}");
        assert_eq!(fg_of(&buffer, "redlab"), Some(Color::Red));
        assert_eq!(fg_of(&buffer, "downhost"), Some(Color::Yellow));
        ui.handle_key(press(KeyCode::Char(' ')));
        let marked = text_of(&drawn(&ui));
        assert!(marked.contains('*'), "{marked}");
    }

    #[test]
    fn enter_opens_the_server_and_escape_comes_back() {
        let (mut ui, red, down) = sample();
        let before = red
            .calls()
            .iter()
            .filter(|(action, _)| action == "status")
            .count();
        let down_before = down.calls().len();
        ui.handle_key(press(KeyCode::Enter));
        let text = text_of(&drawn(&ui));
        assert!(text.contains("Not healthy"), "{text}");
        assert!(!text.contains("downhost"), "{text}");
        assert!(
            red.calls()
                .iter()
                .filter(|(action, _)| action == "status")
                .count()
                > before
        );
        assert_eq!(
            down.calls().len(),
            down_before,
            "an unreachable server is not opened"
        );
        ui.handle_key(press(KeyCode::Esc));
        let back = text_of(&drawn(&ui));
        assert!(back.contains("redlab"), "{back}");
        assert!(back.contains("downhost"), "{back}");
        assert!(!back.contains("Not healthy"), "{back}");
    }

    #[test]
    fn slash_filters_the_list_to_the_typed_name() {
        let (mut ui, _, _) = sample();
        ui.handle_key(press(KeyCode::Char('/')));
        for character in ['d', 'o', 'w', 'n'] {
            ui.handle_key(press(KeyCode::Char(character)));
        }
        let text = text_of(&drawn(&ui));
        assert!(text.contains("downhost"), "{text}");
        assert!(!text.contains("redlab"), "{text}");
        ui.handle_key(press(KeyCode::Esc));
        let all = text_of(&drawn(&ui));
        assert!(all.contains("redlab") && all.contains("downhost"), "{all}");
    }

    #[test]
    fn f_pauses_the_live_log() {
        let (mut ui, red, _) = sample();
        ui.handle_key(press(KeyCode::Char(':')));
        for character in ['l', 'o', 'g', 's'] {
            ui.handle_key(press(KeyCode::Char(character)));
        }
        ui.handle_key(press(KeyCode::Enter));
        assert!(
            red.calls()
                .iter()
                .any(|(action, args)| action == "logs" && args == &["server".to_string()])
        );
        let open = text_of(&drawn(&ui));
        assert!(open.contains("the server is ready"), "{open}");
        assert!(open.contains("following"), "{open}");
        ui.stream
            .as_ref()
            .expect("a stream")
            .push("after the pause\n");
        ui.handle_key(press(KeyCode::Char('f')));
        ui.tick();
        let paused = text_of(&drawn(&ui));
        assert!(paused.contains("paused"), "{paused}");
        assert!(!paused.contains("after the pause"), "{paused}");
        ui.handle_key(press(KeyCode::Char('f')));
        let live = text_of(&drawn(&ui));
        assert!(live.contains("after the pause"), "{live}");
    }

    #[test]
    fn only_a_press_is_a_key_and_the_help_opens() {
        let (mut ui, _, _) = sample();
        ui.handle_key(press(KeyCode::Char('/')));
        assert!(!ui.handle_key(press_of(KeyEventKind::Release, KeyCode::Char('x'))));
        assert!(!ui.handle_key(press_of(KeyEventKind::Repeat, KeyCode::Char('y'))));
        assert!(ui.filter.is_empty(), "a release is not a letter");
        ui.handle_key(press(KeyCode::Esc));
        ui.handle_key(press(KeyCode::Char('?')));
        let help = text_of(&drawn(&ui));
        assert!(help.contains("later command"), "{help}");
        ui.handle_key(press(KeyCode::Esc));
        let back = text_of(&drawn(&ui));
        assert!(!back.contains("later command"), "{back}");
    }

    #[test]
    fn the_overview_speaks_turkish_at_eighty_by_twenty_four() {
        let (mut ui, _, _) = sample();
        ui.language = Language::Tr;
        let buffer = drawn(&ui);
        assert_eq!(buffer.area.width, 80);
        assert_eq!(buffer.area.height, 24);
        let text = text_of(&buffer);
        let health = say(Language::Tr, "harbor.fleet.column.health", &[]);
        assert_ne!(health, "harbor.fleet.column.health");
        assert!(text.contains(&health), "{text}");
        assert!(text.contains("redlab"), "{text}");
    }

    #[test]
    fn a_long_list_keeps_the_cursor_on_the_eighty_by_twenty_four_screen() {
        let mut servers = Vec::new();
        let mut transports: Vec<Arc<dyn Transport + Send + Sync>> = Vec::new();
        for index in 0..30 {
            let name = format!("lab{index:02}");
            servers.push(Server::new(name, "lab"));
            transports.push(Arc::clone(&answering(status(true), backups(), logs()))
                as Arc<dyn Transport + Send + Sync>);
        }
        let mut ui = FleetUi::new(Language::En, servers, transports, Thresholds::default());
        for _ in 0..29 {
            ui.handle_key(press(KeyCode::Char('j')));
        }
        let text = text_of(&drawn(&ui));
        assert!(text.contains("lab29"), "{text}");
        assert!(!text.contains("lab00"), "the window follows the cursor");
    }

    #[test]
    fn enter_on_an_unreachable_server_stays_on_the_list() {
        let (mut ui, _, _) = sample();
        ui.handle_key(press(KeyCode::Char('j')));
        ui.handle_key(press(KeyCode::Enter));
        assert!(ui.on_overview());
        let text = text_of(&drawn(&ui));
        assert!(text.contains("downhost"), "{text}");
        assert!(text.contains("unreachable"), "{text}");
    }

    use std::collections::VecDeque;
    use std::sync::Mutex;

    /// Answers status and backup list from the golden shape, and queues the
    /// writes. Each server has its own queue.
    struct Steps {
        updates: Mutex<VecDeque<Value>>,
        calls: Mutex<Vec<(String, Vec<String>)>>,
    }

    impl Steps {
        fn new(updates: Vec<Value>) -> Self {
            Self {
                updates: Mutex::new(updates.into()),
                calls: Mutex::new(Vec::new()),
            }
        }

        fn calls(&self) -> Vec<(String, Vec<String>)> {
            self.calls
                .lock()
                .unwrap_or_else(|error| error.into_inner())
                .clone()
        }

        fn times(&self, action: &str) -> usize {
            self.calls()
                .iter()
                .filter(|(name, _)| name == action)
                .count()
        }
    }

    impl Transport for Steps {
        fn run(&self, action: &str, args: &[&str]) -> Result<Value, xlarge_harbor::Error> {
            self.calls
                .lock()
                .unwrap_or_else(|error| error.into_inner())
                .push((
                    action.to_string(),
                    args.iter().map(|arg| (*arg).to_string()).collect(),
                ));
            match action {
                "status" => Ok(status(true)),
                "backup_list" => Ok(backups()),
                "logs" => Ok(logs()),
                "backup" => Ok(json!({
                    "id": "20260601T120000Z",
                    "harbor": xlarge_harbor::VERSION
                })),
                "restore" => Ok(json!({
                    "from": "20260601T120000Z",
                    "safety": "20260602T120000Z",
                    "harbor": xlarge_harbor::VERSION
                })),
                "update" => self
                    .updates
                    .lock()
                    .unwrap_or_else(|error| error.into_inner())
                    .pop_front()
                    .ok_or_else(|| xlarge_harbor::Error::Usage("no update was recorded".into())),
                other => Err(xlarge_harbor::Error::Usage(format!(
                    "no answer for {other}"
                ))),
            }
        }
    }

    struct Scratch(std::path::PathBuf);

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn scratch() -> Scratch {
        let path = std::env::temp_dir().join(format!(
            "xlarge-fleet-ui-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).expect("scratch");
        Scratch(path)
    }

    fn type_command(ui: &mut FleetUi, text: &str) {
        ui.handle_key(press(KeyCode::Char(':')));
        for character in text.chars() {
            ui.handle_key(press(KeyCode::Char(character)));
        }
        ui.handle_key(press(KeyCode::Enter));
    }

    fn updated(rolled_back: bool) -> Value {
        let mut value = json!({
            "from": "0.1.0",
            "to": "0.2.0",
            "rolled_back": rolled_back,
            "harbor": xlarge_harbor::VERSION
        });
        if rolled_back {
            value["detail"] = json!("not healthy: server");
        }
        value
    }

    #[test]
    fn a_rolling_update_pauses_after_the_canary_and_stops_on_the_second() {
        let hold = scratch();
        let canary = Arc::new(Steps::new(vec![updated(false)]));
        let second = Arc::new(Steps::new(vec![updated(true)]));
        let third = Arc::new(Steps::new(Vec::new()));
        let mut first = Server::new("canary", "canary");
        first.canary = true;
        let servers = vec![
            first,
            Server::new("two", "two"),
            Server::new("three", "three"),
        ];
        let transports: Vec<Arc<dyn Transport + Send + Sync>> = vec![
            Arc::clone(&canary) as Arc<dyn Transport + Send + Sync>,
            Arc::clone(&second) as Arc<dyn Transport + Send + Sync>,
            Arc::clone(&third) as Arc<dyn Transport + Send + Sync>,
        ];
        let mut ui = FleetUi::new(Language::Tr, servers, transports, Thresholds::default());
        ui.log_path = Some(hold.0.join("fleet.log"));
        ui.operator = "ada".to_string();
        ui.handle_key(press(KeyCode::Char(' ')));
        ui.handle_key(press(KeyCode::Char('j')));
        ui.handle_key(press(KeyCode::Char(' ')));
        ui.handle_key(press(KeyCode::Char('j')));
        ui.handle_key(press(KeyCode::Char(' ')));
        type_command(&mut ui, "update release.json 0s");
        let plan = text_of(&drawn(&ui));
        assert!(plan.contains("canary, two, three"), "{plan}");
        assert!(plan.contains("kanarya"), "{plan}");
        assert!(plan.contains("beklenir"), "{plan}");
        ui.handle_key(press(KeyCode::Esc));
        assert_eq!(canary.times("update"), 0, "escape leaves the plan unsent");

        ui.language = Language::En;
        type_command(&mut ui, "update release.json 0s");
        ui.handle_key(press(KeyCode::Enter));
        let pausing = text_of(&drawn(&ui));
        assert!(pausing.contains("Pausing"), "{pausing}");
        assert!(pausing.contains("canary"), "{pausing}");
        assert_eq!(canary.times("update"), 1);
        assert_eq!(second.times("update"), 0);
        assert_eq!(third.times("update"), 0);
        ui.handle_key(press(KeyCode::Enter));
        assert_eq!(second.times("update"), 0, "enter does not skip the pause");
        ui.tick();
        assert_eq!(second.times("update"), 1);
        assert_eq!(third.times("update"), 0, "the third server stays untouched");
        let stopped = text_of(&drawn(&ui));
        assert!(
            stopped.contains("not started") || stopped.contains("Stopped"),
            "{stopped}"
        );
        let log = std::fs::read_to_string(hold.0.join("fleet.log")).expect("log");
        let lines: Vec<&str> = log.lines().collect();
        assert_eq!(lines.len(), 2, "{log}");
        assert!(lines[0].contains("\"operator\":\"ada\""), "{log}");
        assert!(lines[0].contains("\"server\":\"canary\""), "{log}");
        assert!(lines[0].contains("\"action\":\"update\""), "{log}");
        assert!(lines[0].contains("\"result\":\"ok\""), "{log}");
        assert!(lines[1].contains("\"server\":\"two\""), "{log}");
        assert!(lines[1].contains("not healthy: server"), "{log}");
        assert!(
            !log.contains("\"server\":\"three\""),
            "a server that was not asked has no line: {log}"
        );
    }

    #[test]
    fn a_restore_asks_twice_before_it_is_sent() {
        let hold = scratch();
        let server = Arc::new(Steps::new(Vec::new()));
        let transports: Vec<Arc<dyn Transport + Send + Sync>> =
            vec![Arc::clone(&server) as Arc<dyn Transport + Send + Sync>];
        let mut ui = FleetUi::new(
            Language::En,
            vec![Server::new("lab", "lab")],
            transports,
            Thresholds::default(),
        );
        ui.log_path = Some(hold.0.join("fleet.log"));
        ui.operator = "ada".to_string();
        type_command(&mut ui, "restore 20260601T120000Z");
        assert_eq!(server.times("restore"), 0);
        let plan = text_of(&drawn(&ui));
        assert!(plan.contains("Press enter to run"), "{plan}");
        ui.handle_key(press(KeyCode::Enter));
        assert_eq!(
            server.times("restore"),
            0,
            "the first enter only asks again"
        );
        let again = text_of(&drawn(&ui));
        assert!(again.contains("20260601T120000Z"), "{again}");
        assert!(again.contains("once more"), "{again}");
        ui.handle_key(press(KeyCode::Enter));
        let calls = server.calls();
        assert!(
            calls.iter().any(|(action, args)| {
                action == "restore"
                    && args.iter().any(|arg| arg == "--yes")
                    && args.iter().any(|arg| arg == "20260601T120000Z")
            }),
            "{calls:?}"
        );
        let log = std::fs::read_to_string(hold.0.join("fleet.log")).expect("log");
        assert!(log.contains("\"action\":\"restore\""), "{log}");
        assert!(log.contains("\"server\":\"lab\""), "{log}");
        assert!(log.contains("\"result\":\"ok\""), "{log}");
    }
}
