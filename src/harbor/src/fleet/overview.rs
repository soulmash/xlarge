//! What a fleet read found: the rows, the exit code, and the text a person reads.

use super::*;

/// Why a row is red. The JSON uses these names.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Red {
    /// A service is not healthy, or the stack could not be read.
    Health,
    /// Used disk is over the threshold.
    Disk,
    /// The newest backup is older than the threshold, or there is none.
    Backup,
    /// The certificate has less than the threshold left.
    Certificate,
    /// An update has been waiting longer than the threshold.
    Update,
}

impl Red {
    /// The word the screen and the JSON use.
    pub fn as_str(self) -> &'static str {
        match self {
            Red::Health => "health",
            Red::Disk => "disk",
            Red::Backup => "backup",
            Red::Certificate => "certificate",
            Red::Update => "update",
        }
    }
}

/// One server as `fleet status` and `fleet check` print it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Row {
    /// The name from the fleet file.
    pub name: String,
    /// The SSH destination.
    pub host: String,
    /// The group, when the file has one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub group: Option<String>,
    /// The canary flag from the file.
    pub canary: bool,
    /// Whether the read came back within the budget.
    pub reachable: bool,
    /// The SSH error, or the timeout, when [`Self::reachable`] is false.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    /// The remote Harbor version.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    /// Year and month differ, so only status and update may run.
    pub skew: bool,
    /// `green` or `red`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub health: Option<String>,
    /// Used disk, in percent, rounded down.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub disk_percent: Option<u8>,
    /// Whole hours since the newest backup.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub backup_age_hours: Option<u64>,
    /// The backup list was read and it was empty, or its time could not be read.
    pub backup_missing: bool,
    /// Whole days until the certificate expires. Zero when it already has.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub certificate_days: Option<u64>,
    /// Whole days an update has been waiting.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub update_waiting_days: Option<u64>,
    /// The red rules that fired, in the order the spec lists them.
    pub red: Vec<Red>,
    /// [`UPDATE_HARBOR`] when the versions do not share a month.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

/// Every server, in the fleet file's order.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Overview {
    /// One row per server.
    pub servers: Vec<Row>,
}

/// `0` when every server is green, `1` when any row is red, `2` when any
/// server is unreachable. Unreachable wins when a row is also red: a cron
/// job cannot treat a fleet it could not see as merely unhealthy.
#[must_use]
pub fn check_exit(overview: &Overview) -> u8 {
    if overview.servers.iter().any(|row| !row.reachable) {
        2
    } else if overview.servers.iter().any(|row| !row.red.is_empty()) {
        1
    } else {
        0
    }
}

/// The overview as a person reads it.
pub fn render(overview: &Overview) -> String {
    if overview.servers.is_empty() {
        return "no servers\n".to_string();
    }
    let mut out = String::new();
    for row in &overview.servers {
        out.push_str(&row.name);
        if !row.reachable {
            out.push_str("  unreachable: ");
            out.push_str(row.error.as_deref().unwrap_or("no answer"));
            out.push('\n');
            continue;
        }
        if row.red.is_empty() {
            out.push_str("  green");
        } else {
            out.push_str("  RED");
            for rule in &row.red {
                out.push(' ');
                out.push_str(rule.as_str());
            }
        }
        if let Some(note) = &row.note {
            out.push_str("  ");
            out.push_str(note);
        }
        if let Some(percent) = row.disk_percent {
            out.push_str(&format!("  disk {percent}%"));
        }
        if !row.skew {
            if let Some(hours) = row.backup_age_hours {
                out.push_str(&format!("  backup {hours}h"));
            } else if row.backup_missing {
                out.push_str("  backup none");
            }
        }
        if let Some(days) = row.certificate_days {
            out.push_str(&format!("  certificate {days}d"));
        }
        if let Some(days) = row.update_waiting_days {
            out.push_str(&format!("  update waiting {days}d"));
        }
        if let Some(version) = &row.version {
            out.push_str(&format!("  Harbor {version}"));
        }
        out.push('\n');
    }
    out
}
