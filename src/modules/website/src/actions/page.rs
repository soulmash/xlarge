use super::*;

pub async fn create(handle: &Handle, input: NewPage) -> Result<Page> {
    let mut response = handle
        .conn()
        .query(format!(
            "CREATE type::record('page', $id)
             SET slug = $slug, title = $title
             RETURN {PAGE_FIELDS}"
        ))
        .bind(("id", ids::new_id()))
        .bind(("slug", slug_of(&input.slug)))
        .bind(("title", input.title.trim().to_string()))
        .await
        .map_err(translate)?;
    let row: Option<Page> = response.take(0).map_err(translate)?;
    row.ok_or_else(|| AppError::internal("website.not_created"))
}

pub async fn get(handle: &Handle, id: &str) -> Result<Page> {
    let mut response = handle
        .conn()
        .query(format!(
            "SELECT {PAGE_FIELDS} FROM type::record('page', $id)"
        ))
        .bind(("id", id.to_string()))
        .await
        .map_err(AppError::from)?;
    let row: Option<Page> = response.take(0).map_err(AppError::from)?;
    row.ok_or_else(|| AppError::not_found("website.not_found"))
}

pub async fn update(handle: &Handle, id: &str, change: PageChange) -> Result<Page> {
    // Putting a page on the public site leaves the workspace (`gate::reached`).
    if change.published == Some(true) {
        xlarge_platform::gate::reached(xlarge_platform::gate::Gate::Outgoing)?;
    }
    let hreflang = match &change.hreflang {
        Some(Some(rows)) => Some(rows.clone()),
        _ => None,
    };
    let mut response = handle
        .conn()
        .query(format!(
            "UPDATE type::record('page', $id)
             SET slug = IF $set_slug THEN $slug ELSE slug END,
                 title = IF $set_title THEN $title ELSE title END,
                 description = IF $set_description THEN $description ELSE description END,
                 canonical = IF $set_canonical THEN $canonical ELSE canonical END,
                 hreflang = IF $set_hreflang THEN $hreflang ELSE hreflang END,
                 published = IF $set_published THEN $published ELSE published END,
                 noindex = IF $set_noindex THEN $noindex ELSE noindex END,
                 version = version + 1
             WHERE version = $version
             RETURN {PAGE_FIELDS}"
        ))
        .bind(("id", id.to_string()))
        .bind(("version", change.version))
        .bind(("set_slug", change.slug.is_some()))
        .bind((
            "slug",
            change.slug.as_deref().map(slug_of).unwrap_or_default(),
        ))
        .bind(("set_title", change.title.is_some()))
        .bind(("title", change.title.unwrap_or_default()))
        .bind(("set_description", change.description.is_some()))
        .bind(("description", change.description.flatten()))
        .bind(("set_canonical", change.canonical.is_some()))
        .bind(("canonical", change.canonical.flatten()))
        .bind(("set_hreflang", change.hreflang.is_some()))
        .bind(("hreflang", hreflang))
        .bind(("set_published", change.published.is_some()))
        .bind(("published", change.published.unwrap_or(false)))
        .bind(("set_noindex", change.noindex.is_some()))
        .bind(("noindex", change.noindex.unwrap_or(false)))
        .await
        .map_err(translate)?;
    let rows: Vec<Page> = response.take(0).map_err(translate)?;
    rows.into_iter().next().ok_or_else(|| stale_or_gone(id))
}

pub async fn archive(handle: &Handle, id: &str, version: i64) -> Result<Page> {
    set_archived(handle, id, version, true).await
}

pub async fn restore(handle: &Handle, id: &str, version: i64) -> Result<Page> {
    set_archived(handle, id, version, false).await
}

async fn set_archived(handle: &Handle, id: &str, version: i64, archived: bool) -> Result<Page> {
    let mut response = handle
        .conn()
        .query(format!(
            "UPDATE type::record('page', $id)
             SET archived = $archived, version = version + 1
             WHERE version = $version
             RETURN {PAGE_FIELDS}"
        ))
        .bind(("id", id.to_string()))
        .bind(("version", version))
        .bind(("archived", archived))
        .await
        .map_err(AppError::from)?;
    let rows: Vec<Page> = response.take(0).map_err(AppError::from)?;
    rows.into_iter().next().ok_or_else(|| stale_or_gone(id))
}
pub async fn list(
    handle: &Handle,
    page: PageQuery,
    include_archived: bool,
) -> Result<Listing<Page>> {
    let mut filter: Vec<&'static str> = Vec::new();
    if !include_archived {
        filter.push("archived = false");
    }
    if page.searched().is_some() {
        filter.push("fn::fold_key(title) CONTAINS fn::fold_key($query)");
    }
    xlarge_platform::page::read(
        handle,
        xlarge_platform::page::Source {
            table: "page",
            fields: PAGE_FIELDS,
            order_by: "title",
            sort_key: xlarge_platform::page::SortKey::Text,
            newest_first: false,
            filter: &filter,
        },
        &page,
        page.query_binds(),
        |row: &Page| Cursor::at(row.title.clone(), row.id.clone()),
    )
    .await
}
fn slug_of(raw: &str) -> String {
    raw.trim().to_ascii_lowercase()
}
fn translate(err: surrealdb::Error) -> AppError {
    let mapped = AppError::from(err);
    if mapped.code == "db.duplicate"
        && mapped.params.get("index").map(String::as_str) == Some("page_slug")
    {
        return AppError::conflict("website.slug_taken").on_field("slug");
    }
    mapped
}
