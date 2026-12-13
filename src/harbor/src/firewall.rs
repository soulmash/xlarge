//! The firewall: what install would open, and opening it only on a word.
//!
//! A stack that answers https needs 80 and 443. Nothing else is opened, and
//! nothing at all is changed until `--yes` is said (spec 147, task 3).

use std::process::Command;

use serde::{Deserialize, Serialize};

use crate::Error;

/// Which firewall the machine runs, if any.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum FirewallKind {
    /// `ufw`, the Debian and Ubuntu front end.
    Ufw,
    /// `firewall-cmd`, the Red Hat family's.
    Firewalld,
    /// Neither is installed; the rules are printed for a person to apply.
    None,
    /// Windows Firewall. The rules are a `New-NetFirewallRule` script, applied
    /// only after a yes.
    Windows,
}

impl FirewallKind {
    /// The word a face uses.
    pub fn code(self) -> &'static str {
        match self {
            FirewallKind::Ufw => "ufw",
            FirewallKind::Firewalld => "firewalld",
            FirewallKind::None => "none",
            FirewallKind::Windows => "windows",
        }
    }
}

/// One port to open.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Rule {
    /// The port.
    pub port: u16,
    /// `tcp`.
    pub protocol: String,
    /// Why it is opened, for the line a person reads.
    pub purpose: String,
}

/// What install shows and, with a word, applies.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "outcome", rename_all = "snake_case")]
pub enum FirewallOutcome {
    /// The rules were applied by this firewall.
    Applied {
        /// Which firewall applied them.
        kind: FirewallKind,
        /// What was applied.
        rules: Vec<Rule>,
    },
    /// The rules were shown and not applied.
    Planned {
        /// Which firewall would have applied them.
        kind: FirewallKind,
        /// What would be applied.
        rules: Vec<Rule>,
    },
    /// No firewall is installed, so the rules are only printed.
    NoFirewall {
        /// What a person would apply by hand.
        rules: Vec<Rule>,
    },
}

impl FirewallOutcome {
    /// The rules this outcome carries, applied or not.
    pub fn rules(&self) -> &[Rule] {
        match self {
            FirewallOutcome::Applied { rules, .. }
            | FirewallOutcome::Planned { rules, .. }
            | FirewallOutcome::NoFirewall { rules } => rules,
        }
    }
}

/// The firewall behind a trait, so a test never opens a port (ADR 0044).
pub trait Firewall {
    /// Which firewall this machine has.
    fn detect(&self) -> FirewallKind;
    /// Open one rule. Called only after the person said yes.
    fn apply(&self, kind: FirewallKind, rule: &Rule) -> Result<(), String>;
}

/// The two rules a TLS stack needs, and nothing else.
pub fn rules() -> Vec<Rule> {
    vec![
        Rule {
            port: 80,
            protocol: "tcp".into(),
            purpose: "http, for the certificate and the redirect to https".into(),
        },
        Rule {
            port: 443,
            protocol: "tcp".into(),
            purpose: "https".into(),
        },
    ]
}

/// Detect, then apply only when `yes`. Without it, the rules come back as a
/// plan for a person to read.
pub fn plan(firewall: &dyn Firewall, yes: bool) -> Result<FirewallOutcome, Error> {
    let kind = firewall.detect();
    let rules = rules();
    if kind == FirewallKind::None {
        return Ok(FirewallOutcome::NoFirewall { rules });
    }
    if !yes {
        return Ok(FirewallOutcome::Planned { kind, rules });
    }
    for rule in &rules {
        firewall.apply(kind, rule).map_err(Error::Firewall)?;
    }
    Ok(FirewallOutcome::Applied { kind, rules })
}

/// A machine with no firewall program. Install shows the rules and opens nothing.
#[derive(Debug, Clone, Copy, Default)]
pub struct NoFirewall;

impl Firewall for NoFirewall {
    fn detect(&self) -> FirewallKind {
        FirewallKind::None
    }

    fn apply(&self, _kind: FirewallKind, _rule: &Rule) -> Result<(), String> {
        Ok(())
    }
}

/// The machine's own firewall programs.
#[derive(Debug, Clone, Copy, Default)]
pub struct SystemFirewall;

impl Firewall for SystemFirewall {
    fn detect(&self) -> FirewallKind {
        if installed("ufw") {
            FirewallKind::Ufw
        } else if installed("firewall-cmd") {
            FirewallKind::Firewalld
        } else {
            FirewallKind::None
        }
    }

    fn apply(&self, kind: FirewallKind, rule: &Rule) -> Result<(), String> {
        let protocol = format!("{}/{}", rule.port, rule.protocol);
        match kind {
            FirewallKind::Ufw => {
                run("ufw", &["allow", &protocol])?;
                Ok(())
            }
            FirewallKind::Firewalld => {
                let service = if rule.port == 443 { "https" } else { "http" };
                run("firewall-cmd", &["--permanent", "--add-service", service])?;
                run("firewall-cmd", &["--reload"])?;
                Ok(())
            }
            FirewallKind::None => Ok(()),
            FirewallKind::Windows => Err(
                "the Windows firewall is New-NetFirewallRule, and it is applied by the native install"
                    .into(),
            ),
        }
    }
}

fn installed(program: &str) -> bool {
    Command::new("sh")
        .arg("-c")
        .arg(format!("command -v {program} >/dev/null 2>&1"))
        .status()
        .is_ok_and(|status| status.success())
}

fn run(program: &str, args: &[&str]) -> Result<(), String> {
    let output = Command::new(program)
        .args(args)
        .output()
        .map_err(|error| format!("could not run {program}: {error}"))?;
    if output.status.success() {
        Ok(())
    } else {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        Err(if stderr.is_empty() {
            format!("{program} answered with {}", output.status)
        } else {
            stderr
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    struct FakeFirewall {
        kind: FirewallKind,
        applied: RefCell<Vec<Rule>>,
        refuse: bool,
    }

    impl Default for FakeFirewall {
        fn default() -> Self {
            Self {
                kind: FirewallKind::Ufw,
                applied: RefCell::new(Vec::new()),
                refuse: false,
            }
        }
    }

    impl Firewall for FakeFirewall {
        fn detect(&self) -> FirewallKind {
            self.kind
        }

        fn apply(&self, _kind: FirewallKind, rule: &Rule) -> Result<(), String> {
            if self.refuse {
                return Err("permission denied".into());
            }
            self.applied.borrow_mut().push(rule.clone());
            Ok(())
        }
    }

    #[test]
    fn without_a_word_the_rules_are_only_shown() {
        let firewall = FakeFirewall::default();
        let outcome = plan(&firewall, false).expect("planned");
        assert!(matches!(outcome, FirewallOutcome::Planned { .. }));
        assert_eq!(outcome.rules().len(), 2);
        assert!(firewall.applied.borrow().is_empty());
    }

    #[test]
    fn with_a_word_the_rules_are_applied() {
        let firewall = FakeFirewall::default();
        let outcome = plan(&firewall, true).expect("applied");
        assert!(matches!(outcome, FirewallOutcome::Applied { .. }));
        let applied = firewall.applied.borrow();
        assert_eq!(applied.len(), 2);
        assert_eq!(applied[0].port, 80);
        assert_eq!(applied[1].port, 443);
    }

    #[test]
    fn no_firewall_prints_the_rules_whatever_was_said() {
        let firewall = FakeFirewall {
            kind: FirewallKind::None,
            ..FakeFirewall::default()
        };
        for yes in [false, true] {
            let outcome = plan(&firewall, yes).expect("outcome");
            assert!(matches!(outcome, FirewallOutcome::NoFirewall { .. }));
            assert!(firewall.applied.borrow().is_empty());
        }
    }

    #[test]
    fn a_refused_rule_is_an_error_and_says_so() {
        let firewall = FakeFirewall {
            refuse: true,
            ..FakeFirewall::default()
        };
        let error = plan(&firewall, true).expect_err("refused");
        assert!(matches!(error, Error::Firewall(_)));
    }
}
