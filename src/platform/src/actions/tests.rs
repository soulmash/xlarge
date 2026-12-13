use super::*;

#[test]
fn every_action_here_belongs_to_the_platform_rather_than_to_a_module() {
    // Two things follow from the name. Who may call it, because a
    // permission about the workspace is refused to the people who only do
    // the work; and that it needs no entitlement, because signing in and
    // being told things are not what a customer subscribes to.
    for def in definitions() {
        let module = crate::entitlement::module_of(def.name);
        assert!(
            crate::entitlement::is_platform(module),
            "{} would need a grant nobody gives",
            def.name
        );
        assert_eq!(
            module,
            crate::entitlement::module_of(def.permission),
            "{}: the action and its permission belong to the same part",
            def.name
        );
    }
}

#[test]
fn the_workspace_actions_are_refused_to_the_people_who_only_do_the_work() {
    for def in definitions() {
        if crate::permission::is_about_the_workspace(def.permission) {
            assert!(
                !crate::permission::allows(Role::Staff, def.permission),
                "{}",
                def.name
            );
        }
    }
}

#[test]
fn changing_what_someone_may_do_asks_first() {
    let defs = definitions();
    let changing = defs
        .iter()
        .find(|def| def.name == "identity.set_role")
        .expect("declared");
    assert!(changing.confirm, "it ends their sessions");
    assert_eq!(changing.kind, ActionKind::Write);
}
