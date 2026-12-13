use crate::error::{AppError, Result};

use super::{ActionKind, Ctx, Registry};

impl Registry {
    /// Add a module's sets of rights a person may lend an agent (spec 033).
    ///
    /// Checked at boot: the name is the module's own (`sales.drafting_quotes`),
    /// every action is one this build has, of the module or one it depends
    /// on, none is open to a stranger, a guest
    /// or a portal, and the rate and the days are a sensible size. An action
    /// that asks to be confirmed may be named: an agent proposes it, and the
    /// person takes it.
    pub fn lendable(
        &mut self,
        module: &str,
        depends_on: &[String],
        decls: &[crate::manifest::LendsDecl],
    ) -> Result<()> {
        for decl in decls {
            let refused = |why: &str| {
                AppError::internal("registry.bad_lending_set")
                    .with("set", &decl.name)
                    .with("why", why)
            };
            let word = decl
                .name
                .strip_prefix(module)
                .and_then(|rest| rest.strip_prefix('.'))
                .ok_or_else(|| refused("its name is not the module's"))?;
            if !crate::erasure::plain(word) {
                return Err(refused("its name is not a plain word"));
            }
            if decl.actions.is_empty() {
                return Err(refused("it names no action"));
            }
            for action in &decl.actions {
                let def = self.get(action)?;
                let of = crate::entitlement::module_of(action);
                if of != module && !depends_on.iter().any(|dep| dep == of) {
                    return Err(refused("an action is of a module it does not depend on"));
                }
                if crate::permission::is_public(def.permission)
                    || crate::permission::is_for_a_guest(def.permission)
                    || def.permission.ends_with(".portal")
                {
                    return Err(refused("an action is not a person's"));
                }
            }
            if !(1..=600).contains(&decl.rate) || !(1..=365).contains(&decl.days) {
                return Err(refused("its rate or its days are out of range"));
            }
            let rights = crate::lending::Rights {
                name: decl.name.clone(),
                summary: decl.summary.clone(),
                actions: decl.actions.clone(),
                rate: i64::from(decl.rate),
                days: i64::from(decl.days),
            };
            crate::lending::know(&rights);
            if self
                .tables_mut()
                .lendable
                .insert(decl.name.clone(), rights)
                .is_some()
            {
                return Err(refused("it is named twice"));
            }
        }
        Ok(())
    }

    /// The set a person lends a connector unless they choose another (spec
    /// 036): every read of this build that a person makes, and nothing that
    /// writes. Made once every module's actions are in, so a module's new read
    /// is in it without anybody listing it. What a person may not read stays
    /// refused by the one permission check; this only says what an agent was
    /// not lent.
    ///
    /// Left out: the reads that are about the machinery of trust rather than
    /// the work — keys, hooks, lendings and models, the chain itself, erasure
    /// — and a person's conversations with the team, which no model reads at
    /// any level (spec 036).
    pub fn lend_reading(&mut self) -> Result<()> {
        let actions: Vec<String> = self
            .iter()
            .filter(|def| def.kind == ActionKind::Read)
            .filter(|def| {
                !crate::permission::is_public(def.permission)
                    && !crate::permission::is_for_a_guest(def.permission)
                    && !def.permission.ends_with(".portal")
                    && def.permission != "platform.admin"
            })
            .filter(|def| {
                !crate::connector::NEVER_LENT
                    .iter()
                    .any(|prefix| def.name.starts_with(prefix))
            })
            .map(|def| def.name.to_string())
            .collect();
        if actions.is_empty() {
            return Err(AppError::internal("registry.bad_lending_set")
                .with("set", crate::connector::READING)
                .with("why", "it names no action"));
        }
        let rights = crate::lending::Rights {
            name: crate::connector::READING.into(),
            summary:
                "Read what you may read: every list and record your role opens, and nothing written"
                    .into(),
            actions,
            rate: 600,
            days: 30,
        };
        crate::lending::know(&rights);
        if self
            .tables_mut()
            .lendable
            .insert(rights.name.clone(), rights)
            .is_some()
        {
            return Err(AppError::internal("registry.bad_lending_set")
                .with("set", crate::connector::READING)
                .with("why", "it is named twice"));
        }
        Ok(())
    }

    /// Each module's writes a connector may be lent (spec 211):
    /// `<module>.agent_writes`, every write of the module that a person
    /// makes, generated once every action is in, as the reading set is, so a
    /// module's new write is in it without anybody listing it. A module with
    /// none has no set, and no scope. What the person may not do stays refused
    /// by the role check, which runs after the lending's.
    pub fn lend_writing<'m>(&mut self, modules: impl IntoIterator<Item = &'m str>) -> Result<()> {
        for module in modules {
            let actions: Vec<String> = self
                .iter()
                .filter(|def| def.kind == ActionKind::Write)
                .filter(|def| crate::entitlement::module_of(def.name) == module)
                .filter(|def| {
                    !crate::permission::is_public(def.permission)
                        && !crate::permission::is_for_a_guest(def.permission)
                        && !def.permission.ends_with(".portal")
                        && def.permission != "platform.admin"
                })
                .filter(|def| {
                    !crate::connector::NEVER_LENT
                        .iter()
                        .any(|prefix| def.name.starts_with(prefix))
                })
                // A gated write stays in the set: an agent's call of it is kept
                // as a proposal a person approves (spec 211 §3), never run.
                .map(|def| def.name.to_string())
                .collect();
            if actions.is_empty() {
                continue;
            }
            let rights = crate::lending::Rights {
                name: crate::lending::agent_writes_of(module),
                summary: format!("Change what you may change in {module}, and nothing elsewhere"),
                actions,
                rate: crate::connector::WRITING_RATE,
                days: crate::connector::WRITING_DAYS,
            };
            crate::lending::know(&rights);
            if self
                .tables_mut()
                .lendable
                .insert(rights.name.clone(), rights)
                .is_some()
            {
                return Err(AppError::internal("registry.bad_lending_set")
                    .with("set", crate::lending::agent_writes_of(module))
                    .with("why", "it is named twice"));
            }
        }
        Ok(())
    }

    /// A set of rights a person may lend, by name.
    pub fn rights(&self, name: &str) -> Option<&crate::lending::Rights> {
        self.tables.lendable.get(name)
    }
    /// Of the lendings an agent holds, the first whose set names this action.
    pub fn lending_for<'a>(&self, ctx: &'a Ctx, action: &str) -> Option<&'a crate::lending::Lent> {
        ctx.principal().lendings.iter().find(|lent| {
            self.tables
                .lendable
                .get(&lent.rights)
                .is_some_and(|set| set.actions.iter().any(|named| named == action))
        })
    }
}
