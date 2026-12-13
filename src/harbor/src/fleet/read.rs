//! Reading every server at once, within the budget, and the red rules.

use super::*;

/// How many reads run at once, and how long each one is given.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReadBudget {
    /// At most this many servers are inside a read at once.
    pub at_once: usize,
    /// A server that has not answered in this time is unreachable.
    pub each: Duration,
}

impl Default for ReadBudget {
    fn default() -> Self {
        Self {
            at_once: AT_ONCE,
            each: EACH,
        }
    }
}

/// Read every server. `transports[i]` is how `servers[i]` is asked.
///
/// At most `budget.at_once` reads are inside a transport call at once. A
/// read that passes `budget.each` is abandoned: its row says unreachable and
/// its slot is given to the next server, so one hang cannot hold the rest.
/// The abandoned call itself is not killed (a transport has no cancel); it
/// is not waited on.
pub fn read_fleet(
    servers: &[Server],
    transports: &[Arc<dyn Transport + Send + Sync>],
    thresholds: Thresholds,
    now: SystemTime,
    budget: ReadBudget,
) -> Overview {
    if servers.len() != transports.len() {
        return Overview {
            servers: servers
                .iter()
                .map(|server| {
                    unreachable_row(
                        server,
                        "the fleet was given the wrong number of connections".into(),
                    )
                })
                .collect(),
        };
    }
    let n = servers.len();
    if n == 0 {
        return Overview {
            servers: Vec::new(),
        };
    }
    let gate = Arc::new(Gate::new(budget.at_once));
    let (tx, rx) = std::sync::mpsc::sync_channel(n);
    let mut jobs = Vec::with_capacity(n);
    let mut handles = Vec::with_capacity(n);
    for (index, server) in servers.iter().enumerate() {
        let job = Arc::new(Job {
            started: Mutex::new(None),
            done: AtomicBool::new(false),
            slot: SharedSlot {
                gate: Arc::clone(&gate),
                held: AtomicBool::new(false),
            },
        });
        let job_for_thread = Arc::clone(&job);
        let server = server.clone();
        let transport = Arc::clone(&transports[index]);
        let tx = tx.clone();
        let handle = thread::spawn(move || {
            job_for_thread.slot.acquire();
            let _guard = Release(&job_for_thread.slot);
            {
                let mut started = job_for_thread
                    .started
                    .lock()
                    .unwrap_or_else(|error| error.into_inner());
                *started = Some(Instant::now());
            }
            let row = read_one(&server, transport.as_ref(), thresholds, now);
            job_for_thread.done.store(true, Ordering::SeqCst);
            drop(_guard);
            // The overview may already have recorded a timeout and dropped
            // its end of the channel.
            drop(tx.send((index, row)));
        });
        jobs.push(job);
        handles.push(handle);
    }
    drop(tx);

    let mut rows: Vec<Option<Row>> = vec![None; n];
    let opened = Instant::now();
    let safety = budget
        .each
        .saturating_mul(u32::try_from(n).unwrap_or(u32::MAX))
        .saturating_add(budget.each);
    loop {
        if rows.iter().all(Option::is_some) {
            break;
        }
        if opened.elapsed() > safety {
            for (index, row) in rows.iter_mut().enumerate() {
                if row.is_none() {
                    jobs[index].slot.release();
                    *row = Some(unreachable_row(&servers[index], timeout_text(budget.each)));
                }
            }
            break;
        }
        match rx.recv_timeout(next_wait(&jobs, budget.each)) {
            Ok((index, row)) => rows[index] = Some(row),
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                for (index, job) in jobs.iter().enumerate() {
                    if rows[index].is_some() || job.done.load(Ordering::SeqCst) {
                        continue;
                    }
                    let started = *job
                        .started
                        .lock()
                        .unwrap_or_else(|error| error.into_inner());
                    let overdue = started.is_some_and(|start| {
                        Instant::now().saturating_duration_since(start) > budget.each
                    });
                    if overdue {
                        job.slot.release();
                        if rows[index].is_none() && !job.done.load(Ordering::SeqCst) {
                            rows[index] =
                                Some(unreachable_row(&servers[index], timeout_text(budget.each)));
                        }
                    }
                }
            }
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
                for (index, row) in rows.iter_mut().enumerate() {
                    if row.is_none() {
                        *row = Some(unreachable_row(&servers[index], "the read stopped".into()));
                    }
                }
                break;
            }
        }
    }
    for (handle, job) in handles.into_iter().zip(jobs) {
        if job.done.load(Ordering::SeqCst) {
            // The row is already stored. Joining only waits for that worker
            // to leave; a panic there is a bug in this process, and the
            // channel may already have its message.
            drop(handle.join());
        }
    }
    Overview {
        servers: rows.into_iter().flatten().collect(),
    }
}

fn timeout_text(each: Duration) -> String {
    let ms = each.as_millis();
    if ms.is_multiple_of(1000) {
        format!("timed out after {}s", ms / 1000)
    } else {
        format!("timed out after {ms}ms")
    }
}

fn next_wait(jobs: &[Arc<Job>], each: Duration) -> Duration {
    let mut wait = Duration::from_millis(50);
    for job in jobs {
        if job.done.load(Ordering::SeqCst) {
            continue;
        }
        let started = *job
            .started
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        if let Some(start) = started {
            let due = each.saturating_sub(Instant::now().saturating_duration_since(start));
            if due < wait {
                wait = due;
            }
        }
    }
    if wait.is_zero() {
        Duration::from_millis(1)
    } else {
        wait
    }
}

/// The count of free read slots. Not held across a server read.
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

struct SharedSlot {
    gate: Arc<Gate>,
    held: AtomicBool,
}

impl SharedSlot {
    fn acquire(&self) {
        self.gate.acquire();
        self.held.store(true, Ordering::SeqCst);
    }

    fn release(&self) {
        if self.held.swap(false, Ordering::SeqCst) {
            self.gate.release();
        }
    }
}

struct Release<'a>(&'a SharedSlot);

impl Drop for Release<'_> {
    fn drop(&mut self) {
        self.0.release();
    }
}

struct Job {
    started: Mutex<Option<Instant>>,
    done: AtomicBool,
    slot: SharedSlot,
}

fn read_one(
    server: &Server,
    transport: &dyn Transport,
    thresholds: Thresholds,
    now: SystemTime,
) -> Row {
    let status = match transport.run("status", &[]) {
        Ok(value) => value,
        Err(error) => return unreachable_row(server, error_text(&error)),
    };
    let version = status
        .get("harbor")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let skew = !action_allowed(&version, "backup_list");
    let report = serde_json::from_value::<StatusReport>(status.clone()).ok();
    let (health_green, disk_percent, disk_red) = match &report {
        Some(report) => {
            let percent = disk_percent(&report.disk);
            let over = disk_over(&report.disk, thresholds.disk_percent);
            (report.all_healthy(), Some(percent), over)
        }
        None => (false, None, true),
    };

    let mut backup_age = None;
    let mut backup_missing = false;
    let mut backup_red = false;
    if !skew {
        match transport.run("backup_list", &[]) {
            Ok(value) => match newest_backup(&value) {
                Ok(Some(taken)) => {
                    let age = now.duration_since(taken).unwrap_or(Duration::ZERO);
                    backup_age = Some(age);
                    backup_red = age > hours(thresholds.backup_hours);
                }
                Ok(None) => {
                    backup_missing = true;
                    backup_red = true;
                }
                Err(()) => {
                    backup_missing = true;
                    backup_red = true;
                }
            },
            Err(error) => return unreachable_row(server, error_text(&error)),
        }
    }

    let (certificate_days, certificate_red) = match optional_time(&status, "certificate_expires") {
        Ok(None) => (None, false),
        Ok(Some(expires)) => match expires.duration_since(now) {
            Ok(remaining) => (
                Some(whole_days(remaining)),
                remaining < days(thresholds.certificate_days),
            ),
            // Already expired. Zero days left, and that is red.
            Err(_) => (Some(0), true),
        },
        Err(()) => (None, true),
    };

    let (update_days, update_red) = match optional_time(&status, "update_waiting_since") {
        Ok(None) => (None, false),
        Ok(Some(since)) => {
            let waiting = now.duration_since(since).unwrap_or(Duration::ZERO);
            let is_red = now
                .duration_since(since)
                .is_ok_and(|age| age > days(thresholds.update_days));
            (Some(whole_days(waiting)), is_red)
        }
        Err(()) => (None, true),
    };

    let mut red = Vec::new();
    if !health_green {
        red.push(Red::Health);
    }
    if disk_red {
        red.push(Red::Disk);
    }
    if backup_red {
        red.push(Red::Backup);
    }
    if certificate_red {
        red.push(Red::Certificate);
    }
    if update_red {
        red.push(Red::Update);
    }

    Row {
        name: server.name.clone(),
        host: server.host.clone(),
        group: server.group.clone(),
        canary: server.canary,
        reachable: true,
        error: None,
        version: Some(version),
        skew,
        health: Some(if health_green { "green" } else { "red" }.to_string()),
        disk_percent,
        backup_age_hours: backup_age.map(whole_hours),
        backup_missing,
        certificate_days,
        update_waiting_days: update_days,
        red,
        note: skew.then(|| UPDATE_HARBOR.to_string()),
    }
}

fn unreachable_row(server: &Server, error: String) -> Row {
    Row {
        name: server.name.clone(),
        host: server.host.clone(),
        group: server.group.clone(),
        canary: server.canary,
        reachable: false,
        error: Some(error),
        version: None,
        skew: false,
        health: None,
        disk_percent: None,
        backup_age_hours: None,
        backup_missing: false,
        certificate_days: None,
        update_waiting_days: None,
        red: Vec::new(),
        note: None,
    }
}

fn error_text(error: &Error) -> String {
    match error {
        Error::Ssh(detail) => detail.clone(),
        other => other.to_string(),
    }
}

fn disk_percent(disk: &crate::system::DiskInfo) -> u8 {
    if disk.total_bytes == 0 {
        return 100;
    }
    let used = disk.total_bytes.saturating_sub(disk.available_bytes);
    let percent = u128::from(used) * 100 / u128::from(disk.total_bytes);
    u8::try_from(percent).unwrap_or(100)
}

fn disk_over(disk: &crate::system::DiskInfo, percent: u8) -> bool {
    if disk.total_bytes == 0 {
        return true;
    }
    let used = disk.total_bytes.saturating_sub(disk.available_bytes);
    u128::from(used) * 100 > u128::from(percent) * u128::from(disk.total_bytes)
}

pub(super) fn hours(count: u64) -> Duration {
    Duration::from_secs(count.saturating_mul(3600))
}

pub(super) fn days(count: u64) -> Duration {
    Duration::from_secs(count.saturating_mul(86_400))
}

fn whole_hours(age: Duration) -> u64 {
    age.as_secs() / 3600
}

fn whole_days(age: Duration) -> u64 {
    age.as_secs() / 86_400
}

fn optional_time(status: &Value, key: &str) -> Result<Option<SystemTime>, ()> {
    match status.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(text)) => parse_rfc3339(text).map(Some).ok_or(()),
        Some(_) => Err(()),
    }
}

fn newest_backup(value: &Value) -> Result<Option<SystemTime>, ()> {
    let entries = value.get("entries").and_then(Value::as_array).ok_or(())?;
    let Some(entry) = entries.first() else {
        return Ok(None);
    };
    if let Some(text) = entry.get("time").and_then(Value::as_str)
        && let Some(time) = parse_rfc3339(text)
    {
        return Ok(Some(time));
    }
    if let Some(id) = entry.get("id").and_then(Value::as_str)
        && let Some(time) = parse_backup_id(id)
    {
        return Ok(Some(time));
    }
    Err(())
}

pub(super) fn parse_rfc3339(text: &str) -> Option<SystemTime> {
    DateTime::parse_from_rfc3339(text)
        .ok()
        .map(|time| SystemTime::from(time.with_timezone(&Utc)))
}

fn parse_backup_id(id: &str) -> Option<SystemTime> {
    NaiveDateTime::parse_from_str(id, "%Y%m%dT%H%M%SZ")
        .ok()
        .map(|time| SystemTime::from(time.and_utc()))
}

/// `time` as a UTC timestamp with a `Z`, so a later parse reads the same second.
#[cfg(test)]
pub(super) fn stamp_rfc3339(time: SystemTime) -> String {
    let utc: DateTime<Utc> = time.into();
    utc.to_rfc3339_opts(chrono::SecondsFormat::Secs, true)
}
