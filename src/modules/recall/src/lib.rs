//! recall: a lot or a standard, the results and certificates it touched,
//! frozen when the recall is opened, and one notice per customer (spec 108).
//!
//! The core's since spec 207 step 3.C. The live result can change afterwards.
//! This copy does not. Results and certificates come from the `evidence` a
//! vertical wires; with none wired a recall traces the lot through stock,
//! manufacturing, purchase and sales and freezes nothing else.

pub mod actions;
pub mod approvals;
pub mod events;
pub mod evidence;
pub mod hooks;
pub mod model;
pub mod packs;
pub mod recalls;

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
    ("recall.recalls", include_str!("../surfaces/recalls.toml")),
    ("recall.recall", include_str!("../surfaces/recall.toml")),
    ("recall.packs", include_str!("../surfaces/packs.toml")),
    ("recall.pack", include_str!("../surfaces/pack.toml")),
];

pub const EN: &str = include_str!("../i18n/en.toml");
pub const TR: &str = include_str!("../i18n/tr.toml");
pub const DE: &str = include_str!("../i18n/de.toml");

/// The article, in the three languages the product speaks.
pub const HELP: &[&str] = &[
    include_str!("../help/recall.en.md"),
    include_str!("../help/recall.tr.md"),
    include_str!("../help/recall.de.md"),
];

pub fn dictionary(language: &str) -> &'static str {
    match language {
        "tr" => TR,
        "de" => DE,
        _ => EN,
    }
}

/// Recall numbers, and the jobs that make a pack and forget it. Outside
/// `seed::once`, so a workspace that already exists still receives them.
pub async fn seed(handle: &Handle) -> Result<()> {
    xlarge_platform::series::ensure(
        handle,
        xlarge_platform::series::NewSeries {
            key: "recall".into(),
            prefix: "RCL-".into(),
            padding: 4,
            reset: xlarge_platform::series::Reset::Never,
            show_period: false,
        },
    )
    .await?;
    xlarge_platform::series::ensure(
        handle,
        xlarge_platform::series::NewSeries {
            key: "recall.pack".into(),
            prefix: "PAK-".into(),
            padding: 4,
            reset: xlarge_platform::series::Reset::Never,
            show_period: false,
        },
    )
    .await?;
    xlarge_platform::jobs::ensure(
        handle,
        xlarge_platform::jobs::NewJob {
            key: "recall.make".into(),
            action: "recall.make_packs".into(),
            input: None,
            schedule: xlarge_platform::jobs::Schedule::Every,
            every_seconds: Some(60),
            at_hour: None,
            at_minute: None,
        },
        "UTC",
    )
    .await?;
    xlarge_platform::jobs::ensure(
        handle,
        xlarge_platform::jobs::NewJob {
            key: "recall.forget".into(),
            action: "recall.forget_packs".into(),
            input: None,
            schedule: xlarge_platform::jobs::Schedule::Daily,
            every_seconds: None,
            at_hour: Some(5),
            at_minute: Some(0),
        },
        "UTC",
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
        assert_eq!(manifest.key, "recall");
        assert_eq!(
            manifest.edition,
            xlarge_platform::manifest::Edition::Community
        );
        assert_eq!(
            manifest.extends.permissions,
            vec!["recall.read".to_string(), "recall.write".to_string()]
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
            "recall.read"
        ));
        assert!(!xlarge_platform::permission::allows(
            xlarge_platform::identity::Role::Staff,
            "recall.write"
        ));
        assert!(xlarge_platform::permission::allows(
            xlarge_platform::identity::Role::Operator,
            "recall.write"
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
            assert_eq!(article.id, "recall.recalls");
            assert_eq!(article.module, "recall");
            assert_eq!(
                article.screens,
                vec![
                    "recall.recalls".to_string(),
                    "recall.recall".to_string(),
                    "recall.packs".to_string(),
                    "recall.pack".to_string(),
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
