//! Kalfa's pure core (spec 218, Design 3): counts a person's own steps per
//! action, sorts each filled field into constant, copy or varies, finds the
//! feature that explains a varying field with a plain count table, and marks a
//! pattern offered only when it repeats often enough, long enough and the same
//! often enough.
//!
//! No database, no clock and no I/O. The caller (the nightly job, not built
//! yet) reads the chain and the live records, reduces personal fields to
//! features at once (Design 7), and hands the steps in. Nothing here writes a
//! row or shows anything to anyone.

use std::collections::{BTreeMap, BTreeSet};

use chrono::{DateTime, Duration, Utc};
use serde::{Deserialize, Serialize};

/// The chain's `kind` for a person acting in their own session.
pub const PERSON: &str = "person";

/// One step from the log, built by the caller. Only what the learner needs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Step {
    /// Who acted (the chain's `actor`).
    pub actor: String,
    /// The chain's `kind`: only `person` teaches.
    pub kind: String,
    /// The lending an agent spent (spec 033). Present: not a person's own hand.
    pub lending: Option<String>,
    /// The connector called through (spec 036). Present: not a person's own hand.
    pub connector: Option<String>,
    /// The owner a delegation was held for (spec 149). Present: not a person's own hand.
    pub acting_for: Option<String>,
    /// The step was made by an automation run (its actor is the owner).
    pub automation_run: bool,
    /// The step was made by Kalfa itself, a draft approved unchanged included:
    /// it confirms a rule and is never a new example.
    pub routine_run: bool,
    /// The registry action.
    pub action: String,
    /// The record the step was about; an exception points at it.
    pub record: String,
    /// The partner of that record, if it has one: a word counts as a feature
    /// only once it is seen on enough distinct partners.
    pub partner: Option<String>,
    /// The fields the person filled, and their values.
    pub filled: BTreeMap<String, String>,
    /// The fields of the record the form was opened from, and of the records
    /// it links to, flattened by the caller (for **copy**).
    pub opened_from: BTreeMap<String, String>,
    /// The record's features, already reduced by the caller.
    pub features: BTreeSet<Feature>,
    /// When the step happened.
    pub at: DateTime<Utc>,
}

impl Step {
    /// Whether a person did this by their own hand: not an agent, a
    /// connector, a delegation, an automation run or a Kalfa run.
    pub fn by_own_hand(&self) -> bool {
        self.kind == PERSON
            && self.lending.is_none()
            && self.connector.is_none()
            && self.acting_for.is_none()
            && !self.automation_run
            && !self.routine_run
    }
}

/// A feature of a record that may predict a varying field.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Feature {
    /// A word of a text field (bank description -> account).
    Word { field: String, word: String },
    /// A choice (product -> panel).
    Choice { field: String, value: String },
    /// A link (partner -> agent).
    Link { field: String, id: String },
}

/// The thresholds (spec 218 question 2). A workspace may make them stricter,
/// never looser.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Thresholds {
    /// At least this many repetitions.
    pub repetitions: u32,
    /// Spread over at least this many days, first seen to last seen.
    pub span_days: i64,
    /// At least this share the same outcome, in percent.
    pub same_percent: u32,
    /// The learner reads nothing older than this many days before the newest step.
    pub window_days: i64,
    /// A word is a feature only once seen on records of this many distinct partners.
    pub word_partners: usize,
}

impl Default for Thresholds {
    fn default() -> Self {
        Self {
            repetitions: 5,
            span_days: 14,
            same_percent: 90,
            window_days: 120,
            word_partners: 3,
        }
    }
}

/// How often the same outcome followed, with the exceptions kept.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Tally {
    /// Steps with the same outcome.
    pub same: u32,
    /// Steps counted.
    pub of: u32,
    pub first_seen: DateTime<Utc>,
    pub last_seen: DateTime<Utc>,
    /// The records of the steps that went otherwise, oldest first. Never dropped.
    pub exceptions: Vec<String>,
}

impl Tally {
    /// Steps that went otherwise: "13 of 14 the same, 1 different".
    pub fn different(&self) -> u32 {
        self.of - self.same
    }

    fn share_holds(&self, t: &Thresholds) -> bool {
        u64::from(self.same) * 100 >= u64::from(self.of) * u64::from(t.same_percent)
    }

    /// All three of Design 3 hold: repetitions, span and the same outcome.
    pub fn offered(&self, t: &Thresholds) -> bool {
        self.of >= t.repetitions
            && self.last_seen - self.first_seen >= Duration::days(t.span_days)
            && self.share_holds(t)
    }

    /// Counts the steps where `hit` answers; `None` means not counted.
    fn count(steps: &[&Step], hit: impl Fn(&Step) -> Option<bool>) -> Option<Self> {
        let mut tally: Option<Tally> = None;
        for step in steps {
            let Some(same) = hit(step) else { continue };
            let t = tally.get_or_insert_with(|| Tally {
                same: 0,
                of: 0,
                first_seen: step.at,
                last_seen: step.at,
                exceptions: Vec::new(),
            });
            t.of += 1;
            t.first_seen = t.first_seen.min(step.at);
            t.last_seen = t.last_seen.max(step.at);
            if same {
                t.same += 1;
            } else {
                t.exceptions.push(step.record.clone());
            }
        }
        tally
    }
}

/// What one filled field is over the window.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "class", rename_all = "snake_case")]
pub enum Class {
    /// The same value every time (the same cost centre).
    Constant { value: String, tally: Tally },
    /// Equal to a field of the record the form was opened from.
    Copy { from: String, tally: Tally },
    /// Neither: left alone unless a feature explains it.
    Varies { signals: Vec<Signal> },
}

/// One row of a varying field's decision table: when the record has this
/// feature, this outcome followed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Signal {
    pub feature: Feature,
    pub outcome: String,
    pub tally: Tally,
    pub offered: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FieldPattern {
    pub field: String,
    pub class: Class,
    pub offered: bool,
}

/// The counts for one person + one action.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Pattern {
    pub actor: String,
    pub action: String,
    /// The person's own steps in the window.
    pub repetitions: u32,
    pub first_seen: DateTime<Utc>,
    pub last_seen: DateTime<Utc>,
    pub fields: Vec<FieldPattern>,
    /// At least one field (or one row of a varying field) is offered.
    pub offered: bool,
}

/// Learns the patterns in `steps`. Steps not done by a person's own hand are
/// skipped; the window ends at the newest step taught. A word in
/// `name_words` (the workspace's name index, spec 148 section C, compared in
/// lower case) is never a feature.
pub fn learn(
    steps: &[Step],
    thresholds: &Thresholds,
    name_words: &BTreeSet<String>,
) -> Vec<Pattern> {
    let mut taught: Vec<&Step> = steps.iter().filter(|s| s.by_own_hand()).collect();
    let Some(newest) = taught.iter().map(|s| s.at).max() else {
        return Vec::new();
    };
    let cutoff = newest - Duration::days(thresholds.window_days);
    taught.retain(|s| s.at >= cutoff);
    taught.sort_by(|a, b| (a.at, &a.record).cmp(&(b.at, &b.record)));

    let names: BTreeSet<String> = name_words.iter().map(|w| w.to_lowercase()).collect();
    let mut partners: BTreeMap<String, BTreeSet<&str>> = BTreeMap::new();
    for step in &taught {
        let Some(partner) = step.partner.as_deref() else {
            continue;
        };
        for feature in &step.features {
            if let Feature::Word { word, .. } = feature {
                partners
                    .entry(word.to_lowercase())
                    .or_default()
                    .insert(partner);
            }
        }
    }
    let allowed = |feature: &Feature| match feature {
        Feature::Word { word, .. } => {
            let word = word.to_lowercase();
            !names.contains(&word)
                && partners.get(&word).map_or(0, BTreeSet::len) >= thresholds.word_partners
        }
        Feature::Choice { .. } | Feature::Link { .. } => true,
    };

    let mut groups: BTreeMap<(&str, &str), Vec<&Step>> = BTreeMap::new();
    for step in taught {
        groups
            .entry((step.actor.as_str(), step.action.as_str()))
            .or_default()
            .push(step);
    }

    groups
        .into_iter()
        .map(|((actor, action), steps)| {
            let fields: BTreeSet<&str> = steps
                .iter()
                .flat_map(|s| s.filled.keys().map(String::as_str))
                .collect();
            let fields: Vec<FieldPattern> = fields
                .into_iter()
                .map(|field| field_pattern(field, &steps, thresholds, &allowed))
                .collect();
            Pattern {
                actor: actor.to_string(),
                action: action.to_string(),
                repetitions: u32::try_from(steps.len()).unwrap_or(u32::MAX),
                first_seen: steps.iter().map(|s| s.at).min().unwrap_or(newest),
                last_seen: steps.iter().map(|s| s.at).max().unwrap_or(newest),
                offered: fields.iter().any(|f| f.offered),
                fields,
            }
        })
        .collect()
}

/// The value the step filled in `field`, if it filled it.
fn value_of<'a>(s: &'a Step, field: &str) -> Option<&'a str> {
    s.filled.get(field).map(String::as_str)
}

/// The most common value among `values`; a tie goes to the first in order.
fn most_common<'a>(values: impl Iterator<Item = &'a str>) -> Option<&'a str> {
    let mut counts: BTreeMap<&str, u32> = BTreeMap::new();
    for v in values {
        *counts.entry(v).or_default() += 1;
    }
    let mut best: Option<(&str, u32)> = None;
    for (v, n) in counts {
        if best.is_none_or(|(_, m)| n > m) {
            best = Some((v, n));
        }
    }
    best.map(|(v, _)| v)
}

fn field_pattern(
    field: &str,
    steps: &[&Step],
    t: &Thresholds,
    allowed: &impl Fn(&Feature) -> bool,
) -> FieldPattern {
    let constant = most_common(steps.iter().filter_map(|s| value_of(s, field))).and_then(|best| {
        Tally::count(steps, |s| value_of(s, field).map(|v| v == best)).map(|tally| (best, tally))
    });

    let sources: BTreeSet<&str> = steps
        .iter()
        .flat_map(|s| s.opened_from.keys().map(String::as_str))
        .collect();
    let mut copy: Option<(&str, Tally)> = None;
    for source in sources {
        let tally = Tally::count(steps, |s| {
            value_of(s, field).map(|v| s.opened_from.get(source).map(String::as_str) == Some(v))
        });
        if let Some(tally) = tally
            && copy.as_ref().is_none_or(|(_, best)| tally.same > best.same)
        {
            copy = Some((source, tally));
        }
    }

    // Copy wins a tie with constant: it still holds when the value changes.
    let class = match (constant, copy) {
        (Some((_, c)), Some((from, k))) if k.same >= c.same && k.share_holds(t) => Class::Copy {
            from: from.to_string(),
            tally: k,
        },
        (Some((value, c)), _) if c.share_holds(t) => Class::Constant {
            value: value.to_string(),
            tally: c,
        },
        (_, Some((from, k))) if k.share_holds(t) => Class::Copy {
            from: from.to_string(),
            tally: k,
        },
        _ => Class::Varies {
            signals: signals(field, steps, t, allowed),
        },
    };
    let offered = match &class {
        Class::Constant { tally, .. } | Class::Copy { tally, .. } => tally.offered(t),
        Class::Varies { signals } => signals.iter().any(|s| s.offered),
    };
    FieldPattern {
        field: field.to_string(),
        class,
        offered,
    }
}

/// The decision table of a varying field: for each allowed feature, the
/// outcome that most often followed it, kept when it holds the same share a
/// pattern needs. A plain count; no weights and no model.
fn signals(
    field: &str,
    steps: &[&Step],
    t: &Thresholds,
    allowed: &impl Fn(&Feature) -> bool,
) -> Vec<Signal> {
    let features: BTreeSet<&Feature> = steps
        .iter()
        .filter(|s| value_of(s, field).is_some())
        .flat_map(|s| s.features.iter())
        .filter(|f| allowed(f))
        .collect();
    features
        .into_iter()
        .filter_map(|feature| {
            let with: Vec<&Step> = steps
                .iter()
                .copied()
                .filter(|s| s.features.contains(feature))
                .collect();
            let outcome = most_common(with.iter().filter_map(|s| value_of(s, field)))?;
            let tally = Tally::count(&with, |s| value_of(s, field).map(|v| v == outcome))?;
            tally.share_holds(t).then(|| Signal {
                feature: feature.clone(),
                outcome: outcome.to_string(),
                offered: tally.offered(t),
                tally,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    fn day(n: i64) -> DateTime<Utc> {
        Utc.with_ymd_and_hms(2026, 1, 5, 9, 0, 0).unwrap() + Duration::days(n)
    }

    /// A person's own step by "ayse" on `bank.reconcile`.
    fn step(record: &str, at: i64) -> Step {
        Step {
            actor: "person:ayse".into(),
            kind: PERSON.into(),
            lending: None,
            connector: None,
            acting_for: None,
            automation_run: false,
            routine_run: false,
            action: "bank.reconcile".into(),
            record: record.into(),
            partner: None,
            filled: BTreeMap::new(),
            opened_from: BTreeMap::new(),
            features: BTreeSet::new(),
            at: day(at),
        }
    }

    fn fill(mut s: Step, field: &str, value: &str) -> Step {
        s.filled.insert(field.into(), value.into());
        s
    }

    fn word(mut s: Step, partner: &str, w: &str) -> Step {
        s.partner = Some(partner.into());
        s.features.insert(Feature::Word {
            field: "description".into(),
            word: w.into(),
        });
        s
    }

    fn learn_default(steps: &[Step]) -> Vec<Pattern> {
        learn(steps, &Thresholds::default(), &BTreeSet::new())
    }

    /// `count` steps on the days given, the first `same` filling CC-1 and the rest CC-2.
    fn cost_centre(days: &[i64], same: usize) -> Vec<Step> {
        days.iter()
            .enumerate()
            .map(|(i, d)| {
                let v = if i < same { "CC-1" } else { "CC-2" };
                fill(step(&format!("rec-{i}"), *d), "cost_centre", v)
            })
            .collect()
    }

    fn only(patterns: &[Pattern]) -> &Pattern {
        assert_eq!(patterns.len(), 1, "{patterns:#?}");
        &patterns[0]
    }

    fn signal_for<'a>(p: &'a Pattern, field: &str, w: &str) -> Option<&'a Signal> {
        let f = p.fields.iter().find(|f| f.field == field)?;
        let Class::Varies { signals } = &f.class else {
            panic!("{field} is not varies: {f:#?}")
        };
        signals
            .iter()
            .find(|s| matches!(&s.feature, Feature::Word { word, .. } if word == w))
    }

    #[test]
    fn a_planted_pattern_of_five_over_fifteen_days_at_full_share_is_offered() {
        let p = learn_default(&cost_centre(&[0, 4, 8, 12, 15], 5));
        let p = only(&p);
        assert_eq!(p.repetitions, 5);
        assert!(p.offered, "{p:#?}");
        assert!(matches!(&p.fields[0].class, Class::Constant { value, .. } if value == "CC-1"));
    }

    #[test]
    fn four_repetitions_are_not_offered() {
        let p = learn_default(&cost_centre(&[0, 5, 10, 15], 4));
        assert!(!only(&p).offered);
    }

    #[test]
    fn ten_days_are_not_offered() {
        let p = learn_default(&cost_centre(&[0, 2, 4, 7, 10], 5));
        assert!(!only(&p).offered);
    }

    #[test]
    fn eighty_percent_is_not_offered() {
        let p = learn_default(&cost_centre(&[0, 4, 8, 12, 15], 4));
        assert!(!only(&p).offered);
    }

    /// Four taught steps plus one more made otherwise: still four, not offered.
    fn adds_nothing(change: impl Fn(&mut Step)) {
        let mut steps = cost_centre(&[0, 4, 8, 12], 4);
        let mut extra = fill(step("rec-extra", 15), "cost_centre", "CC-1");
        change(&mut extra);
        steps.push(extra);
        let p = learn_default(&steps);
        let p = only(&p);
        assert_eq!(p.repetitions, 4);
        assert!(!p.offered, "{p:#?}");
    }

    #[test]
    fn an_agent_step_teaches_nothing() {
        adds_nothing(|s| {
            s.kind = "agent".into();
            s.lending = Some("lending:1".into());
        });
    }

    #[test]
    fn a_connector_step_teaches_nothing() {
        adds_nothing(|s| s.connector = Some("connector:1".into()));
    }

    #[test]
    fn a_delegated_step_teaches_nothing() {
        adds_nothing(|s| s.acting_for = Some("person:owner".into()));
    }

    #[test]
    fn an_automation_run_teaches_nothing() {
        adds_nothing(|s| s.automation_run = true);
    }

    #[test]
    fn a_kalfa_run_teaches_nothing() {
        adds_nothing(|s| s.routine_run = true);
    }

    #[test]
    fn a_constant_field_is_constant() {
        let p = learn_default(&cost_centre(&[0, 4, 8, 12, 15], 5));
        let f = &only(&p).fields[0];
        assert_eq!(f.field, "cost_centre");
        let Class::Constant { value, tally } = &f.class else {
            panic!("{f:#?}")
        };
        assert_eq!((value.as_str(), tally.same, tally.of), ("CC-1", 5, 5));
    }

    #[test]
    fn a_field_equal_to_the_opening_records_partner_is_copy() {
        let steps: Vec<Step> = [0, 4, 8, 12, 15]
            .iter()
            .enumerate()
            .map(|(i, d)| {
                let partner = format!("partner:{i}");
                let mut s = fill(step(&format!("pay-{i}"), *d), "partner", &partner);
                s.opened_from.insert("invoice.partner".into(), partner);
                s.opened_from
                    .insert("invoice.currency".into(), "TRY".into());
                s
            })
            .collect();
        let p = learn_default(&steps);
        let p = only(&p);
        let f = &p.fields[0];
        let Class::Copy { from, tally } = &f.class else {
            panic!("{f:#?}")
        };
        assert_eq!(
            (from.as_str(), tally.same, tally.of),
            ("invoice.partner", 5, 5)
        );
        assert!(p.offered);
    }

    /// Six statement lines for each word, each word seen on `partners` partners.
    fn bank_lines(words: &[(&str, &str)], partners: usize) -> Vec<Step> {
        let mut steps = Vec::new();
        for (w, account) in words {
            for i in 0..6 {
                let s = step(&format!("{w}-{i}"), i64::try_from(i).unwrap() * 3);
                let s = word(s, &format!("partner:{}", i % partners), w);
                steps.push(fill(s, "account", account));
            }
        }
        steps
    }

    #[test]
    fn a_varying_field_is_explained_by_a_bank_description_word() {
        let p = learn_default(&bank_lines(&[("turkcell", "770"), ("fatura", "760")], 3));
        let p = only(&p);
        let s = signal_for(p, "account", "turkcell").expect("turkcell explains account");
        assert_eq!(
            (s.outcome.as_str(), s.tally.same, s.tally.of),
            ("770", 6, 6)
        );
        assert!(s.offered);
        let s = signal_for(p, "account", "fatura").expect("fatura explains account");
        assert_eq!(s.outcome, "760");
        assert!(p.offered);
    }

    #[test]
    fn a_word_in_the_name_index_is_not_a_feature() {
        let steps = bank_lines(&[("ahmet", "770"), ("fatura", "760")], 3);
        let names: BTreeSet<String> = ["Ahmet".to_string()].into();
        let p = learn(&steps, &Thresholds::default(), &names);
        let p = only(&p);
        assert!(signal_for(p, "account", "ahmet").is_none(), "{p:#?}");
        assert!(signal_for(p, "account", "fatura").is_some());
    }

    #[test]
    fn a_word_on_two_partners_is_not_a_feature_on_three_it_is() {
        let p = learn_default(&bank_lines(&[("turkcell", "770"), ("fatura", "760")], 2));
        let p = only(&p);
        assert!(signal_for(p, "account", "turkcell").is_none(), "{p:#?}");
        assert!(!p.offered);

        let p = learn_default(&bank_lines(&[("turkcell", "770"), ("fatura", "760")], 3));
        assert!(signal_for(only(&p), "account", "turkcell").is_some());
    }

    #[test]
    fn exceptions_are_counted_and_kept_thirteen_of_fourteen() {
        let days: Vec<i64> = (0..14).map(|i| i * 2).collect();
        let p = learn_default(&cost_centre(&days, 13));
        let p = only(&p);
        let Class::Constant { tally, .. } = &p.fields[0].class else {
            panic!("{p:#?}")
        };
        assert_eq!((tally.same, tally.of, tally.different()), (13, 14, 1));
        assert_eq!(tally.exceptions, vec!["rec-13".to_string()]);
        assert!(p.offered);
    }

    #[test]
    fn steps_older_than_the_window_are_not_read() {
        let mut steps = cost_centre(&[200, 204, 208, 212, 215], 5);
        steps.push(fill(step("old", 0), "cost_centre", "CC-OLD"));
        let p = learn_default(&steps);
        let p = only(&p);
        assert_eq!(p.repetitions, 5);
        assert!(!format!("{p:?}").contains("old"));
    }

    #[test]
    fn a_canary_in_a_skipped_step_or_the_name_index_never_reaches_a_pattern() {
        let mut steps = bank_lines(&[("canaryname", "770"), ("fatura", "760")], 3);
        for (i, change) in [
            (|s: &mut Step| s.kind = "agent".into()) as fn(&mut Step),
            |s| s.connector = Some("c".into()),
            |s| s.acting_for = Some("person:owner".into()),
            |s| s.automation_run = true,
            |s| s.routine_run = true,
        ]
        .iter()
        .enumerate()
        {
            let s = fill(
                step(&format!("skipped-{i}"), 10),
                "account",
                "CANARY-SKIPPED",
            );
            let mut s = word(
                fill(s, "note", "CANARY-SKIPPED"),
                "partner:9",
                "canaryskipped",
            );
            change(&mut s);
            steps.push(s);
        }
        let names: BTreeSet<String> = ["canaryname".to_string()].into();
        let out = format!("{:?}", learn(&steps, &Thresholds::default(), &names)).to_lowercase();
        assert!(out.contains("fatura"), "the test reads the output: {out}");
        for canary in [
            "canary-skipped",
            "canaryskipped",
            "canaryname",
            "note",
            "partner:9",
        ] {
            assert!(!out.contains(canary), "{canary} leaked: {out}");
        }
    }

    #[test]
    fn each_person_and_action_is_its_own_pattern() {
        let mut steps = cost_centre(&[0, 4, 8, 12, 15], 5);
        steps[0].actor = "person:mehmet".into();
        steps[1].action = "bank.split".into();
        let p = learn_default(&steps);
        assert_eq!(p.len(), 3);
        assert!(p.iter().all(|p| !p.offered));
    }
}
