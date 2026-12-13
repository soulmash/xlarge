//! procedures: versioned steps and an execution a second person approves
//! (spec 107).
//!
//! The core's since spec 207 step 3.B. An active procedure takes no more
//! steps. An execution copies the steps and the version, and the operator
//! cannot approve it.

pub mod actions;
pub mod approvals;
pub mod events;
pub mod executions;
pub mod hooks;
pub mod model;
pub mod procedures;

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
    (
        "procedures.procedures",
        include_str!("../surfaces/list.toml"),
    ),
    ("procedures.procedure", include_str!("../surfaces/one.toml")),
    (
        "procedures.executions",
        include_str!("../surfaces/executions.toml"),
    ),
    (
        "procedures.execution",
        include_str!("../surfaces/execution.toml"),
    ),
];

pub const EN: &str = include_str!("../i18n/en.toml");
pub const TR: &str = include_str!("../i18n/tr.toml");
pub const DE: &str = include_str!("../i18n/de.toml");

/// The article, in the three languages the product speaks.
pub const HELP: &[&str] = &[
    include_str!("../help/procedures.en.md"),
    include_str!("../help/procedures.tr.md"),
    include_str!("../help/procedures.de.md"),
];

pub fn dictionary(language: &str) -> &'static str {
    match language {
        "tr" => TR,
        "de" => DE,
        _ => EN,
    }
}

/// Execution numbers. A declaration, outside `seed::once`, so a workspace
/// that already exists still receives the series.
pub async fn seed(handle: &Handle) -> Result<()> {
    xlarge_platform::series::ensure(
        handle,
        xlarge_platform::series::NewSeries {
            key: "procedures.execution".into(),
            prefix: "EXE-".into(),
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
        assert_eq!(manifest.key, "procedures");
        // The core's since spec 207 step 3.B: no sector in it.
        assert_eq!(
            manifest.edition,
            xlarge_platform::manifest::Edition::Community
        );
        assert_eq!(
            manifest.extends.permissions,
            vec![
                "procedures.read".to_string(),
                "procedures.write".to_string(),
            ]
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
            "procedures.read"
        ));
        assert!(!xlarge_platform::permission::allows(
            xlarge_platform::identity::Role::Staff,
            "procedures.write"
        ));
        assert!(xlarge_platform::permission::allows(
            xlarge_platform::identity::Role::Operator,
            "procedures.write"
        ));
        assert_eq!(dictionary_keys(EN), dictionary_keys(TR));
        assert_eq!(dictionary_keys(EN), dictionary_keys(DE));
        assert_eq!(HELP.len(), 3);
    }

    #[test]
    fn the_screens_parse_and_the_help_names_them_in_three_languages() {
        for (name, source) in SURFACES {
            xlarge_catalog::surface::SurfaceDef::parse(source).expect(name);
        }
        let mut langs = Vec::new();
        for source in HELP {
            let article = xlarge_platform::help::parse(source).expect("help");
            assert_eq!(article.id, "procedures.procedures");
            assert_eq!(article.module, "procedures");
            assert_eq!(
                article.screens,
                vec![
                    "procedures.procedures".to_string(),
                    "procedures.procedure".to_string(),
                    "procedures.executions".to_string(),
                    "procedures.execution".to_string(),
                ]
            );
            langs.push(article.lang);
        }
        assert_eq!(
            langs,
            vec!["en".to_string(), "tr".to_string(), "de".to_string()]
        );
    }
}
