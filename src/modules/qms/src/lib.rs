//! qms: corrective and preventive actions (spec 100), then the audits,
//! reviews and risks that hang off them (spec 101), and the objectives,
//! satisfaction and annual report of spec 102.
//!
//! The core's since spec 207 step 3.C (amendment 1, amending ADR 0027). The
//! quality module keeps the daily records: checks, nonconformities, incidents
//! and complaints. This one manages the system around them, and opens a CAPA
//! from those records through a hook, a slot and quality's published door,
//! never by editing their definition or reading their tables.

pub mod actions;
pub mod alerts;
pub mod annual;
pub mod approvals;
pub mod audits;
pub mod bridges;
pub mod capa;
pub mod events;
pub mod hooks;
pub mod model;
pub mod objectives;
pub mod published;
pub mod reviews;
pub mod risks;
pub mod satisfaction;

use xlarge_platform::error::Result;
use xlarge_platform::{db::Handle, schema};

/// This module's declaration, parsed from the file next to the code.
pub fn manifest() -> Result<xlarge_platform::manifest::ModuleManifest> {
    xlarge_platform::manifest::ModuleManifest::parse(include_str!("../module.toml"))
}

/// What this module adds to other modules' tables. Nothing: the place
/// quality left is a field quality already defined.
pub const EXTENDS: &str = include_str!("../extends.surql");

/// The schema this module owns.
pub const SCHEMA: &str = include_str!("../schema.surql");

/// The list, the one CAPA, and the offer on each quality record (spec 100).
pub const SURFACES: &[(&str, &str)] = &[
    ("qms.capas", include_str!("../surfaces/list.toml")),
    ("qms.capa", include_str!("../surfaces/capa.toml")),
    (
        "qms.on_nonconformity",
        include_str!("../surfaces/on_nonconformity.toml"),
    ),
    (
        "qms.on_incident",
        include_str!("../surfaces/on_incident.toml"),
    ),
    (
        "qms.on_complaint",
        include_str!("../surfaces/on_complaint.toml"),
    ),
    ("qms.audits", include_str!("../surfaces/audits.toml")),
    ("qms.audit", include_str!("../surfaces/audit.toml")),
    ("qms.finding", include_str!("../surfaces/finding.toml")),
    ("qms.bank", include_str!("../surfaces/bank.toml")),
    ("qms.reviews", include_str!("../surfaces/reviews.toml")),
    ("qms.review", include_str!("../surfaces/review.toml")),
    ("qms.risks", include_str!("../surfaces/risks.toml")),
    ("qms.risk", include_str!("../surfaces/risk.toml")),
    (
        "qms.objectives",
        include_str!("../surfaces/objectives.toml"),
    ),
    ("qms.objective", include_str!("../surfaces/objective.toml")),
    ("qms.surveys", include_str!("../surfaces/surveys.toml")),
    ("qms.survey", include_str!("../surfaces/survey.toml")),
    (
        "qms.satisfaction",
        include_str!("../surfaces/satisfaction.toml"),
    ),
    (
        "qms.annual_reports",
        include_str!("../surfaces/annual_reports.toml"),
    ),
    (
        "qms.annual_report",
        include_str!("../surfaces/annual_report.toml"),
    ),
];

pub const EN: &str = include_str!("../i18n/en.toml");
pub const TR: &str = include_str!("../i18n/tr.toml");
pub const DE: &str = include_str!("../i18n/de.toml");

/// The articles, in the three languages the product speaks (specs 100, 101 and 102).
pub const HELP: &[&str] = &[
    include_str!("../help/capa.en.md"),
    include_str!("../help/capa.tr.md"),
    include_str!("../help/capa.de.md"),
    include_str!("../help/audits.en.md"),
    include_str!("../help/audits.tr.md"),
    include_str!("../help/audits.de.md"),
    include_str!("../help/report.en.md"),
    include_str!("../help/report.tr.md"),
    include_str!("../help/report.de.md"),
];

pub fn dictionary(language: &str) -> &'static str {
    match language {
        "tr" => TR,
        "de" => DE,
        _ => EN,
    }
}

/// Alert rules stay outside `seed::once`, so a rule somebody turned off stays
/// off. The question bank is starting data: sown once, then the workspace's.
pub async fn seed(handle: &Handle) -> Result<Option<usize>> {
    alerts::sow(handle).await?;
    xlarge_platform::seed::once(handle, "qms", || audits::sow_bank(handle)).await
}

/// Bring one tenant's database up to this module's schema version.
pub async fn migrate(handle: &Handle) -> Result<bool> {
    let manifest = manifest()?;
    schema::apply(handle, &manifest.key, manifest.schema_version, SCHEMA).await
}

/// Apply what this module adds to other modules' tables.
pub async fn extend(handle: &Handle) -> Result<bool> {
    let manifest = manifest()?;
    schema::apply_when_changed(handle, &format!("{}__extends", manifest.key), EXTENDS).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_manifest_parses_and_names_its_permissions() {
        let manifest = manifest().expect("module.toml");
        assert_eq!(manifest.key, "qms");
        assert_eq!(
            manifest.edition,
            xlarge_platform::manifest::Edition::Community
        );
        assert_eq!(
            manifest.extends.permissions,
            vec![
                "qms.read".to_string(),
                "qms.write".to_string(),
                "qms.admin".to_string(),
                "qms.portal".to_string(),
            ]
        );
        let defined: Vec<&str> = actions::definitions().iter().map(|d| d.name).collect();
        for promised in &manifest.extends.actions {
            assert!(
                defined.contains(&promised.as_str()),
                "{promised} is declared but not written"
            );
        }
        assert_eq!(defined.len(), manifest.extends.actions.len());
        let shipped: Vec<&str> = SURFACES.iter().map(|(name, _)| *name).collect();
        assert_eq!(shipped, manifest.extends.surfaces);
        let hooks: Vec<&str> = hooks::definitions().iter().map(|d| d.name).collect();
        assert_eq!(
            hooks,
            manifest
                .extends
                .hooks
                .iter()
                .map(String::as_str)
                .collect::<Vec<_>>()
        );
        let events: Vec<&str> = events::definitions().iter().map(|d| d.name).collect();
        assert_eq!(
            events,
            manifest
                .extends
                .events
                .iter()
                .map(String::as_str)
                .collect::<Vec<_>>()
        );
        assert!(
            !xlarge_platform::permission::allows(
                xlarge_platform::identity::Role::Staff,
                "qms.write"
            ),
            "a staff member reads a CAPA and does not write one"
        );
        assert!(xlarge_platform::permission::allows(
            xlarge_platform::identity::Role::Staff,
            "qms.read"
        ));
        assert!(xlarge_platform::permission::allows(
            xlarge_platform::identity::Role::Operator,
            "qms.write"
        ));
        assert!(
            !xlarge_platform::permission::allows(
                xlarge_platform::identity::Role::Operator,
                "qms.admin"
            ),
            "the owner's alert days are the manager's"
        );
        assert!(xlarge_platform::permission::allows(
            xlarge_platform::identity::Role::Manager,
            "qms.admin"
        ));
        assert!(
            !xlarge_platform::permission::allows(
                xlarge_platform::identity::Role::Manager,
                "qms.portal"
            ),
            "a rating is the customer's, from the portal"
        );
        let days = actions::definitions()
            .into_iter()
            .find(|action| action.name == "qms.set_escalation")
            .expect("the days");
        assert_eq!(days.permission, "qms.admin");
    }

    #[test]
    fn the_screens_parse_and_the_help_names_them_in_three_languages() {
        for (name, source) in SURFACES {
            let screen = xlarge_catalog::surface::SurfaceDef::parse(source).expect(name);
            assert_eq!(screen.surface, *name);
            screen
                .validate()
                .unwrap_or_else(|err| panic!("{name}: {err}"));
        }
        // The host screens come from the quality crate of this checkout.
        let quality = |name: &str| {
            xlarge_module_quality::SURFACES
                .iter()
                .find(|(surface, _)| *surface == name)
                .map(|(_, source)| *source)
                .unwrap_or_else(|| panic!("quality ships {name}"))
        };
        for (host, fill) in [
            (
                quality("quality.nonconformity"),
                include_str!("../surfaces/on_nonconformity.toml"),
            ),
            (
                quality("quality.incident"),
                include_str!("../surfaces/on_incident.toml"),
            ),
            (
                quality("quality.complaint"),
                include_str!("../surfaces/on_complaint.toml"),
            ),
        ] {
            let host =
                xlarge_catalog::surface::SurfaceDef::parse(host).expect("the quality screen");
            let fill = xlarge_catalog::surface::SurfaceDef::parse(fill).expect("the offer");
            host.with_fill(&fill)
                .unwrap_or_else(|err| panic!("{}: {err}", fill.surface));
        }
        let mut by_id: std::collections::BTreeMap<String, Vec<String>> =
            std::collections::BTreeMap::new();
        for source in HELP {
            let article = xlarge_platform::help::parse(source).expect("help");
            assert_eq!(article.module, "qms");
            let expected: &[&str] = match article.id.as_str() {
                "qms.capa" => &["qms.capas", "qms.capa"],
                "qms.audits" => &[
                    "qms.audits",
                    "qms.audit",
                    "qms.bank",
                    "qms.finding",
                    "qms.reviews",
                    "qms.review",
                    "qms.risks",
                    "qms.risk",
                ],
                "qms.report" => &[
                    "qms.objectives",
                    "qms.objective",
                    "qms.surveys",
                    "qms.survey",
                    "qms.satisfaction",
                    "qms.annual_reports",
                    "qms.annual_report",
                ],
                other => panic!("unexpected help {other}"),
            };
            assert_eq!(
                article.screens,
                expected
                    .iter()
                    .map(|screen| (*screen).to_string())
                    .collect::<Vec<_>>()
            );
            by_id.entry(article.id).or_default().push(article.lang);
        }
        let three = vec!["en".to_string(), "tr".to_string(), "de".to_string()];
        assert_eq!(by_id.get("qms.capa").cloned().unwrap_or_default(), three);
        assert_eq!(by_id.get("qms.audits").cloned().unwrap_or_default(), three);
        assert_eq!(by_id.get("qms.report").cloned().unwrap_or_default(), three);
    }
}
