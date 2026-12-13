use super::SECRETS;

/// The same value with every secret replaced by a marker that says one was
/// there. Keys are compared without case, dashes or underscores, so `apiKey`,
/// `api_key` and `API-KEY` are the same name.
pub fn redact(value: serde_json::Value) -> serde_json::Value {
    fn plain(key: &str) -> String {
        key.chars()
            .filter(|c| *c != '_' && *c != '-')
            .flat_map(char::to_lowercase)
            .collect()
    }
    match value {
        serde_json::Value::Object(map) => serde_json::Value::Object(
            map.into_iter()
                .map(|(key, inner)| {
                    let hidden = SECRETS.iter().any(|secret| plain(secret) == plain(&key));
                    if hidden && !inner.is_null() {
                        (key, serde_json::Value::String("[redacted]".into()))
                    } else {
                        (key, redact(inner))
                    }
                })
                .collect(),
        ),
        serde_json::Value::Array(items) => {
            serde_json::Value::Array(items.into_iter().map(redact).collect())
        }
        other => other,
    }
}

/// Fold a key the way `redact` does, so `workPhone`, `work_phone` and
/// `WORK-PHONE` are one name. Public for the build check that compares an
/// action's personal fields, written as the wire spells them, with the schema's
/// (spec 030).
pub fn folded(key: &str) -> String {
    key.chars()
        .filter(|c| *c != '_' && *c != '-')
        .flat_map(char::to_lowercase)
        .collect()
}

fn is_personal(personal: &[&str], key: &str) -> bool {
    let key = folded(key);
    personal.iter().any(|name| folded(name) == key)
}

/// What stands in the chain where a personal value was.
pub const PERSONAL: &str = "[personal]";
const PERSONAL_CHANGED: &str = "[personal: changed]";
/// What stands in the chain for a personal value a write left as it was. The
/// history reads it to say the field did not change (`audit::changed`).
pub const PERSONAL_UNCHANGED: &str = "[personal: unchanged]";

/// The same value with every personal field of one action replaced by a marker
/// that says one was there. `null` stays `null`, because "there was none" is
/// not personal data and it is what tells an auditor a value was cleared.
pub fn conceal(personal: &[&str], value: serde_json::Value) -> serde_json::Value {
    if personal.is_empty() {
        return value;
    }
    match value {
        serde_json::Value::Object(map) => serde_json::Value::Object(
            map.into_iter()
                .map(|(key, inner)| {
                    if is_personal(personal, &key) && !inner.is_null() {
                        (key, serde_json::Value::String(PERSONAL.into()))
                    } else {
                        (key, conceal(personal, inner))
                    }
                })
                .collect(),
        ),
        serde_json::Value::Array(items) => serde_json::Value::Array(
            items
                .into_iter()
                .map(|item| conceal(personal, item))
                .collect(),
        ),
        other => other,
    }
}

/// What a write left behind, with each personal field saying whether it moved.
///
/// Compared with the row as it was before the write, the one place both values
/// are in hand, so the chain can say "changed" without holding either of them —
/// not even as a hash, because a phone number is short enough to guess from
/// its hash. With no before-image (a row being made) it says only that a value
/// is there.
pub(super) fn mark(
    personal: &[&str],
    before: Option<&serde_json::Value>,
    after: serde_json::Value,
) -> serde_json::Value {
    if personal.is_empty() {
        return after;
    }
    match after {
        serde_json::Value::Object(map) => serde_json::Value::Object(
            map.into_iter()
                .map(|(key, now)| {
                    if !is_personal(personal, &key) || now.is_null() {
                        return (key, conceal(personal, now));
                    }
                    let then = before.and_then(|row| row.get(&key));
                    let marker = match then {
                        None => PERSONAL,
                        Some(then) if *then == now => PERSONAL_UNCHANGED,
                        Some(_) => PERSONAL_CHANGED,
                    };
                    (key, serde_json::Value::String(marker.into()))
                })
                .collect(),
        ),
        other => conceal(personal, other),
    }
}
