use super::*;
use crate::transport::Transport;
use serde_json::json;
use std::collections::VecDeque;
use std::sync::atomic::AtomicUsize;

mod add;
mod read;

#[test]
fn a_fleet_file_on_disk_is_reachable_and_a_missing_one_is_not() {
    let dir = std::env::temp_dir().join(format!(
        "harbor-fleet-reach-{}-{:?}",
        std::process::id(),
        std::thread::current().id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("folder");
    let path = dir.join("fleet.toml");
    assert!(!fleet_reachable(&path));
    std::fs::write(&path, "servers = []\n").expect("file");
    assert!(fleet_reachable(&path));
    std::fs::remove_dir_all(&dir).ok();
}

/// Both signatures of `content` by the test keys (spec 234).
fn test_signatures(content: &[u8]) -> Signatures {
    Signatures {
        ed25519: Some(crate::update::sign(content).1),
        mldsa: Some(crate::fake::mldsa_test_sign(
            &crate::fake::MLDSA_TEST_SEED,
            content,
        )),
    }
}

fn now() -> SystemTime {
    parse_rfc3339("2026-11-03T00:00:00Z").expect("the fixed clock")
}

fn server(name: &str) -> Server {
    Server::new(name, name)
}

fn reading(version: &str, healthy: bool, total: u64, free: u64) -> Value {
    json!({
        "harbor": version,
        "install_dir": "/opt/yerly-xl",
        "services": [{
            "service": "server",
            "state": if healthy { "running" } else { "exited" },
            "health": if healthy { "healthy" } else { "unhealthy" },
            "image": "server",
            "healthy": healthy
        }],
        "disk": {"total_bytes": total, "available_bytes": free},
        "memory": {"total_bytes": 8, "available_bytes": 4},
        "error": null
    })
}

fn with_time(mut status: Value, key: &str, time: SystemTime) -> Value {
    status
        .as_object_mut()
        .expect("status")
        .insert(key.to_string(), Value::String(stamp_rfc3339(time)));
    status
}

fn backups_at(time: SystemTime) -> Value {
    json!({
        "folder": "/var/backups/yerly-xl",
        "entries": [{
            "id": "20261102T230000Z",
            "time": stamp_rfc3339(time),
            "version": "0.1.0",
            "tenant": "acme",
            "bytes": 1,
            "files": 1
        }]
    })
}

fn no_backups() -> Value {
    json!({"folder": "/var/backups/yerly-xl", "entries": []})
}

fn recent() -> SystemTime {
    now()
        .checked_sub(Duration::from_secs(3600))
        .expect("an hour ago")
}

enum Step {
    Ok(Value),
    Err(String),
}

struct Script {
    steps: Mutex<VecDeque<Step>>,
    calls: Mutex<Vec<String>>,
}

impl Script {
    fn new(steps: Vec<Step>) -> Self {
        Self {
            steps: Mutex::new(steps.into()),
            calls: Mutex::new(Vec::new()),
        }
    }

    fn calls(&self) -> Vec<String> {
        self.calls
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .clone()
    }
}

impl Transport for Script {
    fn run(&self, action: &str, _args: &[&str]) -> Result<Value, Error> {
        self.calls
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .push(action.to_string());
        match self
            .steps
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .pop_front()
        {
            Some(Step::Ok(value)) => Ok(value),
            Some(Step::Err(detail)) => Err(Error::Ssh(detail)),
            None => Err(Error::Usage(format!("no answer was recorded for {action}"))),
        }
    }
}

fn arc(script: Script) -> Arc<dyn Transport + Send + Sync> {
    Arc::new(script)
}

fn row_of(script: Script, thresholds: Thresholds) -> (Row, Arc<Script>) {
    let script = Arc::new(script);
    let transport: Arc<dyn Transport + Send + Sync> = Arc::clone(&script) as _;
    let overview = read_fleet(
        &[server("lab")],
        &[transport],
        thresholds,
        now(),
        ReadBudget {
            at_once: 8,
            each: Duration::from_secs(2),
        },
    );
    (overview.servers.into_iter().next().expect("a row"), script)
}

struct MemCopy {
    sent: Mutex<Vec<(String, String, Vec<u8>)>>,
}

impl RemoteCopy for MemCopy {
    fn send(&self, host: &str, remote_path: &str, bytes: &[u8]) -> Result<(), Error> {
        self.sent
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .push((host.to_string(), remote_path.to_string(), bytes.to_vec()));
        Ok(())
    }
}

fn signed_test() -> SignedBinary {
    SignedBinary {
        bytes: b"test".to_vec(),
        signatures: test_signatures(b"test"),
        keys: crate::fake::release_keys(),
    }
}

#[test]
fn the_defaults_are_the_specs_and_a_short_file_keeps_them() {
    assert_eq!(Thresholds::default().disk_percent, 85);
    assert_eq!(Thresholds::default().backup_hours, 26);
    assert_eq!(Thresholds::default().certificate_days, 14);
    assert_eq!(Thresholds::default().update_days, 14);
    assert_eq!(ReadBudget::default().at_once, 8);
    assert_eq!(ReadBudget::default().each, Duration::from_secs(10));
    let file: FleetFile =
        toml::from_str("[[servers]]\nname = \"lab\"\nhost = \"ops@lab\"\n").expect("toml");
    assert_eq!(file.thresholds, Thresholds::default());
    assert_eq!(file.servers[0].host, "ops@lab");
    assert!(!file.servers[0].canary);
    assert!(file.servers[0].group.is_none());
}

#[test]
fn the_file_round_trips_and_a_missing_file_is_empty() {
    let dir = std::env::temp_dir().join(format!("xlarge-fleet-file-{}", std::process::id()));
    drop(std::fs::remove_dir_all(&dir));
    let path = dir.join("fleet.toml");
    let loaded = load(&path).expect("missing");
    assert!(loaded.servers.is_empty());
    let mut file = FleetFile {
        thresholds: Thresholds {
            backup_hours: 1,
            ..Thresholds::default()
        },
        ..FleetFile::default()
    };
    file.servers.push(Server {
        group: Some("test".into()),
        canary: true,
        ..Server::new("lab", "lab")
    });
    save(&path, &file).expect("save");
    let text = std::fs::read_to_string(&path).expect("text");
    assert!(text.contains("disk_percent = 85"));
    assert!(text.contains("backup_hours = 1"));
    assert!(text.contains("[[servers]]"));
    assert_eq!(load(&path).expect("load"), file);
    drop(std::fs::remove_dir_all(&dir));
}

#[test]
fn a_bad_fleet_file_is_refused() {
    assert!(toml::from_str::<FleetFile>("surprise = true").is_err());
    let path = std::env::temp_dir().join(format!("xlarge-fleet-bad-{}.toml", std::process::id()));
    std::fs::write(&path, "surprise = true\n").expect("write");
    assert!(matches!(load(&path), Err(Error::Fleet(_))));
    drop(std::fs::remove_file(&path));
}

#[test]
fn skew_allows_only_status_and_update() {
    assert!(action_allowed(VERSION, "backup_list"));
    assert!(action_allowed("2026.11.1", "logs"));
    assert!(!action_allowed("2026.10.0", "backup_list"));
    assert!(!action_allowed("2026.10.0", "logs"));
    assert!(!action_allowed("2026.10.0", "check"));
    assert!(!action_allowed("2026.10.0", "install"));
    assert!(!action_allowed("2026.10.0", "restore"));
    assert!(action_allowed("2026.10.0", "status"));
    assert!(action_allowed("2026.10.0", "update"));
    assert!(!action_allowed("not-a-version", "backup"));
}
