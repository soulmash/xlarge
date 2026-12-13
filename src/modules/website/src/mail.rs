//! A mail from the same blocks as a page (spec 179, gap B34).
//!
//! The preview is mail-safe HTML: inline styles, no script, no stylesheet
//! and no form. A saved template keeps the blocks. Nothing here is sent.

use xlarge_platform::db::Handle;
use xlarge_platform::error::{AppError, Result};
use xlarge_platform::ids;

use crate::actions;
use crate::draw;
use crate::model::{
    Block, BlockInput, MailChange, MailDraft, MailHtml, MailTemplate, MailTheme, MailView, NewMail,
};

const MOST_NAME: usize = 200;
const MOST_BLOCKS: usize = 100;

const MAIL_FIELDS: &str = "record::id(id) AS id, name, language, theme, version";
const BLOCK_FIELDS: &str = "record::id(id) AS id, position, kind, body FROM mail_block WHERE template = type::record('mail_template', $id) ORDER BY position";

/// The mail-safe HTML of these blocks. Nothing is stored.
pub fn preview(input: MailDraft) -> Result<MailHtml> {
    let language = language_of(&input.language)?;
    checked(&input.blocks)?;
    Ok(MailHtml {
        html: draw::mail_document(&language, &input.blocks),
    })
}

/// Save a mail. It is not sent.
pub async fn create(handle: &Handle, input: NewMail) -> Result<MailView> {
    let name = name_of(&input.name)?;
    let language = language_of(&input.language)?;
    let theme = theme_of(&input.theme)?;
    checked(&input.blocks)?;
    let id = ids::new_id();
    handle
        .conn()
        .query(
            "CREATE type::record('mail_template', $id) SET
                 name = $name, language = $language, theme = $theme",
        )
        .bind(("id", id.clone()))
        .bind(("name", name))
        .bind(("language", language))
        .bind(("theme", theme))
        .await
        .map_err(AppError::from)?
        .check()
        .map_err(AppError::from)?;
    write_blocks(handle, &id, &input.blocks).await?;
    get(handle, &id).await
}

/// One saved mail, with the preview of the blocks it keeps.
pub async fn get(handle: &Handle, id: &str) -> Result<MailView> {
    let template = row(handle, id).await?;
    let blocks = blocks_of(handle, id).await?;
    let inputs: Vec<BlockInput> = blocks
        .iter()
        .map(|block| BlockInput {
            kind: block.kind.clone(),
            body: block.body.clone(),
        })
        .collect();
    Ok(MailView {
        html: draw::mail_document(&template.language, &inputs),
        blocks,
        template,
    })
}

/// Change what was named, at the version read.
pub async fn update(handle: &Handle, change: MailChange) -> Result<MailView> {
    let current = row(handle, &change.id).await?;
    if current.version != change.version {
        return Err(AppError::new("website.stale").on_field("version"));
    }
    let name = match change.name.as_deref() {
        Some(name) => name_of(name)?,
        None => current.name.clone(),
    };
    let language = match change.language.as_deref() {
        Some(language) => language_of(language)?,
        None => current.language.clone(),
    };
    let theme = match change.theme.as_deref() {
        Some(theme) => theme_of(theme)?,
        None => current.theme.clone(),
    };
    if let Some(blocks) = &change.blocks {
        checked(blocks)?;
    }
    let mut response = handle
        .conn()
        .query(format!(
            "UPDATE type::record('mail_template', $id) SET
                 name = $name, language = $language, theme = $theme, version = version + 1
             WHERE version = $version
             RETURN {MAIL_FIELDS}"
        ))
        .bind(("id", change.id.clone()))
        .bind(("version", change.version))
        .bind(("name", name))
        .bind(("language", language))
        .bind(("theme", theme))
        .await
        .map_err(AppError::from)?;
    let rows: Vec<MailTemplate> = response.take(0).map_err(AppError::from)?;
    if rows.is_empty() {
        return Err(AppError::new("website.stale").on_field("version"));
    }
    if let Some(blocks) = change.blocks {
        write_blocks(handle, &change.id, &blocks).await?;
    }
    get(handle, &change.id).await
}

async fn row(handle: &Handle, id: &str) -> Result<MailTemplate> {
    let mut response = handle
        .conn()
        .query(format!(
            "SELECT {MAIL_FIELDS} FROM type::record('mail_template', $id)"
        ))
        .bind(("id", id.to_string()))
        .await
        .map_err(AppError::from)?;
    let row: Option<MailTemplate> = response.take(0).map_err(AppError::from)?;
    row.ok_or_else(|| AppError::not_found("website.not_found"))
}

async fn blocks_of(handle: &Handle, id: &str) -> Result<Vec<Block>> {
    let mut response = handle
        .conn()
        .query(format!("SELECT {BLOCK_FIELDS}"))
        .bind(("id", id.to_string()))
        .await
        .map_err(AppError::from)?;
    response.take(0).map_err(AppError::from)
}

async fn write_blocks(handle: &Handle, id: &str, blocks: &[BlockInput]) -> Result<()> {
    handle
        .conn()
        .query("DELETE mail_block WHERE template = type::record('mail_template', $id)")
        .bind(("id", id.to_string()))
        .await
        .map_err(AppError::from)?
        .check()
        .map_err(AppError::from)?;
    for (position, block) in blocks.iter().enumerate() {
        handle
            .conn()
            .query(
                "CREATE mail_block SET
                     template = type::record('mail_template', $id),
                     position = $position, kind = $kind, body = $body",
            )
            .bind(("id", id.to_string()))
            .bind(("position", position as i64))
            .bind(("kind", block.kind.clone()))
            .bind(("body", actions::stored_body(block)))
            .await
            .map_err(AppError::from)?
            .check()
            .map_err(AppError::from)?;
    }
    Ok(())
}

fn checked(blocks: &[BlockInput]) -> Result<()> {
    if blocks.len() > MOST_BLOCKS {
        return Err(AppError::new("website.too_long").on_field("blocks"));
    }
    for block in blocks {
        actions::check_block(block)?;
    }
    Ok(())
}

fn name_of(raw: &str) -> Result<String> {
    let name = raw.trim();
    if name.is_empty() {
        return Err(AppError::new("website.blank").on_field("name"));
    }
    if name.chars().count() > MOST_NAME {
        return Err(AppError::new("website.too_long").on_field("name"));
    }
    Ok(name.to_string())
}

fn theme_of(raw: &str) -> Result<String> {
    let theme = raw.trim();
    if theme.is_empty() {
        return Ok("plain".to_string());
    }
    if matches!(theme, "plain" | "newsletter" | "announcement") {
        Ok(theme.to_string())
    } else {
        Err(AppError::new("website.mail.bad_theme").on_field("theme"))
    }
}

/// The three ready themes the block designer offers (gap B36). Each is a
/// block document the caller may save as it stands, or change.
pub fn themes(language: &str) -> Vec<MailTheme> {
    let language = match language {
        "tr" | "de" => language,
        _ => "en",
    };
    vec![
        MailTheme {
            key: "plain".into(),
            name: draw::word(language, "website.mail.theme.plain"),
            blocks: vec![
                BlockInput {
                    kind: "heading".into(),
                    body: serde_json::json!({
                        "text": draw::word(language, "website.mail.theme.plain_heading"),
                        "level": 1
                    }),
                },
                BlockInput {
                    kind: "richText".into(),
                    body: serde_json::json!({
                        "html": draw::word(language, "website.mail.theme.plain_body")
                    }),
                },
            ],
        },
        MailTheme {
            key: "newsletter".into(),
            name: draw::word(language, "website.mail.theme.newsletter"),
            blocks: vec![
                BlockInput {
                    kind: "heading".into(),
                    body: serde_json::json!({
                        "text": draw::word(language, "website.mail.theme.newsletter_heading"),
                        "level": 1
                    }),
                },
                BlockInput {
                    kind: "richText".into(),
                    body: serde_json::json!({
                        "html": draw::word(language, "website.mail.theme.newsletter_intro")
                    }),
                },
                BlockInput {
                    kind: "heading".into(),
                    body: serde_json::json!({
                        "text": draw::word(language, "website.mail.theme.newsletter_story"),
                        "level": 2
                    }),
                },
                BlockInput {
                    kind: "richText".into(),
                    body: serde_json::json!({
                        "html": draw::word(language, "website.mail.theme.newsletter_body")
                    }),
                },
            ],
        },
        MailTheme {
            key: "announcement".into(),
            name: draw::word(language, "website.mail.theme.announcement"),
            blocks: vec![
                BlockInput {
                    kind: "heading".into(),
                    body: serde_json::json!({
                        "text": draw::word(language, "website.mail.theme.announcement_heading"),
                        "level": 1
                    }),
                },
                BlockInput {
                    kind: "richText".into(),
                    body: serde_json::json!({
                        "html": draw::word(language, "website.mail.theme.announcement_body")
                    }),
                },
            ],
        },
    ]
}

fn language_of(raw: &str) -> Result<String> {
    let language = raw.trim();
    if language.is_empty() {
        return Ok("en".to_string());
    }
    if xlarge_platform::i18n::LANGUAGES.contains(&language) {
        Ok(language.to_string())
    } else {
        Err(AppError::new("website.mail.bad_language").on_field("language"))
    }
}

#[cfg(test)]
mod language_tests {
    use super::language_of;

    /// Which language a mail template may be written in, before it read the
    /// platform's registry (spec 210 step 1); the move keeps every answer.
    #[test]
    fn a_mail_s_language_answers_what_it_answered_before() {
        for (asked, answered) in [
            ("en", Some("en")),
            ("tr", Some("tr")),
            ("de", Some("de")),
            ("", Some("en")),
            ("  ", Some("en")),
            (" tr ", Some("tr")),
            ("fr", None),
            ("TR", None),
            ("tr-TR", None),
            ("pt-BR", None),
        ] {
            let got = language_of(asked);
            match answered {
                Some(language) => assert_eq!(got.ok().as_deref(), Some(language), "{asked:?}"),
                None => assert_eq!(
                    got.err().map(|err| err.code),
                    Some("website.mail.bad_language".to_string()),
                    "{asked:?}"
                ),
            }
        }
    }
}
