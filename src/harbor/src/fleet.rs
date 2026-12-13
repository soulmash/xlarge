//! The fleet file and the readings over it (spec 172, task 2).
//!
//! `fleet.toml` lives at `~/.config/xlarge/fleet.toml` on Linux and on macOS
//! (the same path, not the platform's application-support folder). `add` asks
//! the server through a [`Transport`]: the CLI passes [`crate::Ssh`]. A missing
//! Harbor is copied only after a yes, and only after spec 147's signature
//! check has accepted the bytes. `status` and `check` read every server at
//! once, at most eight, and give up on one after ten seconds so a server that
//! does not answer cannot hold the screen.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread;
use std::time::{Duration, Instant, SystemTime};

use chrono::{DateTime, NaiveDateTime, Utc};
use serde::Serialize;
use serde_json::Value;

use crate::Error;
use crate::signature::{self, ReleaseKeys, Signatures};
use crate::status::StatusReport;
use crate::transport::{self, Program, Transport, VERSION, shares_release};

mod add;
mod overview;
mod read;
#[cfg(test)]
mod tests;

pub use add::{
    AddResult, RemoteCopy, ScpCopy, SignedBinary, add_server, added_line, check_host, check_name,
    offer_line, place_signed, scp_argv, signed_beside,
};
pub use overview::{Overview, Red, Row, check_exit, render};
pub use read::{ReadBudget, read_fleet};
#[cfg(test)]
use read::{days, hours, parse_rfc3339, stamp_rfc3339};

/// How many servers are read at once when nothing else is said.
pub const AT_ONCE: usize = 8;

/// How long one server's read may take before it is unreachable.
pub const EACH: Duration = Duration::from_secs(10);

/// Where a copied Harbor is placed. The same path the nightly backup runs.
pub const REMOTE_HARBOR: &str = "/usr/local/bin/xlarge";

/// The line a skewed server shows. Only `status` and `update` may run there.
pub const UPDATE_HARBOR: &str = "update Harbor there";

/// Disk, backup, certificate and update limits. The file carries them; these
/// are the values a missing key gets (spec 172).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Thresholds {
    /// Used disk above this percent is red. Over the number, not equal to it.
    #[serde(default = "default_disk_percent")]
    pub disk_percent: u8,
    /// A newest backup older than this many hours is red.
    #[serde(default = "default_backup_hours")]
    pub backup_hours: u64,
    /// A certificate with less than this many days left is red.
    #[serde(default = "default_certificate_days")]
    pub certificate_days: u64,
    /// An update that has been waiting longer than this many days is red.
    #[serde(default = "default_update_days")]
    pub update_days: u64,
}

fn default_disk_percent() -> u8 {
    85
}

fn default_backup_hours() -> u64 {
    26
}

fn default_certificate_days() -> u64 {
    14
}

fn default_update_days() -> u64 {
    14
}

impl Default for Thresholds {
    fn default() -> Self {
        Self {
            disk_percent: default_disk_percent(),
            backup_hours: default_backup_hours(),
            certificate_days: default_certificate_days(),
            update_days: default_update_days(),
        }
    }
}

/// One server in the fleet file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Server {
    /// The name the overview prints. Unique in the file.
    pub name: String,
    /// An OpenSSH destination. An alias from `~/.ssh/config` is the intended
    /// use, so the port and the key stay OpenSSH's.
    pub host: String,
    /// `live` or `test`, when the operator set one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group: Option<String>,
    /// Updated first when the fleet rolls an update through.
    #[serde(default)]
    pub canary: bool,
}

impl Server {
    /// A server with no group and the canary flag off.
    pub fn new(name: impl Into<String>, host: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            host: host.into(),
            group: None,
            canary: false,
        }
    }
}

/// `fleet.toml`: the thresholds and the servers.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FleetFile {
    /// Red rules. Missing keys keep [`Thresholds::default`].
    #[serde(default)]
    pub thresholds: Thresholds,
    /// The order the overview prints.
    #[serde(default)]
    pub servers: Vec<Server>,
}

/// Whether spec 172's fleet file is on disk. The Filo tab is drawn only then.
pub fn fleet_reachable(path: &Path) -> bool {
    path.is_file()
}

/// `~/.config/xlarge/fleet.toml`. macOS uses this path too.
pub fn fleet_path() -> Result<PathBuf, Error> {
    let home = std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .ok_or_else(|| {
            Error::Usage("there is no home directory, so the fleet file has nowhere to go".into())
        })?;
    Ok(PathBuf::from(home)
        .join(".config")
        .join("xlarge")
        .join("fleet.toml"))
}

/// Read the fleet file. A missing file is an empty fleet, not an error.
pub fn load(path: &Path) -> Result<FleetFile, Error> {
    if !path.exists() {
        return Ok(FleetFile::default());
    }
    let text = std::fs::read_to_string(path).map_err(|source| Error::Io {
        path: path.to_path_buf(),
        source,
    })?;
    if text.trim().is_empty() {
        return Ok(FleetFile::default());
    }
    toml::from_str(&text).map_err(|error| Error::Fleet(error.to_string()))
}

/// Write the fleet file, creating the folder when it is not there yet.
pub fn save(path: &Path, file: &FleetFile) -> Result<(), Error> {
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent).map_err(|source| Error::Io {
            path: parent.to_path_buf(),
            source,
        })?;
    }
    let text = toml::to_string_pretty(file).map_err(|error| Error::Fleet(error.to_string()))?;
    std::fs::write(path, text).map_err(|source| Error::Io {
        path: path.to_path_buf(),
        source,
    })
}

/// Whether `action` may run on a server whose Harbor reports `remote`.
///
/// The year and the month must match ([`shares_release`]). Otherwise only
/// `status` and `update` run, so a newer fleet does not ask an older Harbor
/// for a shape it does not have.
pub fn action_allowed(remote: &str, action: &str) -> bool {
    shares_release(VERSION, remote) || matches!(action, "status" | "update")
}
