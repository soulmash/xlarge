//! country: the data package a workspace chooses when it opens (spec 186).
//!
//! `tr` loads the uniform chart, the VAT rates and the export fiscal
//! position by calling the seeds that already exist. A workspace with no
//! country is left to those seeds. `de` is refused.

pub mod actions;
pub mod approvals;
pub mod events;
pub mod gib;
pub mod hooks;
pub mod package;

use xlarge_platform::db::Handle;
use xlarge_platform::error::Result;
use xlarge_platform::manifest::ModuleManifest;
use xlarge_platform::schema;

/// This module's declaration, parsed from the file next to the code.
pub fn manifest() -> Result<ModuleManifest> {
    ModuleManifest::parse(include_str!("../module.toml"))
}

/// What this module adds to other modules' tables. Applied after every module's
/// own schema, so the owner's `DEFINE TABLE OVERWRITE` has already run.
pub const EXTENDS: &str = include_str!("../extends.surql");

/// The schema this module owns. The choice itself is an identity table, so
/// the seeds can read it before this module is migrated.
pub const SCHEMA: &str = include_str!("../schema.surql");

/// The screens this module ships, as data.
pub const SURFACES: [(&str, &str); 1] =
    [("country.package", include_str!("../surfaces/package.toml"))];

/// Dictionaries, compiled in so a missing one is a build error.
pub const EN: &str = include_str!("../i18n/en.toml");
pub const TR: &str = include_str!("../i18n/tr.toml");
pub const DE: &str = include_str!("../i18n/de.toml");

/// How to do things in this module (spec 036).
pub const HELP: [&str; 3] = [
    include_str!("../help/package.de.md"),
    include_str!("../help/package.en.md"),
    include_str!("../help/package.tr.md"),
];

pub fn dictionary(language: &str) -> &'static str {
    match language {
        "tr" => TR,
        "de" => DE,
        _ => EN,
    }
}

/// What a workspace is given when it is granted this module, and again at
/// every boot. A missing country does nothing, which is the only way the
/// old seeds still run. A chosen country loads its package, and a second
/// load adds only a code the template gained since.
pub async fn seed(handle: &Handle) -> Result<Option<usize>> {
    if xlarge_platform::country::chosen(handle).await?.is_none() {
        return Ok(None);
    }
    let applied = package::apply(handle).await?;
    Ok(Some(
        applied.chart_added
            + applied.taxes_added
            + applied.exemptions_added
            + applied.withholdings_added,
    ))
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
    fn the_manifest_parses_and_matches_what_the_module_ships() {
        let manifest = manifest().expect("module.toml");
        assert_eq!(manifest.key, "country");

        let defined: Vec<&str> = actions::definitions().iter().map(|d| d.name).collect();
        for promised in &manifest.extends.actions {
            assert!(
                defined.contains(&promised.as_str()),
                "{promised} is declared but not written"
            );
        }
        assert_eq!(defined.len(), manifest.extends.actions.len());

        let shipped: Vec<&str> = SURFACES.iter().map(|(name, _)| *name).collect();
        for promised in &manifest.extends.surfaces {
            assert!(
                shipped.contains(&promised.as_str()),
                "{promised} is declared but not written"
            );
        }
        assert_eq!(shipped.len(), manifest.extends.surfaces.len());
    }
}
