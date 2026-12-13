//! Where a document's signed bytes come from (spec 098, spec 207 steps 3.2
//! and 3.B).
//!
//! A report is the vertical's that writes it, not this module's. esign signs
//! the bytes the vertical answers with and never reaches into its crate. The
//! community `report_provider` port names a report and prints its marks; it
//! does not hand over the lines a signature covers, so this module owns its
//! own port. The host wires one answer when it mounts the vertical. A host
//! that wires none has no report to sign: `esign.no_such_document`.
//!
//! A certificate, a validation, a calibration certificate and a notebook page
//! are frozen documents another module stores. esign read them from that
//! module's tables by name while it was the commercial tier's; in the core a
//! module reads only its own tables (contract rule 10), so they come through
//! the same source (`ReportSource::frozen`), and a source that does not
//! answer them has none.

use std::sync::OnceLock;

use xlarge_platform::db::Handle;
use xlarge_platform::error::AppError;
pub use xlarge_platform::readings_sink::Answer;

/// What the vertical that writes reports answers with. One answer per
/// process, set by the host alone.
pub trait ReportSource: Send + Sync {
    /// The report on `subject`, as the exact bytes a signature covers: the
    /// same subject in the same state answers the same bytes, and one changed
    /// line changes them. A subject that is not one of the vertical's is a
    /// 404 refusal, which esign answers as `esign.no_such_document`.
    fn lines<'a>(&'a self, handle: &'a Handle, subject: &'a str) -> Answer<'a, Vec<u8>>;

    /// The frozen document of `kind` (`certificate`, `validation`,
    /// `calibration` or `notebook`) on `subject`, as it was stored to be
    /// signed (spec 099). A source that keeps none of that kind answers the
    /// 404 this default does, which esign answers as
    /// `esign.no_such_document`.
    fn frozen<'a>(
        &'a self,
        handle: &'a Handle,
        kind: &'a str,
        subject: &'a str,
    ) -> Answer<'a, Vec<u8>> {
        let _ = (handle, kind, subject);
        Box::pin(async { Err(AppError::not_found("esign.no_such_document")) })
    }
}

static SOURCE: OnceLock<&'static dyn ReportSource> = OnceLock::new();

/// The host calls this once, when it mounts the vertical. A second call is
/// refused and answers false.
pub fn wire(source: &'static dyn ReportSource) -> bool {
    SOURCE.set(source).is_ok()
}

/// The vertical that writes reports, when one is wired.
pub fn source() -> Option<&'static dyn ReportSource> {
    SOURCE.get().copied()
}
