//! Plan, then approval, then apply (spec 182, task 10; ADR 0049 §6).
//!
//! A write returns a plan and changes nothing. `apply` with that plan's id
//! changes the machine only when the call carries an approval: the word
//! `yes`, or the token the person gave for that one plan. A plan expires
//! after fifteen minutes. It is bound to the status it was made on.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use chrono::{DateTime, SecondsFormat, Utc};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::Error;
use crate::plan::Language;
use crate::strings;

/// How long a plan may be applied. After this, it is made again.
pub const EXPIRY: Duration = Duration::from_secs(15 * 60);

/// One plan an agent can ask to apply. The token the person gave is not in
/// this value: it stays on the desk.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Plan {
    /// The id `apply` is called with.
    pub id: String,
    /// The action the plan will run.
    pub action: String,
    /// What will happen, in order.
    pub steps: Vec<String>,
    /// What changes on the machine.
    pub changes: String,
    /// How the change can be undone.
    pub undo: String,
    /// What the change can cost.
    pub risk: String,
    /// The status this plan was made on.
    pub fingerprint: String,
    /// When the plan stops being applicable, UTC.
    pub expires: String,
}

/// What a person presented with `apply`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Presented<'a> {
    /// A person's yes, or `--yes` on the command line.
    Yes,
    /// The token the person gave for this one plan.
    Token(&'a str),
}

/// Why `apply` did not run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    /// No plan has that id.
    Missing,
    /// The call named a plan and no approval.
    NoApproval,
    /// The token is not the one bound to this plan.
    WrongToken,
    /// The plan is older than [`EXPIRY`].
    Expired,
    /// Status changed since the plan was made.
    Stale,
}

impl Refusal {
    /// The i18n code for this refusal.
    pub fn code(self) -> &'static str {
        match self {
            Refusal::Missing => "harbor.plan.missing",
            Refusal::NoApproval => "harbor.plan.no_approval",
            Refusal::WrongToken => "harbor.plan.wrong_token",
            Refusal::Expired => "harbor.plan.expired",
            Refusal::Stale => "harbor.plan.stale",
        }
    }

    /// The sentence a person reads.
    pub fn say(self, language: Language) -> String {
        strings::say(language, self.code(), &[])
    }
}

/// The plans this process is holding. Nothing is written until `take` says so.
#[derive(Debug, Default)]
pub struct Desk {
    next: u64,
    plans: BTreeMap<String, Stored>,
}

#[derive(Debug, Clone)]
struct Stored {
    plan: Plan,
    made: SystemTime,
    token: Option<String>,
}

/// The fields a new plan is built from. The desk names it and stamps the time.
pub struct Offer {
    /// The action `apply` will run.
    pub action: String,
    /// What will happen, in order.
    pub steps: Vec<String>,
    /// What changes.
    pub changes: String,
    /// How it can be undone.
    pub undo: String,
    /// What it can cost.
    pub risk: String,
    /// The status fingerprint the plan is bound to.
    pub fingerprint: String,
    /// The token the person gave, when they gave one.
    pub token: Option<String>,
}

impl Desk {
    /// Remember a plan. An empty token is no token.
    pub fn offer(&mut self, offer: Offer, now: SystemTime) -> Result<Plan, Error> {
        let token = match offer.token {
            Some(token) => Some(check_token(&token)?),
            None => None,
        };
        self.next += 1;
        let secs = now
            .duration_since(SystemTime::UNIX_EPOCH)
            .map(|age| age.as_secs())
            .unwrap_or(0);
        let id = format!("plan-{secs}-{}", self.next);
        let expires_at = now.checked_add(EXPIRY).unwrap_or(now);
        let plan = Plan {
            id: id.clone(),
            action: offer.action,
            steps: offer.steps,
            changes: offer.changes,
            undo: offer.undo,
            risk: offer.risk,
            fingerprint: offer.fingerprint,
            expires: stamp_time(expires_at),
        };
        self.plans.insert(
            id,
            Stored {
                plan: plan.clone(),
                made: now,
                token,
            },
        );
        Ok(plan)
    }

    /// Take a plan off the desk when the approval, the age and the status all
    /// hold. A missing approval or a wrong token leaves the plan where it is.
    /// An expired or a stale plan is dropped, so a later yes cannot run it.
    pub fn take(
        &mut self,
        id: &str,
        now: SystemTime,
        fingerprint: &str,
        approval: Option<Presented<'_>>,
    ) -> Result<Plan, Refusal> {
        let Some(stored) = self.plans.get(id) else {
            return Err(Refusal::Missing);
        };
        let Some(approval) = approval else {
            return Err(Refusal::NoApproval);
        };
        match approval {
            Presented::Yes => {}
            Presented::Token(token) => {
                if stored.token.as_deref() != Some(token) {
                    return Err(Refusal::WrongToken);
                }
            }
        }
        let age = now.duration_since(stored.made).unwrap_or(Duration::ZERO);
        if age > EXPIRY {
            self.plans.remove(id);
            return Err(Refusal::Expired);
        }
        if stored.plan.fingerprint != fingerprint {
            self.plans.remove(id);
            return Err(Refusal::Stale);
        }
        match self.plans.remove(id) {
            Some(stored) => Ok(stored.plan),
            None => Err(Refusal::Missing),
        }
    }
}

/// `yes` wins. A token is the other approval. Anything else is no approval.
pub fn presented<'a>(approval: Option<&'a str>, token: Option<&'a str>) -> Option<Presented<'a>> {
    if approval.is_some_and(|word| word.trim() == "yes") {
        return Some(Presented::Yes);
    }
    token
        .map(str::trim)
        .filter(|token| !token.is_empty())
        .map(Presented::Token)
}

/// sha256 of the status a plan is bound to, as hex.
pub fn fingerprint(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

/// `time` as UTC with a `Z`, to the second.
pub fn stamp_time(time: SystemTime) -> String {
    let utc: DateTime<Utc> = time.into();
    utc.to_rfc3339_opts(SecondsFormat::Secs, true)
}

/// One line of `history.jsonl`: who, when, the result, and the plan id.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HistoryLine {
    /// A person, a script, or an agent.
    pub who: String,
    /// When the write finished, UTC.
    pub when: String,
    /// `ok`, or the error.
    pub result: String,
    /// The plan that was applied.
    pub plan_id: String,
}

/// Where this install records the writes it applied.
pub fn history_path(install_dir: &Path) -> PathBuf {
    install_dir.join("history.jsonl")
}

/// Append one line. `who` is one line of at most 128 characters.
pub fn append_history(path: &Path, line: &HistoryLine) -> Result<(), Error> {
    check_who(&line.who)?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|source| Error::Io {
            path: parent.to_path_buf(),
            source,
        })?;
    }
    let mut text = serde_json::to_string(line)?;
    text.push('\n');
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .map_err(|source| Error::Io {
            path: path.to_path_buf(),
            source,
        })?;
    std::io::Write::write_all(&mut file, text.as_bytes()).map_err(|source| Error::Io {
        path: path.to_path_buf(),
        source,
    })
}

/// The lines in the file, oldest first. A missing file is an empty log.
pub fn read_history(path: &Path) -> Result<Vec<HistoryLine>, Error> {
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(source) if source.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(source) => {
            return Err(Error::Io {
                path: path.to_path_buf(),
                source,
            });
        }
    };
    let mut lines = Vec::new();
    for line in text.lines() {
        if line.trim().is_empty() {
            continue;
        }
        lines.push(serde_json::from_str(line)?);
    }
    Ok(lines)
}

fn check_token(token: &str) -> Result<String, Error> {
    let token = token.trim();
    if token.is_empty()
        || token.len() > 128
        || token
            .chars()
            .any(|letter| letter.is_control() || letter.is_whitespace())
    {
        return Err(Error::Usage(
            "a plan token is one word, up to 128 characters".into(),
        ));
    }
    Ok(token.to_string())
}

fn check_who(who: &str) -> Result<(), Error> {
    if who.trim().is_empty() || who.len() > 128 || who.chars().any(|letter| letter.is_control()) {
        return Err(Error::Usage(
            "who is one line of at most 128 characters".into(),
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(secs: u64) -> SystemTime {
        SystemTime::UNIX_EPOCH + Duration::from_secs(secs)
    }

    fn offer_of(token: Option<&str>) -> Offer {
        Offer {
            action: "backup".into(),
            steps: vec!["export the database".into()],
            changes: "a new folder".into(),
            undo: "delete that folder".into(),
            risk: "reads the database".into(),
            fingerprint: "aaa".into(),
            token: token.map(str::to_string),
        }
    }

    #[test]
    fn a_yes_applies_and_a_missing_approval_does_not() {
        let mut desk = Desk::default();
        let now = at(1_700_000_000);
        let plan = desk.offer(offer_of(None), now).expect("offered");
        assert!(plan.id.starts_with("plan-"));
        assert_eq!(
            desk.take(&plan.id, now, "aaa", None).expect_err("refused"),
            Refusal::NoApproval
        );
        let taken = desk
            .take(&plan.id, now, "aaa", Some(Presented::Yes))
            .expect("applied");
        assert_eq!(taken.id, plan.id);
        assert_eq!(
            desk.take(&plan.id, now, "aaa", Some(Presented::Yes))
                .expect_err("spent"),
            Refusal::Missing
        );
    }

    #[test]
    fn the_persons_token_applies_and_another_does_not() {
        let mut desk = Desk::default();
        let now = at(1_700_000_000);
        let plan = desk
            .offer(offer_of(Some("office-7")), now)
            .expect("offered");
        assert_eq!(
            desk.take(&plan.id, now, "aaa", Some(Presented::Token("nope")))
                .expect_err("wrong"),
            Refusal::WrongToken
        );
        let taken = desk
            .take(&plan.id, now, "aaa", Some(Presented::Token("office-7")))
            .expect("token");
        assert_eq!(taken.action, "backup");
        assert!(desk.offer(offer_of(Some("two words")), now).is_err());
    }

    #[test]
    fn a_plan_expires_after_fifteen_minutes_and_a_changed_status_is_remade() {
        let mut desk = Desk::default();
        let now = at(1_700_000_000);
        let plan = desk.offer(offer_of(None), now).expect("offered");
        let on_time = desk
            .take(&plan.id, now + EXPIRY, "aaa", Some(Presented::Yes))
            .expect("fifteen minutes is still the plan");
        assert_eq!(on_time.id, plan.id);

        let later = desk.offer(offer_of(None), now).expect("again");
        assert_eq!(
            desk.take(
                &later.id,
                now + EXPIRY + Duration::from_secs(1),
                "aaa",
                Some(Presented::Yes)
            )
            .expect_err("expired"),
            Refusal::Expired
        );
        assert_eq!(
            desk.take(&later.id, now, "aaa", Some(Presented::Yes))
                .expect_err("dropped"),
            Refusal::Missing
        );

        let stale = desk.offer(offer_of(None), now).expect("third");
        assert_eq!(
            desk.take(&stale.id, now, "bbb", Some(Presented::Yes))
                .expect_err("stale"),
            Refusal::Stale
        );
        assert!(Refusal::Stale.say(Language::En).contains("Status"));
        assert_ne!(
            Refusal::Stale.say(Language::Tr),
            Refusal::Stale.say(Language::En)
        );
    }

    #[test]
    fn the_history_is_a_line_per_write_and_a_missing_file_is_empty() {
        let folder = std::env::temp_dir().join(format!(
            "harbor-history-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        let _ = std::fs::remove_dir_all(&folder);
        let path = history_path(&folder);
        assert!(read_history(&path).expect("missing").is_empty());
        let line = HistoryLine {
            who: "ada".into(),
            when: stamp_time(at(1_700_000_000)),
            result: "ok".into(),
            plan_id: "plan-1".into(),
        };
        append_history(&path, &line).expect("append");
        append_history(
            &path,
            &HistoryLine {
                who: "agent".into(),
                result: "the disk filled".into(),
                ..line.clone()
            },
        )
        .expect("second");
        let read = read_history(&path).expect("read");
        assert_eq!(read.len(), 2);
        assert_eq!(read[0], line);
        assert!(
            append_history(
                &path,
                &HistoryLine {
                    who: "a\nb".into(),
                    ..line
                }
            )
            .is_err()
        );
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn a_fingerprint_changes_when_the_status_does() {
        assert_ne!(fingerprint(b"one"), fingerprint(b"two"));
        assert_eq!(fingerprint(b"one"), fingerprint(b"one"));
    }

    #[test]
    fn the_schema_names_the_fields_a_plan_and_a_history_line_carry() {
        let schema: serde_json::Value =
            serde_json::from_str(include_str!("../../../docs/harbor-schema.json"))
                .expect("the schema is JSON");
        let plan = Plan {
            id: "plan-1".into(),
            action: "backup".into(),
            steps: vec!["export".into()],
            changes: "a folder".into(),
            undo: "delete it".into(),
            risk: "reads the database".into(),
            fingerprint: "abc".into(),
            expires: stamp_time(at(1)),
        };
        let value = serde_json::to_value(&plan).expect("plan");
        for name in schema["plan"]["required"]
            .as_array()
            .expect("plan required")
        {
            let name = name.as_str().expect("a name");
            assert!(value.get(name).is_some(), "{name} is on a plan");
        }
        let line = HistoryLine {
            who: "ada".into(),
            when: stamp_time(at(1)),
            result: "ok".into(),
            plan_id: plan.id.clone(),
        };
        let value = serde_json::to_value(&line).expect("line");
        for name in schema["history"]["required"]
            .as_array()
            .expect("history required")
        {
            let name = name.as_str().expect("a name");
            assert!(value.get(name).is_some(), "{name} is on a history line");
        }
        let stamped = crate::action_json(&plan).expect("stamped");
        assert_eq!(stamped["harbor"], crate::transport::VERSION);
    }
}
