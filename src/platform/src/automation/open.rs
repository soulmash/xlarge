//! The tables a rule may name, as the modules' `[[automation]]` entries say.

use std::collections::BTreeMap;

use crate::entitlement;
use crate::erasure::plain;
use crate::error::{AppError, Result};
use crate::manifest::AutomationDecl;
use crate::registry::{ActionKind, Registry};

/// One table a module opened to rules.
#[derive(Debug, Clone)]
pub struct OpenTable {
    /// What a rule's author must be allowed, to have their rule read it.
    pub(super) read: String,
    /// The company predicate of its query, empty for a shared table. None for
    /// one that follows the record it is about.
    pub(super) wall: Option<String>,
    writes: BTreeMap<String, &'static str>,
}

impl OpenTable {
    /// Read one declaration against the actions of this build. Anything that
    /// does not hold stops the boot.
    pub(crate) fn read(registry: &Registry, module: &str, decl: &AutomationDecl) -> Result<Self> {
        let wrong = |because: &str| {
            AppError::internal("registry.bad_rule_table")
                .with("module", module)
                .with("table", decl.table.as_str())
                .with("because", because)
        };
        if !plain(&decl.table) {
            return Err(wrong("the table is not a plain name"));
        }
        let wall = match (&decl.company, &decl.shared, decl.about) {
            (Some(path), None, false) if path.split('.').all(plain) => Some(company(path)),
            (None, Some(reason), false) if !reason.trim().is_empty() => Some(String::new()),
            (None, None, true) => None,
            _ => return Err(wrong("it must say one way its company is told")),
        };
        let mut writes = BTreeMap::new();
        for (field, name) in &decl.writes {
            let def = registry.get(name).map_err(|_| wrong("no such action"))?;
            if !plain(field) {
                return Err(wrong("a field is not a plain name"));
            }
            if module != "platform" && entitlement::module_of(def.name) != module {
                return Err(wrong("an action is another module's"));
            }
            // Nobody sits at a rule's write to confirm it or to prove who they
            // are, so an action that asks for a person is never a rule's.
            if def.kind != ActionKind::Write
                || registry.is_gated(def)
                || crate::identity::needs_step_up(def.name)
            {
                return Err(wrong("an action is a read, or asks for a person"));
            }
            writes.insert(field.clone(), def.name);
        }
        Ok(Self {
            read: if decl.about {
                "activities.read".to_string()
            } else {
                format!("{module}.read")
            },
            wall,
            writes,
        })
    }

    /// The action that owns this field, where a rule may change it.
    pub fn writer(&self, field: &str) -> Option<&'static str> {
        self.writes.get(field).copied()
    }

    /// Every field a rule may change, with the action that owns it.
    pub fn writers(&self) -> impl Iterator<Item = (&str, &'static str)> {
        self.writes
            .iter()
            .map(|(field, action)| (field.as_str(), *action))
    }
}

/// The predicate for a company at the end of `path`. A row with no company yet
/// is the workspace's first company's, as everywhere (spec 189). One whose
/// parent is gone has no company to tell, and is nobody's.
fn company(path: &str) -> String {
    let parent = path
        .rsplit_once('.')
        .map(|(parent, _)| format!(" AND {parent}.id != NONE"))
        .unwrap_or_default();
    format!("{parent} AND record::id({path} ?? type::record('company', 'the')) IN $xl_companies")
}
