//! A phone number kept as E.164 (spec 178).
//!
//! A blank is nothing. A number that already names its country, with `+` or
//! with `00`, is kept as that country. A national number that starts with a
//! single `0` and then ten digits is a Turkish number: the product's own
//! example is `0212 555 00 00`. Anything else that is only digits, eight to
//! fifteen of them, is kept with a `+` in front. Letters, a leading zero
//! after `+`, and a number that is too short are refused.

use crate::error::{AppError, Result};
use crate::wire::tidy;

/// The number to store, or nothing when the box was cleared.
pub fn kept(raw: Option<String>) -> Result<Option<String>> {
    let Some(text) = tidy(raw) else {
        return Ok(None);
    };
    Ok(Some(e164(&text)?))
}

fn refused() -> AppError {
    AppError::new("phone.not_a_number").on_field("phone")
}

fn separator(ch: char) -> bool {
    ch.is_whitespace() || matches!(ch, '-' | '(' | ')' | '.' | '/')
}

fn e164(raw: &str) -> Result<String> {
    let text = raw.trim();
    let mut chars = text.chars();
    let plus = chars.next() == Some('+');
    let rest = if plus { chars.as_str() } else { text };
    let mut digits = String::new();
    for ch in rest.chars() {
        if ch.is_ascii_digit() {
            digits.push(ch);
        } else if separator(ch) {
            continue;
        } else {
            return Err(refused());
        }
    }
    let body = if plus {
        digits
    } else if let Some(international) = digits.strip_prefix("00") {
        international.to_string()
    } else if let Some(national) = digits.strip_prefix('0') {
        if national.len() != 10 || national.starts_with('0') {
            return Err(refused());
        }
        format!("90{national}")
    } else {
        digits
    };
    if !(8..=15).contains(&body.len())
        || body.starts_with('0')
        || !body.bytes().all(|byte| byte.is_ascii_digit())
    {
        return Err(refused());
    }
    Ok(format!("+{body}"))
}
