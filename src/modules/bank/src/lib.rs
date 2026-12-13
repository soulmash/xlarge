//! bank: the company's bank accounts, their statement lines matched to open
//! invoices, and the cheque portfolio (spec 028).

pub mod actions;
pub mod approvals;
pub mod banking;
pub mod cheques;
pub mod euro;
pub mod events;
pub mod hooks;
pub mod intercompany;
pub mod model;
pub mod payee;
pub mod published;
pub mod reconcile;
pub mod statement;
pub mod words;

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
pub const SURFACES: [(&str, &str); 10] = [
    ("bank.accounts", include_str!("../surfaces/accounts.toml")),
    ("bank.account", include_str!("../surfaces/account.toml")),
    ("bank.lines", include_str!("../surfaces/lines.toml")),
    ("bank.line", include_str!("../surfaces/line.toml")),
    (
        "bank.suggestion",
        include_str!("../surfaces/suggestion.toml"),
    ),
    ("bank.cheques", include_str!("../surfaces/cheques.toml")),
    (
        "bank.cheque_book",
        include_str!("../surfaces/cheque_book.toml"),
    ),
    ("bank.cheque", include_str!("../surfaces/cheque.toml")),
    (
        "bank.cheque_sheet",
        include_str!("../surfaces/cheque_sheet.toml"),
    ),
    ("bank.rules", include_str!("../surfaces/rules.toml")),
];

/// Dictionaries, compiled in so a missing one is a build error.
pub const EN: &str = include_str!("../i18n/en.toml");
pub const TR: &str = include_str!("../i18n/tr.toml");
pub const DE: &str = include_str!("../i18n/de.toml");

/// How to do things in this module (spec 036): one article per file and
/// language in `help/`, read by YerlyBot's bubble.
pub const HELP: [&str; 6] = [
    include_str!("../help/cheques.de.md"),
    include_str!("../help/cheques.en.md"),
    include_str!("../help/cheques.tr.md"),
    include_str!("../help/matching.de.md"),
    include_str!("../help/matching.en.md"),
    include_str!("../help/matching.tr.md"),
];

pub fn dictionary(language: &str) -> &'static str {
    match language {
        "tr" => TR,
        "de" => DE,
        _ => EN,
    }
}

/// What a workspace is given when it is granted this module, and again at
/// every boot: the work it runs by itself, declared outside any once — every
/// morning, cheques due in the coming week are told. It sows nothing.
pub async fn seed(handle: &Handle) -> Result<Option<usize>> {
    xlarge_platform::jobs::ensure(
        handle,
        xlarge_platform::jobs::NewJob {
            key: "bank.cheques_due".into(),
            action: "bank.cheques_due".into(),
            input: None,
            schedule: xlarge_platform::jobs::Schedule::Daily,
            every_seconds: None,
            at_hour: Some(5),
            at_minute: Some(0),
        },
        "UTC",
    )
    .await?;
    Ok(None)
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
        assert_eq!(manifest.key, "bank");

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

    #[test]
    fn the_readme_names_the_group_the_schema_and_the_five_and_the_lines_screen_loads_a_file() {
        let readme = include_str!("../README.md");
        assert!(readme.contains("| Group | commercial |"), "{readme}");
        assert!(readme.contains("| Schema version | 4 |"), "{readme}");
        let depends = readme
            .lines()
            .find(|line| line.starts_with("| Depends on |"))
            .unwrap_or("");
        for name in ["partners", "invoice", "accounting", "currency"] {
            assert!(depends.contains(name), "{name} missing from {depends}");
        }
        let uses = readme
            .lines()
            .find(|line| line.starts_with("| Uses |"))
            .unwrap_or("");
        assert!(uses.contains("purchase"), "{uses}");
        let lines = include_str!("../surfaces/lines.toml");
        assert!(
            lines.contains("submit = \"bank.import_statement\""),
            "{lines}"
        );
        assert!(
            lines.contains("options = [\"csv\", \"camt.053\", \"mt940\"]"),
            "{lines}"
        );
        assert!(
            lines.contains("field = \"text\"") && lines.contains("input = \"note\""),
            "{lines}"
        );
    }
}
