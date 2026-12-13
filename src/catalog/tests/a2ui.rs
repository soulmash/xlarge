//! The A2UI 1.0 validator the conformance tests use (spec 208).
//!
//! The schemas under `tests/a2ui-v1_0` are the published files, committed
//! exactly as they were published. `catalog.json` is this product's own
//! catalog, resolved rather than opened, so a message is checked against the
//! vocabulary a renderer will actually be given.

use std::path::{Path, PathBuf};

use serde_json::Value;

/// One published schema file, by name, under the directory given.
pub fn published(root: &Path, name: &str) -> Value {
    let path = root.join(format!("{name}.json"));
    let raw =
        std::fs::read_to_string(&path).unwrap_or_else(|err| panic!("{}: {err}", path.display()));
    serde_json::from_str(&raw).expect("the schema is json")
}

/// The schemas the published files reference, by the file name in their
/// `$id`. `catalog.json` is the catalog a surface names, which is ours.
/// Nothing is fetched.
pub struct PublishedSchemas {
    root: PathBuf,
}

impl PublishedSchemas {
    pub fn new(root: &Path) -> Self {
        Self {
            root: root.to_path_buf(),
        }
    }
}

impl jsonschema::Retrieve for PublishedSchemas {
    fn retrieve(
        &self,
        uri: &jsonschema::Uri<String>,
    ) -> Result<Value, Box<dyn std::error::Error + Send + Sync>> {
        let text = uri.as_str();
        let name = text
            .split('#')
            .next()
            .unwrap_or(text)
            .rsplit('/')
            .next()
            .filter(|name| !name.is_empty() && !name.contains(".."))
            .ok_or_else(|| format!("no schema file in {text}"))?;
        if name == "catalog.json" {
            return Ok(serde_json::from_str(xlarge_catalog::CATALOG)?);
        }
        let path = self.root.join(name);
        let raw =
            std::fs::read_to_string(&path).map_err(|err| format!("{}: {err}", path.display()))?;
        Ok(serde_json::from_str(&raw).map_err(|err| format!("{}: {err}", path.display()))?)
    }
}

pub fn validator(schema: &Value, root: &Path) -> jsonschema::Validator {
    jsonschema::options()
        .with_retriever(PublishedSchemas::new(root))
        .build(schema)
        .expect("the schema compiles")
}

pub fn errors_of(validator: &jsonschema::Validator, message: &Value) -> Vec<String> {
    validator
        .iter_errors(message)
        .map(|err| format!("  at {}: {err}", err.instance_path()))
        .collect()
}

pub fn must_conform(validator: &jsonschema::Validator, message: &Value, what: &str) {
    let errors = errors_of(validator, message);
    assert!(
        errors.is_empty(),
        "{what} is not what A2UI 1.0 describes:\n{}\nthe message was:\n{}",
        errors.join("\n"),
        serde_json::to_string_pretty(message).unwrap_or_default()
    );
}

#[allow(dead_code)]
pub fn refused(validator: &jsonschema::Validator, message: &Value, what: &str) {
    assert!(
        validator.iter_errors(message).next().is_some(),
        "the schema accepted {what}"
    );
}
