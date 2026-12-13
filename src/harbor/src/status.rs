//! What the stack is doing now: each service's health, the disk, the memory.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::docker::Docker;
use crate::system::{DiskInfo, MemoryInfo, System};

/// One service of the stack as the status screen shows it.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ServiceStatus {
    /// The service's name in `compose.yml`.
    pub service: String,
    /// `running`, `exited`, `created` …
    pub state: String,
    /// `healthy`, `starting`, `unhealthy`, or nothing when no healthcheck.
    pub health: Option<String>,
    /// The image it was started from.
    pub image: String,
    /// Whether this service is doing its job right now.
    pub healthy: bool,
}

/// Everything the status screen shows.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct StatusReport {
    /// The folder whose `compose.yml` was read.
    pub install_dir: PathBuf,
    /// One row per service.
    pub services: Vec<ServiceStatus>,
    /// Room on the install folder's filesystem.
    pub disk: DiskInfo,
    /// The machine's memory.
    pub memory: MemoryInfo,
    /// How busy the processors are, from 0 to 100. The home screen draws
    /// this same number. JSON written before this field reads as 0.
    #[serde(default)]
    pub cpu_percent: u8,
    /// Why the services could not be read, when they could not.
    pub error: Option<String>,
}

impl StatusReport {
    /// Whether every service is healthy and nothing was left unread.
    pub fn all_healthy(&self) -> bool {
        self.error.is_none()
            && !self.services.is_empty()
            && self.services.iter().all(|service| service.healthy)
    }

    /// The services not doing their job, for a line that names them.
    pub fn unhealthy(&self) -> Vec<&ServiceStatus> {
        self.services
            .iter()
            .filter(|service| !service.healthy)
            .collect()
    }
}

/// Read the stack. Nothing here changes it.
pub fn run(docker: &dyn Docker, system: &dyn System, install_dir: &Path) -> StatusReport {
    let (services, error) = match docker.containers(install_dir) {
        Ok(containers) => (
            containers
                .into_iter()
                .map(|container| {
                    let healthy = is_healthy(&container.state, container.health.as_deref());
                    ServiceStatus {
                        service: container.service,
                        state: container.state,
                        health: container.health,
                        image: container.image,
                        healthy,
                    }
                })
                .collect(),
            None,
        ),
        Err(error) => (Vec::new(), Some(error)),
    };
    StatusReport {
        install_dir: install_dir.to_path_buf(),
        services,
        disk: system.disk(install_dir),
        memory: system.memory(),
        cpu_percent: system.cpu_percent(),
        error,
    }
}

fn is_healthy(state: &str, health: Option<&str>) -> bool {
    state == "running" && !matches!(health, Some("unhealthy" | "starting"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::docker::ContainerHealth;
    use crate::fake::{FakeDocker, FakeSystem};

    #[test]
    fn every_service_answered_healthy() {
        let report = run(
            &FakeDocker::default(),
            &FakeSystem::default(),
            Path::new("/opt/yerly-xl"),
        );
        assert!(report.all_healthy());
        assert_eq!(report.services.len(), 3);
        assert!(report.services.iter().all(|service| service.healthy));
        assert!(report.error.is_none());
        assert_eq!(report.disk.available_bytes, 50 * 1024 * 1024 * 1024);
    }

    #[test]
    fn an_unhealthy_service_is_named_and_the_rest_still_show() {
        let docker = FakeDocker {
            containers: Ok(vec![
                ContainerHealth {
                    service: "database".into(),
                    state: "running".into(),
                    health: Some("healthy".into()),
                    image: "surrealdb@sha256:aa".into(),
                },
                ContainerHealth {
                    service: "server".into(),
                    state: "running".into(),
                    health: Some("starting".into()),
                    image: "server@sha256:bb".into(),
                },
            ]),
            ..FakeDocker::default()
        };
        let report = run(&docker, &FakeSystem::default(), Path::new("/opt/yerly-xl"));
        assert!(!report.all_healthy());
        let unhealthy = report.unhealthy();
        assert_eq!(unhealthy.len(), 1);
        assert_eq!(unhealthy[0].service, "server");
    }

    #[test]
    fn a_container_that_exited_is_not_healthy() {
        let docker = FakeDocker {
            containers: Ok(vec![ContainerHealth {
                service: "caddy".into(),
                state: "exited".into(),
                health: None,
                image: "caddy@sha256:cc".into(),
            }]),
            ..FakeDocker::default()
        };
        let report = run(&docker, &FakeSystem::default(), Path::new("/opt/yerly-xl"));
        assert!(!report.all_healthy());
    }

    #[test]
    fn docker_unread_is_said_not_hidden() {
        let docker = FakeDocker {
            containers: Err("no such file: compose.yml".into()),
            ..FakeDocker::default()
        };
        let report = run(&docker, &FakeSystem::default(), Path::new("/opt/yerly-xl"));
        assert_eq!(report.error.as_deref(), Some("no such file: compose.yml"));
        assert!(report.services.is_empty());
        assert!(!report.all_healthy());
    }

    #[test]
    fn the_report_is_json_a_script_can_read() {
        let report = run(
            &FakeDocker::default(),
            &FakeSystem::default(),
            Path::new("/opt/yerly-xl"),
        );
        let value = serde_json::to_value(&report).expect("json");
        assert_eq!(value["services"][0]["service"], "database");
        assert_eq!(value["services"][0]["healthy"], true);
        assert!(value["memory"]["total_bytes"].is_number());
    }
}
