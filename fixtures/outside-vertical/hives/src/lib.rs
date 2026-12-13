//! Hives: the outside vertical's one module (spec 207 step 2.3).
//!
//! Shaped as every module in `src/modules` is (`manifest`, `migrate`,
//! `extend`, `seed`, `SCHEMA`, `SURFACES`, `dictionary`), so the platform's
//! test composition helper takes it as it takes a core module. What makes it
//! a vertical's module is that no community file names it: it reaches the
//! server through [`extra::HIVES`], the readings port through [`sink`] and the
//! report port through [`provider`].

pub mod actions;
pub mod extra;
pub mod model;
pub mod provider;
pub mod sink;

use xlarge_platform::error::Result;
use xlarge_platform::manifest::ModuleManifest;
use xlarge_platform::{db::Handle, schema};

/// This module's declaration, parsed from the file next to the code.
pub fn manifest() -> Result<ModuleManifest> {
    ModuleManifest::parse(include_str!("../module.toml"))
}

/// What this module adds to other modules' tables: nothing.
pub const EXTENDS: &str = include_str!("../extends.surql");

/// The schema this module owns.
pub const SCHEMA: &str = include_str!("../schema.surql");

/// The screens this module ships, as data.
pub const SURFACES: [(&str, &str); 1] = [("hives.list", include_str!("../surfaces/list.toml"))];

pub const EN: &str = include_str!("../i18n/en.toml");
pub const TR: &str = include_str!("../i18n/tr.toml");
pub const DE: &str = include_str!("../i18n/de.toml");

pub fn dictionary(language: &str) -> &'static str {
    match language {
        "tr" => TR,
        "de" => DE,
        _ => EN,
    }
}

/// The first hive, once ever.
pub async fn seed(handle: &Handle) -> Result<Option<usize>> {
    xlarge_platform::seed::once(handle, "hives", || actions::seed(handle)).await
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
    fn the_manifest_matches_what_the_module_ships() {
        let manifest = manifest().expect("module.toml");
        assert_eq!(manifest.key, "hives");
        let defined: Vec<&str> = actions::definitions().iter().map(|d| d.name).collect();
        let declared: Vec<&str> = manifest
            .extends
            .actions
            .iter()
            .map(String::as_str)
            .collect();
        assert_eq!(defined, declared);
        let shipped: Vec<&str> = SURFACES.iter().map(|(name, _)| *name).collect();
        let promised: Vec<&str> = manifest
            .extends
            .surfaces
            .iter()
            .map(String::as_str)
            .collect();
        assert_eq!(shipped, promised);
    }

    #[test]
    fn every_language_has_the_same_codes() {
        let codes = |text: &str| {
            let table: toml::Table = text.parse().expect("a dictionary");
            table.keys().cloned().collect::<Vec<_>>()
        };
        assert_eq!(codes(EN), codes(TR));
        assert_eq!(codes(EN), codes(DE));
    }
}
