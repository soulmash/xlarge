//! Published lookups asked by name (spec 207 step 1.4, ADR 0050).
//!
//! A module reads another's rows through that module's `published` lookups
//! (module contract, "published"). When the module it reads is a sector's —
//! the customer portal reading the laboratory's samples, sales its test
//! panels — naming that crate would tie the core to the sector. It asks here
//! instead, by the lookup's name, `<module>.<lookup>`; the module that owns
//! the rows answers, and the host wires the answer when it mounts the module.
//!
//! The question and the answer are JSON, the shape of the owning module's
//! published type; the asker reads only the fields it needs. A lookup nobody
//! answers is `None`: the build carries no such module, which the asker
//! already guards with `Ctx::workspace_has` where the module is one it uses.

use std::collections::BTreeMap;
use std::sync::{OnceLock, RwLock};

use serde::de::DeserializeOwned;

use crate::db::Handle;
use crate::error::{AppError, Result};
use crate::readings_sink::Answer;

/// One answered lookup: the workspace's handle and the question, the answer.
pub type Lookup = for<'a> fn(&'a Handle, serde_json::Value) -> Answer<'a, serde_json::Value>;

static LOOKUPS: OnceLock<RwLock<BTreeMap<&'static str, Lookup>>> = OnceLock::new();

fn lookups() -> &'static RwLock<BTreeMap<&'static str, Lookup>> {
    LOOKUPS.get_or_init(Default::default)
}

/// The owning module answers `name` (`<module>.<lookup>`). The host calls
/// this from `registry` when it mounts the module; a second call for the
/// same name keeps the first answer, so wiring twice changes nothing.
pub fn answer(name: &'static str, lookup: Lookup) {
    let mut map = lookups().write().unwrap_or_else(|e| e.into_inner());
    map.entry(name).or_insert(lookup);
}

/// Whether a module in this build answers `name`.
pub fn answered(name: &str) -> bool {
    lookups()
        .read()
        .unwrap_or_else(|e| e.into_inner())
        .contains_key(name)
}

/// Ask `name` with `question`. `None` when no module in this build answers
/// it; otherwise the answer, read as `T`.
pub async fn ask<T: DeserializeOwned>(
    handle: &Handle,
    name: &str,
    question: serde_json::Value,
) -> Result<Option<T>> {
    let found = lookups()
        .read()
        .unwrap_or_else(|e| e.into_inner())
        .get(name)
        .copied();
    let Some(lookup) = found else {
        return Ok(None);
    };
    let answer = lookup(handle, question).await?;
    serde_json::from_value(answer)
        .map(Some)
        .map_err(|_| AppError::internal("lookup.bad_answer").with("lookup", name))
}

/// The question's string field `key`, for an answering module to read.
pub fn field<'q>(question: &'q serde_json::Value, key: &str) -> Result<&'q str> {
    question
        .get(key)
        .and_then(|v| v.as_str())
        .ok_or_else(|| AppError::internal("lookup.bad_question").with("field", key))
}

/// An answering module's typed result, as the JSON the asker reads.
pub fn reply<T: serde::Serialize>(value: T) -> Result<serde_json::Value> {
    serde_json::to_value(value).map_err(|_| AppError::internal("lookup.bad_answer"))
}
