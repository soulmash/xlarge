use super::*;

const WORDS: usize = 20_000;
const LINK: usize = 2_000;

/// The lessons of one revision, in the order they are read. A draft is only
/// an administrator's; a published revision is anyone's who may read.
pub async fn lessons(ctx: &Ctx, id: &str) -> Result<Vec<Lesson>> {
    let open = revision(ctx.handle(), id).await?;
    if open.published_at.is_none() && !is_admin(ctx) {
        return Err(AppError::forbidden("trainings.admin_only"));
    }
    lessons_of(ctx.handle(), &open.id).await
}

/// Add a lesson to the open draft, or replace one that is already there.
/// An archived course is refused before anything else. A published revision
/// is refused, and the database refuses it again.
pub async fn save_lesson(ctx: &Ctx, input: LessonSave) -> Result<Vec<Lesson>> {
    if !is_admin(ctx) {
        return Err(AppError::forbidden("trainings.admin_only"));
    }
    let id = bare(&input.course, "course");
    let found = course(ctx.handle(), &id).await?;
    if found.archived {
        return Err(AppError::new("trainings.course_archived").on_field("course"));
    }
    let open = revision(ctx.handle(), &found.draft).await?;
    if open.published_at.is_some() {
        return Err(AppError::new("trainings.revision_frozen").on_field("course"));
    }
    let title = input.title.trim();
    if title.is_empty() || title.chars().count() > 200 {
        return Err(AppError::new("trainings.say_the_title").on_field("title"));
    }
    let kind = input.kind.trim();
    let (body, file) = checked_lesson(ctx, kind, input.body, input.file).await?;
    match tidy(input.id) {
        None => create_lesson(ctx, &open.id, title, kind, body, file).await?,
        Some(lesson) => {
            let lesson = bare(&lesson, "lesson");
            ensure_on_draft(ctx, &lesson, &open.id).await?;
            ctx.handle()
                .guarded(
                    "UPDATE type::record('lesson', $id) SET
                         title = $title, kind = $kind,
                         body = $body ?? NONE, file = $file ?? NONE;",
                )
                .bind("id", &lesson)
                .bind("title", title)
                .bind("kind", kind)
                .bind("body", body)
                .bind("file", file)
                .run()
                .await?;
        }
    }
    lessons_of(ctx.handle(), &open.id).await
}

/// Take a lesson off the open draft and number the rest from one again.
pub async fn remove_lesson(ctx: &Ctx, at: LessonAt) -> Result<Vec<Lesson>> {
    if !is_admin(ctx) {
        return Err(AppError::forbidden("trainings.admin_only"));
    }
    let id = bare(&at.course, "course");
    let found = course(ctx.handle(), &id).await?;
    if found.archived {
        return Err(AppError::new("trainings.course_archived").on_field("course"));
    }
    let open = revision(ctx.handle(), &found.draft).await?;
    if open.published_at.is_some() {
        return Err(AppError::new("trainings.revision_frozen").on_field("course"));
    }
    let lesson = bare(&at.id, "lesson");
    ensure_on_draft(ctx, &lesson, &open.id).await?;
    let left: Vec<serde_json::Value> = lessons_of(ctx.handle(), &open.id)
        .await?
        .into_iter()
        .filter(|row| row.id != lesson)
        .enumerate()
        .map(|(at, row)| serde_json::json!({ "id": row.id, "position": at + 1 }))
        .collect();
    ctx.handle()
        .guarded(
            "DELETE type::record('lesson', $id);
             FOR $at IN $left {
                 UPDATE type::record('lesson', $at.id) SET position = $at.position + 1000;
             };
             FOR $at IN $left {
                 UPDATE type::record('lesson', $at.id) SET position = $at.position;
             };",
        )
        .bind("id", &lesson)
        .bind("left", left)
        .run()
        .await?;
    lessons_of(ctx.handle(), &open.id).await
}

async fn lessons_of(handle: &Handle, revision: &str) -> Result<Vec<Lesson>> {
    let mut found = handle
        .conn()
        .query(format!(
            "SELECT {LESSON_FIELDS} FROM lesson
             WHERE revision = type::record('course_revision', $id)
             ORDER BY position"
        ))
        .bind(("id", revision.to_string()))
        .await
        .map_err(AppError::from)?;
    found.take(0).map_err(AppError::from)
}

async fn one_lesson(handle: &Handle, id: &str) -> Result<Lesson> {
    let mut found = handle
        .conn()
        .query(format!(
            "SELECT {LESSON_FIELDS} FROM type::record('lesson', $id)"
        ))
        .bind(("id", id.to_string()))
        .await
        .map_err(AppError::from)?;
    let rows: Vec<Lesson> = found.take(0).map_err(AppError::from)?;
    rows.into_iter()
        .next()
        .ok_or_else(|| AppError::not_found("trainings.no_such_lesson").on_field("id"))
}

/// A lesson that is not on this draft is either frozen with a published
/// revision or not this course's.
async fn ensure_on_draft(ctx: &Ctx, lesson: &str, draft: &str) -> Result<()> {
    let existing = one_lesson(ctx.handle(), lesson).await?;
    if existing.revision == draft {
        return Ok(());
    }
    let other = revision(ctx.handle(), &existing.revision).await?;
    if other.published_at.is_some() {
        Err(AppError::new("trainings.revision_frozen").on_field("id"))
    } else {
        Err(AppError::not_found("trainings.no_such_lesson").on_field("id"))
    }
}

async fn create_lesson(
    ctx: &Ctx,
    draft: &str,
    title: &str,
    kind: &str,
    body: Option<String>,
    file: Option<String>,
) -> Result<()> {
    let id = xlarge_platform::ids::new_id();
    ctx.handle()
        .guarded(
            "LET $taken = (SELECT VALUE position FROM lesson
                 WHERE revision = type::record('course_revision', $draft)
                 ORDER BY position DESC LIMIT 1);
             LET $position = IF array::len($taken) = 0 THEN 1 ELSE $taken[0] + 1 END;
             CREATE type::record('lesson', $id) SET
                 revision = type::record('course_revision', $draft),
                 position = $position, title = $title, kind = $kind,
                 body = $body ?? NONE, file = $file ?? NONE;",
        )
        .bind("id", &id)
        .bind("draft", draft)
        .bind("title", title)
        .bind("kind", kind)
        .bind("body", body)
        .bind("file", file)
        .run()
        .await?;
    Ok(())
}

/// Text has words and no file. A link is an http(s) address and no file.
/// A PDF or a video has a file of that kind, and may have a caption.
async fn checked_lesson(
    ctx: &Ctx,
    kind: &str,
    body: Option<String>,
    file: Option<String>,
) -> Result<(Option<String>, Option<String>)> {
    let body = tidy(body);
    let file = tidy(file);
    if body
        .as_deref()
        .is_some_and(|text| text.chars().count() > WORDS)
    {
        return Err(AppError::new("trainings.lesson_needs_words").on_field("body"));
    }
    match kind {
        "text" => {
            if file.is_some() {
                return Err(AppError::new("trainings.file_is_not_that_kind").on_field("file"));
            }
            let Some(body) = body else {
                return Err(AppError::new("trainings.lesson_needs_words").on_field("body"));
            };
            Ok((Some(body), None))
        }
        "link" => {
            if file.is_some() {
                return Err(AppError::new("trainings.file_is_not_that_kind").on_field("file"));
            }
            let Some(body) = body else {
                return Err(AppError::new("trainings.lesson_needs_link").on_field("body"));
            };
            Ok((Some(checked_link(&body)?), None))
        }
        "pdf" | "video" => {
            let Some(file) = file else {
                return Err(AppError::new("trainings.lesson_needs_file").on_field("file"));
            };
            let row = kept_file(ctx, &file).await?;
            let fits = if kind == "pdf" {
                row.content_type == "application/pdf"
            } else {
                row.content_type == "video/mp4" || row.content_type == "video/webm"
            };
            if !fits {
                return Err(AppError::new("trainings.file_is_not_that_kind").on_field("file"));
            }
            Ok((body, Some(row.id)))
        }
        _ => Err(AppError::new("trainings.bad_lesson_kind").on_field("kind")),
    }
}

fn checked_link(link: &str) -> Result<String> {
    let scheme = link.to_ascii_lowercase();
    let host = scheme
        .strip_prefix("https://")
        .or_else(|| scheme.strip_prefix("http://"))
        .map(|rest| rest.split(['/', '?', '#']).next().unwrap_or(""));
    let refused = link.chars().count() > LINK
        || link.chars().any(|c| c.is_whitespace() || c.is_control())
        || link.contains('@')
        || link.contains('\\')
        || host.is_none_or(|host| host.is_empty());
    if refused {
        Err(AppError::new("trainings.link_refused").on_field("body"))
    } else {
        Ok(link.to_string())
    }
}

async fn kept_file(ctx: &Ctx, id: &str) -> Result<xlarge_platform::files::Attachment> {
    let id = bare(id, "attachment");
    match xlarge_platform::files::get(ctx.handle(), &id).await {
        Ok(row) if row.removed_at.is_none() => Ok(row),
        Ok(_) => Err(AppError::not_found("trainings.no_such_file").on_field("file")),
        Err(err) if err.code == "files.not_found" => {
            Err(AppError::not_found("trainings.no_such_file").on_field("file"))
        }
        Err(err) => Err(err),
    }
}
