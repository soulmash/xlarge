//! What the vertical that tests lots knows about one (spec 108, spec 207
//! step 3.3).
//!
//! A lot's results, the samples they were drawn from and the certificates
//! issued for it belong to a vertical, not to this module. Recall reads them
//! through this port and never names that vertical's crates. The host wires
//! one answer when it mounts the vertical. A host that wires none, as the
//! community server does, still traces a lot through stock, manufacturing,
//! purchase and sales; the recall freezes no result and no certificate, and
//! tells no customer of a sample.

use std::sync::OnceLock;

use xlarge_platform::context::Ctx;
pub use xlarge_platform::readings_sink::Answer;

/// One result a lot was used on, as the vertical answers it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Touched {
    /// The tested thing the result belongs to: what the recall freezes.
    pub test: String,
    pub sample_code: String,
    pub method_code: String,
    pub parameter: String,
    /// The value as it reads now, or None before one was entered.
    pub value_text: Option<String>,
    pub result_state: Option<String>,
    pub used_on: String,
    /// The lot the sample was drawn from, whose certificates the recall
    /// freezes too.
    pub sample_lot: Option<String>,
    /// The customer the sample is for: the partner told once.
    pub customer: Option<String>,
    pub customer_name: Option<String>,
}

/// One certificate issued for a lot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Certificate {
    pub id: String,
    pub number: String,
    pub revision: i64,
    pub lot_code: String,
    pub day: String,
}

/// What the vertical that tests lots answers with. One answer per process,
/// set by the host alone.
pub trait Evidence: Send + Sync {
    /// Every result the lot was used on (a standard, a reagent), with the
    /// sample each was drawn from. A lot that touched nothing is empty.
    fn touched<'a>(&'a self, ctx: &'a Ctx, lot: &'a str) -> Answer<'a, Vec<Touched>>;

    /// The approved results of the samples drawn from the lot, each as the
    /// text it reads, for the lot's pack.
    fn results_of<'a>(&'a self, ctx: &'a Ctx, lot: &'a str) -> Answer<'a, Vec<String>>;

    /// The certificates issued for the lot with this code, any revision.
    fn certificates<'a>(&'a self, ctx: &'a Ctx, lot_code: &'a str) -> Answer<'a, Vec<Certificate>>;
}

static EVIDENCE: OnceLock<&'static dyn Evidence> = OnceLock::new();

/// The host calls this once, when it mounts the vertical. A second call is
/// refused and answers false.
pub fn wire(evidence: &'static dyn Evidence) -> bool {
    EVIDENCE.set(evidence).is_ok()
}

/// The vertical that tests lots, when one is wired.
pub fn source() -> Option<&'static dyn Evidence> {
    EVIDENCE.get().copied()
}
