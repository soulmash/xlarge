//! What another module may ask of this one, without reading its tables
//! (contract rule 10): a year's trainings in figures, which the annual quality
//! report reads (spec 102), and the questions of a published course without
//! the correct index (spec 190). The read does not write an attempt.

use serde::Deserialize;
use surrealdb::types::SurrealValue;
use xlarge_platform::db::Handle;
use xlarge_platform::error::{AppError, Result};

pub use crate::model::Figures;

/// One question of a published course, as a stranger may see it. The correct
/// index is not selected.
#[derive(Debug, Clone, Deserialize, SurrealValue)]
pub struct PublishedQuestion {
    pub prompt: String,
    pub choices: Vec<String>,
}

/// The questions of the course's published revision, in order. Nothing when
/// the course is missing or still a draft. This does not write.
pub async fn questions(handle: &Handle, code: &str) -> Result<Option<Vec<PublishedQuestion>>> {
    let code = code.trim().to_ascii_uppercase();
    if code.is_empty() {
        return Ok(None);
    }
    #[derive(Deserialize, SurrealValue)]
    struct Published {
        revision: Option<String>,
    }
    let mut found = handle
        .conn()
        .query(
            "SELECT IF published = NONE THEN NONE ELSE record::id(published) END AS revision
             FROM course WHERE code = $code LIMIT 1",
        )
        .bind(("code", code))
        .await
        .map_err(AppError::from)?;
    let rows: Vec<Published> = found.take(0).map_err(AppError::from)?;
    let Some(revision) = rows.into_iter().find_map(|row| row.revision) else {
        return Ok(None);
    };
    let mut found = handle
        .conn()
        .query(
            "SELECT prompt, choices FROM question
             WHERE revision = type::record('course_revision', $revision)
             ORDER BY position",
        )
        .bind(("revision", revision))
        .await
        .map_err(AppError::from)?;
    let questions: Vec<PublishedQuestion> = found.take(0).map_err(AppError::from)?;
    if questions.is_empty() {
        return Ok(None);
    }
    Ok(Some(questions))
}

/// The records completed in a year and their hours, and the certificates
/// that expired in it with nothing replacing them.
pub async fn figures(handle: &Handle, year: i32) -> Result<Figures> {
    crate::courses::figures(handle, year).await
}
