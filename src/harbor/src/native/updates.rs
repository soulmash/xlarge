//! Update and rollback: the journal of steps, the history of updates, and a
//! resumed or rolled-back run.

use super::*;

impl Native<'_> {
    pub(super) fn update(&self, env: &Env) -> Result<serde_json::Value, Error> {
        if let Some(journal) = Journal::open(&self.places.install)? {
            return self.resume(journal, env);
        }
        let (manifest, _text) = read_signed(env, self.system)?;
        let from = read_current(&self.places.install)?;
        if manifest.version == from {
            return Err(Error::Plan(format!(
                "the stack already runs {from}, which is what this release names"
            )));
        }
        let pins = ordered(&env.next_pins)?;
        // Checksums before the backup, and before a binary is replaced.
        let bytes = fetch_all(self.fetch, &pins)?;
        let mut journal = Journal {
            kind: "native".to_string(),
            open: true,
            install_dir: self.places.install.clone(),
            from_version: from.clone(),
            to_version: manifest.version.clone(),
            backup: String::new(),
            backup_dir: env.backup_dir.clone(),
            steps: Vec::new(),
            failure: None,
        };
        self.step(&mut journal, "maintenance_on", env, |this| {
            this.maintenance(true)
        })?;
        let backup = self.step(&mut journal, "backup", env, |this| this.backup(env))?;
        journal.backup = backup.id.clone();
        journal.save()?;
        self.step(&mut journal, "verify", env, |_this| {
            backup::verify(&backup.folder(&env.backup_dir))
        })?;
        self.step(&mut journal, "swap", env, |this| {
            this.lay_down(&manifest, &pins, &bytes, env)?;
            Ok(())
        })?;
        self.step(&mut journal, "start", env, |this| this.restart())?;
        let health = self.status_report()?;
        if !health.all_healthy() {
            journal.failure = Some("not healthy. logs: xlarge logs server".to_string());
            journal.save()?;
            return self.rollback_journal(journal, env);
        }
        self.step(&mut journal, "health", env, |_| Ok(()))?;
        self.step(&mut journal, "maintenance_off", env, |this| {
            this.maintenance(false)
        })?;
        remember(&journal)?;
        journal.open = false;
        journal.save()?;
        stamped(&Updated {
            from,
            to: manifest.version,
            backup: journal.backup,
            rolled_back: false,
            detail: None,
            health,
        })
    }

    fn resume(&self, journal: Journal, env: &Env) -> Result<serde_json::Value, Error> {
        // A swap that never reached a healthy start is rolled back. Stopping
        // earlier than that did not change the binaries; the journal says so
        // and the next attempt starts clean only after it is removed.
        if journal.steps.iter().any(|step| step == "swap")
            && !journal.steps.iter().any(|step| step == "health")
        {
            return self.rollback_journal(journal, env);
        }
        Err(Error::Plan(format!(
            "an update stopped before the binaries changed ({}); remove {} to start again",
            journal.steps.last().map(String::as_str).unwrap_or("start"),
            self.places.install.join(update::JOURNAL_FILE).display()
        )))
    }

    pub(super) fn rollback(&self, env: &Env) -> Result<serde_json::Value, Error> {
        if let Some(journal) = Journal::open(&self.places.install)? {
            return self.resume(journal, env);
        }
        let record = find_record(&self.places.install, env.backup_id.as_deref())?;
        if !env.yes {
            return stamped(&RollbackPlan {
                backup: record.backup.clone(),
                from_version: record.from_version.clone(),
                to_version: record.to_version.clone(),
                steps: rollback_steps(&record),
            });
        }
        // Before the release is stopped, not after.
        backup::verify(&record.backup_dir.join(&record.backup))?;
        let journal = Journal {
            kind: "native".to_string(),
            open: true,
            install_dir: self.places.install.clone(),
            from_version: record.from_version.clone(),
            to_version: record.to_version.clone(),
            backup: record.backup.clone(),
            backup_dir: record.backup_dir.clone(),
            steps: vec!["swap".to_string()],
            failure: Some(format!("restored {}", record.backup)),
        };
        journal.save()?;
        self.rollback_journal(journal, env)
    }

    fn rollback_journal(
        &self,
        mut journal: Journal,
        env: &Env,
    ) -> Result<serde_json::Value, Error> {
        let _ = env;
        self.maintenance(true)?;
        self.stop()?;
        self.publish_version(&journal.from_version)?;
        self.restart()?;
        let folder = journal.backup_dir.join(&journal.backup);
        self.restore_folder(&folder)?;
        let health = self.status_report()?;
        if health.all_healthy() {
            self.maintenance(false)?;
        }
        let detail = journal
            .failure
            .clone()
            .unwrap_or_else(|| format!("restored {}", journal.backup));
        remember(&journal)?;
        journal.open = false;
        journal.failure = Some(detail.clone());
        journal.steps.push("rolled_back".to_string());
        journal.save()?;
        stamped(&Updated {
            from: journal.from_version,
            to: journal.to_version,
            backup: journal.backup,
            rolled_back: true,
            detail: Some(detail),
            health,
        })
    }

    fn publish_version(&self, version: &str) -> Result<(), Error> {
        let dir = self.places.install.join("versions").join(version);
        let text = std::fs::read_to_string(dir.join("pins.json")).map_err(|source| Error::Io {
            path: dir.join("pins.json"),
            source,
        })?;
        let pins: Vec<BinaryPin> = serde_json::from_str(&text)?;
        for pin in &pins {
            publish(&self.places, &dir, &pin.file_name)?;
        }
        if dir.join("release.json").is_file() {
            std::fs::copy(
                dir.join("release.json"),
                self.places.install.join("release.json"),
            )
            .map_err(|source| Error::Io {
                path: self.places.install.join("release.json"),
                source,
            })?;
        }
        install::write(
            &self.places.install.join("current"),
            &format!("{version}\n"),
            false,
        )?;
        Ok(())
    }

    fn step<T>(
        &self,
        journal: &mut Journal,
        name: &str,
        env: &Env,
        body: impl FnOnce(&Self) -> Result<T, Error>,
    ) -> Result<T, Error> {
        let _ = env;
        let value = body(self)?;
        journal.steps.push(name.to_string());
        journal.save()?;
        if halt_after(name) {
            return Err(Error::Plan(format!("stopped after {name}")));
        }
        Ok(value)
    }
}

fn rollback_steps(record: &Record) -> Vec<String> {
    vec![
        "turn maintenance on".to_string(),
        "stop the three services".to_string(),
        format!("put {}'s programs back", record.from_version),
        format!("restore {}", record.backup),
        "start the three services and turn maintenance off".to_string(),
    ]
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Journal {
    kind: String,
    open: bool,
    install_dir: PathBuf,
    from_version: String,
    to_version: String,
    backup: String,
    backup_dir: PathBuf,
    steps: Vec<String>,
    failure: Option<String>,
}

impl Journal {
    fn path(install: &Path) -> PathBuf {
        install.join(update::JOURNAL_FILE)
    }

    fn open(install: &Path) -> Result<Option<Self>, Error> {
        let path = Self::path(install);
        if !path.is_file() {
            return Ok(None);
        }
        let text = std::fs::read_to_string(&path).map_err(|source| Error::Io {
            path: path.clone(),
            source,
        })?;
        let journal: Self = serde_json::from_str(&text)?;
        if journal.kind != "native" || !journal.open {
            return Ok(None);
        }
        Ok(Some(journal))
    }

    fn save(&self) -> Result<(), Error> {
        let path = Self::path(&self.install_dir);
        let text = serde_json::to_string_pretty(self)? + "\n";
        install::write(&path, &text, false)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
struct History {
    entries: Vec<Record>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Record {
    backup: String,
    backup_dir: PathBuf,
    from_version: String,
    to_version: String,
}

fn remember(journal: &Journal) -> Result<(), Error> {
    let path = journal.install_dir.join(HISTORY_FILE);
    let mut history = if path.is_file() {
        let text = std::fs::read_to_string(&path).map_err(|source| Error::Io {
            path: path.clone(),
            source,
        })?;
        serde_json::from_str(&text)?
    } else {
        History::default()
    };
    if history.entries.first().is_some_and(|entry| {
        entry.backup == journal.backup && entry.from_version == journal.from_version
    }) {
        return Ok(());
    }
    history.entries.insert(
        0,
        Record {
            backup: journal.backup.clone(),
            backup_dir: journal.backup_dir.clone(),
            from_version: journal.from_version.clone(),
            to_version: journal.to_version.clone(),
        },
    );
    history.entries.truncate(update::ROLLBACK_KEEP);
    install::write(
        &path,
        &(serde_json::to_string_pretty(&history)? + "\n"),
        false,
    )
}

fn find_record(install: &Path, id: Option<&str>) -> Result<Record, Error> {
    let path = install.join(HISTORY_FILE);
    let text = std::fs::read_to_string(&path).map_err(|source| Error::Io {
        path: path.clone(),
        source,
    })?;
    let history: History = serde_json::from_str(&text)?;
    let record = match id {
        Some(id) => history
            .entries
            .iter()
            .find(|entry| entry.backup == id)
            .ok_or_else(|| {
                Error::Plan(format!(
                    "{id} is not one of the last {} updates",
                    update::ROLLBACK_KEEP
                ))
            })?,
        None => history
            .entries
            .first()
            .ok_or_else(|| Error::Plan("there is no update to roll back".into()))?,
    };
    Ok(record.clone())
}
