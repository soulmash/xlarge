//! A photo is a file on one checklist item (spec 158). It is kept, so the
//! bytes cannot be thrown away. Once a report exists, the row cannot either.

use xlarge_platform::context::Ctx;
use xlarge_platform::error::{AppError, Result};
use xlarge_platform::ids;

use crate::model::{Inspection, Photo, PhotoGone};
use crate::visits::{self, inspection};

pub async fn add(ctx: &Ctx, input: Photo) -> Result<Inspection> {
    let handle = ctx.handle();
    let found = inspection(handle, &input.id).await?;
    visits::may_do(ctx, &found.row).await?;
    if found.row.state != "in_progress" {
        return Err(AppError::new("inspection.not_open").on_field("state"));
    }
    let line = found
        .lines
        .iter()
        .find(|line| line.position == input.position)
        .ok_or_else(|| AppError::not_found("inspection.no_such_line").on_field("position"))?;
    let file = xlarge_platform::files::get(handle, input.file.trim()).await?;
    if !file.content_type.starts_with("image/") {
        return Err(AppError::new("inspection.not_a_picture").on_field("file"));
    }
    if file.retention != "regulated" {
        return Err(AppError::new("inspection.photo_stays").on_field("file"));
    }
    xlarge_platform::files::set_about(
        handle,
        &file.id,
        Some(&format!("inspection:{}", found.row.id)),
    )
    .await?;
    let id = ids::new_id();
    handle
        .guarded(
            "CREATE type::record('inspection_photo', $id) SET
                 line = type::record('inspection_line', $line),
                 inspection = type::record('inspection', $inspection),
                 file = $file, name = $name, checksum = $checksum,
                 taken_by = type::record('app_user', $by);",
        )
        .bind("id", &id)
        .bind("line", &line.id)
        .bind("inspection", &found.row.id)
        .bind("file", file.id)
        .bind("name", file.name)
        .bind("checksum", file.checksum)
        .bind("by", ctx.principal().user.clone())
        .run()
        .await?;
    inspection(handle, &found.row.id).await
}

pub async fn remove(ctx: &Ctx, input: PhotoGone) -> Result<Inspection> {
    let handle = ctx.handle();
    let found = inspection(handle, &input.id).await?;
    visits::may_do(ctx, &found.row).await?;
    if found.has_report {
        return Err(AppError::new("inspection.photo_kept").on_field("photo"));
    }
    let photo = found
        .photos
        .iter()
        .find(|photo| photo.id == input.photo.trim())
        .ok_or_else(|| AppError::not_found("inspection.no_such_photo").on_field("photo"))?;
    handle
        .guarded("DELETE type::record('inspection_photo', $photo);")
        .bind("photo", &photo.id)
        .run()
        .await?;
    inspection(handle, &found.row.id).await
}
