//! stats: gauge R&R, capability and experiments (spec 109).
//!
//! The core's since spec 207 step 3.B. A figure is read from the readings
//! when somebody asks for the study. It is never written down.

pub mod actions;
pub mod approvals;
pub mod capability;
pub mod caps;
pub mod events;
pub mod experiments;
pub mod factorial;
pub mod hooks;
pub mod model;
pub mod msa;
pub mod studies;

use xlarge_platform::error::Result;
use xlarge_platform::{db::Handle, schema};

/// This module's declaration, parsed from the file next to the code.
pub fn manifest() -> Result<xlarge_platform::manifest::ModuleManifest> {
    xlarge_platform::manifest::ModuleManifest::parse(include_str!("../module.toml"))
}

/// What this module adds to other modules' tables. Nothing.
pub const EXTENDS: &str = include_str!("../extends.surql");

/// The schema this module owns.
pub const SCHEMA: &str = include_str!("../schema.surql");

/// The screens, in the manifest's order.
pub const SURFACES: &[(&str, &str)] = &[
    ("stats.studies", include_str!("../surfaces/studies.toml")),
    ("stats.msa", include_str!("../surfaces/msa.toml")),
    (
        "stats.capabilities",
        include_str!("../surfaces/capabilities.toml"),
    ),
    (
        "stats.capability",
        include_str!("../surfaces/capability.toml"),
    ),
    (
        "stats.experiments",
        include_str!("../surfaces/experiments.toml"),
    ),
    (
        "stats.experiment",
        include_str!("../surfaces/experiment.toml"),
    ),
];

pub const EN: &str = include_str!("../i18n/en.toml");
pub const TR: &str = include_str!("../i18n/tr.toml");
pub const DE: &str = include_str!("../i18n/de.toml");

/// The article, in the three languages the product speaks.
pub const HELP: &[&str] = &[
    include_str!("../help/studies.en.md"),
    include_str!("../help/studies.tr.md"),
    include_str!("../help/studies.de.md"),
];

pub fn dictionary(language: &str) -> &'static str {
    match language {
        "tr" => TR,
        "de" => DE,
        _ => EN,
    }
}

/// The gauge-study numbers. Outside `seed::once`, so a workspace that
/// already exists still receives them.
pub async fn seed(handle: &Handle) -> Result<()> {
    xlarge_platform::series::ensure(
        handle,
        xlarge_platform::series::NewSeries {
            key: "stats.msa".into(),
            prefix: "MSA-".into(),
            padding: 4,
            reset: xlarge_platform::series::Reset::Never,
            show_period: false,
        },
    )
    .await?;
    xlarge_platform::series::ensure(
        handle,
        xlarge_platform::series::NewSeries {
            key: "stats.capability".into(),
            prefix: "CAP-".into(),
            padding: 4,
            reset: xlarge_platform::series::Reset::Never,
            show_period: false,
        },
    )
    .await?;
    xlarge_platform::series::ensure(
        handle,
        xlarge_platform::series::NewSeries {
            key: "stats.experiment".into(),
            prefix: "EXP-".into(),
            padding: 4,
            reset: xlarge_platform::series::Reset::Never,
            show_period: false,
        },
    )
    .await?;
    Ok(())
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

    fn dictionary_keys(source: &str) -> Vec<String> {
        source
            .lines()
            .filter_map(|line| {
                let line = line.trim();
                let rest = line.strip_prefix('"')?;
                let end = rest.find('"')?;
                Some(rest[..end].to_string())
            })
            .collect()
    }

    #[test]
    fn the_manifest_parses_and_names_its_permissions() {
        let manifest = manifest().expect("module.toml");
        assert_eq!(manifest.key, "stats");
        // The core's since spec 207 step 3.B: manufacturing uses it as much
        // as any vertical.
        assert_eq!(
            manifest.edition,
            xlarge_platform::manifest::Edition::Community
        );
        assert_eq!(
            manifest.extends.permissions,
            vec!["stats.read".to_string(), "stats.write".to_string(),]
        );
        let defined: Vec<&str> = actions::definitions()
            .iter()
            .map(|action| action.name)
            .collect();
        for promised in &manifest.extends.actions {
            assert!(
                defined.contains(&promised.as_str()),
                "{promised} is declared but not written"
            );
        }
        assert_eq!(defined.len(), manifest.extends.actions.len());
        let shipped: Vec<&str> = SURFACES.iter().map(|(name, _)| *name).collect();
        assert_eq!(shipped, manifest.extends.surfaces);
        let hooks: Vec<&str> = hooks::definitions().iter().map(|hook| hook.name).collect();
        assert_eq!(
            hooks,
            manifest
                .extends
                .hooks
                .iter()
                .map(String::as_str)
                .collect::<Vec<_>>()
        );
        let events: Vec<&str> = events::definitions()
            .iter()
            .map(|event| event.name)
            .collect();
        assert_eq!(
            events,
            manifest
                .extends
                .events
                .iter()
                .map(String::as_str)
                .collect::<Vec<_>>()
        );
        assert!(xlarge_platform::permission::allows(
            xlarge_platform::identity::Role::Staff,
            "stats.read"
        ));
        assert!(!xlarge_platform::permission::allows(
            xlarge_platform::identity::Role::Staff,
            "stats.write"
        ));
        assert!(xlarge_platform::permission::allows(
            xlarge_platform::identity::Role::Operator,
            "stats.write"
        ));
        assert!(xlarge_platform::permission::allows(
            xlarge_platform::identity::Role::Manager,
            "stats.write"
        ));
        assert_eq!(HELP.len(), 3);
        assert_eq!(dictionary_keys(EN), dictionary_keys(TR));
        assert_eq!(dictionary_keys(EN), dictionary_keys(DE));
    }

    #[test]
    fn the_screens_parse_and_the_help_names_them_in_three_languages() {
        for (name, source) in SURFACES {
            xlarge_catalog::surface::SurfaceDef::parse(source)
                .expect(name)
                .validate()
                .unwrap_or_else(|error| panic!("{name}: {error}"));
        }
        let mut langs = Vec::new();
        for source in HELP {
            let article = xlarge_platform::help::parse(source).expect("help");
            assert_eq!(article.id, "stats.studies");
            assert_eq!(article.module, "stats");
            assert_eq!(
                article.screens,
                vec![
                    "stats.studies".to_string(),
                    "stats.msa".to_string(),
                    "stats.capabilities".to_string(),
                    "stats.capability".to_string(),
                    "stats.experiments".to_string(),
                    "stats.experiment".to_string(),
                ]
            );
            langs.push(article.lang);
        }
        assert_eq!(
            langs,
            vec!["en".to_string(), "tr".to_string(), "de".to_string()]
        );
    }

    #[test]
    fn a_gauge_figure_is_not_a_column() {
        let fields = SCHEMA
            .lines()
            .filter(|line| line.contains("DEFINE FIELD"))
            .collect::<Vec<_>>()
            .join("\n")
            .to_ascii_lowercase();
        for word in ["grr", "ndc", "cpk", "percent", "repeatability", "effect"] {
            assert!(
                !fields.contains(word),
                "{word} would be a figure kept on a row"
            );
        }
    }
}
