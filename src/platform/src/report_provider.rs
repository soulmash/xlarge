//! What a subject's report is called and what marks it carries (spec 159,
//! spec 207 step 1.6).
//!
//! A report is the module's that writes it, a module above the platform. The
//! door prints its marks under a page, and the sign screen names the document
//! it signs by the report's number; neither may reach into that module. They
//! ask through this port instead. The host wires the module's answer when it
//! mounts it (ADR 0050). A host that mounts no such module leaves the port
//! unanswered: a page prints no mark of it, and the sign screen finds no
//! report to sign.
//!
//! An extra module's own marks are not asked here: `ExtraModule::report_marks`
//! carries those, and the door adds them after this port's.

use std::sync::OnceLock;

use crate::context::Ctx;
use crate::db::Handle;
use crate::readings_sink::Answer;

/// What the module that writes reports answers with. One answer per process,
/// set by the host alone, as every port here is.
pub trait ReportProvider: Send + Sync {
    /// The number of the report the subject is on now, as its page prints it.
    /// A subject that is not one of the module's is the module's refusal.
    fn number<'a>(&'a self, ctx: &'a Ctx, subject: &'a str) -> Answer<'a, String>;

    /// The marks the module prints under the subject's page. Empty for a
    /// record that is not one of its subjects, rather than a refusal.
    fn marks<'a>(&'a self, handle: &'a Handle, subject: &'a str) -> Answer<'a, Vec<String>>;
}

static PROVIDER: OnceLock<&'static dyn ReportProvider> = OnceLock::new();

/// The host calls this from `registry`, once, when it mounts the modules.
pub fn wire(provider: &'static dyn ReportProvider) -> bool {
    PROVIDER.set(provider).is_ok()
}

/// The module that writes reports, when one is mounted.
pub fn provider() -> Option<&'static dyn ReportProvider> {
    PROVIDER.get().copied()
}
