//! What every face can do, named once.
//!
//! The terminal UI, the command line and the MCP server (spec 147, task 6) are
//! three ways into the same list. The tests in `src/apps/harbor` walk it, so an
//! action added here without a command or without an MCP tool is a red test
//! rather than a gap only a reader of three files would find.

/// One thing a person or an agent can ask Harbor to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Action {
    /// The word every face uses for it. The MCP tool is the same word.
    pub name: &'static str,
    /// Whether it changes the machine. A face asks before doing one.
    pub writes: bool,
}

/// Every action this slice ships, in the order a person meets them.
pub const ACTIONS: &[Action] = &[
    Action {
        name: "check",
        writes: false,
    },
    Action {
        name: "status",
        writes: false,
    },
    Action {
        name: "install",
        writes: true,
    },
    Action {
        name: "logs",
        writes: false,
    },
    Action {
        name: "backup",
        writes: true,
    },
    Action {
        name: "backup_list",
        writes: false,
    },
    Action {
        name: "restore",
        writes: true,
    },
    Action {
        name: "update",
        writes: true,
    },
    Action {
        name: "rollback",
        writes: true,
    },
];

/// The action with this name, if this build has it.
pub fn find(name: &str) -> Option<&'static Action> {
    ACTIONS.iter().find(|action| action.name == name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_action_has_one_entry() {
        let mut names: Vec<&str> = ACTIONS.iter().map(|action| action.name).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), ACTIONS.len());
        assert!(find("check").is_some_and(|action| !action.writes));
        assert!(find("install").is_some_and(|action| action.writes));
        assert!(find("nonesuch").is_none());
    }

    #[test]
    fn the_actions_that_change_the_machine_are_the_ones_a_face_asks_about() {
        let writing: Vec<&str> = ACTIONS
            .iter()
            .filter(|action| action.writes)
            .map(|action| action.name)
            .collect();
        assert_eq!(
            writing,
            vec!["install", "backup", "restore", "update", "rollback"]
        );
    }
}
