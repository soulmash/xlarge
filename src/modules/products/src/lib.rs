//! products.
//!
//! Copied from `src/modules/_template` by `just module new products`. Everything
//! below is a working shape, not a placeholder: it compiles, it has one action,
//! one screen and tests that try to break its rules. Replace the parts that are
//! about products and keep the shape.

pub mod actions;
pub mod approvals;
pub mod categories;
pub mod combos;
pub mod events;
mod gs1;
pub mod hooks;
pub mod model;
pub mod published;
mod showroom;
pub mod tags;
pub mod variants;

use xlarge_platform::error::Result;
use xlarge_platform::manifest::ModuleManifest;
use xlarge_platform::{db::Handle, schema};

/// This module's declaration, parsed from the file next to the code.
pub fn manifest() -> Result<ModuleManifest> {
    ModuleManifest::parse(include_str!("../module.toml"))
}

/// What this module adds to other modules' tables. Applied after every module's
/// own schema, so the owner's `DEFINE TABLE OVERWRITE` has already run.
pub const EXTENDS: &str = include_str!("../extends.surql");

/// The schema this module owns.
pub const SCHEMA: &str = include_str!("../schema.surql");

/// The screens this module ships, as data.
pub const SURFACES: [(&str, &str); 3] = [
    ("products.list", include_str!("../surfaces/list.toml")),
    ("products.form", include_str!("../surfaces/form.toml")),
    ("products.product", include_str!("../surfaces/product.toml")),
];

/// Dictionaries, compiled in so a missing one is a build error.
pub const EN: &str = include_str!("../i18n/en.toml");
pub const TR: &str = include_str!("../i18n/tr.toml");
pub const DE: &str = include_str!("../i18n/de.toml");

/// How to do things in this module (spec 036): one article per file and
/// language in `help/`, read by YerlyBot's bubble.
pub const HELP: [&str; 3] = [
    include_str!("../help/add.de.md"),
    include_str!("../help/add.en.md"),
    include_str!("../help/add.tr.md"),
];

pub fn dictionary(language: &str) -> &'static str {
    match language {
        "tr" => TR,
        "de" => DE,
        _ => EN,
    }
}

/// This module brings no starting data. Declared anyway, because the server
/// asks every module in the build and a reader should not have to wonder
/// whether one was forgotten. Fill it in and list the seed in `module.toml`.
///
/// What runs here is not a seed but a migration (spec 187): every product that
/// existed before this module had variants gets one default variant of itself,
/// with the code and barcode it already carries. It is outside `seed::once` on
/// purpose — the server calls `seed` again at every boot, and the work is safe
/// to run again: a product that has its default variant is not selected.
pub async fn seed(handle: &Handle) -> Result<Option<usize>> {
    match variants::ensure_defaults(handle).await? {
        0 => Ok(None),
        made => Ok(Some(made)),
    }
}

/// Bring one tenant's database up to this module's schema version.
pub async fn migrate(handle: &Handle) -> Result<bool> {
    let manifest = manifest()?;
    schema::apply(handle, &manifest.key, manifest.schema_version, SCHEMA).await
}

/// Apply what this module adds to other modules' tables.
///
/// A second pass, after every module's own schema, so the owner's
/// `DEFINE TABLE OVERWRITE` has already run.
///
/// There is no version number here, and that is the fix for a real failure: it
/// used to be applied at `manifest.schema_version`, the module's own number, so
/// editing this file alone applied nothing to any workspace that already
/// existed — while the comment here said the opposite. What decides now is the
/// file itself: `apply_when_changed` keeps a hash of what it applied, so an
/// edited `extends.surql` ships, and an unedited one is skipped.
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
        assert_eq!(manifest.key, "products");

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
