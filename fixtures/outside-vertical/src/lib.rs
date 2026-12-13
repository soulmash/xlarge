//! An apiary: a vertical built outside the xlarge workspace (spec 207 step
//! 2.3).
//!
//! It adds to the community server only through the seams the core declares
//! (docs/module-contract.md, "Building a vertical outside this repository"):
//! its module through `serve_with`, its kind through the kind registry, its
//! scales through the readings port and its printed marks through the report
//! port. No community file names it.

use xlarge::extras::{BoxFuture, ExtraModule};
use xlarge::kinds::{OwnKind, Preset};
use xlarge_platform::db::Handle;
use xlarge_platform::error::Result;

/// The modules this vertical adds, for `serve_with`.
pub const EXTRAS: &[&dyn ExtraModule] = &[&apiary_hives::extra::HIVES];

/// The kinds this vertical brings, for the kind registry. A binary that
/// installs its own set carries only those.
pub const KINDS: &[&dyn OwnKind] = &[&Apiary];

/// The note an apiary keeps once it is made, so a workspace restored from its
/// takeout is still an apiary.
pub const SOWN: &str = "vertical.apiary";

/// Everything the binary does before `serve_with`: the kinds, then the ports.
/// Each is the first and only wiring of the process, so it stands.
pub fn prepare() {
    xlarge::kinds::install(KINDS);
    apiary_hives::sink::wire();
    apiary_hives::provider::wire();
}

/// The apiary kind.
pub struct Apiary;

impl OwnKind for Apiary {
    fn preset(&self) -> Result<Preset> {
        Ok(Preset {
            key: "apiary".into(),
            modules: vec!["hives".into(), "partners".into()],
        })
    }

    /// A bundle of its own: an owner of any kind may switch the hives on
    /// with the partners who buy the honey.
    fn bundles(&self) -> Result<Vec<Preset>> {
        Ok(vec![Preset {
            key: "beekeeping".into(),
            modules: vec!["hives".into(), "partners".into()],
        }])
    }

    fn sown(&self) -> &'static str {
        SOWN
    }

    fn group(&self) -> &'static str {
        "apiary"
    }

    fn sow<'a>(&'a self, handle: &'a Handle) -> BoxFuture<'a, Result<()>> {
        // The hives sow their own first hive; the kind only remembers itself.
        Box::pin(async move {
            xlarge_platform::seed::once(handle, SOWN, || async { Ok(0) }).await?;
            Ok(())
        })
    }

    fn button(&self) -> String {
        "demo.action.open.apiary".into()
    }

    fn dictionary(&self, language: &str) -> &'static str {
        match language {
            "tr" => include_str!("../i18n/tr.toml"),
            "de" => include_str!("../i18n/de.toml"),
            _ => include_str!("../i18n/en.toml"),
        }
    }

    fn mark(&self) -> &'static str {
        "layers"
    }

    fn demo_name(&self) -> &'static str {
        "Demo apiary"
    }
}
