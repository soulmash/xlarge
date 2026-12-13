//! The job that answers a nonconformity, an incident or a complaint (spec
//! 110): written on quality's own record, asked for through `published`.

use xlarge_platform::company::{self, READ_IN};
use xlarge_platform::db::Handle;
use xlarge_platform::error::Result;

use crate::published::NamesAJob;

/// Name the job that answers a nonconformity, an incident or a complaint, or
/// take it off (spec 110): on whichever of the three the id is, as its own
/// write, its version moved. None when the id is none of the three.
pub(crate) async fn name_work_order(
    handle: &Handle,
    id: &str,
    job: Option<&str>,
) -> Result<Option<NamesAJob>> {
    let (open, companies) = company::bound(handle);
    let mut committed = handle
        .guarded(format!(
            "IF record::exists(type::record('nonconformity', $id)) {{
                 UPDATE type::record('nonconformity', $id) SET work_order = $job ?? NONE, version += 1
                 WHERE {READ_IN};
             }};
             IF record::exists(type::record('incident', $id)) {{
                 UPDATE type::record('incident', $id) SET work_order = $job ?? NONE, version += 1
                 WHERE {READ_IN};
             }};
             IF record::exists(type::record('complaint', $id)) {{
                 UPDATE type::record('complaint', $id) SET work_order = $job ?? NONE, version += 1
                 WHERE {READ_IN};
             }};
             RETURN array::concat(
                 (SELECT 'nonconformity' AS kind, record::id(id) AS id, number, title
                     FROM nonconformity WHERE id = type::record('nonconformity', $id) AND {READ_IN}),
                 (SELECT 'incident' AS kind, record::id(id) AS id, number, title
                     FROM incident WHERE id = type::record('incident', $id) AND {READ_IN}),
                 (SELECT 'complaint' AS kind, record::id(id) AS id, number, title
                     FROM complaint WHERE id = type::record('complaint', $id) AND {READ_IN})
             );"
        ))
        .bind("xl_open", open)
        .bind("xl_companies", companies)
        .bind("id", id)
        .bind("job", job)
        .run()
        .await?;
    let named: Vec<NamesAJob> = committed.answer()?;
    Ok(named.into_iter().next())
}
