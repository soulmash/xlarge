//! Approval gates by class (spec 211 §3).
//!
//! An action that moves money, binds in law, or leaves the workspace runs only
//! when a person runs it. Which class an action is in is the module's to say,
//! in the `[gates]` table of its `module.toml`:
//!
//! ```toml
//! [gates]
//! money = ["invoice.issue", "invoice.record_payment"]
//! outgoing = ["invoice.send"]
//! ```
//!
//! The registry reads that table when the build is put together
//! (`Registry::gate_actions`) and answers `Registry::gate` and
//! `Registry::is_gated`. The class is kept beside the action rather than as a
//! field of every `ActionDef` literal: about two thousand of those exist, and
//! the classes belong to the module that declares them. A `confirm: true`
//! action is gated too, whatever its class.
//!
//! A list can miss one, so the list is not all there is. The code that posts
//! to the ledger, spends credits, sends out of the workspace or publishes
//! says so on the line before it does ([`reached`]); under an agent's write
//! that line refuses, whatever the action is called and whether or not its
//! module named it. The class a module declares is what
//! turns the agent's call into a proposal a person approves; the line is what
//! holds when nobody declared one.

use std::future::Future;

use crate::error::{AppError, Result};

tokio::task_local! {
    /// The write an agent is running on this task, or none inside a person's
    /// standing word (an automation rule they wrote) that the write set off.
    static AN_AGENTS_WRITE: Option<&'static str>;
}

/// Run an agent's write. Whatever it reaches that posts, pays, sends or
/// publishes is refused at that line ([`reached`]), its hooks' work too.
pub async fn fenced<T>(action: &'static str, work: impl Future<Output = T>) -> T {
    AN_AGENTS_WRITE.scope(Some(action), work).await
}

/// Run what a person decided before the agent came: an automation rule they
/// wrote runs as it does after anybody's write.
pub async fn unfenced<T>(work: impl Future<Output = T>) -> T {
    AN_AGENTS_WRITE.scope(None, work).await
}

/// Said on the line before money moves (a post to the ledger, a payment, a
/// credit spent) or something leaves the workspace (a mail, a message, a
/// page published). Under an agent's write it refuses with
/// `agent.needs_the_person`, before anything of it happened; for a person,
/// a script, the machine or anybody else it says nothing.
pub fn reached(gate: Gate) -> Result<()> {
    match AN_AGENTS_WRITE.try_with(|action| *action) {
        Ok(Some(action)) => {
            tracing::warn!(
                action,
                gate = gate.as_str(),
                "refused: an agent's write reached what only a person may do"
            );
            Err(AppError::forbidden("agent.needs_the_person")
                .with("action", action)
                .with("gate", gate.as_str()))
        }
        Ok(None) | Err(_) => Ok(()),
    }
}

/// The approval class of an action (spec 211 §3, ADR 0035): what only a
/// person may run, because it moves money, binds in law, or leaves the
/// workspace. A module declares its classes in the `[gates]` table of its
/// `module.toml`; the registry keeps them beside the actions, and an action
/// nobody named is `None`. A gated action is never script-safe, and an agent
/// under a lending only proposes it (`crate::proposal`): a person approves.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Gate {
    #[default]
    None,
    Money,
    Legal,
    Outgoing,
}

impl Gate {
    pub fn as_str(self) -> &'static str {
        match self {
            Gate::None => "none",
            Gate::Money => "money",
            Gate::Legal => "legal",
            Gate::Outgoing => "outgoing",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Gate;
    use crate::context::Ctx;
    use crate::error::Result;
    use crate::manifest::{GatesDecl, ModuleManifest};
    use crate::registry::{ActionDef, ActionKind, Registry};

    fn nothing(_: Ctx, _: serde_json::Value) -> crate::registry::ActionResult {
        Box::pin(async { Ok(serde_json::Value::Null) })
    }

    fn def(name: &'static str, kind: ActionKind, confirm: bool, script_safe: bool) -> ActionDef {
        ActionDef {
            name,
            permission: "invoice.write",
            kind,
            confirm,
            script_safe,
            summary: "",
            personal: &[],
            handler: nothing,
        }
    }

    fn registry() -> Result<Registry> {
        let mut registry = Registry::new();
        registry.add([
            def("invoice.send", ActionKind::Write, false, false),
            def("invoice.issue", ActionKind::Write, true, false),
            def("invoice.create", ActionKind::Write, false, true),
            def("invoice.invoices", ActionKind::Read, false, true),
            def("partners.create", ActionKind::Write, false, false),
        ])?;
        Ok(registry)
    }

    fn gates(money: &[&str], legal: &[&str], outgoing: &[&str]) -> GatesDecl {
        let names = |list: &[&str]| list.iter().map(|name| name.to_string()).collect();
        GatesDecl {
            money: names(money),
            legal: names(legal),
            outgoing: names(outgoing),
        }
    }

    #[test]
    fn a_declared_write_answers_its_class_and_is_gated() -> Result<()> {
        let mut registry = registry()?;
        registry.gate_actions("invoice", &gates(&[], &[], &["invoice.send"]))?;
        assert_eq!(registry.gate("invoice.send"), Gate::Outgoing);
        assert!(registry.is_gated(registry.get("invoice.send")?));
        Ok(())
    }

    #[test]
    fn an_action_nobody_named_is_none_and_a_confirm_is_gated_all_the_same() -> Result<()> {
        let registry = registry()?;
        assert_eq!(registry.gate("partners.create"), Gate::None);
        assert!(!registry.is_gated(registry.get("partners.create")?));
        assert_eq!(registry.gate("invoice.issue"), Gate::None);
        assert!(registry.is_gated(registry.get("invoice.issue")?));
        Ok(())
    }

    #[test]
    fn a_name_in_gates_that_is_no_action_stops_the_boot() -> Result<()> {
        let mut registry = registry()?;
        let refused = registry
            .gate_actions("invoice", &gates(&["invoice.sned"], &[], &[]))
            .expect_err("a typo gates nothing");
        assert_eq!(refused.code, "registry.gate_on_no_action");
        Ok(())
    }

    #[test]
    fn a_gate_on_a_read_another_modules_write_a_script_safe_one_or_twice_stops_the_boot()
    -> Result<()> {
        for (module, decl, code) in [
            (
                "invoice",
                gates(&["invoice.invoices"], &[], &[]),
                "registry.gate_on_a_read",
            ),
            (
                "invoice",
                gates(&[], &["partners.create"], &[]),
                "registry.gate_of_another_module",
            ),
            (
                "invoice",
                gates(&["invoice.create"], &[], &[]),
                "registry.gated_script_safe",
            ),
            (
                "invoice",
                gates(&["invoice.send"], &[], &["invoice.send"]),
                "registry.gated_twice",
            ),
        ] {
            let mut registry = registry()?;
            let refused = registry
                .gate_actions(module, &decl)
                .expect_err("refused at boot");
            assert_eq!(refused.code, code, "{decl:?}");
        }
        Ok(())
    }

    #[test]
    fn a_class_the_manifest_misspells_is_refused_when_it_is_read() {
        let text = |gates: &str| {
            format!(
                "key = \"invoice\"\nname = \"Invoice\"\ngroup = \"commercial\"\n\
                 edition = \"community\"\nschema_version = 1\n\n[gates]\n{gates}\n"
            )
        };
        let read = ModuleManifest::parse(&text("money = [\"invoice.issue\"]")).expect("a manifest");
        assert_eq!(read.gates.money, vec!["invoice.issue".to_string()]);
        assert!(ModuleManifest::parse(&text("mony = [\"invoice.issue\"]")).is_err());
    }
}
