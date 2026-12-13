//! The time limits this build's actions and scripts run to. A server has the
//! product's own; this crate's walks, which are not about a limit, have ones a
//! busy machine does not reach. So `action.took_too_long` or
//! `scripts.too_long` in a walk is a regression, not a loaded machine.

use std::time::Instant;

use xlarge_platform::db::TEST_BUDGET;
use xlarge_platform::registry::Registry;

/// An empty registry with this build's read deadline.
pub(crate) fn registry() -> Registry {
    registry_of(cfg!(test))
}

/// The clock a script's wall time is read from.
pub(crate) fn script_clock() -> xlarge_scripts::Now {
    script_clock_of(cfg!(test))
}

/// `walks` is the seam a test proves a server's own limits through.
fn registry_of(walks: bool) -> Registry {
    if walks {
        Registry::new().with_read_deadline(TEST_BUDGET)
    } else {
        Registry::new()
    }
}

fn script_clock_of(walks: bool) -> xlarge_scripts::Now {
    if walks {
        xlarge_scripts::stopped_clock
    } else {
        Instant::now
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use xlarge_platform::calendar::WAIT;
    use xlarge_platform::db::READ_DEADLINE;

    use super::*;

    #[test]
    fn a_server_keeps_the_product_s_limits() {
        let server = registry_of(false);
        assert_eq!(server.read_budget(READ_DEADLINE), Duration::from_secs(30));
        assert_eq!(server.read_budget(WAIT), Duration::from_secs(4));
        assert_eq!(xlarge_scripts::WALL_SECS, 2);
        let now = script_clock_of(false);
        let before = now();
        std::thread::sleep(Duration::from_millis(2));
        assert!(now() > before, "a server's scripts are timed");
    }

    #[test]
    fn a_walk_is_not_cut_by_a_busy_machine() {
        let walks = crate::modules::registry().expect("the registry");
        assert_eq!(walks.read_budget(READ_DEADLINE), TEST_BUDGET);
        let now = script_clock();
        let before = now();
        std::thread::sleep(Duration::from_millis(2));
        assert_eq!(now(), before);
    }
}
