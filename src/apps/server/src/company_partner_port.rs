//! Wires invoice's company-partner writer into the slot the platform owns
//! (spec 189, ADR 0050).
//!
//! The call lives in this file so `modules.rs` still names each module once.

/// The host calls this from `registry`, once, when it mounts the modules.
pub fn wire() {
    xlarge_platform::company_partner::wire(&xlarge_module_invoice::company_partner::MAKER);
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_host_wires_the_company_partner() {
        super::wire();
        assert!(xlarge_platform::company_partner::is_wired());
    }
}
