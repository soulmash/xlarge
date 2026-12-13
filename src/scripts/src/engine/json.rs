//! Values across the door: JSON into a script, and its answer back out.

use super::*;

use rhai::{Dynamic, Map};

pub(super) fn json_to_dynamic(value: &serde_json::Value) -> Dynamic {
    match value {
        serde_json::Value::Null => Dynamic::UNIT,
        serde_json::Value::Bool(v) => Dynamic::from(*v),
        serde_json::Value::Number(n) => {
            if let Some(i) = n.as_i64() {
                Dynamic::from(i)
            } else {
                Dynamic::from(n.to_string())
            }
        }
        serde_json::Value::String(s) => Dynamic::from(s.clone()),
        serde_json::Value::Array(items) => {
            let arr: rhai::Array = items.iter().map(json_to_dynamic).collect();
            Dynamic::from(arr)
        }
        serde_json::Value::Object(map) => {
            let mut out = Map::new();
            for (key, value) in map {
                out.insert(key.clone().into(), json_to_dynamic(value));
            }
            Dynamic::from(out)
        }
    }
}

/// Bytes of a run's answer, as JSON. Past this the answer is a short notice.
const ANSWER_MAX: usize = 64 * 1024;

/// The stored answer and the one the door returns. An object, so the row
/// keeps these words and does not wrap them again.
pub(super) fn cap_answer(value: serde_json::Value) -> serde_json::Value {
    let bytes = serde_json::to_vec(&value)
        .map(|raw| raw.len())
        .unwrap_or(usize::MAX);
    if bytes > ANSWER_MAX {
        serde_json::json!({ "value": "answer too large" })
    } else {
        value
    }
}

pub(super) fn dynamic_to_json(value: &Dynamic) -> std::result::Result<serde_json::Value, Walk> {
    to_json(value, 0, run_limits().depth)
}

fn to_json(
    value: &Dynamic,
    depth: usize,
    limit: usize,
) -> std::result::Result<serde_json::Value, Walk> {
    if depth > limit {
        return Err(Walk::Depth);
    }
    if value.is_unit() {
        return Ok(serde_json::Value::Null);
    }
    if let Some(v) = value.clone().try_cast::<bool>() {
        return Ok(serde_json::Value::Bool(v));
    }
    if let Some(v) = value.clone().try_cast::<i64>() {
        return Ok(serde_json::json!(v));
    }
    if let Some(v) = value.clone().try_cast::<String>() {
        return Ok(serde_json::Value::String(v));
    }
    if let Some(v) = value.clone().try_cast::<rhai::ImmutableString>() {
        return Ok(serde_json::Value::String(v.to_string()));
    }
    if let Ok(arr) = value.as_array_ref() {
        let mut out = Vec::with_capacity(arr.len());
        for item in arr.iter() {
            out.push(to_json(item, depth + 1, limit)?);
        }
        return Ok(serde_json::Value::Array(out));
    }
    if let Ok(map) = value.as_map_ref() {
        let mut obj = serde_json::Map::new();
        for (key, item) in map.iter() {
            obj.insert(key.to_string(), to_json(item, depth + 1, limit)?);
        }
        return Ok(serde_json::Value::Object(obj));
    }
    // `Display` of a function pointer is only its name today (rhai 1.27.0).
    // A script cannot curry, so this list is empty. The walk still follows
    // curried values, and the depth cap stops it.
    if let Some(fp) = value.read_lock::<rhai::FnPtr>() {
        let mut curry = Vec::new();
        for item in fp.iter_curry() {
            curry.push(to_json(item, depth + 1, limit)?);
        }
        if curry.is_empty() {
            return Ok(serde_json::json!({ "fn": fp.fn_name() }));
        }
        return Ok(serde_json::json!({ "fn": fp.fn_name(), "curry": curry }));
    }
    Ok(serde_json::Value::String(value.to_string()))
}
