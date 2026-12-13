#![cfg(test)]
//! The alert rules the modules ship.

use super::*;

/// Every rule the modules sow is one the scan before each run lets through. A
/// rule it refused would be counted broken on every pass and never ring.
#[tokio::test]
async fn every_rule_the_modules_ship_is_a_single_read() -> Result<()> {
    let (_db, handle) = super::jobs::a_workspace().await?;
    let rules = xlarge_platform::notify::rules(&handle).await?;
    let modules: std::collections::BTreeSet<&str> = rules
        .iter()
        .filter_map(|rule| rule.key.split('.').next())
        .collect();
    assert_eq!(
        modules.into_iter().collect::<Vec<_>>(),
        [
            "calibration",
            "documents",
            "emergency",
            "equipment",
            "invoice",
            "meetings",
            "ohs",
            "purchase",
            "qms",
            "stock",
            "trainings",
            "vehicles",
        ],
        "the modules that ship a rule"
    );
    for rule in &rules {
        xlarge_platform::surql::single_read(&rule.query)
            .and_then(|()| xlarge_platform::surql::reaches_no_secret(&rule.query))
            .unwrap_or_else(|err| panic!("{}: {}: {}", rule.key, err.code, rule.query));
    }
    Ok(())
}
