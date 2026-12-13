//! The laboratory's list of people who may sign each kind.

/// The three PDFs this spec signs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DocumentKind {
    /// A test report.
    Report,
    /// A certificate of analysis.
    Certificate,
    /// A calibration certificate.
    Calibration,
}

/// One named signer for one kind.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Signer {
    /// The person, as the laboratory wrote them.
    pub person: String,
    /// The national id their qualified certificate carries.
    pub national_id: String,
    /// The kind they may sign.
    pub kind: DocumentKind,
}

/// The people the laboratory has named.
#[derive(Debug, Clone, Default)]
pub struct SignerList {
    signers: Vec<Signer>,
}

impl SignerList {
    /// A list of named signers.
    pub fn new(signers: Vec<Signer>) -> Self {
        Self { signers }
    }

    /// Whether this national id is named for this kind.
    pub fn names(&self, national_id: &str, kind: DocumentKind) -> bool {
        self.signers
            .iter()
            .any(|signer| signer.kind == kind && signer.national_id.as_str() == national_id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_named_person_is_on_the_list_for_that_kind_only() {
        let list = SignerList::new(vec![Signer {
            person: "Ada".into(),
            national_id: "10000000146".into(),
            kind: DocumentKind::Report,
        }]);
        assert!(list.names("10000000146", DocumentKind::Report));
        assert!(!list.names("10000000146", DocumentKind::Certificate));
        assert!(!list.names("10000000147", DocumentKind::Report));
    }
}
