//! Wires a carrier's delivery rule into the port sales owns (spec 178, A35,
//! ADR 0050).
//!
//! The call lives in this file so `modules.rs` still names each module once.

/// The host calls this from `registry`, once, when it mounts the modules.
pub fn wire() {
    xlarge_module_sales::delivery_fee::wire(&xlarge_module_stock::carriers::RULE);
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_host_wires_the_carrier_rule_into_sales() {
        super::wire();
        assert!(xlarge_module_sales::delivery_fee::is_wired());
    }
}
