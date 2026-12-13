//! The preflight: can this machine run the stack, and is anything in the way?
//!
//! Every answer is a `Check` with a stable id for a screen to translate, a
//! level, and the value it read. The command line prints the same report as
//! JSON; the terminal UI draws the same report in colour.

use std::path::PathBuf;

use chrono::{Datelike, Utc};
use serde::{Deserialize, Serialize};

use crate::DEFAULT_INSTALL_DIR;
use crate::docker::Docker;
use crate::system::System;

/// The ids a screen translates. A check added here without a word in the
/// dictionaries still shows its id, which is what the i18n test catches.
pub mod id {
    /// The operating system and its release.
    pub const OS: &str = "os";
    /// Processors.
    pub const CPU: &str = "cpu";
    /// Memory.
    pub const RAM: &str = "ram";
    /// Room on the install folder's filesystem.
    pub const DISK: &str = "disk";
    /// Docker and Compose.
    pub const DOCKER: &str = "docker";
    /// Ports 80 and 443.
    pub const PORTS: &str = "ports";
    /// The wall clock.
    pub const CLOCK: &str = "clock";
    /// The name's DNS, when a name was given.
    pub const DNS: &str = "dns";
    /// systemd, on the native path, where Docker is not the runtime.
    pub const SYSTEMD: &str = "systemd";
    /// The service manager on a native install that is not Linux.
    pub const SERVICE_MANAGER: &str = "service_manager";
}

/// How a check came out.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "lowercase")]
pub enum Level {
    /// Fine.
    Pass,
    /// Usable, with something to know.
    Warn,
    /// This will not work.
    Fail,
}

impl Level {
    /// The word the dictionaries use.
    pub fn code(self) -> &'static str {
        match self {
            Level::Pass => "pass",
            Level::Warn => "warn",
            Level::Fail => "fail",
        }
    }
}

/// One thing the preflight looked at.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Check {
    /// One of `id`'s constants.
    pub id: String,
    /// How it came out.
    pub level: Level,
    /// What was read: a version, a size, a reason.
    pub detail: String,
}

/// Everything the preflight found.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct CheckReport {
    /// In the order a person reads them.
    pub checks: Vec<Check>,
}

impl CheckReport {
    /// The worst level in the report.
    pub fn overall(&self) -> Level {
        self.checks
            .iter()
            .map(|check| check.level)
            .max()
            .unwrap_or(Level::Pass)
    }

    /// Whether anything says this machine cannot run the stack.
    pub fn failed(&self) -> bool {
        self.overall() == Level::Fail
    }
}

/// What the preflight is asked about.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CheckRequest {
    /// The folder the install will use; its filesystem is the one measured.
    pub install_dir: PathBuf,
    /// The name the person will reach the stack at, when one is known.
    pub domain: Option<String>,
}

impl Default for CheckRequest {
    fn default() -> Self {
        Self {
            install_dir: PathBuf::from(DEFAULT_INSTALL_DIR),
            domain: None,
        }
    }
}

impl CheckRequest {
    /// A request for one install folder.
    pub fn new(install_dir: PathBuf) -> Self {
        Self {
            install_dir,
            domain: None,
        }
    }

    /// The same request, also checking this name's DNS.
    pub fn with_domain(mut self, domain: impl Into<String>) -> Self {
        self.domain = Some(domain.into());
        self
    }
}

/// Run every check. Nothing here changes the machine.
pub fn run(system: &dyn System, docker: &dyn Docker, request: &CheckRequest) -> CheckReport {
    assemble(system, request, docker_check(docker))
}

/// The same checks, with systemd in Docker's place. A native install has no
/// daemon to ask (spec 182).
pub fn run_native(system: &dyn System, request: &CheckRequest) -> CheckReport {
    assemble(system, request, systemd_check(system))
}

/// The same checks, with the operating system's service manager named in
/// Docker's place. Windows has the Service Control Manager; it is not systemd.
pub fn run_managed(system: &dyn System, request: &CheckRequest, manager: &str) -> CheckReport {
    assemble(
        system,
        request,
        check(id::SERVICE_MANAGER, Level::Pass, manager.to_string()),
    )
}

fn assemble(system: &dyn System, request: &CheckRequest, engine: Check) -> CheckReport {
    let mut checks = vec![
        os_check(system),
        cpu_check(system),
        ram_check(system),
        disk_check(system, &request.install_dir),
        engine,
        ports_check(system),
        clock_check(system),
    ];
    if let Some(domain) = request.domain.as_deref().map(str::trim)
        && !domain.is_empty()
    {
        checks.push(dns_check(system, domain));
    }
    CheckReport { checks }
}

fn os_check(system: &dyn System) -> Check {
    let os = system.os();
    let detail = if os.name.is_empty() {
        os.id.clone()
    } else if os.version.is_empty() {
        os.name.clone()
    } else {
        format!("{} {}", os.name, os.version)
    };
    let level = if os.id.is_empty() && os.name.is_empty() {
        Level::Fail
    } else if matches!(os.id.as_str(), "debian" | "ubuntu") {
        Level::Pass
    } else {
        Level::Warn
    };
    check(id::OS, level, detail)
}

fn cpu_check(system: &dyn System) -> Check {
    let cores = system.cpu_count();
    let level = match cores {
        0 => Level::Fail,
        1 => Level::Warn,
        _ => Level::Pass,
    };
    check(id::CPU, level, format!("{cores} cores"))
}

fn ram_check(system: &dyn System) -> Check {
    const GIB: u64 = 1024 * 1024 * 1024;
    let total = system.memory().total_bytes;
    let level = if total >= 4 * GIB {
        Level::Pass
    } else if total >= 2 * GIB {
        Level::Warn
    } else {
        Level::Fail
    };
    check(id::RAM, level, crate::human_bytes(total))
}

fn disk_check(system: &dyn System, path: &std::path::Path) -> Check {
    const GIB: u64 = 1024 * 1024 * 1024;
    let available = system.disk(path).available_bytes;
    let level = if available >= 10 * GIB {
        Level::Pass
    } else if available >= 5 * GIB {
        Level::Warn
    } else {
        Level::Fail
    };
    check(id::DISK, level, crate::human_bytes(available))
}

fn systemd_check(system: &dyn System) -> Check {
    if system.has_systemd() {
        check(id::SYSTEMD, Level::Pass, "systemd".into())
    } else {
        check(
            id::SYSTEMD,
            Level::Fail,
            "systemd is not running this machine".into(),
        )
    }
}

fn docker_check(docker: &dyn Docker) -> Check {
    let versions = match docker.version() {
        Ok(versions) => versions,
        Err(error) => return check(id::DOCKER, Level::Fail, error),
    };
    let name = if versions.engine.is_empty() {
        "docker"
    } else {
        versions.engine.as_str()
    };
    let detail = format!(
        "{name} {}, compose {}",
        versions.docker.trim(),
        versions.compose.trim()
    );
    // Podman's own version is not a Docker version. A 5.x Podman is current,
    // and the Docker rule (warn below 24) would mark it old.
    let level = if major(&versions.compose).is_some_and(|major| major < 2) {
        Level::Fail
    } else if versions.engine != "podman" && major(&versions.docker).is_some_and(|major| major < 24)
    {
        Level::Warn
    } else {
        Level::Pass
    };
    check(id::DOCKER, level, detail)
}

fn ports_check(system: &dyn System) -> Check {
    let busy: Vec<String> = [80u16, 443]
        .into_iter()
        .filter(|port| !system.port_free(*port))
        .map(|port| port.to_string())
        .collect();
    if busy.is_empty() {
        check(id::PORTS, Level::Pass, "80 and 443 are free".into())
    } else {
        check(
            id::PORTS,
            Level::Fail,
            format!("in use: {}", busy.join(", ")),
        )
    }
}

fn clock_check(system: &dyn System) -> Check {
    let year = chrono::DateTime::<Utc>::from(system.clock()).year();
    // No network is asked what time it is (ADR 0016). A clock that says 1970
    // or 2107 is wrong enough to break a certificate and a token, and that is
    // what this notices.
    let level = if (2025..=2100).contains(&year) {
        Level::Pass
    } else {
        Level::Fail
    };
    check(id::CLOCK, level, year.to_string())
}

fn dns_check(system: &dyn System, domain: &str) -> Check {
    match system.resolve(domain) {
        Ok(ips) if !ips.is_empty() => check(
            id::DNS,
            Level::Pass,
            ips.iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
                .join(", "),
        ),
        Ok(_) => check(id::DNS, Level::Fail, format!("{domain} answers nobody")),
        Err(error) => check(id::DNS, Level::Fail, error),
    }
}

fn check(id: &str, level: Level, detail: String) -> Check {
    Check {
        id: id.to_string(),
        level,
        detail,
    }
}

fn major(version: &str) -> Option<u64> {
    version
        .trim()
        .trim_start_matches('v')
        .split('.')
        .next()?
        .parse()
        .ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::docker::DockerVersion;
    use crate::fake::{FakeDocker, FakeSystem};
    use crate::system::{DiskInfo, MemoryInfo, OsInfo};

    fn report(system: &FakeSystem, docker: &FakeDocker) -> CheckReport {
        run(system, docker, &CheckRequest::new("/opt/yerly-xl".into()))
    }

    fn level(report: &CheckReport, id: &str) -> Level {
        report
            .checks
            .iter()
            .find(|check| check.id == id)
            .unwrap_or_else(|| panic!("{id} is in the report"))
            .level
    }

    #[test]
    fn a_fresh_debian_with_docker_passes_everything() {
        let report = report(&FakeSystem::default(), &FakeDocker::default());
        assert_eq!(report.overall(), Level::Pass);
        assert!(!report.failed());
        assert_eq!(report.checks.len(), 7);
        assert!(report.checks.iter().all(|check| check.level == Level::Pass));
    }

    #[test]
    fn another_linux_runs_with_a_warning() {
        let alpine = FakeSystem {
            os: OsInfo {
                id: "alpine".into(),
                ..FakeSystem::default().os
            },
            ..FakeSystem::default()
        };
        assert_eq!(
            level(&report(&alpine, &FakeDocker::default()), id::OS),
            Level::Warn
        );
        let nothing = FakeSystem {
            os: OsInfo {
                id: String::new(),
                name: String::new(),
                version: String::new(),
            },
            ..FakeSystem::default()
        };
        assert_eq!(
            level(&report(&nothing, &FakeDocker::default()), id::OS),
            Level::Fail
        );
    }

    #[test]
    fn one_core_warns_and_none_fails() {
        let one = FakeSystem {
            cpu: 1,
            ..FakeSystem::default()
        };
        assert_eq!(
            level(&report(&one, &FakeDocker::default()), id::CPU),
            Level::Warn
        );
        let none = FakeSystem {
            cpu: 0,
            ..FakeSystem::default()
        };
        assert_eq!(
            level(&report(&none, &FakeDocker::default()), id::CPU),
            Level::Fail
        );
    }

    #[test]
    fn memory_has_a_floor_and_a_comfortable_size() {
        let comfortable = FakeSystem {
            memory: MemoryInfo {
                total_bytes: 2 * 1024 * 1024 * 1024,
                ..FakeSystem::default().memory
            },
            ..FakeSystem::default()
        };
        assert_eq!(
            level(&report(&comfortable, &FakeDocker::default()), id::RAM),
            Level::Warn
        );
        let tight = FakeSystem {
            memory: MemoryInfo {
                total_bytes: 1024 * 1024 * 1024,
                ..FakeSystem::default().memory
            },
            ..FakeSystem::default()
        };
        assert_eq!(
            level(&report(&tight, &FakeDocker::default()), id::RAM),
            Level::Fail
        );
    }

    #[test]
    fn disk_is_measured_where_the_install_will_write() {
        let cosy = FakeSystem {
            disk: DiskInfo {
                available_bytes: 6 * 1024 * 1024 * 1024,
                ..FakeSystem::default().disk
            },
            ..FakeSystem::default()
        };
        assert_eq!(
            level(&report(&cosy, &FakeDocker::default()), id::DISK),
            Level::Warn
        );
        let tight = FakeSystem {
            disk: DiskInfo {
                available_bytes: 4 * 1024 * 1024 * 1024,
                ..FakeSystem::default().disk
            },
            ..FakeSystem::default()
        };
        assert_eq!(
            level(&report(&tight, &FakeDocker::default()), id::DISK),
            Level::Fail
        );
    }

    #[test]
    fn no_docker_is_a_failure_and_old_compose_is_too() {
        let missing = report(
            &FakeSystem::default(),
            &FakeDocker {
                version: Err("could not run docker: not found".into()),
                ..FakeDocker::default()
            },
        );
        assert_eq!(level(&missing, id::DOCKER), Level::Fail);
        assert!(missing.failed());

        let old_compose = report(
            &FakeSystem::default(),
            &FakeDocker {
                version: Ok(DockerVersion {
                    docker: "28.0.1".into(),
                    compose: "1.29.2".into(),
                    engine: String::new(),
                }),
                ..FakeDocker::default()
            },
        );
        assert_eq!(level(&old_compose, id::DOCKER), Level::Fail);

        let old_docker = report(
            &FakeSystem::default(),
            &FakeDocker {
                version: Ok(DockerVersion {
                    docker: "23.0.6".into(),
                    compose: "2.20.0".into(),
                    engine: String::new(),
                }),
                ..FakeDocker::default()
            },
        );
        assert_eq!(level(&old_docker, id::DOCKER), Level::Warn);
    }

    #[test]
    fn podman_is_a_compose_engine_and_its_version_is_not_judged_as_docker() {
        let report = report(
            &FakeSystem::default(),
            &FakeDocker {
                version: Ok(DockerVersion {
                    docker: "5.2.2".into(),
                    compose: "2.39.1".into(),
                    engine: "podman".into(),
                }),
                ..FakeDocker::default()
            },
        );
        let found = report
            .checks
            .iter()
            .find(|check| check.id == id::DOCKER)
            .expect("docker");
        assert_eq!(found.detail, "podman 5.2.2, compose 2.39.1");
        assert_eq!(found.level, Level::Pass);
    }

    #[test]
    fn a_taken_port_is_named() {
        let system = FakeSystem {
            busy_ports: vec![443],
            ..FakeSystem::default()
        };
        let report = report(&system, &FakeDocker::default());
        assert_eq!(level(&report, id::PORTS), Level::Fail);
        let ports = report
            .checks
            .iter()
            .find(|check| check.id == id::PORTS)
            .expect("ports");
        assert!(ports.detail.contains("443"));
    }

    #[test]
    fn a_clock_that_is_wrong_is_a_failure() {
        let system = FakeSystem {
            clock: crate::fake::at(1970),
            ..FakeSystem::default()
        };
        assert_eq!(
            level(&report(&system, &FakeDocker::default()), id::CLOCK),
            Level::Fail
        );
    }

    #[test]
    fn a_name_is_checked_only_when_one_is_given() {
        let system = FakeSystem::default();
        let docker = FakeDocker::default();
        let without = report(&system, &docker);
        assert!(!without.checks.iter().any(|check| check.id == id::DNS));
        let with = run(
            &system,
            &docker,
            &CheckRequest::new("/opt/yerly-xl".into()).with_domain("xl.example.com"),
        );
        assert_eq!(level(&with, id::DNS), Level::Pass);
        assert_eq!(with.checks.len(), 8);
    }

    #[test]
    fn a_name_that_answers_nobody_is_a_failure() {
        let system = FakeSystem {
            dns: Err("no such host".into()),
            ..FakeSystem::default()
        };
        let report = run(
            &system,
            &FakeDocker::default(),
            &CheckRequest::default().with_domain("nonesuch.invalid"),
        );
        assert_eq!(level(&report, id::DNS), Level::Fail);
    }

    #[test]
    fn the_report_is_json_a_script_can_read() {
        let report = report(&FakeSystem::default(), &FakeDocker::default());
        let value = serde_json::to_value(&report).expect("json");
        assert_eq!(value["checks"][0]["id"], "os");
        assert_eq!(value["checks"][0]["level"], "pass");
        assert!(value["checks"][0]["detail"].is_string());
    }
}
