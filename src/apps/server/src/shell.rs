//! What is xlarge's own about the shell: which screens the platform puts in
//! the menu beside the modules' own, and the menu's groups in the order the
//! previous panel's people knew (spec 007). The shell itself — the menu, the
//! palette, the metrics — is the door's (`xlarge_door::shell`, ADR 0031) and
//! reads these through `crate::modules::XlargeProduct`.

pub use xlarge_door::shell::definitions;
#[cfg(test)]
#[allow(unused_imports)]
pub(crate) use xlarge_door::shell::{group_accent, group_rank, may_open, needs_a_record};

/// The screens the platform itself puts in the menu: screen, label, group,
/// order and icon. A module declares its own in its manifest; these belong to
/// no module, so they are declared here.
pub(crate) const PLATFORM_NAV: [(&str, &str, &str, i32, &str); 47] = [
    // A report somebody needs, asked for and answered (spec 038): each
    // person's own, and every request for the leaders.
    (
        "reports.mine",
        "reports.nav.mine",
        "daily_work",
        12,
        "file-text",
    ),
    (
        "reports.requests",
        "reports.nav.requests",
        "daily_work",
        13,
        "inbox",
    ),
    // A quote's and an invoice's own words, by language (spec 133).
    (
        "branding.words",
        "branding.nav.words",
        "system",
        47,
        "file-text",
    ),
    // The workspace's number series, the owner's (spec 133).
    (
        "series.list",
        "series.nav.series",
        "system",
        46,
        "list-checks",
    ),
    // Reports sent on a schedule, with their data (spec 133): the leaders'.
    (
        "reports.schedules",
        "reports.nav.schedules",
        "daily_work",
        14,
        "calendar-clock",
    ),
    // The owner's notes on the modules' screens (spec 131).
    (
        "module_notes.list",
        "module_notes.nav.notes",
        "system",
        45,
        "notebook",
    ),
    // What is waiting for this person, first thing.
    (
        "shell.dashboard",
        "shell.nav.dashboard",
        "daily_work",
        1,
        "dashboard",
    ),
    // The workspace's figures for a period, the owner's and the managers'
    // (spec 038).
    (
        "shell.overview",
        "shell.nav.overview",
        "daily_work",
        2,
        "gauge",
    ),
    // Dashboards a person builds, and the three the product ships (spec 178).
    (
        "shell.boards",
        "dashboards.nav",
        "daily_work",
        3,
        "dashboard",
    ),
    (
        "approvals.waiting",
        "approvals.nav.waiting",
        "daily_work",
        10,
        "check-circle",
    ),
    // Loading a spreadsheet is the first thing a workspace does on its first
    // day, and until now it could only be done from a command line.
    (
        "imports.jobs",
        "imports.nav.imports",
        "system",
        50,
        "upload",
    ),
    // Who changed what, and when: the chain read back (spec 008). Shown to
    // the owner and the managers only, because `audit.list` is theirs.
    ("audit.log", "audit.nav.log", "system", 60, "history"),
    // From which amount a subject asks for somebody's yes (spec 009): the
    // owner sets it, the managers see it, because `approvals.policies` is
    // theirs.
    (
        "approvals.tiers",
        "approvals.nav.tiers",
        "system",
        70,
        "scale",
    ),
    // Fields of the workspace's own on its records, and the tables of rules
    // that answer them and the tiers (spec 134): the owner sets them, the
    // managers see them.
    ("fields.list", "fields.nav.list", "system", 72, "panels"),
    ("rules.list", "rules.nav.list", "system", 73, "list-checks"),
    ("scripts.list", "scripts.nav.list", "system", 74, "cpu"),
    // Approval authority lent for a range of days (spec 025).
    (
        "approvals.delegations",
        "approvals.nav.delegations",
        "system",
        71,
        "users",
    ),
    // Several workspaces read together, by whoever owns them all (spec 083).
    (
        "workspace.group",
        "workspace.nav.group",
        "system",
        87,
        "network",
    ),
    // The whole workspace in one file, the owner's alone (spec 082).
    (
        "workspace.takeouts",
        "workspace.nav.takeouts",
        "system",
        99,
        "download",
    ),
    // Which modules the workspace has, its kind and its bundles: the
    // owner's to switch and the managers' to read (spec 081).
    (
        "workspace.modules",
        "workspace.nav.modules",
        "system",
        88,
        "layers",
    ),
    // What the workspace pays (spec 146): the owner and the managers read
    // it, and the owner asks the team to buy.
    (
        "workspace.subscription",
        "workspace.nav.subscription",
        "system",
        86,
        "file-text",
    ),
    // Whose name is on the paper a report leaves on. Beside the people, not
    // beside the work: it is a decision about the workspace itself.
    (
        "platform.branding",
        "branding.nav.branding",
        "system",
        89,
        "stamp",
    ),
    (
        "identity.people",
        "identity.nav.people",
        "system",
        90,
        "users",
    ),
    // Erasing a person's data: the owner's and the managers' (spec 030).
    ("erasure.page", "erasure.nav.page", "system", 91, "user-x"),
    // Who is told what, at which address: the owner's (spec 023).
    (
        "webhooks.endpoints",
        "webhooks.nav.endpoints",
        "system",
        92,
        "network",
    ),
    // Keys that act as a person: the owner's (spec 023).
    ("apikeys.keys", "apikeys.nav.keys", "system", 93, "key"),
    // Which provider the workspace's people sign in with: the owner's
    // (spec 074).
    (
        "identity.single-sign-on",
        "identity.nav.single_sign_on",
        "system",
        96,
        "shield-check",
    ),
    // A directory people sign in with: the owner's (spec 178, B53).
    ("identity.ldap", "identity.nav.ldap", "system", 96, "key"),
    // The mail the workspace sent or is sending: the owner's and the
    // managers' (spec 076).
    ("mail.list", "mail.nav.list", "system", 97, "inbox"),
    // The mail server the workspace's mail goes through: the owner's
    // (spec 076).
    ("mail.server", "mail.nav.server", "system", 98, "network"),
    // The model the assistant talks to, and how much it is shown: the
    // owner's (spec 033).
    ("agents.model", "agents.nav.model", "system", 94, "cpu"),
    // Agents outside, such as Claude at claude.ai: the owner's switch
    // (spec 036). Shown only where the server offers it.
    (
        "agents.connector",
        "agents.nav.connector",
        "system",
        95,
        "link",
    ),
    // One month of every dated thing this person may see (spec 111).
    (
        "calendar.month",
        "calendar.nav.month",
        "daily_work",
        4,
        "calendar",
    ),
    // A request in words, under a set of rights the person lent (spec 033).
    (
        "agents.assistant",
        "agents.nav.assistant",
        "daily_work",
        5,
        "cpu",
    ),
    // A person's conversations with the assistant, and what it remembers of
    // them (spec 095): their own.
    (
        "agents.conversations",
        "agents.nav.conversations",
        "daily_work",
        6,
        "history",
    ),
    (
        "agents.memory",
        "agents.nav.memory",
        "account",
        95,
        "notebook",
    ),
    // The workspace's own instructions to the assistant: the owner's
    // (spec 095).
    (
        "agents.instructions",
        "agents.nav.instructions",
        "system",
        94,
        "file-text",
    ),
    // What a person lent the assistant, and taking it back (spec 033).
    (
        "agents.lendings",
        "agents.nav.lendings",
        "account",
        97,
        "key",
    ),
    // The programs a person let act for them, and ending one (spec 036).
    // Shown only where the server offers connectors.
    (
        "agents.connectors",
        "agents.nav.connectors",
        "account",
        96,
        "link",
    ),
    // Everybody's: an owner invited with a code has no password until they
    // choose one here.
    // Everybody's too: where a person deletes their own account (spec 014).
    ("auth.account", "auth.nav.account", "account", 98, "id-card"),
    ("auth.password", "auth.nav.password", "account", 99, "key"),
    // A short address and how often it was opened (spec 178). The count is a
    // number. Nothing of who opened it is kept.
    ("links.list", "links.nav.list", "daily_work", 16, "link"),
    // Scores given for a record (spec 178). Who gave a score is not kept.
    (
        "rating.report",
        "rating.nav.report",
        "daily_work",
        17,
        "star",
    ),
    // What is still open for this person (spec 178). A to-do can stand
    // alone, with no record. The count sits on the entry when there is one.
    (
        "activities.mine",
        "activities.nav.mine",
        "daily_work",
        18,
        "list-checks",
    ),
    // A named list of steps, launched on a record together (spec 178).
    (
        "activities.plans",
        "activities.nav.plans",
        "daily_work",
        19,
        "clipboard-list",
    ),
    // A member asks a manager to turn a module on (spec 178). The request
    // also sits in each manager's activities.
    (
        "install.ask",
        "install.nav.ask",
        "daily_work",
        20,
        "list-checks",
    ),
    (
        "install.open",
        "install.nav.open",
        "daily_work",
        21,
        "inbox",
    ),
];

/// The menu's groups, in the order they are shown, each with its colour: the
/// previous panel's seven, which its people knew their way around (spec 007),
/// and a customer's own.
///
/// The order is also the screen a person lands on, because the client opens
/// whatever the server put first. The list exists because sorting by the
/// group's own name once put the dashboard **last**: the first screen of the
/// product was decided by the alphabet. A group nobody names here comes after
/// these, in its own name's order and in slate, so a new module still appears
/// in the menu with no edit to this file.
pub(crate) const GROUPS: [(&str, &str); 8] = [
    ("daily_work", "blue"),
    ("laboratory", "teal"),
    ("quality", "rose"),
    ("commercial", "indigo"),
    ("organisation", "purple"),
    ("system", "info"),
    ("account", "slate"),
    // The one group a customer following their link is shown.
    ("portal", "teal"),
];

#[cfg(test)]
mod tests {
    use super::*;
    use xlarge_platform::registry::ActionKind;
    use xlarge_platform::{entitlement, permission};

    /// The previous panel's groups, in its order and with colours the client
    /// has; a group nobody named after them, in slate; and the dashboard first,
    /// because the first entry is where a person lands (spec 007).
    #[test]
    fn the_menu_is_in_the_old_panels_groups_and_an_unknown_one_comes_last_in_slate() {
        crate::modules::install();
        let keys: Vec<&str> = GROUPS.iter().map(|(key, _)| *key).collect();
        assert_eq!(
            keys[..7],
            [
                "daily_work",
                "laboratory",
                "quality",
                "commercial",
                "organisation",
                "system",
                "account"
            ]
        );
        for (group, accent) in GROUPS {
            assert!(
                xlarge_catalog::accent::ALL.contains(&accent),
                "{group} is drawn in {accent}, which the client has no classes for"
            );
        }
        assert_eq!(group_rank("a_module_of_its_own"), GROUPS.len());
        assert_eq!(group_accent("a_module_of_its_own"), "slate");
        let first = PLATFORM_NAV
            .iter()
            .min_by_key(|(_, _, group, order, _)| (group_rank(group), *order))
            .expect("the shell's own entries");
        assert_eq!(first.0, "shell.dashboard");
    }

    #[test]
    fn the_shell_is_a_read_that_needs_no_grant() {
        let defs = definitions();
        let shell = defs.first().expect("declared");
        assert_eq!(shell.kind, ActionKind::Read);
        assert!(
            entitlement::is_platform(entitlement::module_of(shell.name)),
            "a workspace with no grants must still be able to draw itself"
        );
        // Everybody who is signed in, including somebody who may only look.
        assert!(permission::allows(
            xlarge_platform::identity::Role::Staff,
            shell.permission
        ));
    }
}
