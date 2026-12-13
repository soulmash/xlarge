//! Wires stock's moving average into the cost port sales owns (ADR 0050).
//!
//! The call lives in this file so `modules.rs` still names each module once.

/// The host calls this from `registry`, once, when it mounts the modules.
pub fn wire() {
    xlarge_module_sales::cost::wire(&xlarge_module_stock::unit_cost::MOVING_AVERAGE);
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_host_wires_stock_into_sales() {
        super::wire();
        assert!(xlarge_module_sales::cost::is_wired());
    }
}
