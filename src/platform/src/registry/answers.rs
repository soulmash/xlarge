use std::collections::BTreeSet;

/// Where an action's answer comes from, for the leak guard (spec 148, test 3).
///
/// A workspace's records must never leave for a model, and an answer the build
/// itself wrote — a manifest's module, action or field name, an article, a
/// dictionary word — is not one of them. A model may rightly write those names
/// in its next call, so recording them as tool values refuses a safe request.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Answers {
    /// The answer is the workspace's: every leaf is recorded.
    #[default]
    Workspace,
    /// The whole answer is the build's own text: nothing is recorded.
    Product,
    /// Some keys, at any depth, are the build's own text; the rest of the
    /// answer is the workspace's. A mixed answer is split before recording.
    Mixed(&'static [&'static str]),
}

impl Answers {
    /// The workspace's part of an answer, which the guard must record, and the
    /// build's part, which it must exempt. A product key exempts only a leaf
    /// that is one of the build's own strings (`known`); a value in that key
    /// that the build does not know is the workspace's and is recorded. Even
    /// an answer declared wholly the workspace's keeps out the build's own
    /// strings: a record's `kind` is the build's vocabulary, not its value.
    pub fn split(
        self,
        answer: &serde_json::Value,
        known: &BTreeSet<String>,
    ) -> (serde_json::Value, serde_json::Value) {
        match self {
            Self::Workspace => (without_known(answer, known), serde_json::Value::Null),
            Self::Product => (serde_json::Value::Null, answer.clone()),
            Self::Mixed(product) => split_product(answer, product, known),
        }
    }
}

/// A value without the leaves the build itself wrote: those are not workspace
/// values and the guard must not record them.
fn without_known(value: &serde_json::Value, known: &BTreeSet<String>) -> serde_json::Value {
    use serde_json::Value;
    match value {
        Value::String(text) => {
            if known.contains(text) {
                Value::Null
            } else {
                Value::String(text.clone())
            }
        }
        Value::Number(number) => {
            if known.contains(&number.to_string()) {
                Value::Null
            } else {
                Value::Number(number.clone())
            }
        }
        Value::Array(items) => Value::Array(
            items
                .iter()
                .map(|item| without_known(item, known))
                .collect(),
        ),
        Value::Object(map) => Value::Object(
            map.iter()
                .map(|(key, inner)| (key.clone(), without_known(inner, known)))
                .collect(),
        ),
        other => other.clone(),
    }
}

/// Split one value into its workspace part and its product part. A product key
/// takes only the leaves this build wrote; every other key is walked, so a
/// list's rows may each hold a product field (`screen`) beside a record's own
/// (`title`).
fn split_product(
    value: &serde_json::Value,
    product: &[&str],
    known: &BTreeSet<String>,
) -> (serde_json::Value, serde_json::Value) {
    use serde_json::Value;
    match value {
        Value::Object(map) => {
            let mut workspace = serde_json::Map::new();
            let mut built = serde_json::Map::new();
            for (key, inner) in map {
                let (held, text) = if product.contains(&key.as_str()) {
                    split_known(inner, known)
                } else {
                    split_product(inner, product, known)
                };
                workspace.insert(key.clone(), held);
                if !text.is_null() {
                    built.insert(key.clone(), text);
                }
            }
            (Value::Object(workspace), Value::Object(built))
        }
        Value::Array(items) => {
            let mut workspace = Vec::new();
            let mut built = Vec::new();
            for item in items {
                let (held, text) = split_product(item, product, known);
                workspace.push(held);
                if !text.is_null() {
                    built.push(text);
                }
            }
            (Value::Array(workspace), Value::Array(built))
        }
        other => (other.clone(), Value::Null),
    }
}

/// Split a subtree under a product key: a leaf the build knows is the build's
/// text; any other leaf is the workspace's and must be recorded.
fn split_known(
    value: &serde_json::Value,
    known: &BTreeSet<String>,
) -> (serde_json::Value, serde_json::Value) {
    use serde_json::Value;
    match value {
        Value::String(text) => {
            if known.contains(text) {
                (Value::Null, Value::String(text.clone()))
            } else {
                (Value::String(text.clone()), Value::Null)
            }
        }
        Value::Number(number) => {
            if known.contains(&number.to_string()) {
                (Value::Null, Value::Number(number.clone()))
            } else {
                (Value::Number(number.clone()), Value::Null)
            }
        }
        Value::Array(items) => {
            let mut workspace = Vec::new();
            let mut built = Vec::new();
            for item in items {
                let (held, text) = split_known(item, known);
                workspace.push(held);
                if !text.is_null() {
                    built.push(text);
                }
            }
            (Value::Array(workspace), Value::Array(built))
        }
        Value::Object(map) => {
            let mut workspace = serde_json::Map::new();
            let mut built = serde_json::Map::new();
            for (key, inner) in map {
                let (held, text) = split_known(inner, known);
                workspace.insert(key.clone(), held);
                if !text.is_null() {
                    built.insert(key.clone(), text);
                }
            }
            (Value::Object(workspace), Value::Object(built))
        }
        other => (Value::Null, other.clone()),
    }
}
