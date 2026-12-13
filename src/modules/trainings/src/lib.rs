//! trainings: the training catalogue; who completed which training or holds
//! which certificate, and when it expires, banded due and expired and rung to
//! the person and their manager once; and the workspace's badges, awarded to
//! people (spec 120). A course, and the revision publishing freezes, live
//! here too (spec 168).

pub mod actions;
pub mod approvals;
pub mod assign;
pub mod competence;
pub mod courses;
pub mod events;
pub mod hooks;
pub mod learning;
pub mod model;
pub mod outside;
pub mod published;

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
pub const SURFACES: [(&str, &str); 14] = [
    (
        "trainings.catalogue",
        include_str!("../surfaces/catalogue.toml"),
    ),
    (
        "trainings.records",
        include_str!("../surfaces/records.toml"),
    ),
    ("trainings.badges", include_str!("../surfaces/badges.toml")),
    (
        "trainings.of_card",
        include_str!("../surfaces/of_card.toml"),
    ),
    (
        "trainings.course_editor",
        include_str!("../surfaces/course_editor.toml"),
    ),
    ("trainings.course", include_str!("../surfaces/course.toml")),
    (
        "trainings.my_training",
        include_str!("../surfaces/my_training.toml"),
    ),
    (
        "trainings.course_results",
        include_str!("../surfaces/course_results.toml"),
    ),
    (
        "trainings.competence",
        include_str!("../surfaces/competence.toml"),
    ),
    (
        "trainings.method_evidence",
        include_str!("../surfaces/method_evidence.toml"),
    ),
    (
        "trainings.revision_history",
        include_str!("../surfaces/revision_history.toml"),
    ),
    (
        "trainings.assignment_history",
        include_str!("../surfaces/assignment_history.toml"),
    ),
    (
        "trainings.attempt_history",
        include_str!("../surfaces/attempt_history.toml"),
    ),
    (
        "trainings.competence_history",
        include_str!("../surfaces/competence_history.toml"),
    ),
];

/// Dictionaries, compiled in so a missing one is a build error.
pub const EN: &str = include_str!("../i18n/en.toml");
pub const TR: &str = include_str!("../i18n/tr.toml");
pub const DE: &str = include_str!("../i18n/de.toml");

/// How to do things in this module (spec 036): one article per file and
/// language in `help/`, read by YerlyBot's bubble.
pub const HELP: [&str; 6] = [
    include_str!("../help/about.en.md"),
    include_str!("../help/about.tr.md"),
    include_str!("../help/about.de.md"),
    include_str!("../help/learning.en.md"),
    include_str!("../help/learning.tr.md"),
    include_str!("../help/learning.de.md"),
];

pub fn dictionary(language: &str) -> &'static str {
    match language {
        "tr" => TR,
        "de" => DE,
        _ => EN,
    }
}

/// What a workspace is given when it is granted this module, and what it is
/// given again at every boot. The server asks every module in the build for
/// both, so this is declared even when there is nothing to give — a reader
/// should not have to wonder whether one was forgotten.
///
/// **Two halves that look alike and are not, and this is the line a module
/// author gets wrong.**
///
/// *Starting data* goes inside `seed::once`, which runs its body once per
/// workspace ever. Write it as `actions::seed`, guard every row so that writing
/// it twice changes nothing, and list it in `module.toml` under `seeds`:
///
/// ```ignore
/// pub async fn seed(handle: &Handle) -> Result<Option<usize>> {
///     xlarge_platform::seed::once(handle, "trainings", || actions::seed(handle)).await
/// }
/// ```
///
/// *The work the module runs by itself* goes here, **outside** the once, so
/// that it is applied again every time this is called:
///
/// ```ignore
///     xlarge_platform::jobs::ensure(
///         handle,
///         xlarge_platform::jobs::NewJob {
///             key: "trainings.sweep".into(),
///             action: "trainings.sweep".into(),
///             input: None,
///             schedule: xlarge_platform::jobs::Schedule::Every,
///             every_seconds: Some(3600),
///             at_hour: None,
///             at_minute: None,
///         },
///         "UTC",
///     )
///     .await?;
/// ```
///
/// Put it outside and the interval you change tomorrow reaches the workspaces
/// that already run the job, the way a changed schema reaches their tables.
/// Put it inside and the build that first granted the module fixes its schedule
/// for good — which is what `equipment` did for a phase, invisibly, because
/// every development database is new.
/// `no_module_declares_a_job_inside_its_seed` is the check that says so now.
pub async fn seed(handle: &Handle) -> Result<Option<usize>> {
    // Declared, not sown: the bell's rules reach a workspace made before
    // them, and one that changed or turned them off keeps its change.
    courses::bell_rules(handle).await?;
    // The two course rules, beside the four certificate rules (spec 168).
    assign::bell_rules(handle).await?;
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
        assert_eq!(manifest.key, "trainings");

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

    /// The readme and the schema header name the version `module.toml` ships.
    /// A header left on an older number is how a reader misses a migration.
    #[test]
    fn the_readme_and_the_schema_header_name_this_modules_version() {
        let manifest = manifest().expect("module.toml");
        let version = manifest.schema_version.to_string();
        let named = include_str!("../README.md")
            .lines()
            .find(|line| line.contains("Schema version"))
            .expect("the readme names the schema version");
        assert!(
            named.contains(&version),
            "readme says `{named}`, module.toml says {version}"
        );
        let header = SCHEMA.lines().next().expect("a schema header");
        assert!(
            header.contains(&format!("schema version {version}")),
            "schema header says `{header}`, module.toml says {version}"
        );
    }
}
