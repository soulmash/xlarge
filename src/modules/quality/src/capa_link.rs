//! The mark a CAPA leaves on a nonconformity or a complaint (spec 100, ADR
//! 0027): `capa_opened`, quality's own field, written here and asked for
//! through `published` by the module that opened the CAPA.

use xlarge_platform::company::{self, READ_IN};
use xlarge_platform::db::Handle;
use xlarge_platform::error::Result;

/// Say on a nonconformity or a complaint that a CAPA was opened for it, as
/// quality's own write, its version moved. Only while the record is still
/// being worked and only once: a closed one, or one already marked, is left
/// as it is. An incident keeps no such mark.
pub(crate) async fn mark_capa_opened(handle: &Handle, kind: &str, id: &str) -> Result<()> {
    let statement = match kind {
        "nonconformity" => {
            "UPDATE type::record('nonconformity', $id) SET capa_opened = true, version += 1
             WHERE capa_opened = false AND state NOT IN ['closed', 'cancelled']"
        }
        "complaint" => {
            "UPDATE type::record('complaint', $id) SET capa_opened = true, version += 1
             WHERE capa_opened = false AND state NOT IN ['closed', 'rejected']"
        }
        _ => return Ok(()),
    };
    let (open, companies) = company::bound(handle);
    handle
        .guarded(format!("{statement} AND {READ_IN};"))
        .bind("xl_open", open)
        .bind("xl_companies", companies)
        .bind("id", id)
        .run()
        .await?;
    Ok(())
}
