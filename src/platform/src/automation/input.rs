use serde_json::Value;

use crate::error::{AppError, Result};

use super::{ActionIn, Prepared, Put, StoredAction, StoredSecret};

pub(super) fn prepare(action: &ActionIn, position: usize) -> Result<Prepared> {
    let kind = kind_of(&action.kind)?;
    let field = optional_word(action.field.clone(), "field")?;
    let written = optional_text(action.value.clone(), 4000, "value")?;
    let address = optional_text(action.address.clone(), 200, "address")?;
    let template = optional_text(action.template.clone(), 80, "template")?;
    let subject = optional_text(action.subject.clone(), 200, "subject")?;
    let body = optional_text(action.body.clone(), 4000, "body")?;
    let activity_type = optional_word(action.activity_type.clone(), "activityType")?;
    let activity_summary = optional_text(action.activity_summary.clone(), 200, "activitySummary")?;
    let webhook_url = optional_text(action.webhook_url.clone(), 500, "url")?;
    match kind {
        "write" => {
            if field.is_none() {
                return Err(AppError::new("automation.needs_field").on_field("field"));
            }
            if written.is_none() {
                return Err(AppError::new("automation.needs_value").on_field("value"));
            }
        }
        "mail" => {
            if address.is_none() {
                return Err(AppError::new("automation.needs_address").on_field("address"));
            }
            if subject.is_none() && template.is_none() {
                return Err(AppError::new("automation.needs_subject").on_field("subject"));
            }
            if body.is_none() && template.is_none() {
                return Err(AppError::new("automation.needs_body").on_field("body"));
            }
        }
        "activity" => {
            if activity_summary.is_none() {
                return Err(AppError::new("automation.needs_subject").on_field("activitySummary"));
            }
        }
        "webhook" => {
            if webhook_url
                .as_deref()
                .is_none_or(|url| !url.starts_with("https://"))
            {
                return Err(AppError::new("automation.needs_url").on_field("url"));
            }
            if action
                .secret
                .as_deref()
                .is_none_or(|secret| secret.is_empty())
            {
                return Err(AppError::new("automation.needs_secret").on_field("secret"));
            }
        }
        "sms" => {
            if address.is_none() {
                return Err(AppError::new("automation.needs_address").on_field("address"));
            }
            if body.is_none() {
                return Err(AppError::new("automation.needs_body").on_field("body"));
            }
        }
        _ => return Err(AppError::new("automation.bad_kind").on_field("kind")),
    }
    let id = crate::ids::new_id();
    let secret = if kind == "webhook" {
        let secret = action.secret.clone().unwrap_or_default();
        let key = crate::second_step::key().ok_or_else(|| AppError::new("automation.no_key"))?;
        let sealed = key.seal(secret.as_bytes())?;
        Some(StoredSecret {
            id: crate::ids::new_id(),
            action: id.clone(),
            sealed,
            key: key.id().to_string(),
        })
    } else {
        None
    };
    Ok(Prepared {
        action: StoredAction {
            id,
            kind: kind.to_string(),
            field,
            written,
            address,
            template,
            subject,
            body,
            activity_type,
            activity_summary,
            webhook_url,
            position: i64::try_from(position).unwrap_or(i64::MAX),
        },
        secret,
    })
}

pub(super) fn check_when(
    trigger: &str,
    field: Option<&str>,
    to_value: Option<&str>,
    input: &Put,
) -> Result<()> {
    match trigger {
        "field" => {
            if field.is_none() {
                return Err(AppError::new("automation.needs_field").on_field("field"));
            }
            if to_value.is_none() {
                return Err(AppError::new("automation.needs_value").on_field("to"));
            }
        }
        "date" => {
            if field.is_none() {
                return Err(AppError::new("automation.needs_field").on_field("field"));
            }
        }
        "schedule" => match (input.every_seconds, input.at_hour) {
            (Some(every), None) if (60..=31_622_400).contains(&every) => {}
            (None, Some(hour)) if (0..=23).contains(&hour) => {}
            _ => {
                return Err(AppError::new("automation.bad_schedule").on_field("everySeconds"));
            }
        },
        "created" => {}
        _ => return Err(AppError::new("automation.bad_when").on_field("when")),
    }
    Ok(())
}

pub(super) fn when_of(raw: &str) -> Result<&'static str> {
    match raw.trim() {
        "created" => Ok("created"),
        "field" => Ok("field"),
        "date" => Ok("date"),
        "schedule" => Ok("schedule"),
        _ => Err(AppError::new("automation.bad_when").on_field("when")),
    }
}

fn kind_of(raw: &str) -> Result<&'static str> {
    match raw.trim() {
        "write" => Ok("write"),
        "mail" => Ok("mail"),
        "activity" => Ok("activity"),
        "webhook" => Ok("webhook"),
        "sms" => Ok("sms"),
        _ => Err(AppError::new("automation.bad_kind").on_field("kind")),
    }
}

pub(super) fn tidy_name(raw: &str) -> Result<String> {
    let name = raw.trim();
    if name.is_empty() || name.chars().count() > 80 {
        return Err(AppError::new("automation.bad_name").on_field("name"));
    }
    Ok(name.to_string())
}

pub(super) fn word(raw: &str, field: &str) -> Result<String> {
    let name = raw.trim();
    let ok = (1..=41).contains(&name.len())
        && name.starts_with(|c: char| c.is_ascii_lowercase())
        && name
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_');
    if !ok {
        return Err(AppError::new("automation.bad_name").on_field(field));
    }
    Ok(name.to_string())
}

pub(super) fn optional_word(raw: Option<String>, field: &str) -> Result<Option<String>> {
    match crate::wire::tidy(raw) {
        Some(text) => word(&text, field).map(Some),
        None => Ok(None),
    }
}

pub(super) fn optional_text(
    raw: Option<String>,
    limit: usize,
    field: &str,
) -> Result<Option<String>> {
    match crate::wire::tidy(raw) {
        Some(text) if text.chars().count() <= limit => Ok(Some(text)),
        Some(_) => Err(AppError::new("automation.bad_name").on_field(field)),
        None => Ok(None),
    }
}

pub(super) fn page_of(input: Value) -> Result<crate::page::Page> {
    if input.is_null() {
        Ok(crate::page::Page::default())
    } else {
        crate::wire::read(input)
    }
}

/// A rule id is the key `save` minted, or one a caller names: letters and
/// digits, and nothing else a query could read as syntax.
pub(super) fn rule_key(raw: &str) -> Result<String> {
    let id = raw.trim();
    let ok = (1..=40).contains(&id.len()) && id.chars().all(|c| c.is_ascii_alphanumeric());
    if !ok {
        return Err(AppError::new("automation.bad_name").on_field("id"));
    }
    Ok(id.to_string())
}
