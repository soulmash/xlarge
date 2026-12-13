//! loyalty: programs, rules and rewards, the cards and codes a customer
//! carries, and their history (spec 178, A54).
//!
//! A program says how loyalty is earned and what it is worth: points for every
//! minor unit spent, a buy-X-get-Y rule, a discount code, a gift card or an
//! e-wallet. A code presented on a quote, an order or at the till is written
//! on that document through the module that owns it, and a single-use code is
//! spent once in the database itself.

pub mod actions;
pub mod approvals;
pub mod events;
pub mod hooks;
pub mod model;

use xlarge_platform::error::Result;
use xlarge_platform::manifest::ModuleManifest;
use xlarge_platform::{db::Handle, schema};

pub fn manifest() -> Result<ModuleManifest> {
    ModuleManifest::parse(include_str!("../module.toml"))
}

pub const EXTENDS: &str = include_str!("../extends.surql");
pub const SCHEMA: &str = include_str!("../schema.surql");

pub const SURFACES: [(&str, &str); 5] = [
    (
        "loyalty.programs",
        include_str!("../surfaces/programs.toml"),
    ),
    ("loyalty.cards", include_str!("../surfaces/cards.toml")),
    ("loyalty.card", include_str!("../surfaces/card.toml")),
    ("loyalty.codes", include_str!("../surfaces/codes.toml")),
    ("loyalty.at_till", include_str!("../surfaces/at_till.toml")),
];

pub const EN: &str = include_str!("../i18n/en.toml");
pub const TR: &str = include_str!("../i18n/tr.toml");
pub const DE: &str = include_str!("../i18n/de.toml");

pub const HELP: [&str; 3] = [
    include_str!("../help/about.de.md"),
    include_str!("../help/about.en.md"),
    include_str!("../help/about.tr.md"),
];

pub fn dictionary(language: &str) -> &'static str {
    match language {
        "tr" => TR,
        "de" => DE,
        _ => EN,
    }
}

pub async fn seed(handle: &Handle) -> Result<Option<usize>> {
    xlarge_platform::seed::once(handle, "loyalty", || actions::seed(handle)).await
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
        assert_eq!(manifest.key, "loyalty");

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

        let subscribed: Vec<&str> = events::definitions().iter().map(|d| d.name).collect();
        assert_eq!(subscribed.len(), manifest.extends.events.len());
    }
}
