use super::*;

/// Replace a page's blocks. A kind outside the list is refused before
/// anything is deleted. The version, the delete and the new rows are one
/// script, so a refusal keeps the blocks that were there.
pub async fn save_blocks(handle: &Handle, save: BlocksSave) -> Result<Page> {
    for block in &save.blocks {
        check_block(block)?;
    }
    let mut blocks = Vec::with_capacity(save.blocks.len());
    for (position, block) in save.blocks.iter().enumerate() {
        blocks.push(serde_json::json!({
            "position": position as i64,
            "kind": block.kind,
            "body": stored_body(block),
        }));
    }
    handle
        .guarded(
            "LET $moved = (UPDATE type::record('page', $id)
                 SET version = version + 1
                 WHERE version = $version
                 RETURN AFTER);
             IF array::len($moved) = 0 {
                 THROW '{\"code\":\"website.stale\",\"field\":\"version\"}'
             };
             DELETE block WHERE page = type::record('page', $id);
             FOR $block IN $blocks {
                 CREATE block SET page = type::record('page', $id),
                     position = $block.position, kind = $block.kind, body = $block.body;
             }",
        )
        .bind("id", save.id.clone())
        .bind("version", save.version)
        .bind("blocks", blocks)
        .run()
        .await?;
    get(handle, &save.id).await
}

/// The body as it is stored. Rich text is cleaned here, and again when the
/// page is drawn, so a script never sits in the row.
pub(crate) fn stored_body(block: &BlockInput) -> serde_json::Value {
    if block.kind != "richText" {
        return block.body.clone();
    }
    let Some(html) = block.body.get("html").and_then(serde_json::Value::as_str) else {
        return block.body.clone();
    };
    let clean = ammonia::clean(html);
    let mut body = block.body.clone();
    if let Some(object) = body.as_object_mut() {
        object.insert("html".to_string(), serde_json::Value::String(clean));
    }
    body
}

pub async fn blocks_of(handle: &Handle, page: &str) -> Result<Vec<Block>> {
    let mut response = handle
        .conn()
        .query(
            "SELECT record::id(id) AS id, position, kind, body FROM block
             WHERE page = type::record('page', $page)
             ORDER BY position",
        )
        .bind(("page", page.to_string()))
        .await
        .map_err(AppError::from)?;
    response.take(0).map_err(AppError::from)
}

pub(crate) fn check_block(block: &BlockInput) -> Result<()> {
    if !KINDS.contains(&block.kind.as_str()) {
        return Err(AppError::new("website.bad_block").on_field("kind"));
    }
    if !block.body.is_object() {
        return Err(AppError::new("website.bad_block").on_field("body"));
    }
    if block.kind == "heading"
        && let Some(level) = block.body.get("level")
    {
        let ok = level.as_i64().is_some_and(|n| (1..=3).contains(&n));
        if !ok {
            return Err(AppError::new("website.bad_block").on_field("level"));
        }
    }
    Ok(())
}
