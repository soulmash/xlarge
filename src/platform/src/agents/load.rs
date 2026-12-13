//! `tools.load` (spec 193). Not an action: it writes nothing and lends nothing
//! the turn's filter has not already allowed. One call names modules. The
//! following requests of this turn offer those modules' action tools, and
//! `report.run` gains their sources. The next ask starts again from the three
//! fixed tools.

use std::collections::BTreeSet;

use serde_json::Value;

use super::provider::Tool;
use crate::error::{AppError, Result};

/// The tool's name. It is not an action of the registry.
pub const NAME: &str = "tools.load";

/// The most distinct modules one turn may load. A fifth is refused and the
/// four already loaded stay.
pub const MOST: usize = 4;

/// The one line a module contributes to the tool's description. It does not
/// name the module's actions, so adding actions does not change it.
pub fn line(module: &str) -> String {
    format!("{module}: this module's records and actions")
}

/// The tool, with the modules this person may use. An empty list is still the
/// tool: a call is then refused, the same way `screen.open` keeps an empty
/// screen enum.
pub fn tool(modules: &std::collections::BTreeMap<String, String>) -> Tool {
    let keys: Vec<&str> = modules.keys().map(String::as_str).collect();
    let description = modules.values().cloned().collect::<Vec<_>>().join("\n");
    let items = if keys.is_empty() {
        serde_json::json!({ "type": "string" })
    } else {
        serde_json::json!({ "type": "string", "enum": keys })
    };
    Tool {
        name: NAME.to_string(),
        summary: "Load one to four modules this person may use. Their actions, \
                  and that module's report sources, are on the next request of \
                  this turn and no later turn. A fifth module is refused. This \
                  writes nothing."
            .to_string(),
        input: serde_json::json!({
            "type": "object",
            "additionalProperties": false,
            "properties": {
                "modules": {
                    "type": "array",
                    "minItems": 1,
                    "maxItems": MOST,
                    "description": description,
                    "items": items
                }
            },
            "required": ["modules"]
        }),
    }
}

/// The modules this call adds, when every name is one the person may use and
/// the turn would still be within [`MOST`]. Nothing is written. A name outside
/// `allowed`, an empty list, or a shape that is not a list of names is
/// `agent.unknown_module` and loads nothing. One name too many is
/// `agent.too_many_modules` and loads nothing.
pub fn take(
    allowed: &BTreeSet<String>,
    loaded: &BTreeSet<String>,
    input: &Value,
) -> Result<Vec<String>> {
    let asked = names(input)?;
    for name in &asked {
        if !allowed.contains(name) {
            return Err(AppError::forbidden("agent.unknown_module")
                .with("module", name)
                .on_field("modules"));
        }
    }
    let mut next = loaded.clone();
    for name in &asked {
        next.insert(name.clone());
    }
    if next.len() > MOST {
        return Err(AppError::too_many("agent.too_many_modules").on_field("modules"));
    }
    Ok(asked)
}

/// The distinct module names, in the order the call named them.
fn names(input: &Value) -> Result<Vec<String>> {
    let Some(list) = input.get("modules").and_then(Value::as_array) else {
        return Err(AppError::forbidden("agent.unknown_module").on_field("modules"));
    };
    let mut names = Vec::new();
    for item in list {
        let Some(name) = item.as_str() else {
            return Err(AppError::forbidden("agent.unknown_module").on_field("modules"));
        };
        if name.is_empty() || names.iter().any(|seen| seen == name) {
            continue;
        }
        names.push(name.to_string());
    }
    if names.is_empty() {
        return Err(AppError::forbidden("agent.unknown_module").on_field("modules"));
    }
    Ok(names)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn allowed(names: &[&str]) -> BTreeSet<String> {
        names.iter().map(|name| (*name).to_string()).collect()
    }

    #[test]
    fn a_module_the_person_may_not_use_is_refused_and_loads_nothing() {
        let allowed = allowed(&["partners"]);
        let loaded = BTreeSet::new();
        let err = take(&allowed, &loaded, &json!({ "modules": ["stock"] })).expect_err("forged");
        assert_eq!(err.code, "agent.unknown_module");
        assert!(loaded.is_empty());

        let err = take(
            &allowed,
            &loaded,
            &json!({ "modules": ["partners", "stock"] }),
        )
        .expect_err("one forged name refuses the call");
        assert_eq!(err.code, "agent.unknown_module");
    }

    #[test]
    fn the_fifth_module_is_refused_and_four_stay() {
        let may = allowed(&["a", "b", "c", "d", "e"]);
        let mut loaded = allowed(&["a", "b", "c", "d"]);
        let err = take(&may, &loaded, &json!({ "modules": ["e"] })).expect_err("a fifth");
        assert_eq!(err.code, "agent.too_many_modules");
        assert_eq!(loaded.len(), 4);

        let again = take(&may, &loaded, &json!({ "modules": ["a", "b"] })).expect("already loaded");
        assert_eq!(again, vec!["a".to_string(), "b".to_string()]);
        loaded.extend(again);
        assert_eq!(loaded.len(), 4);

        let err = take(
            &may,
            &BTreeSet::new(),
            &json!({ "modules": ["a", "b", "c", "d", "e"] }),
        )
        .expect_err("five in one call");
        assert_eq!(err.code, "agent.too_many_modules");
    }

    #[test]
    fn a_repeated_name_counts_once() {
        let allowed = allowed(&["partners", "sales"]);
        let names = take(
            &allowed,
            &BTreeSet::new(),
            &json!({ "modules": ["partners", "partners", "sales"] }),
        )
        .expect("two modules");
        assert_eq!(names, vec!["partners".to_string(), "sales".to_string()]);
    }

    #[test]
    fn the_line_does_not_name_an_action() {
        let text = line("partners");
        assert!(!text.contains("partners.list"));
        assert!(text.starts_with("partners:"));
    }
}
