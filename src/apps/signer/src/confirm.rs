//! The person's confirmation on the helper's own window.

use std::sync::Arc;
use std::sync::Mutex;

/// Show the document's name and wait for the person. A page cannot do this.
pub trait Confirm: Send + Sync {
    /// True when the person confirmed this document's name.
    fn confirm(&self, document_name: &str) -> bool;
}

/// Always answers `yes`. For tests that are past the window.
pub struct Always;

impl Confirm for Always {
    fn confirm(&self, _document_name: &str) -> bool {
        true
    }
}

/// Always answers `no`.
pub struct Refuse;

impl Confirm for Refuse {
    fn confirm(&self, _document_name: &str) -> bool {
        false
    }
}

/// Records the name it was shown, then answers as constructed.
#[derive(Clone)]
pub struct Recording {
    yes: bool,
    seen: Arc<Mutex<Vec<String>>>,
}

impl Recording {
    /// Answer `yes` when `yes` is true.
    pub fn new(yes: bool) -> Self {
        Self {
            yes,
            seen: Arc::new(Mutex::new(Vec::new())),
        }
    }

    /// The document names this window was shown, in order.
    pub fn seen(&self) -> Vec<String> {
        self.seen.lock().expect("the recording lock").clone()
    }
}

impl Confirm for Recording {
    fn confirm(&self, document_name: &str) -> bool {
        self.seen
            .lock()
            .expect("the recording lock")
            .push(document_name.to_string());
        self.yes
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recording_keeps_the_name_and_the_answer() {
        let yes = Recording::new(true);
        assert!(yes.confirm("Report R-0001"));
        assert_eq!(yes.seen(), ["Report R-0001"]);
        let no = Recording::new(false);
        assert!(!no.confirm("Certificate C-0001"));
        assert_eq!(no.seen(), ["Certificate C-0001"]);
    }
}
