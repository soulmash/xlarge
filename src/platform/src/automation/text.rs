use serde_json::Value;

use super::CARD_KEYS;

pub(super) fn text_of(value: &Value, field: &str) -> Option<String> {
    let object = value.as_object()?;
    let camel = snake_to_camel(field);
    object
        .get(field)
        .or_else(|| object.get(&camel))
        .and_then(shown)
}

fn shown(value: &Value) -> Option<String> {
    match value {
        Value::Null => None,
        Value::String(text) => Some(text.clone()),
        Value::Number(number) => Some(number.to_string()),
        Value::Bool(flag) => Some(flag.to_string()),
        _ => None,
    }
}

pub(super) fn snake_to_camel(snake: &str) -> String {
    let mut out = String::new();
    let mut upper = false;
    for character in snake.chars() {
        if character == '_' {
            upper = true;
        } else if upper {
            out.extend(character.to_uppercase());
            upper = false;
        } else {
            out.push(character);
        }
    }
    out
}

pub(super) fn fill(template: &str, record: &Value) -> String {
    let Some(object) = record.as_object() else {
        return template.to_string();
    };
    let mut out = template.to_string();
    for (key, value) in object {
        let Some(text) = shown(value) else {
            continue;
        };
        out = out.replace(&format!("{{{key}}}"), &text);
    }
    out
}

pub(super) fn clip(text: &str, limit: usize) -> String {
    text.chars().take(limit).collect()
}

pub(super) fn strip_cards(value: Value) -> Value {
    match value {
        Value::Object(map) => Value::Object(
            map.into_iter()
                .map(|(key, inner)| {
                    if CARD_KEYS.contains(&crate::registry::folded(&key).as_str()) {
                        (key, Value::String("[redacted]".into()))
                    } else {
                        (key, strip_cards(inner))
                    }
                })
                .collect(),
        ),
        Value::Array(items) => Value::Array(items.into_iter().map(strip_cards).collect()),
        other => other,
    }
}
