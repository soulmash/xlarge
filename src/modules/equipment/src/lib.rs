//! equipment: the one register of instruments and assets, the maintenance
//! done on them, and the plans that raise that work on its day.
//!
//! `README.md` says every rule in plain words.

pub mod actions;
pub mod approvals;
pub mod bookings;
pub mod calendar;
pub mod energy;
pub mod events;
pub mod faults;
pub mod hooks;
pub mod meters;
pub mod model;
pub mod published;
pub mod reliability;
pub mod teams;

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
pub const SURFACES: [(&str, &str); 18] = [
    ("equipment.energy", include_str!("../surfaces/energy.toml")),
    ("equipment.list", include_str!("../surfaces/list.toml")),
    ("equipment.form", include_str!("../surfaces/form.toml")),
    ("equipment.item", include_str!("../surfaces/item.toml")),
    (
        "equipment.requests",
        include_str!("../surfaces/requests.toml"),
    ),
    (
        "equipment.request_form",
        include_str!("../surfaces/request_form.toml"),
    ),
    (
        "equipment.move_request",
        include_str!("../surfaces/move_request.toml"),
    ),
    ("equipment.plans", include_str!("../surfaces/plans.toml")),
    (
        "equipment.plan_form",
        include_str!("../surfaces/plan_form.toml"),
    ),
    // Faults (spec 034).
    ("equipment.faults", include_str!("../surfaces/faults.toml")),
    (
        "equipment.fault_form",
        include_str!("../surfaces/fault_form.toml"),
    ),
    ("equipment.fault", include_str!("../surfaces/fault.toml")),
    // Cost and reliability (spec 034).
    (
        "equipment.reliability",
        include_str!("../surfaces/reliability.toml"),
    ),
    // Bookings (spec 034).
    (
        "equipment.bookings",
        include_str!("../surfaces/bookings.toml"),
    ),
    (
        "equipment.booking_form",
        include_str!("../surfaces/booking_form.toml"),
    ),
    (
        "equipment.booking",
        include_str!("../surfaces/booking.toml"),
    ),
    // The workspace's stages and the month of work due (spec 178).
    ("equipment.stages", include_str!("../surfaces/stages.toml")),
    (
        "equipment.calendar",
        include_str!("../surfaces/calendar.toml"),
    ),
];

/// Dictionaries, compiled in so a missing one is a build error.
pub const EN: &str = include_str!("../i18n/en.toml");
pub const TR: &str = include_str!("../i18n/tr.toml");
pub const DE: &str = include_str!("../i18n/de.toml");

/// How to do things in this module (spec 036): one article per file and
/// language in `help/`, read by YerlyBot's bubble.
pub const HELP: [&str; 12] = [
    include_str!("../help/energy.de.md"),
    include_str!("../help/energy.en.md"),
    include_str!("../help/energy.tr.md"),
    include_str!("../help/bookings.de.md"),
    include_str!("../help/bookings.en.md"),
    include_str!("../help/bookings.tr.md"),
    include_str!("../help/maintenance.de.md"),
    include_str!("../help/maintenance.en.md"),
    include_str!("../help/maintenance.tr.md"),
    include_str!("../help/register.de.md"),
    include_str!("../help/register.en.md"),
    include_str!("../help/register.tr.md"),
];

pub fn dictionary(language: &str) -> &'static str {
    match language {
        "tr" => TR,
        "de" => DE,
        _ => EN,
    }
}

/// What a workspace is given when it is granted this module, and what it is
/// given again at every boot.
///
/// Two halves that look alike and are not.
///
/// **The work this module runs by itself is a declaration**, so it is outside
/// `seed::once` and is applied again every time this is called: an interval
/// this build changes, an action name it corrects and a job it adds all reach
/// the workspaces that already run the module, the way a changed schema reaches
/// their tables. It used to be inside, and a seed is sown once per workspace
/// ever — so the build that first granted the module fixed its hourly run for
/// good, on every workspace, with nothing saying so and no repair but editing
/// the row by hand. It was invisible here because every development database is
/// new, and because the platform's own two jobs are declared at every boot.
///
/// **The rows below are starting data**, sown once and then the workspace's: a
/// person who deleted a default deleted it on purpose, and a grant that put it
/// back would be arguing with them.
pub async fn seed(handle: &Handle) -> Result<Option<usize>> {
    xlarge_platform::jobs::ensure(
        handle,
        xlarge_platform::jobs::NewJob {
            key: "equipment.raise_due_requests".into(),
            action: "equipment.raise_due_requests".into(),
            input: None,
            schedule: xlarge_platform::jobs::Schedule::Every,
            every_seconds: Some(3600),
            at_hour: None,
            at_minute: None,
        },
        // `Every` counts seconds from the last run and reads no timezone; the
        // run takes its day from the workspace each time it runs.
        "UTC",
    )
    .await?;
    // Declared, not sown: a workspace made before the warning existed is given
    // it, and one that turned it off keeps it off (`notify::ensure_rule`).
    actions::seed_plan_due_soon(handle).await?;
    faults::seed_fault_stops_use(handle).await?;
    xlarge_platform::seed::once(handle, "equipment", || actions::seed(handle)).await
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
        assert_eq!(manifest.key, "equipment");
        let version = manifest.schema_version;
        assert!(
            include_str!("../README.md").contains(&format!("| Schema version | {version} |")),
            "README.md names a schema version other than {version}"
        );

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
