//! The module contract's fixture: all nine extension points, used.
//!
//! This is not a module of the product. It is a workspace member so that it
//! compiles and its tests run, and nothing depends on it, so it is in neither
//! build. Everything it declares is present when a test asks and absent from
//! the server, which is what "a module adds without editing anything" has to
//! mean if it means anything.
//!
//! What it demonstrates, one per point:
//!
//! | Point | Here |
//! |---|---|
//! | `schema` | `extends.surql` puts `hello_greeted_at` on partners' table |
//! | `actions` | `hello.create`, `hello.list`, `hello.greet` |
//! | `hooks` | a before-hook that refuses a partner code with a space in it |
//! | `events` | a subscriber that stamps a partner when one is created |
//! | `surfaces` | `hello.list` |
//! | `nav` | an entry in the master-data group |
//! | `seeds` | one greeting, sown once ever |
//! | `i18n` | English and Turkish |
//! | `permissions` | `hello.read` and `hello.write` |
//!
//! `tests/rules.rs` is where each of those is asked to take effect.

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

/// What this module adds to other modules' tables.
pub const EXTENDS: &str = include_str!("../extends.surql");

/// The schema this module owns.
pub const SCHEMA: &str = include_str!("../schema.surql");

pub const SURFACES: [(&str, &str); 3] = [
    ("hello.list", include_str!("../surfaces/list.toml")),
    ("hello.form", include_str!("../surfaces/form.toml")),
    // A fill for another module's screen, not a screen (ADR 0025).
    (
        "hello.partner_mark",
        include_str!("../surfaces/partner-mark.toml"),
    ),
];

pub const EN: &str = include_str!("../i18n/en.toml");
pub const TR: &str = include_str!("../i18n/tr.toml");

pub fn dictionary(language: &str) -> &'static str {
    match language {
        "tr" => TR,
        _ => EN,
    }
}

/// What a workspace is given when it is granted this module, and what it is
/// given again at every boot.
///
/// Both halves, because the line between them is the one a module author gets
/// wrong. A job is not an extension point — `module.toml` says nothing about
/// it, and this fixture still exercises nine — but it is a primitive a module
/// uses, and where a module calls it decides whether it can ever be changed.
///
/// **Outside `seed::once`: the work this module runs by itself.** A
/// declaration, applied again every time this is called, so an interval a later
/// build changes reaches the workspaces that already run the job.
///
/// **Inside: the starting data.** Sown once per workspace ever, and then the
/// workspace's own — a greeting somebody deleted stays deleted.
///
/// `equipment` declared its hourly run inside the once for a phase. Nothing
/// said so: every development database is new, so the job was always written
/// fresh, and the platform's own two jobs are declared at every boot and looked
/// as though they proved the mechanism worked.
pub async fn seed(handle: &Handle) -> Result<Option<usize>> {
    xlarge_platform::jobs::ensure(
        handle,
        xlarge_platform::jobs::NewJob {
            key: "hello.greet_the_workspace".into(),
            action: "hello.greet".into(),
            input: None,
            schedule: xlarge_platform::jobs::Schedule::Every,
            every_seconds: Some(3600),
            at_hour: None,
            at_minute: None,
        },
        // `Every` counts seconds from the last run and reads no timezone. A
        // `Daily` job would, and a module is the one that knows which it wants.
        "UTC",
    )
    .await?;
    xlarge_platform::seed::once(handle, "hello", || actions::seed(handle)).await
}

/// Bring one tenant's database up to this module's schema version.
pub async fn migrate(handle: &Handle) -> Result<bool> {
    let manifest = manifest()?;
    schema::apply(handle, &manifest.key, manifest.schema_version, SCHEMA).await
}

/// Apply what this module adds to other modules' tables.
///
/// What decides is the file, not a number: `apply_when_changed` keeps a hash of
/// what it applied, so an edited `extends.surql` ships without anybody
/// remembering to raise anything.
pub async fn extend(handle: &Handle) -> Result<bool> {
    let manifest = manifest()?;
    schema::apply_when_changed(handle, &format!("{}__extends", manifest.key), EXTENDS).await
}
