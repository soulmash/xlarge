use super::*;

/// A selling VAT rate a line may take: in use, and for selling.
pub(super) async fn vat_named(
    handle: &Handle,
    code: &str,
) -> Result<xlarge_module_tax::published::RateRef> {
    let rate = xlarge_module_tax::published::by_code(handle, code.trim())
        .await?
        .ok_or_else(|| {
            AppError::not_found("invoice.no_such_vat")
                .with("vat", code.trim())
                .on_field("vatCode")
        })?;
    if rate.side != "sale" || rate.archived {
        return Err(AppError::new("invoice.vat_not_for_selling")
            .with("vat", &rate.code)
            .on_field("vatCode"));
    }
    Ok(rate)
}

/// The declaration tag of a rate, as a line copies it. A rate that names
/// none, or a code the table does not hold, copies none. The line's own
/// check that the rate exists is the caller's.
/// The formula as a line stores it: trimmed, or none when the rate has none.
pub(crate) fn formula_column(formula: Option<String>) -> (bool, String) {
    match formula
        .map(|text| text.trim().to_string())
        .filter(|text| !text.is_empty())
    {
        Some(text) => (true, text),
        None => (false, String::new()),
    }
}

pub(super) async fn tag_copied(handle: &Handle, code: &str) -> Result<(bool, String)> {
    let tag = xlarge_module_tax::published::by_code(handle, code)
        .await?
        .and_then(|rate| rate.declaration_tag)
        .filter(|tag| !tag.trim().is_empty());
    Ok(match tag {
        Some(tag) => (true, tag),
        None => (false, String::new()),
    })
}

#[derive(Debug, Deserialize, SurrealValue)]
struct BackfillMark {
    done: bool,
}

#[derive(Debug, Deserialize, SurrealValue)]
struct UntaggedLine {
    id: String,
    vat_code: String,
}

/// Copy the rate's declaration tag onto issued lines that still have none.
/// One workspace does this once: the marker stays set, so a second call
/// returns 0 even when a later line is empty. A line written after the rate
/// has a tag already copied it.
pub async fn backfill_tags(handle: &Handle) -> Result<u32> {
    let mut response = handle
        .conn()
        .query("SELECT done FROM type::record('invoice_tag_backfill', 'once')")
        .await
        .map_err(AppError::from)?;
    let marked: Option<BackfillMark> = response.take(0).map_err(AppError::from)?;
    if marked.is_some_and(|row| row.done) {
        return Ok(0);
    }
    let mut response = handle
        .conn()
        .query(
            "SELECT record::id(id) AS id, vat_code FROM invoice_line
             WHERE declaration_tag = NONE AND invoice.state = 'issued'",
        )
        .await
        .map_err(AppError::from)?;
    let lines: Vec<UntaggedLine> = response.take(0).map_err(AppError::from)?;
    let mut known: Vec<(String, Option<String>)> = Vec::new();
    let mut filled = 0u32;
    for line in lines {
        let tag = if let Some((_, tag)) = known.iter().find(|(code, _)| code == &line.vat_code) {
            tag.clone()
        } else {
            let tag = xlarge_module_tax::published::by_code(handle, &line.vat_code)
                .await?
                .and_then(|rate| rate.declaration_tag)
                .filter(|tag| !tag.trim().is_empty());
            known.push((line.vat_code.clone(), tag.clone()));
            tag
        };
        let Some(tag) = tag else {
            continue;
        };
        handle
            .guarded("UPDATE type::record('invoice_line', $id) SET declaration_tag = $tag;")
            .bind("id", line.id)
            .bind("tag", tag)
            .run()
            .await?;
        filled += 1;
    }
    handle
        .guarded("UPSERT type::record('invoice_tag_backfill', 'once') SET done = true;")
        .run()
        .await?;
    Ok(filled)
}

/// The VAT a customer withholds on one line: that fraction of the line's VAT,
/// half up at the currency's places, the same rounding `fn::money_line_withheld`
/// uses. None, or nought, withholds nothing.
pub(crate) fn withheld_of(vat: Decimal, fraction: Option<Decimal>, places: u32) -> Result<Decimal> {
    let mut zero = Decimal::ZERO;
    zero.rescale(places);
    let Some(fraction) = fraction.filter(|fraction| !fraction.is_zero()) else {
        return Ok(zero);
    };
    crate::tax_engine::withheld(vat, fraction, places)
}

/// A withholding code the table holds, by the code a line names.
pub(super) async fn withholding_named(handle: &Handle, code: &str) -> Result<(String, Decimal)> {
    #[derive(Deserialize, SurrealValue)]
    struct Found {
        code: String,
        fraction: Decimal,
    }
    let mut response = handle
        .conn()
        .query("SELECT code, fraction FROM invoice_withholding WHERE code = $code LIMIT 1")
        .bind(("code", code.to_string()))
        .await
        .map_err(AppError::from)?;
    let rows: Vec<Found> = response.take(0).map_err(AppError::from)?;
    let Some(found) = rows.into_iter().next() else {
        return Err(AppError::new("invoice.unknown_withholding")
            .with("code", code)
            .on_field("withholdingCode"));
    };
    Ok((found.code, found.fraction))
}

/// How many following inserts skip the "already stored" read, so a test can
/// make the unique index the thing that refuses the row.
#[cfg(test)]
static BLIND_WITHHOLDING_INSERTS: std::sync::atomic::AtomicU32 =
    std::sync::atomic::AtomicU32::new(0);

#[cfg(test)]
pub(crate) fn insert_withholdings_blindly(times: u32) {
    BLIND_WITHHOLDING_INSERTS.store(times, std::sync::atomic::Ordering::SeqCst);
}

#[cfg(test)]
fn take_blind_withholding() -> bool {
    let left = BLIND_WITHHOLDING_INSERTS.load(std::sync::atomic::Ordering::SeqCst);
    if left == 0 {
        return false;
    }
    BLIND_WITHHOLDING_INSERTS.fetch_sub(1, std::sync::atomic::Ordering::SeqCst);
    true
}

/// Copy a dated list into the withholding table. A code already there is
/// left, fraction and name included, so loading the list again adds nothing.
///
/// The read and the insert are one statement. Two copies at once can both
/// pass that read; the unique index then refuses the loser, and that
/// refusal does not stop the rest of the list.
pub async fn load_withholding_codes(
    handle: &Handle,
    rows: &[crate::published::WithholdingToLoad],
) -> Result<usize> {
    let result = load_withholding_codes_once(handle, rows).await;
    #[cfg(test)]
    BLIND_WITHHOLDING_INSERTS.store(0, std::sync::atomic::Ordering::SeqCst);
    result
}

async fn load_withholding_codes_once(
    handle: &Handle,
    rows: &[crate::published::WithholdingToLoad],
) -> Result<usize> {
    let mut added = 0;
    for row in rows {
        let code = row.code.trim();
        let name = row.name.trim();
        if code.is_empty() || name.is_empty() {
            return Err(AppError::internal("invoice.withholding_list_row").with("code", code));
        }
        if insert_withholding(handle, code, name, row.fraction).await? {
            added += 1;
        }
    }
    Ok(added)
}

/// `true` when this call stored the code. The other copy's row is `false`.
async fn insert_withholding(
    handle: &Handle,
    code: &str,
    name: &str,
    fraction: Decimal,
) -> Result<bool> {
    let blind = {
        #[cfg(test)]
        {
            take_blind_withholding()
        }
        #[cfg(not(test))]
        {
            false
        }
    };
    // The statement is a literal at the door. A local holding it is the same
    // words, and the tenant scan cannot see that it is.
    let pending = if blind {
        handle.guarded(
            "CREATE type::record('invoice_withholding', $id) SET
                 code = $code, name = $name, fraction = type::decimal($fraction);
             RETURN true;",
        )
    } else {
        handle.guarded(
            "LET $existing = (SELECT code FROM invoice_withholding WHERE code = $code LIMIT 1);
             IF array::len($existing) = 0 {
                 CREATE type::record('invoice_withholding', $id) SET
                     code = $code, name = $name, fraction = type::decimal($fraction);
             };
             RETURN array::len($existing) = 0;",
        )
    };
    let committed = pending
        .bind("id", ids::new_id())
        .bind("code", code.to_string())
        .bind("name", name.to_string())
        .bind("fraction", fraction.normalize().to_string())
        .run()
        .await;
    match committed {
        Ok(mut committed) => committed
            .answer::<Option<bool>>()
            .map(|wrote| wrote.unwrap_or(false)),
        Err(err) if err.code == "db.duplicate" => Ok(false),
        Err(err) => Err(err),
    }
}

/// The withholding codes, in code order. The table ships empty and stays
/// short: it is filled from a dated list, not grown by the day (spec 163).
pub async fn withholding_codes(handle: &Handle, page: &Page) -> Result<Listing<WithholdingCode>> {
    let mut response = handle
        .conn()
        .query("SELECT code, name, fraction FROM invoice_withholding ORDER BY code")
        .await
        .map_err(AppError::from)?;
    let rows: Vec<WithholdingCode> = response.take(0).map_err(AppError::from)?;
    Ok(Listing::of_all(rows, page))
}
