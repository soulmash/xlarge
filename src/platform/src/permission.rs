//! What a role may do, decided in one place.
//!
//! The previous system asserted roles at 635 call sites and forgot to at 305
//! more. The lesson is not "be careful": it is that a rule written out at every
//! call site is a rule that will be missed at one of them. Here the check
//! happens inside `Registry::call`, which is the only way an action runs, so
//! being covered is not something a handler can opt into or forget.
//!
//! A permission is `<module>.<verb>`. The verb says how far it reaches, and the
//! module says what it reaches into.

use crate::identity::Role;

/// How far a permission reaches.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verb {
    /// Looking at what is already there.
    Read,
    /// Changing the work: records, documents, the day's business.
    Write,
    /// Changing who may work and under what terms.
    Admin,
    /// Something a person does to their own things and nobody else's: their
    /// password, their notifications. Everybody signed in has it, because the
    /// action itself decides whose things it touches from the session rather
    /// than from anything the caller sends.
    Own,
    /// Deciding somebody else's request: approving it or refusing it.
    ///
    /// Its own verb rather than a kind of `write`, because the two are
    /// deliberately different things — the whole point of an approval is that
    /// the person who did the work is not the person who lets it through, and a
    /// module must be able to grant one without the other.
    ///
    /// It reaches everybody who does the work and not staff. That is wider than
    /// it looks, and it is the coarse gate rather than the real one: **a step
    /// names the role it needs, and the decider's role has to meet or exceed
    /// it** (`docs/invariants.md` 127). This answers "may this person take part
    /// in approvals at all"; the step answers "is this person senior enough for
    /// this one". Narrower here and four eyes between two operators — the
    /// commonest approval in a warehouse — could not be configured at all.
    Approve,
    /// A word nobody has given a meaning to yet. Refused to everyone but an
    /// owner, because a module that invents `partners.publish` must not find
    /// that half the workspace already had it. New authority is granted, never
    /// inherited by accident.
    Unknown,
}

impl Verb {
    pub fn of(permission: &str) -> Self {
        match permission.rsplit('.').next().unwrap_or("") {
            "read" | "list" | "view" => Verb::Read,
            "write" | "create" | "update" | "delete" => Verb::Write,
            "admin" => Verb::Admin,
            // `verify` is the same shape as `approve` and is deliberately a
            // separate word: in a laboratory, checking somebody else's result
            // and signing it off are two jobs held by two people. The coarse
            // gate treats them alike — both are "may this person pass judgement
            // on work that is not their own" — while the two permission names
            // stay distinct, which is what a finer grant will read.
            "approve" | "verify" => Verb::Approve,
            // Signing is the person's own act (spec 098): the action signs as
            // whoever is signed in, and never as a name the caller sends.
            "own" | "sign" => Verb::Own,
            _ => Verb::Unknown,
        }
    }
}

/// Whether a permission is about the workspace itself rather than the work done
/// in it: who may sign in, what the tenant is called, what it may use.
pub fn is_about_the_workspace(permission: &str) -> bool {
    matches!(
        permission.split('.').next().unwrap_or(""),
        "identity" | "tenant" | "platform" | "entitlement"
    )
}

/// May this role do this?
///
/// Five roles, and the rule fits on a page on purpose. Two of them, operator
/// and accountant, are the same today because every module in this build is
/// operational; the difference appears when the finance modules do, and it will
/// be drawn from the module's own declared group rather than from a list of
/// names kept here. Saying that plainly is better than inventing a distinction
/// now and being wrong about it for a year.
/// Whether this principal may do what a permission names — `allows`, with the
/// portal's line drawn first: a permission `<module>.portal` is for a customer
/// following their link and nobody else, and such a customer holds that and
/// nothing else. Then the role, a permission added on the account, or a
/// delegation the principal carries (spec 149). The registry and the menu
/// both ask this, so a screen a person is shown is a screen they may open.
pub fn allows_for(principal: &crate::identity::Principal, permission: &str) -> bool {
    // Open to anybody, signed in or not (spec 032): a read, which the registry
    // made sure of when it was added. A stranger holds that and nothing else.
    if is_public(permission) {
        return true;
    }
    if principal.is_stranger() {
        return false;
    }
    // A guest's pass and a `.guest` action are for each other alone, as the
    // portal is: a pass calls nothing else, and nobody else — an owner
    // included — calls one.
    let for_a_guest = is_for_a_guest(permission);
    if principal.guest.is_some() || for_a_guest {
        return principal.guest.is_some() && for_a_guest;
    }
    let for_the_portal = permission.ends_with(".portal");
    match (principal.portal.is_some(), for_the_portal) {
        (true, true) => true,
        // The one thing outside the portal a customer's session asks: the
        // shell drawing itself — its menu, which is filtered by this very
        // function, so it lists the portal and nothing else.
        (true, false) => permission == SHELL,
        (false, true) => false,
        // The role, or that exact string on the account, or a delegation.
        // A delegation reaches what an owner reaches, including `platform.*`,
        // which still cannot be stored on the account. The lines above stay
        // shut, so neither opens a guest or a portal permission.
        (false, false) => {
            allows(principal.role, permission)
                || principal
                    .added
                    .as_ref()
                    .is_some_and(|added| added.iter().any(|one| one == permission))
                || (principal.delegation.is_some() && allows(Role::Owner, permission))
        }
    }
}

/// Whether a permission opens an action to anybody, with no session at all
/// (spec 032): `<module>.public`. Only a read may carry it; `Registry::add`
/// refuses a write that does, so a stranger can look and never change.
pub fn is_public(permission: &str) -> bool {
    permission.ends_with(".public")
}

/// Whether a permission is for a guest's pass alone (spec 032):
/// `<module>.guest`.
pub fn is_for_a_guest(permission: &str) -> bool {
    permission.ends_with(".guest")
}

/// What the shell's own description asks: everybody signed in, a customer
/// following their link included.
pub const SHELL: &str = "shell.own";

pub fn allows(role: Role, permission: &str) -> bool {
    let verb = Verb::of(permission);
    let workspace = is_about_the_workspace(permission);
    match role {
        // Everything, including who else may be here.
        Role::Owner => true,
        // Runs the business, including inviting people, but cannot give away
        // the workspace itself or change what it may use.
        Role::Manager => match verb {
            Verb::Read | Verb::Write | Verb::Own => true,
            Verb::Admin | Verb::Approve => !workspace,
            Verb::Unknown => false,
        },
        // Does the work. Can see who is here, cannot change it.
        Role::Operator | Role::Accountant => match verb {
            Verb::Read | Verb::Own => true,
            Verb::Write | Verb::Approve => !workspace,
            Verb::Admin | Verb::Unknown => false,
        },
        // Reads, and nothing about the workspace at all.
        Role::Staff => verb == Verb::Own || (verb == Verb::Read && !workspace),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_owner_may_do_everything_and_a_staff_member_may_only_look() {
        for permission in [
            "partners.read",
            "partners.write",
            "identity.write",
            "tenant.admin",
        ] {
            assert!(allows(Role::Owner, permission), "owner: {permission}");
        }
        assert!(allows(Role::Staff, "partners.read"));
        for permission in ["partners.write", "identity.read", "tenant.admin"] {
            assert!(!allows(Role::Staff, permission), "staff: {permission}");
        }
    }

    #[test]
    fn a_manager_runs_the_business_but_does_not_own_the_workspace() {
        assert!(allows(Role::Manager, "partners.write"));
        assert!(allows(Role::Manager, "identity.write"), "may invite people");
        assert!(!allows(Role::Manager, "tenant.admin"), "may not sell it");
        assert!(!allows(Role::Manager, "entitlement.admin"));
    }

    #[test]
    fn someone_doing_the_work_cannot_change_who_does_it() {
        for role in [Role::Operator, Role::Accountant] {
            assert!(allows(role, "partners.write"), "{role}");
            assert!(allows(role, "identity.read"), "{role}");
            assert!(!allows(role, "identity.write"), "{role}");
            assert!(!allows(role, "partners.admin"), "{role}");
        }
    }

    /// `approve` is a verb this model knows, and it does not mean "the owner".
    ///
    /// An unfamiliar verb belongs to the owner alone, which is right for a word
    /// nobody has thought about and wrong for this one: a `stock.approve`
    /// permission would have worked for exactly one person per workspace, so
    /// four eyes on an adjustment would have meant the owner's, every time, in
    /// every workspace.
    ///
    /// Its reach is everybody who does the work, because **a step names the
    /// role it needs and the decider's role has to meet it** — the coarse gate
    /// here answers "may this person take part in approvals at all", and the
    /// step answers "is this person senior enough for this one". A verb
    /// narrower than a step's possible requirement would make four eyes between
    /// two operators unconfigurable, and that is the commonest approval there
    /// is in a warehouse.
    ///
    /// Staff is out: staff reads.
    #[test]
    fn the_word_approve_is_not_an_unknown_verb() {
        assert_eq!(Verb::of("stock.approve"), Verb::Approve);
        for role in [Role::Owner, Role::Manager, Role::Operator, Role::Accountant] {
            assert!(
                allows(role, "stock.approve"),
                "{role} may take part in approvals; which step they may decide is the \
                 step's own business"
            );
        }
        assert!(
            !allows(Role::Staff, "stock.approve"),
            "staff reads, and approving is not reading"
        );
        // And it is still not a way into the workspace itself.
        assert!(!allows(Role::Operator, "identity.approve"));
        assert!(!allows(Role::Manager, "tenant.approve"));
    }

    #[test]
    fn checking_somebody_elses_work_is_the_same_shape_as_approving_it() {
        // A second pair of eyes on somebody else's work. Left as an unknown
        // verb it would have been refused to everybody but the owner, so the
        // person whose job it is could not have done it — and nothing would
        // have said why.
        assert_eq!(Verb::of("quality.verify"), Verb::Approve);
        assert!(allows(Role::Manager, "quality.verify"));
        assert!(allows(Role::Operator, "quality.verify"));
        assert!(!allows(Role::Staff, "quality.verify"));
    }

    #[test]
    fn a_verb_nobody_has_defined_yet_belongs_to_the_owner_alone() {
        // A module inventing `partners.publish` must not find that everybody
        // already had it. New authority is refused until it is granted.
        assert_eq!(Verb::of("partners.publish"), Verb::Unknown);
        assert!(allows(Role::Owner, "partners.publish"));
        for role in [Role::Manager, Role::Operator, Role::Accountant, Role::Staff] {
            assert!(!allows(role, "partners.publish"), "{role}");
        }
    }

    /// `esign.sign` is the person's own signature (spec 098). The matrix, in
    /// that module, says which kind and meaning they may use. `esign.admin`
    /// is the key and that matrix: a manager's work, not an operator's.
    #[test]
    fn signing_is_the_persons_own_and_the_key_is_the_managers() {
        assert_eq!(Verb::of("esign.sign"), Verb::Own);
        assert_eq!(Verb::of("esign.admin"), Verb::Admin);
        for role in Role::ALL {
            assert!(allows(role, "esign.sign"), "{role}");
        }
        assert!(allows(Role::Manager, "esign.admin"));
        assert!(!allows(Role::Operator, "esign.admin"));
        assert!(!allows(Role::Staff, "esign.admin"));
        // A word still nobody has defined stays the owner's.
        assert_eq!(Verb::of("partners.publish"), Verb::Unknown);
    }

    #[test]
    fn everybody_may_look_after_their_own_things() {
        for role in Role::ALL {
            assert!(allows(role, "auth.own"), "{role}");
            assert!(allows(role, "notify.own"), "{role}");
        }
    }

    #[test]
    fn the_verb_is_read_from_the_end_of_the_name() {
        assert_eq!(Verb::of("partners.read"), Verb::Read);
        assert_eq!(Verb::of("stock.moves.write"), Verb::Write);
        assert_eq!(Verb::of("tenant.admin"), Verb::Admin);
        assert_eq!(Verb::of(""), Verb::Unknown);
    }
}
