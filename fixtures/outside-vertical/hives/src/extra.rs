//! Hives, as the community server asks for a module it does not name
//! (`xlarge::extras::ExtraModule`, spec 097). Every answer is an item this
//! crate already has; the server reads it the way it reads a core module's.

use xlarge::extras::{BoxFuture, ExtraModule};
use xlarge_platform::approval::EffectDef;
use xlarge_platform::db::Handle;
use xlarge_platform::error::Result;
use xlarge_platform::event::SubscriberDef;
use xlarge_platform::manifest::ModuleManifest;
use xlarge_platform::registry::{ActionDef, HookDef, SubjectDef};

/// The module, for `serve_with`.
pub struct Hives;

/// The one value a binary hands the server.
pub static HIVES: Hives = Hives;

impl ExtraModule for Hives {
    fn manifest(&self) -> Result<ModuleManifest> {
        crate::manifest()
    }

    fn schema(&self) -> &'static str {
        crate::SCHEMA
    }

    fn extends(&self) -> &'static str {
        crate::EXTENDS
    }

    fn surfaces(&self) -> &'static [(&'static str, &'static str)] {
        &crate::SURFACES
    }

    fn help(&self) -> &'static [&'static str] {
        &[]
    }

    fn dictionary(&self, language: &str) -> &'static str {
        crate::dictionary(language)
    }

    fn actions(&self) -> Vec<ActionDef> {
        crate::actions::definitions()
    }

    fn subjects(&self) -> &'static [SubjectDef] {
        crate::actions::SUBJECTS
    }

    fn hooks(&self) -> Vec<HookDef> {
        Vec::new()
    }

    fn approvals(&self) -> Vec<EffectDef> {
        Vec::new()
    }

    fn events(&self) -> Vec<SubscriberDef> {
        Vec::new()
    }

    fn migrate<'a>(&'a self, handle: &'a Handle) -> BoxFuture<'a, Result<bool>> {
        Box::pin(crate::migrate(handle))
    }

    fn extend<'a>(&'a self, handle: &'a Handle) -> BoxFuture<'a, Result<bool>> {
        Box::pin(crate::extend(handle))
    }

    fn seed<'a>(&'a self, handle: &'a Handle) -> BoxFuture<'a, Result<()>> {
        Box::pin(async move { crate::seed(handle).await.map(|_| ()) })
    }
}
