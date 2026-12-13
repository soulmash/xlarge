//! `xlarge fleet`: the overview, the readings and the writes across servers.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use xlarge_harbor::fleet::{self, AddResult};
use xlarge_harbor::signature::ReleaseKeys;
use xlarge_harbor::{Answers, RealSystem, System, Transport, writes};

use super::args::FleetCommand;

/// `xlarge fleet` with no subcommand: the overview.
pub(super) fn run_fleet_tui() -> Result<u8, Box<dyn std::error::Error>> {
    let path = fleet::fleet_path()?;
    let file = fleet::load(&path)?;
    let transports: Vec<Arc<dyn Transport + Send + Sync>> = file
        .servers
        .iter()
        .map(|server| {
            Arc::new(xlarge_harbor::Ssh::new(server.host.clone()))
                as Arc<dyn Transport + Send + Sync>
        })
        .collect();
    let mut ui = crate::fleet_ui::FleetUi::new(
        Answers::default().language,
        file.servers,
        transports,
        file.thresholds,
    );
    crate::fleet_ui::run(&mut ui)?;
    Ok(0)
}

/// `fleet add`, the readings, and the writes against the fleet file.
pub(super) fn run_fleet(command: FleetCommand) -> Result<u8, Box<dyn std::error::Error>> {
    match command {
        FleetCommand::Add { name, host, yes } => add_fleet_server(&name, &host, yes),
        FleetCommand::Status { json } => {
            show_fleet(json)?;
            Ok(0)
        }
        FleetCommand::Check { json } => {
            let overview = show_fleet(json)?;
            Ok(fleet::check_exit(&overview))
        }
        FleetCommand::Backup {
            group,
            yes,
            json,
            servers,
        } => fleet_backup(group.as_deref(), &servers, yes, json),
        FleetCommand::Update {
            group,
            manifest,
            pause,
            yes,
            json,
            servers,
        } => fleet_update(group.as_deref(), &servers, &manifest, &pause, yes, json),
        FleetCommand::Restore {
            server,
            id,
            yes,
            confirm,
            json,
        } => fleet_restore(&server, &id, yes, confirm, json),
    }
}

fn show_fleet(json: bool) -> Result<fleet::Overview, Box<dyn std::error::Error>> {
    let overview = read_fleet_now()?;
    if json {
        println!("{}", fleet_status_json(&overview)?);
    } else {
        print!("{}", fleet::render(&overview));
    }
    Ok(overview)
}

fn read_fleet_now() -> Result<fleet::Overview, Box<dyn std::error::Error>> {
    let path = fleet::fleet_path()?;
    let file = fleet::load(&path)?;
    let transports: Vec<Arc<dyn Transport + Send + Sync>> = file
        .servers
        .iter()
        .map(|server| {
            Arc::new(xlarge_harbor::Ssh::new(server.host.clone()))
                as Arc<dyn Transport + Send + Sync>
        })
        .collect();
    Ok(fleet::read_fleet(
        &file.servers,
        &transports,
        file.thresholds,
        RealSystem.clock(),
        fleet::ReadBudget::default(),
    ))
}

fn add_fleet_server(name: &str, host: &str, yes: bool) -> Result<u8, Box<dyn std::error::Error>> {
    let path = fleet::fleet_path()?;
    let mut file = fleet::load(&path)?;
    let transport = xlarge_harbor::Ssh::new(host);
    let copy = fleet::ScpCopy::new();
    let mut binary = || {
        let exe = std::env::current_exe().map_err(|source| xlarge_harbor::Error::Io {
            path: PathBuf::from("xlarge"),
            source,
        })?;
        fleet::signed_beside(&exe, &ReleaseKeys::built_in())
    };
    match fleet::add_server(&mut file, name, host, yes, &transport, &mut binary, &copy)? {
        AddResult::Added { version } => {
            fleet::save(&path, &file)?;
            println!("{}", fleet::added_line(name, host, &version));
            Ok(0)
        }
        AddResult::Offer => {
            println!("{}", fleet::offer_line(host));
            Ok(0)
        }
    }
}

fn fleet_targets(
    group: Option<&str>,
    names: &[String],
) -> Result<Vec<writes::Target>, Box<dyn std::error::Error>> {
    let path = fleet::fleet_path()?;
    let file = fleet::load(&path)?;
    let transports: Vec<Arc<dyn Transport + Send + Sync>> = file
        .servers
        .iter()
        .map(|server| {
            Arc::new(xlarge_harbor::Ssh::new(server.host.clone()))
                as Arc<dyn Transport + Send + Sync>
        })
        .collect();
    Ok(writes::choose(&file.servers, &transports, group, names)?)
}

fn show_plan(plan: &writes::WritePlan, json: bool) -> Result<u8, Box<dyn std::error::Error>> {
    if json {
        println!("{}", fleet_plan_json(plan)?);
    } else {
        print!("{}", writes::render_plan(plan));
    }
    Ok(0)
}

/// The overview as `xlarge fleet status --json` and `fleet check --json`
/// print it. The MCP `fleet_status` and `fleet_check` tools print this same
/// text, so the faces cannot drift apart.
pub fn fleet_status_json(overview: &fleet::Overview) -> Result<String, serde_json::Error> {
    xlarge_harbor::action_json_pretty(overview)
}

/// A fleet write's plan as `xlarge fleet backup --json` (and update, and
/// restore) prints it before `--yes`. The MCP write tools print this same
/// text when `--allow-writes` is on.
pub fn fleet_plan_json(plan: &writes::WritePlan) -> Result<String, serde_json::Error> {
    xlarge_harbor::action_json_pretty(plan)
}

fn show_report(report: &writes::WriteReport, json: bool) -> Result<u8, Box<dyn std::error::Error>> {
    if json {
        println!("{}", xlarge_harbor::action_json_pretty(report)?);
    } else {
        print!("{}", writes::render_report(report));
    }
    Ok(u8::from(!report.succeeded()))
}

fn fleet_backup(
    group: Option<&str>,
    servers: &[String],
    yes: bool,
    json: bool,
) -> Result<u8, Box<dyn std::error::Error>> {
    let targets = fleet_targets(group, servers)?;
    let plan = writes::backup_plan(&targets);
    if !yes {
        return show_plan(&plan, json);
    }
    let operator = writes::operator_name();
    let log = writes::log_path()?;
    let ctx = writes::Writer {
        operator: &operator,
        log: &log,
        now: SystemTime::now(),
        at_once: fleet::AT_ONCE,
    };
    let report = writes::run_backup(&targets, &ctx);
    show_report(&report, json)
}

fn fleet_update(
    group: Option<&str>,
    servers: &[String],
    manifest: &str,
    pause: &str,
    yes: bool,
    json: bool,
) -> Result<u8, Box<dyn std::error::Error>> {
    let pause = writes::parse_pause(pause)?;
    let targets = fleet_targets(group, servers)?;
    let plan = writes::update_plan(&targets, manifest, pause)?;
    if !yes {
        return show_plan(&plan, json);
    }
    let operator = writes::operator_name();
    let log = writes::log_path()?;
    let ctx = writes::Writer {
        operator: &operator,
        log: &log,
        now: SystemTime::now(),
        at_once: fleet::AT_ONCE,
    };
    let after = plan.canary.last().cloned().unwrap_or_default();
    let mut run = writes::UpdateRun::start(targets, manifest.to_string(), pause);
    let mut sleeper = |wait: Duration| {
        if !json {
            println!("pausing {} after {after}", writes::format_pause(wait));
        }
        std::thread::sleep(wait);
    };
    let report = writes::run_to_end(&mut run, &ctx, &mut sleeper);
    show_report(&report, json)
}

fn fleet_restore(
    server: &str,
    id: &str,
    yes: bool,
    confirm: bool,
    json: bool,
) -> Result<u8, Box<dyn std::error::Error>> {
    let names = vec![server.to_string()];
    let targets = fleet_targets(None, &names)?;
    let plan = writes::restore_plan(&targets, id)?;
    if !yes {
        return show_plan(&plan, json);
    }
    if !confirm {
        if json {
            println!(
                "{}",
                xlarge_harbor::action_json_pretty(&serde_json::json!({
                    "action": "restore",
                    "server": server,
                    "id": id,
                    "needs": "--yes --confirm",
                }))?
            );
        } else {
            print!("{}", writes::render_restore_again(server, id));
        }
        return Ok(0);
    }
    let operator = writes::operator_name();
    let log = writes::log_path()?;
    let ctx = writes::Writer {
        operator: &operator,
        log: &log,
        now: SystemTime::now(),
        at_once: fleet::AT_ONCE,
    };
    let report = writes::run_restore(&targets, id, &ctx)?;
    show_report(&report, json)
}
