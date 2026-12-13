//! The kinds of business beside the laboratory, the solution bundles, and the
//! modules still to come that they name (spec 081).
//!
//! Declarations, read from the files next to the code: a kind is the modules a
//! workspace made as one is given, a bundle the modules an owner switches on
//! together. What they are given is worked out by the server, which knows the
//! build's modules and what each depends on; this crate only says what each
//! wants. The laboratory is a kind too, with starting rows, so it keeps its
//! own crate.

use serde::Deserialize;
use xlarge_platform::error::{AppError, Result};

/// A named set of modules: a kind of business, or a bundle.
#[derive(Debug, Clone, Deserialize)]
pub struct Preset {
    pub key: String,
    /// What it wants, by module key: some this build carries, the rest in
    /// `coming()`.
    pub modules: Vec<String>,
}

/// A module a kind or a bundle names that this build does not carry yet, and
/// the spec of the finishing plan that brings it.
#[derive(Debug, Clone, Deserialize)]
pub struct Coming {
    pub key: String,
    pub spec: String,
}

#[derive(Deserialize)]
struct Kinds {
    kind: Vec<Preset>,
}

#[derive(Deserialize)]
struct Bundles {
    bundle: Vec<Preset>,
}

#[derive(Deserialize)]
struct Comings {
    /// None left once every module a kind or a bundle names is in the build
    /// (spec 128 brought the last).
    #[serde(default)]
    coming: Vec<Coming>,
}

fn parsed<T: for<'de> Deserialize<'de>>(text: &str) -> Result<T> {
    toml::from_str(text).map_err(|_| AppError::internal("vertical.manifest_invalid"))
}

/// The fifteen kinds of business beside the laboratory.
pub fn kinds() -> Result<Vec<Preset>> {
    Ok(parsed::<Kinds>(include_str!("../kinds.toml"))?.kind)
}

/// The ten solution bundles the core declares, naming core modules only. A
/// vertical adds its own, and its modules to these, through `merged` (spec
/// 207 step 2.2).
pub fn bundles() -> Result<Vec<Preset>> {
    Ok(parsed::<Bundles>(include_str!("../bundles.toml"))?.bundle)
}

/// The core's bundles with what verticals add: a bundle under a key the core
/// declares gains the modules it does not name yet, in the vertical's order
/// after the core's; one under a new key follows the core's, in the order
/// given.
pub fn merged(core: Vec<Preset>, added: impl IntoIterator<Item = Preset>) -> Vec<Preset> {
    let mut all = core;
    for addition in added {
        match all.iter_mut().find(|b| b.key == addition.key) {
            Some(bundle) => {
                for module in addition.modules {
                    if !bundle.modules.contains(&module) {
                        bundle.modules.push(module);
                    }
                }
            }
            None => all.push(addition),
        }
    }
    all
}

/// The modules still to come.
pub fn coming() -> Result<Vec<Coming>> {
    Ok(parsed::<Comings>(include_str!("../coming.toml"))?.coming)
}

/// The names of the kinds, the bundles and the modules to come, in one
/// language: `workspace.kind.<key>`, `workspace.bundle.<key>`,
/// `workspace.bundle_about.<key>` and `workspace.coming.<key>`.
pub fn dictionary(language: &str) -> &'static str {
    match language {
        "tr" => include_str!("../i18n/tr.toml"),
        "de" => include_str!("../i18n/de.toml"),
        _ => include_str!("../i18n/en.toml"),
    }
}

/// The name under which a workspace remembers it was made as a kind, or given
/// a bundle: in its own database, so its takeout carries it and a restore
/// gives it the same modules again (`xlarge_platform::seed`).
pub fn noted(what: &str, key: &str) -> String {
    format!("{what}.{key}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_declarations_read_and_name_each_key_once() {
        let kinds = kinds().expect("kinds");
        let bundles = bundles().expect("bundles");
        let coming = coming().expect("coming");
        assert_eq!(kinds.len(), 15, "the fifteen kinds beside the laboratory");
        assert_eq!(bundles.len(), 10, "the core's ten bundles");
        for (what, keys) in [
            (
                "kind",
                kinds.iter().map(|k| k.key.as_str()).collect::<Vec<_>>(),
            ),
            ("bundle", bundles.iter().map(|b| b.key.as_str()).collect()),
            ("coming", coming.iter().map(|c| c.key.as_str()).collect()),
        ] {
            let mut seen = std::collections::BTreeSet::new();
            for key in keys {
                assert!(seen.insert(key), "{what} {key} twice");
            }
        }
        for preset in kinds.iter().chain(&bundles) {
            let mut seen = std::collections::BTreeSet::new();
            for module in &preset.modules {
                assert!(seen.insert(module), "{} names {module} twice", preset.key);
            }
        }
    }

    /// The core's kinds and bundles name no module of the laboratory's
    /// (spec 207 step 2.2): the laboratory declares its `lims` bundle, and
    /// its modules for `ebr` and `elogs`, in its own `vertical.toml`. Read
    /// from the files' text as well as their rows, so a comment's example
    /// cannot carry one back either.
    #[test]
    fn the_core_s_bundles_name_no_laboratory_module() {
        for preset in kinds()
            .expect("kinds")
            .iter()
            .chain(&bundles().expect("bundles"))
        {
            for module in &preset.modules {
                assert!(!module.starts_with("lab_"), "{} names {module}", preset.key);
            }
        }
        for (file, text) in [
            ("bundles.toml", include_str!("../bundles.toml")),
            ("kinds.toml", include_str!("../kinds.toml")),
        ] {
            assert!(!text.contains("\"lab_"), "{file} names a laboratory module");
        }
        assert!(
            !bundles().expect("bundles").iter().any(|b| b.key == "lims"),
            "lims is the laboratory's bundle"
        );
    }

    /// A vertical's bundle under a core key adds what the core's does not
    /// name, after it; one under a new key follows the core's.
    #[test]
    fn a_vertical_s_bundles_add_to_the_core_s() {
        let preset = |key: &str, modules: &[&str]| Preset {
            key: key.into(),
            modules: modules.iter().map(|m| m.to_string()).collect(),
        };
        let all = merged(
            vec![
                preset("ebr", &["manufacturing", "quality"]),
                preset("wms", &["stock"]),
            ],
            [
                preset("lims", &["lab_samples"]),
                preset("ebr", &["quality", "lab_samples"]),
            ],
        );
        let shown: Vec<(&str, Vec<&str>)> = all
            .iter()
            .map(|b| {
                (
                    b.key.as_str(),
                    b.modules.iter().map(String::as_str).collect(),
                )
            })
            .collect();
        assert_eq!(
            shown,
            [
                ("ebr", vec!["manufacturing", "quality", "lab_samples"]),
                ("wms", vec!["stock"]),
                ("lims", vec!["lab_samples"]),
            ]
        );
    }

    #[test]
    fn every_kind_bundle_and_coming_module_has_a_name_in_every_language() {
        let mut wanted = Vec::new();
        for kind in kinds().expect("kinds") {
            wanted.push(format!("workspace.kind.{}", kind.key));
        }
        for bundle in bundles().expect("bundles") {
            wanted.push(format!("workspace.bundle.{}", bundle.key));
            wanted.push(format!("workspace.bundle_about.{}", bundle.key));
        }
        for coming in coming().expect("coming") {
            wanted.push(format!("workspace.coming.{}", coming.key));
        }
        for language in ["en", "tr", "de"] {
            let words: toml::Table = toml::from_str(dictionary(language)).expect("words");
            for code in &wanted {
                assert!(
                    words
                        .get(code)
                        .and_then(|v| v.as_str())
                        .is_some_and(|w| !w.is_empty()),
                    "{language}: {code}"
                );
            }
            assert_eq!(words.len(), wanted.len(), "{language}: a word nobody uses");
        }
    }
}
