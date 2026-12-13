//! lunch (spec 178, C49): suppliers, a menu with prices, one order a person
//! a day before the cut-off, a balance in whole kuruş, and the order sent.

pub mod actions;
pub mod approvals;
pub mod events;
pub mod hooks;
pub mod lunch;
pub mod model;

use xlarge_platform::error::Result;
use xlarge_platform::manifest::ModuleManifest;
use xlarge_platform::{db::Handle, schema};

pub fn manifest() -> Result<ModuleManifest> {
    ModuleManifest::parse(include_str!("../module.toml"))
}

pub const EXTENDS: &str = include_str!("../extends.surql");
pub const SCHEMA: &str = include_str!("../schema.surql");

pub const SURFACES: [(&str, &str); 1] = [("lunch.day", include_str!("../surfaces/day.toml"))];

pub const EN: &str = include_str!("../i18n/en.toml");
pub const TR: &str = include_str!("../i18n/tr.toml");
pub const DE: &str = include_str!("../i18n/de.toml");

pub const HELP: [&str; 3] = [
    include_str!("../help/about.en.md"),
    include_str!("../help/about.tr.md"),
    include_str!("../help/about.de.md"),
];

pub fn dictionary(language: &str) -> &'static str {
    match language {
        "tr" => TR,
        "de" => DE,
        _ => EN,
    }
}

pub async fn seed(handle: &Handle) -> Result<Option<usize>> {
    let _ = handle;
    Ok(None)
}

pub async fn migrate(handle: &Handle) -> Result<bool> {
    let manifest = manifest()?;
    schema::apply(handle, &manifest.key, manifest.schema_version, SCHEMA).await
}

pub async fn extend(handle: &Handle) -> Result<bool> {
    let manifest = manifest()?;
    schema::apply_when_changed(handle, &format!("{}__extends", manifest.key), EXTENDS).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_manifest_parses_and_matches_what_the_module_ships() {
        let manifest = manifest().expect("module.toml");
        assert_eq!(manifest.key, "lunch");
        let defined: Vec<&str> = actions::definitions().iter().map(|d| d.name).collect();
        for promised in &manifest.extends.actions {
            assert!(
                defined.contains(&promised.as_str()),
                "{promised} is declared but not written"
            );
        }
        for (name, _) in SURFACES {
            assert!(
                manifest.extends.surfaces.contains(&name.to_string()),
                "{name} is written but not declared"
            );
        }
    }
}
