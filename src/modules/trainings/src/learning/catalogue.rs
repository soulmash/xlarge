use super::*;

#[derive(Debug, serde::Deserialize, SurrealValue)]
struct ListedCourse {
    id: String,
    code: String,
    title: String,
    summary: String,
    pass_mark: i64,
    published: String,
    published_number: i64,
}

#[derive(Debug, serde::Deserialize, SurrealValue)]
struct Mark {
    revision: String,
    score: Option<i64>,
    passed: Option<bool>,
}

/// Published courses that have not been put away, each with the caller's own
/// latest finished score. No staff card is an empty score, not a refusal:
/// the list is the catalogue.
pub async fn offered(ctx: &Ctx) -> Result<Vec<OfferedCourse>> {
    let mut found = ctx
        .handle()
        .conn()
        .query(
            "SELECT record::id(id) AS id, code, title, summary, pass_mark,
                    record::id(published) AS published, published.number AS published_number
             FROM course WHERE archived = false AND published != NONE
             ORDER BY code",
        )
        .await
        .map_err(AppError::from)?;
    let rows: Vec<ListedCourse> = found.take(0).map_err(AppError::from)?;
    let marks = my_marks(ctx).await?;
    Ok(rows
        .into_iter()
        .map(|row| {
            let (score, passed) = marks.get(&row.published).copied().unwrap_or((None, None));
            OfferedCourse {
                id: row.id,
                code: row.code,
                title: row.title,
                summary: row.summary,
                pass_mark: row.pass_mark,
                published: row.published,
                published_number: row.published_number,
                score,
                passed,
            }
        })
        .collect())
}

/// The caller's latest finished score on each revision, newest first so the
/// first one kept is the latest. Nobody else's rows are read.
async fn my_marks(
    ctx: &Ctx,
) -> Result<std::collections::HashMap<String, (Option<i64>, Option<bool>)>> {
    let card = match xlarge_module_employees::published::of_user(ctx.handle(), ctx.actor()).await? {
        Some(card) if !card.archived => card.id,
        _ => return Ok(std::collections::HashMap::new()),
    };
    let mut found = ctx
        .handle()
        .conn()
        .query(
            "SELECT record::id(revision) AS revision, score, passed FROM attempt
             WHERE employee = type::record('employees', $card) AND finished_at != NONE
             ORDER BY finished_at DESC",
        )
        .bind(("card", card))
        .await
        .map_err(AppError::from)?;
    let rows: Vec<Mark> = found.take(0).map_err(AppError::from)?;
    let mut marks = std::collections::HashMap::new();
    for row in rows {
        marks.entry(row.revision).or_insert((row.score, row.passed));
    }
    Ok(marks)
}

struct PublishedRef {
    course: String,
    code: String,
    revision: String,
}

async fn published_refs(ctx: &Ctx) -> Result<Vec<PublishedRef>> {
    let rows = offered(ctx).await?;
    Ok(rows
        .into_iter()
        .map(|row| PublishedRef {
            course: row.id,
            code: row.code,
            revision: row.published,
        })
        .collect())
}

/// Lessons of every published course, in each course's order. A draft is not
/// here.
pub async fn open_lessons(ctx: &Ctx) -> Result<Vec<OpenLesson>> {
    let refs = published_refs(ctx).await?;
    let ids: Vec<String> = refs.iter().map(|row| row.revision.clone()).collect();
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    let mut found = ctx
        .handle()
        .conn()
        .query(format!(
            "SELECT {LESSON_FIELDS} FROM lesson
             WHERE record::id(revision) IN $ids
             ORDER BY position"
        ))
        .bind(("ids", ids))
        .await
        .map_err(AppError::from)?;
    let lessons: Vec<Lesson> = found.take(0).map_err(AppError::from)?;
    let mut by_revision = std::collections::HashMap::new();
    for row in &refs {
        by_revision.insert(row.revision.clone(), row);
    }
    let mut out = Vec::new();
    for lesson in lessons {
        let Some(course) = by_revision.get(&lesson.revision) else {
            continue;
        };
        out.push(OpenLesson {
            id: lesson.id,
            course: course.course.clone(),
            code: course.code.clone(),
            revision: lesson.revision,
            position: lesson.position,
            title: lesson.title,
            kind: lesson.kind,
            body: lesson.body,
            file: lesson.file,
        });
    }
    Ok(out)
}

#[derive(Debug, serde::Deserialize, SurrealValue)]
struct BareQuestion {
    id: String,
    revision: String,
    position: i64,
    prompt: String,
    choices: Vec<String>,
}

/// Questions of every published course, with no correct index in the row.
pub async fn open_questions(ctx: &Ctx) -> Result<Vec<OpenQuestion>> {
    let refs = published_refs(ctx).await?;
    let ids: Vec<String> = refs.iter().map(|row| row.revision.clone()).collect();
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    let mut found = ctx
        .handle()
        .conn()
        .query(
            "SELECT record::id(id) AS id, record::id(revision) AS revision,
                    position, prompt, choices
             FROM question WHERE record::id(revision) IN $ids
             ORDER BY position",
        )
        .bind(("ids", ids))
        .await
        .map_err(AppError::from)?;
    let questions: Vec<BareQuestion> = found.take(0).map_err(AppError::from)?;
    let mut by_revision = std::collections::HashMap::new();
    for row in &refs {
        by_revision.insert(row.revision.clone(), row);
    }
    let mut out = Vec::new();
    for question in questions {
        let Some(course) = by_revision.get(&question.revision) else {
            continue;
        };
        let line = question.choices.join("\n");
        out.push(OpenQuestion {
            id: question.id,
            course: course.course.clone(),
            code: course.code.clone(),
            revision: question.revision,
            position: question.position,
            prompt: question.prompt,
            choices: question.choices,
            line,
        });
    }
    Ok(out)
}
