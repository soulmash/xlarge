//! Every integration test of this crate, in one binary: each file beside this
//! one is a module of it. Each binary links every dependency again, so one
//! per file cost the disk and the linker that much again. A new file is named
//! here, or the platform's `tests/source.rs` says it never runs.

mod chart;
mod contracts;
mod lock_198;
mod rules;
mod skills_178;
mod tags_178;
mod through_the_door;

/// An account list names who can sign in. That is not daily-work data, so a
/// script cannot be granted it.
#[test]
fn unlinked_accounts_is_not_for_a_script() {
    let def = xlarge_module_employees::actions::definitions()
        .into_iter()
        .find(|def| def.name == "employees.unlinked_accounts")
        .expect("the action");
    assert!(!def.script_safe, "an account list is not daily-work data");
}
