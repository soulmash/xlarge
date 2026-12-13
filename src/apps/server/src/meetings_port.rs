//! Wires meetings into the deal-meetings port CRM owns (spec 196, ADR 0050).
//!
//! The call lives in this file so `modules.rs` still names each module once.
//! A build that mounts CRM without meetings leaves the port unanswered: a deal
//! shows no meetings and nothing fails.

/// The host calls this from `registry`, once, when it mounts the modules.
pub fn wire() {
    xlarge_module_crm::meetings::wire(&xlarge_module_meetings::deal_meetings::DEAL_MEETINGS);
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_host_wires_meetings_into_crm() {
        super::wire();
        assert!(xlarge_module_crm::meetings::is_wired());
    }
}
