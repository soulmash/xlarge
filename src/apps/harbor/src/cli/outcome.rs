//! What a local write is recorded as, and how an update is answered.

use std::time::SystemTime;

use xlarge_harbor::writes;

use super::args::ActedAs;
use super::render::{render_rollback, render_updated};

/// Who a local write is recorded as. A fleet laptop sends `--operator` and
/// `--server`; a person at this machine is their own user on `local`.
fn identity(acted: &ActedAs) -> (String, String) {
    let operator = match &acted.operator {
        Some(name) if !name.is_empty() => name.clone(),
        _ => writes::operator_name(),
    };
    let server = match &acted.server {
        Some(name) if !name.is_empty() => name.clone(),
        _ => "local".to_string(),
    };
    (operator, server)
}

/// Append the server's own line. The laptop's fleet log is a different file.
pub(super) fn record_at(
    path: &std::path::Path,
    acted: &ActedAs,
    action: &str,
    result: &str,
) -> Result<(), xlarge_harbor::Error> {
    let (operator, server) = identity(acted);
    writes::note(path, &operator, &server, action, result, SystemTime::now())
}

/// Record a write that happened, and say so when the log could not be written.
pub(super) fn note_outcome(
    acted: &ActedAs,
    action: &str,
    result: &str,
) -> Result<(), Box<dyn std::error::Error>> {
    let path = writes::log_path()?;
    record_at(&path, acted, action, result)?;
    Ok(())
}

/// Record a write that failed, then return that failure. A log failure is
/// named in the same error, because the line is part of the write.
pub(super) fn keep_error(
    acted: &ActedAs,
    action: &str,
    error: xlarge_harbor::Error,
) -> xlarge_harbor::Error {
    let detail = error.to_string();
    match writes::log_path().and_then(|path| record_at(&path, acted, action, &detail)) {
        Ok(()) => error,
        Err(log_error) => xlarge_harbor::Error::Usage(format!(
            "{detail}; the fleet log was not written: {log_error}"
        )),
    }
}

/// Print an update and return its exit code. A rollback is not a healthy release.
pub(super) fn answered_update(
    acted: &ActedAs,
    json: bool,
    updated: xlarge_harbor::Updated,
) -> Result<u8, Box<dyn std::error::Error>> {
    let result = if updated.healthy() {
        "ok".to_string()
    } else {
        updated
            .detail
            .clone()
            .unwrap_or_else(|| "rolled back".to_string())
    };
    note_outcome(acted, "update", &result)?;
    if json {
        println!("{}", xlarge_harbor::action_json_pretty(&updated)?);
    } else {
        print!("{}", render_updated(&updated));
    }
    Ok(u8::from(!updated.healthy()))
}

/// Print a hand rollback. The exit code follows the restored stack, not
/// `Updated::healthy`, which stays false because the release was put back.
pub(super) fn answered_rollback(
    acted: &ActedAs,
    json: bool,
    updated: xlarge_harbor::Updated,
) -> Result<u8, Box<dyn std::error::Error>> {
    let failed = !updated.health.all_healthy();
    let result = if failed {
        updated
            .detail
            .clone()
            .unwrap_or_else(|| "not healthy".to_string())
    } else {
        "ok".to_string()
    };
    note_outcome(acted, "rollback", &result)?;
    if json {
        println!("{}", xlarge_harbor::action_json_pretty(&updated)?);
    } else {
        print!("{}", render_rollback(&updated));
    }
    Ok(u8::from(failed))
}
