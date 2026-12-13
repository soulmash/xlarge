//! What a caller may do with a partner.
//!
//! Five actions, and every one of them is also an HTTP endpoint, a tool an
//! agent may call, and a button on a screen. They are written once here; the
//! registry publishes them. Nothing in this file knows which of those three a
//! given call came from, which is what keeps an agent exactly as powerful as
//! the person it acts for, and no more.

use xlarge_platform::db::Handle;
use xlarge_platform::error::{AppError, Result};
use xlarge_platform::page::{Cursor, Listing, Page};
use xlarge_platform::phone::kept;
use xlarge_platform::registry::{ActionDef, ActionKind, SubjectDef};
use xlarge_platform::wire::tidy;
use xlarge_platform::{ids, schema};

use crate::depth;
use crate::model::{
    NewPartner, NewPartnerBank, NewPartnerTag, NewPlace, Partner, PartnerEdit, PartnerTagChange,
    PartnerTagSet,
};

/// The unique index the schema defines. Named here so that renaming it in
/// `schema.surql` without renaming it here is a failing test, not a surprise
/// in production.
const CODE_INDEX: &str = "partner_code_unique";

/// The two indexed fields the palette and the list search. A word, or the
/// start of one, is enough (spec 165): the index keeps every prefix, so a
/// fragment from the middle of a name no longer finds it.
pub const SEARCH_FILTER: &str = "(name @@ $query OR code @@ $query)";

/// The same, and a partner whose own field (spec 134) holds the word. That
/// last branch cannot use an index, so it is added only when the workspace's
/// own fields actually found a record; a workspace with none — every
/// workspace until one is defined — asks the indexed shape alone.
pub const SEARCH_FILTER_WITH_OWN_FIELDS: &str = "(name @@ $query OR code @@ $query \
     OR record::id(id) IN (IF type::is_array($own_found) { $own_found } ELSE { [$own_found] }))";

/// The fields a read returns. `record::id` turns the record link into the plain
/// identifier the wire carries.
pub(crate) const FIELDS: &str = "record::id(id) AS id, code, name, kind, tax_number, email, \
     phone, address, city, street, street_number, unit, zip, country, province, gln, \
     leitweg_id, endpoint_scheme, endpoint_id, latitude, longitude, \
     IF parent = NONE THEN NONE ELSE record::id(parent) END AS parent, relation, \
     IF preferred = NONE THEN false ELSE preferred END AS preferred, \
     auto_post ?? false AS auto_post, \
     { LET $partner = id; (SELECT VALUE record::id(tag) FROM partner_tag_link WHERE partner = $partner) } AS tags, \
     archived, version";

/// A tax number for the partner's country. No country, and Turkey (TR), keep the
/// check digits. Another country keeps the shape in `tax::foreign_tax_id`.
pub fn tax_number_for(country: Option<&str>, text: Option<String>) -> Result<Option<String>> {
    match country.map(|code| code.to_ascii_uppercase()).as_deref() {
        None | Some("TR") => tax_number_checked(text),
        Some(country) => crate::tax::foreign_tax_id(country, text),
    }
}

/// A tax number as the tax authority writes it, or the refusal that says it is
/// not one (spec 020): ten digits for a company (VKN), eleven for a person
/// (TCKN), each with its check digits right. Spaces are taken out; an empty
/// box is no number.
pub fn tax_number_checked(text: Option<String>) -> Result<Option<String>> {
    let Some(text) = tidy(text) else {
        return Ok(None);
    };
    let digits: String = text.chars().filter(|c| !c.is_whitespace()).collect();
    let refused = || AppError::new("partners.not_a_tax_number").on_field("taxNumber");
    if !digits.chars().all(|c| c.is_ascii_digit()) {
        return Err(refused());
    }
    let d: Vec<u32> = digits.chars().filter_map(|c| c.to_digit(10)).collect();
    let right = match d.len() {
        // VKN: each of the first nine digits shifted by its place, doubled up
        // by its place modulo nine; the last digit makes the sum end in nought.
        10 => {
            let mut sum = 0;
            for (i, digit) in d.iter().take(9).enumerate() {
                let shifted = (digit + 9 - i as u32) % 10;
                let mut weighted = (shifted * 2u32.pow(9 - i as u32)) % 9;
                if shifted != 0 && weighted == 0 {
                    weighted = 9;
                }
                sum += weighted;
            }
            (10 - sum % 10) % 10 == d[9]
        }
        // TCKN: never begins with nought; the tenth digit from the odd and
        // even places, the eleventh from the first ten.
        11 => {
            let odd: u32 = [0, 2, 4, 6, 8].iter().map(|&i| d[i]).sum();
            let even: u32 = [1, 3, 5, 7].iter().map(|&i| d[i]).sum();
            let tenth = (odd * 7 + 100 - even) % 10;
            let eleventh = d.iter().take(10).sum::<u32>() % 10;
            d[0] != 0 && tenth == d[9] && eleventh == d[10]
        }
        _ => false,
    };
    if right {
        Ok(Some(digits))
    } else {
        Err(refused())
    }
}

/// Create a partner. The code comes from the tenant's sequence unless the
/// caller supplied one, so two requests arriving together cannot collide.
pub async fn create(handle: &Handle, input: NewPartner) -> Result<Partner> {
    let name = input.name.trim().to_string();
    let country = depth::country_of(input.country.clone())?;
    let tax_number = tax_number_for(country.as_deref(), input.tax_number.clone())?;
    let street = depth::text_box(input.street.clone(), 200, "partners.bad_street", "street")?;
    let street_number = depth::text_box(
        input.street_number.clone(),
        40,
        "partners.bad_street_number",
        "streetNumber",
    )?;
    let unit = depth::text_box(input.unit.clone(), 20, "partners.bad_unit", "unit")?;
    let zip = depth::text_box(input.zip.clone(), 16, "partners.bad_zip", "zip")?;
    let province = depth::text_box(
        input.province.clone(),
        80,
        "partners.bad_province",
        "province",
    )?;
    let gln = depth::gln_of(input.gln.clone())?;
    let leitweg_id = crate::endpoint::leitweg_of(input.leitweg_id.clone())?;
    let (endpoint_scheme, endpoint_id) =
        crate::endpoint::pair(input.endpoint_scheme.clone(), input.endpoint_id.clone())?;
    let parent = tidy(input.parent.clone());
    let relation = depth::place_for_create(input.relation.clone(), parent.as_deref())?;
    let id = ids::new_id();

    let code = match input.code {
        Some(code) if !code.trim().is_empty() => code.trim().to_string(),
        _ => next_code(handle).await?,
    };

    let mut response = handle
        .conn()
        .query(format!(
            "CREATE type::record('partner', $id) SET
                 code = $code, name = $name, kind = $kind,
                 tax_number = $tax_number, email = $email,
                 phone = $phone, address = $address, city = $city,
                 street = $street, street_number = $street_number, unit = $unit,
                 zip = $zip, country = $country, province = $province, gln = $gln,
                 leitweg_id = $leitweg_id, endpoint_scheme = $endpoint_scheme,
                 endpoint_id = $endpoint_id,
                 latitude = $latitude, longitude = $longitude,
                 parent = IF ($parent ?? NONE) = NONE THEN NONE
                          ELSE type::record('partner', $parent) END,
                 relation = $relation
             RETURN {FIELDS}"
        ))
        .bind(("id", id))
        .bind(("code", code))
        .bind(("name", name))
        .bind(("kind", input.kind.as_str().to_string()))
        // Tidied on the way in, exactly as `update` does a hundred lines below.
        // It did not used to be: a cleared box arrived as `""` and was stored,
        // a pasted `" 1234567890 "` kept its padding and a later lookup missed
        // it, and the column then had two ways to be empty — so "does this
        // partner have an e-mail" answered yes for a partner with none. The one
        // create path in the product that skipped this, with the module's own
        // comment stating the rule it was breaking.
        .bind(("tax_number", tax_number))
        .bind(("email", tidy(input.email)))
        .bind(("phone", kept(input.phone)?))
        .bind(("address", tidy(input.address)))
        .bind(("city", tidy(input.city)))
        .bind(("street", street))
        .bind(("street_number", street_number))
        .bind(("unit", unit))
        .bind(("zip", zip))
        .bind(("country", country))
        .bind(("province", province))
        .bind(("gln", gln))
        .bind(("leitweg_id", leitweg_id))
        .bind(("endpoint_scheme", endpoint_scheme))
        .bind(("endpoint_id", endpoint_id))
        .bind(("latitude", input.latitude))
        .bind(("longitude", input.longitude))
        .bind(("parent", parent))
        .bind(("relation", relation))
        .await
        // A unique index refuses at execution, not at read time, so the
        // translation belongs on both edges.
        .map_err(translate)?;

    let row: Option<Partner> = response.take(0).map_err(translate)?;
    row.ok_or_else(|| AppError::internal("partners.not_created"))
}

/// One partner, by id.
pub async fn get(handle: &Handle, id: &str) -> Result<Partner> {
    let mut response = handle
        .conn()
        .query(format!("SELECT {FIELDS} FROM type::record('partner', $id)"))
        .bind(("id", id.to_string()))
        .await
        .map_err(AppError::from)?;
    let row: Option<Partner> = response.take(0).map_err(translate)?;
    row.ok_or_else(|| AppError::not_found("partners.not_found"))
}

/// A page of partners, newest first. Archived ones are out of the way unless
/// asked for; the cursor is the last id seen, never an offset.
///
/// Newest first is a promise, not a preference: a person who has just added a
/// partner has to see it. With the oldest first, the two hundred and first
/// partner a tenant creates lands on page two and the person who typed it is
/// told nothing. Ordering by a sortable id means the newest is also the last
/// created, with no second column to keep in step.
pub async fn list(handle: &Handle, page: Page, include_archived: bool) -> Result<Listing<Partner>> {
    list_of(handle, page, include_archived, false).await
}

/// The suppliers only, in use: what a purchase order's picker offers (spec
/// 019). A picker cannot pass a filter, so it has a list of its own.
pub async fn suppliers(handle: &Handle, page: Page) -> Result<Listing<Partner>> {
    list_of(handle, page, false, true).await
}

async fn list_of(
    handle: &Handle,
    page: Page,
    include_archived: bool,
    suppliers: bool,
) -> Result<Listing<Partner>> {
    // Through the platform's pager rather than a query of this module's own.
    // Every module had its own, each one a different shape for the
    // tenant-boundary scan to understand and each one paging by id whatever it
    // sorted by. The conditions are literals here; the values in them travel
    // through `binds`.
    let mut filter: Vec<&str> = Vec::new();
    if !include_archived {
        filter.push("archived = false");
    }
    // A contact or an address is not a partner of its own on the list.
    filter.push("relation = 'company'");
    if suppliers {
        filter.push("kind IN ['supplier', 'both']");
    }
    // By a word, or the start of one, through the full-text indexes on name
    // and code (spec 165). The analyzer folds case and the Turkish I, which
    // is what `fn::fold_key` did before it: the capital dotted I lower-cases
    // to an `i` and a combining dot above it, so somebody who typed `istanbul`
    // did not find a customer whose name began with that letter.
    // And by a field of the workspace's own that says it is searched (spec
    // 134): the platform answers which partners hold the word. That branch
    // is kept out of the query when it found nothing, because an `IN` beside
    // a full-text index makes the planner read the whole table.
    let mut binds = page.query_binds();
    if page.searched().is_some() {
        let found = xlarge_platform::fields::found(handle, "partner", &page).await?;
        if found.is_empty() {
            filter.push(SEARCH_FILTER);
        } else {
            filter.push(SEARCH_FILTER_WITH_OWN_FIELDS);
            binds.push(("own_found", serde_json::json!(found)));
        }
    }

    xlarge_platform::page::read(
        handle,
        xlarge_platform::page::Source {
            table: "partner",
            fields: FIELDS,
            order_by: "id",
            sort_key: xlarge_platform::page::SortKey::Id,
            newest_first: true,
            filter: &filter,
        },
        &page,
        binds,
        |row: &Partner| Cursor::by_id(row.id.clone()),
    )
    .await
}

/// The tax number an update leaves behind, when the country or the number
/// moved. `None` means the column stays as it is.
async fn tax_after(
    handle: &Handle,
    id: &str,
    edit: &PartnerEdit,
) -> Result<Option<Option<String>>> {
    if edit.tax_number.is_none() && edit.country.is_none() {
        return Ok(None);
    }
    let current = get(handle, id).await?;
    let country = match edit.country.clone() {
        Some(next) => depth::country_of(next)?,
        None => current.country.clone(),
    };
    let number = match edit.tax_number.clone() {
        Some(next) => next,
        None => current.tax_number.clone(),
    };
    let checked = tax_number_for(country.as_deref(), number)?;
    if edit.tax_number.is_some() || checked != current.tax_number {
        Ok(Some(checked))
    } else {
        Ok(None)
    }
}

/// Change a partner. The caller sends the version it read; if someone else
/// wrote in between, this fails rather than overwriting their work.
pub async fn update(handle: &Handle, id: &str, edit: PartnerEdit) -> Result<Partner> {
    // `&'static str`, not `String`, and the type is the point. These are
    // joined into the query body, so if one of them could be built from a
    // request this would be the place a caller's words reached the database —
    // and a batch carrying a caller's words can carry `USE DB` into another
    // workspace. A `String` is not a `&'static str`, so that line does not
    // compile. Every value here travels as a bound parameter below.
    // A country and a tax number are one fact. Changing either one checks the
    // number that will be left on the record, including a number already there
    // when only the country moves.
    let tax_number = tax_after(handle, id, &edit).await?;
    let mut assignments: Vec<&'static str> = vec!["version += 1", "updated_at = time::now()"];
    if edit.name.is_some() {
        assignments.push("name = $name");
    }
    if edit.kind.is_some() {
        assignments.push("kind = $kind");
    }
    if tax_number.is_some() {
        assignments.push("tax_number = $tax_number");
    }
    if edit.email.is_some() {
        assignments.push("email = $email");
    }
    if edit.phone.is_some() {
        assignments.push("phone = $phone");
    }
    if edit.address.is_some() {
        assignments.push("address = $address");
    }
    if edit.city.is_some() {
        assignments.push("city = $city");
    }
    if edit.street.is_some() {
        assignments.push("street = $street");
    }
    if edit.street_number.is_some() {
        assignments.push("street_number = $street_number");
    }
    if edit.unit.is_some() {
        assignments.push("unit = $unit");
    }
    if edit.zip.is_some() {
        assignments.push("zip = $zip");
    }
    if edit.country.is_some() {
        assignments.push("country = $country");
    }
    if edit.province.is_some() {
        assignments.push("province = $province");
    }
    if edit.gln.is_some() {
        assignments.push("gln = $gln");
    }
    if edit.leitweg_id.is_some() {
        assignments.push("leitweg_id = $leitweg_id");
    }
    if edit.endpoint_scheme.is_some() || edit.endpoint_id.is_some() {
        assignments.push("endpoint_scheme = $endpoint_scheme");
        assignments.push("endpoint_id = $endpoint_id");
    }
    if edit.latitude.is_some() {
        assignments.push("latitude = $latitude");
    }
    if edit.longitude.is_some() {
        assignments.push("longitude = $longitude");
    }

    let mut query = handle
        .conn()
        .query(format!(
            "UPDATE type::record('partner', $id) SET {} WHERE version = $version RETURN {FIELDS}",
            assignments.join(", ")
        ))
        .bind(("id", id.to_string()))
        .bind(("version", edit.version));
    if let Some(name) = edit.name.clone() {
        query = query.bind(("name", name.trim().to_string()));
    }
    if let Some(kind) = edit.kind {
        query = query.bind(("kind", kind.as_str().to_string()));
    }
    // The inner `Option` is what reaches the database: `Some(None)` binds NONE
    // and clears the column, which is what the caller asked for by sending
    // null. A blank string is nobody writing anything rather than an address
    // that is empty, so it clears too — a column with two ways to be empty has
    // two answers to "is this set?".
    if let Some(tax_number) = tax_number {
        query = query.bind(("tax_number", tax_number));
    }
    if let Some(email) = edit.email.clone() {
        query = query.bind(("email", tidy(email)));
    }
    if let Some(phone) = edit.phone.clone() {
        query = query.bind(("phone", kept(phone)?));
    }
    if let Some(address) = edit.address.clone() {
        query = query.bind(("address", tidy(address)));
    }
    if let Some(city) = edit.city.clone() {
        query = query.bind(("city", tidy(city)));
    }
    if let Some(street) = edit.street.clone() {
        query = query.bind((
            "street",
            depth::text_box(street, 200, "partners.bad_street", "street")?,
        ));
    }
    if let Some(street_number) = edit.street_number.clone() {
        query = query.bind((
            "street_number",
            depth::text_box(
                street_number,
                40,
                "partners.bad_street_number",
                "streetNumber",
            )?,
        ));
    }
    if let Some(unit) = edit.unit.clone() {
        query = query.bind((
            "unit",
            depth::text_box(unit, 20, "partners.bad_unit", "unit")?,
        ));
    }
    if let Some(zip) = edit.zip.clone() {
        query = query.bind(("zip", depth::text_box(zip, 16, "partners.bad_zip", "zip")?));
    }
    if let Some(country) = edit.country.clone() {
        query = query.bind(("country", depth::country_of(country)?));
    }
    if let Some(province) = edit.province.clone() {
        query = query.bind((
            "province",
            depth::text_box(province, 80, "partners.bad_province", "province")?,
        ));
    }
    if let Some(gln) = edit.gln.clone() {
        query = query.bind(("gln", depth::gln_of(gln)?));
    }
    if let Some(leitweg_id) = edit.leitweg_id.clone() {
        query = query.bind(("leitweg_id", crate::endpoint::leitweg_of(leitweg_id)?));
    }
    if edit.endpoint_scheme.is_some() || edit.endpoint_id.is_some() {
        let current = get(handle, id).await?;
        let scheme = match edit.endpoint_scheme.clone() {
            Some(value) => value,
            None => current.endpoint_scheme,
        };
        let endpoint_id = match edit.endpoint_id.clone() {
            Some(value) => value,
            None => current.endpoint_id,
        };
        let (scheme, endpoint_id) = crate::endpoint::pair(scheme, endpoint_id)?;
        query = query
            .bind(("endpoint_scheme", scheme))
            .bind(("endpoint_id", endpoint_id));
    }
    if let Some(latitude) = edit.latitude {
        query = query.bind(("latitude", latitude));
    }
    if let Some(longitude) = edit.longitude {
        query = query.bind(("longitude", longitude));
    }

    let mut response = query.await.map_err(translate)?;
    let row: Option<Partner> = response.take(0).map_err(translate)?;
    match row {
        Some(partner) => Ok(partner),
        // Nothing changed. Either it is gone or someone else got there first,
        // and the caller deserves to know which.
        None => Err(why_no_row(handle, id).await),
    }
}

/// Archive a partner. Nothing is deleted: documents point at partners, and a
/// document with a hole in it is worse than a partner nobody uses.
pub async fn archive(handle: &Handle, id: &str, version: i64) -> Result<Partner> {
    set_archived(handle, id, version, true).await
}

/// The way back. An archive nobody can undo is a delete with extra steps, and
/// until this existed a partner archived by mistake could be reached by no path
/// in the product at all.
pub async fn restore(handle: &Handle, id: &str, version: i64) -> Result<Partner> {
    set_archived(handle, id, version, false).await
}

/// Turn the daily posting of this partner's future drafts on or off (spec 196).
/// A partner written before the column reads as off.
pub async fn set_auto_post(
    handle: &Handle,
    id: &str,
    version: i64,
    auto_post: bool,
) -> Result<Partner> {
    let mut response = handle
        .conn()
        .query(format!(
            "UPDATE type::record('partner', $id)
             SET auto_post = $auto_post, version += 1, updated_at = time::now()
             WHERE version = $version RETURN {FIELDS}"
        ))
        .bind(("id", id.to_string()))
        .bind(("version", version))
        .bind(("auto_post", auto_post))
        .await
        .map_err(translate)?;
    let row: Option<Partner> = response.take(0).map_err(translate)?;
    match row {
        Some(partner) => Ok(partner),
        None => Err(why_no_row(handle, id).await),
    }
}

async fn set_archived(handle: &Handle, id: &str, version: i64, archived: bool) -> Result<Partner> {
    let mut response = handle
        .conn()
        .query(format!(
            "UPDATE type::record('partner', $id)
             SET archived = $archived, version += 1, updated_at = time::now()
             WHERE version = $version RETURN {FIELDS}"
        ))
        .bind(("id", id.to_string()))
        .bind(("version", version))
        .bind(("archived", archived))
        .await
        .map_err(translate)?;
    let row: Option<Partner> = response.take(0).map_err(translate)?;
    match row {
        Some(partner) => Ok(partner),
        None => Err(why_no_row(handle, id).await),
    }
}

/// The series partner codes are taken from: `C-000001`, for ever.
const CODES: &str = "partners.code";

/// The next code for this tenant, from the workspace's number series rather
/// than from counting rows — counting is what gives two callers the same
/// number.
///
/// A series and not a database `SEQUENCE`, which is what this used before: a
/// sequence's position does not travel in a takeout, so a restored workspace
/// started again from `C-000001` and refused its first new customer once per
/// thousand it already had (phase 2's audit). A series is a row of the
/// workspace, and it comes back with the rest. The first time one is made for
/// a workspace that already has partners, it starts where their codes end.
async fn next_code(handle: &Handle) -> Result<String> {
    let series = xlarge_platform::series::ensure(
        handle,
        xlarge_platform::series::NewSeries {
            key: CODES.into(),
            prefix: "C-".into(),
            padding: 6,
            reset: xlarge_platform::series::Reset::Never,
            show_period: false,
        },
    )
    .await?;
    if series.next == 0 {
        let mut response = handle
            .conn()
            .query("SELECT VALUE code FROM partner WHERE string::starts_with(code, 'C-')")
            .await
            .map_err(AppError::from)?;
        let codes: Vec<String> = response.take(0).map_err(AppError::from)?;
        let highest = codes
            .iter()
            .filter_map(|code| code.strip_prefix("C-")?.parse::<i64>().ok())
            .max()
            .unwrap_or(0);
        xlarge_platform::series::advance_to(handle, CODES, highest).await?;
    }
    // A code somebody typed — a laboratory bringing its own customer numbers —
    // can be one the sequence reaches later, and then a person who typed no
    // code at all would be refused for a clash they did not make. So a taken
    // number is passed over. Bounded, because a gap of more than this many
    // typed numbers in a row is a workspace that numbers its own.
    for _ in 0..1000 {
        let code = xlarge_platform::series::next(handle, CODES, "UTC").await?;
        let taken: Vec<i64> = handle
            .conn()
            .query("SELECT VALUE count() FROM partner WHERE code = $code GROUP ALL")
            .bind(("code", code.clone()))
            .await
            .map_err(AppError::from)?
            .take(0)
            .map_err(AppError::from)?;
        if taken.first().copied().unwrap_or_default() == 0 {
            return Ok(code);
        }
    }
    Err(AppError::conflict("partners.codes_taken").on_field("code"))
}

/// An update that changed nothing: say whether the record is missing or the
/// caller's copy is stale.
async fn why_no_row(handle: &Handle, id: &str) -> AppError {
    match get(handle, id).await {
        Ok(_) => AppError::conflict("partners.stale").on_field("version"),
        Err(err) => err,
    }
}

/// Turn a database refusal into this module's language. The platform already
/// recognises the shape; only the module knows what its own index means.
fn translate(err: surrealdb::Error) -> AppError {
    let mapped = AppError::from(err);
    if mapped.code == "db.duplicate" {
        return match mapped.params.get("index").map(String::as_str) {
            Some(CODE_INDEX) => AppError::conflict("partners.code_taken").on_field("code"),
            Some("partner_gln") => AppError::conflict("partners.gln_taken").on_field("gln"),
            Some(index)
                if index == "partner_tax_number" || index.ends_with(".partner_tax_number") =>
            {
                AppError::conflict("partners.tax_number_taken").on_field("taxNumber")
            }
            _ => mapped,
        };
    }
    mapped
}

/// Schema is applied by the caller; this exists so a test can say what it needs
/// in one line.
pub async fn migrate(handle: &Handle) -> Result<bool> {
    let manifest = crate::manifest()?;
    schema::apply(
        handle,
        &manifest.key,
        manifest.schema_version,
        crate::SCHEMA,
    )
    .await
}

/// What this module publishes. The registry turns each of these into an HTTP
/// endpoint, an entry in the API document, a tool an agent may call, and the
/// action name a button carries.
/// What each of this module's writes is about, for the chain (spec 008): the
/// kind of record, and the field its id is in. A record's history is the
/// chain's entries about it, so a write left out here is recorded but not
/// findable from its record.
pub const SUBJECTS: &[SubjectDef] = &[
    SubjectDef {
        action: "partners.create",
        kind: "partner",
        id: "id",
    },
    SubjectDef {
        action: "partners.update",
        kind: "partner",
        id: "id",
    },
    SubjectDef {
        action: "partners.archive",
        kind: "partner",
        id: "id",
    },
    SubjectDef {
        action: "partners.restore",
        kind: "partner",
        id: "id",
    },
    // The kept partner, whichever was named first.
    SubjectDef {
        action: "partners.merge",
        kind: "partner",
        id: "kept",
    },
    SubjectDef {
        action: "partners.add_tag",
        kind: "partner_tag",
        id: "id",
    },
    SubjectDef {
        action: "partners.update_tag",
        kind: "partner_tag",
        id: "id",
    },
    SubjectDef {
        action: "partners.set_tags",
        kind: "partner",
        id: "id",
    },
    SubjectDef {
        action: "partners.add_place",
        kind: "partner",
        id: "id",
    },
    // A bank account is in its partner's history: the partner's screen reads
    // the chain by `kind = "partner"`.
    SubjectDef {
        action: "partners.add_bank",
        kind: "partner",
        id: "partner",
    },
    SubjectDef {
        action: "partners.archive_bank",
        kind: "partner",
        id: "partner",
    },
    SubjectDef {
        action: "partners.set_auto_post",
        kind: "partner",
        id: "id",
    },
];

/// What is a person's on a partner (spec 030): a partner may be one — a sole
/// trader, a customer buying for themselves — and its tax number is then their
/// national identity number. Every action here keeps these out of the audit
/// chain, which records that one was set, changed or cleared and never what
/// it held, because the chain is never rewritten and erasure has to be able to
/// keep its word. The figures a document needs are in its own copy: an issued
/// invoice keeps who it was issued to. The same list as `[[personal]]` in
/// `module.toml`, as the wire spells it.
const BANK_PERSONAL: &[&str] = &["iban", "holder", "bic"];

const PERSONAL: &[&str] = &[
    "name",
    "taxNumber",
    "email",
    "phone",
    "address",
    "city",
    "street",
    "streetNumber",
    "unit",
    "zip",
    "country",
    "province",
    "gln",
    "leitwegId",
    "endpointScheme",
    "endpointId",
];

pub fn definitions() -> Vec<ActionDef> {
    let mut actions = vec![
        ActionDef {
            name: "partners.create",
            permission: "partners.write",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: true,
            summary: "Add a partner",
            personal: PERSONAL,
            handler: |ctx, input| {
                Box::pin(async move {
                    let input: NewPartner = xlarge_platform::wire::read(input)?;
                    let partner = create(ctx.handle(), input).await?;
                    to_output(&partner)
                })
            },
        },
        ActionDef {
            name: "partners.get",
            permission: "partners.read",
            kind: ActionKind::Read,
            confirm: false,
            script_safe: true,
            summary: "One partner by id",
            personal: PERSONAL,
            handler: |ctx, input| {
                Box::pin(async move {
                    let args: ById = xlarge_platform::wire::read(input)?;
                    let partner = get(ctx.handle(), &args.id).await?;
                    to_output(&partner)
                })
            },
        },
        ActionDef {
            name: "partners.list",
            permission: "partners.read",
            kind: ActionKind::Read,
            confirm: false,
            script_safe: true,
            summary: "A page of partners",
            personal: PERSONAL,
            handler: |ctx, input| {
                Box::pin(async move {
                    let args: ListArgs = xlarge_platform::wire::read(input)?;
                    let listing = list(ctx.handle(), args.page, args.include_archived).await?;
                    xlarge_platform::page::answer(listing).await
                })
            },
        },
        ActionDef {
            name: "partners.suppliers",
            permission: "partners.read",
            kind: ActionKind::Read,
            confirm: false,
            script_safe: true,
            summary: "A page of the suppliers in use",
            personal: PERSONAL,
            handler: |ctx, input| {
                Box::pin(async move {
                    let page: Page = xlarge_platform::wire::read(input)?;
                    to_output(&suppliers(ctx.handle(), page).await?)
                })
            },
        },
        ActionDef {
            name: "partners.update",
            permission: "partners.write",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: true,
            summary: "Change a partner",
            personal: PERSONAL,
            handler: |ctx, input| {
                Box::pin(async move {
                    let args: UpdateArgs = xlarge_platform::wire::read(input)?;
                    // What it looked like before, for the audit entry. Nothing
                    // generic could fetch this: only the handler knows what it
                    // is about to change.
                    ctx.remember(&get(ctx.handle(), &args.id).await?);
                    let partner = update(ctx.handle(), &args.id, args.edit).await?;
                    to_output(&partner)
                })
            },
        },
        ActionDef {
            name: "partners.archive",
            permission: "partners.write",
            kind: ActionKind::Write,
            // Archiving hides a partner from every list in the product, so a
            // person is asked first and an agent has to surface the question.
            confirm: true,
            script_safe: false,
            summary: "Put a partner away without deleting it",
            personal: PERSONAL,
            handler: |ctx, input| {
                Box::pin(async move {
                    let args: ArchiveArgs = xlarge_platform::wire::read(input)?;
                    ctx.remember(&get(ctx.handle(), &args.id).await?);
                    let partner = archive(ctx.handle(), &args.id, args.version).await?;
                    to_output(&partner)
                })
            },
        },
        ActionDef {
            name: "partners.restore",
            permission: "partners.write",
            kind: ActionKind::Write,
            // No confirm: putting something back is the undo, and asking twice
            // before undoing is what makes people stop reading the question.
            confirm: false,
            script_safe: false,
            summary: "Bring a partner back from the archive",
            personal: PERSONAL,
            handler: |ctx, input| {
                Box::pin(async move {
                    let args: ArchiveArgs = xlarge_platform::wire::read(input)?;
                    ctx.remember(&get(ctx.handle(), &args.id).await?);
                    let partner = restore(ctx.handle(), &args.id, args.version).await?;
                    to_output(&partner)
                })
            },
        },
        ActionDef {
            name: "partners.duplicates",
            permission: "partners.read",
            kind: ActionKind::Read,
            confirm: false,
            script_safe: true,
            summary: "A page of partners that share a name, a tax number or an e-mail",
            personal: PERSONAL,
            handler: |ctx, input| {
                Box::pin(async move {
                    let page: Page = if input.is_null() {
                        Page::default()
                    } else {
                        xlarge_platform::wire::read(input)?
                    };
                    let listing = crate::merge::duplicates(ctx.handle(), &page).await?;
                    xlarge_platform::page::answer(listing).await
                })
            },
        },
        ActionDef {
            name: "partners.merge",
            permission: "partners.write",
            kind: ActionKind::Write,
            // It archives a partner: a person is asked first.
            confirm: true,
            script_safe: false,
            summary: "Join two duplicate partners into the older one; the other is archived and its documents move once",
            personal: PERSONAL,
            handler: |ctx, input| {
                Box::pin(async move {
                    let args: MergeArgs = xlarge_platform::wire::read(input)?;
                    // The chain's entry is about the partner that is kept,
                    // with it as it was before.
                    let kept = crate::merge::kept_of(ctx.handle(), &args.id, &args.other).await?;
                    ctx.remember(&get(ctx.handle(), &kept).await?);
                    let merged =
                        crate::merge::merge(ctx.handle(), ctx.actor(), &args.id, &args.other)
                            .await?;
                    to_output(&merged)
                })
            },
        },
        ActionDef {
            name: "partners.geocode",
            permission: "partners.write",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: true,
            summary: "Fill a partner's coordinates from its address through the geocoding port",
            personal: PERSONAL,
            handler: |ctx, input| {
                Box::pin(async move {
                    let asked: crate::places::Geocoding = xlarge_platform::wire::read(input)?;
                    let partner =
                        crate::places::geocode(ctx.handle(), &asked.id, asked.version).await?;
                    to_output(&partner)
                })
            },
        },
        ActionDef {
            name: "partners.fill_from_company",
            permission: "partners.write",
            kind: ActionKind::Write,
            // It replaces what the card says with what the registry knows.
            confirm: true,
            script_safe: false,
            summary: "Fill a partner's name, tax number and address from the company registry, by the tax number, e-mail domain or name already there",
            personal: PERSONAL,
            handler: |ctx, input| {
                Box::pin(async move {
                    let asked: crate::company_data::Filling = xlarge_platform::wire::read(input)?;
                    let before = crate::actions::get(ctx.handle(), &asked.id).await?;
                    ctx.remember(&before);
                    let partner =
                        crate::company_data::fill(ctx.handle(), &asked.id, asked.version).await?;
                    to_output(&partner)
                })
            },
        },
        ActionDef {
            name: "partners.suggest_address",
            permission: "partners.read",
            kind: ActionKind::Read,
            confirm: false,
            script_safe: true,
            summary: "Places a partial address may be, through the same geocoding port",
            personal: &[],
            handler: |_ctx, input| {
                Box::pin(async move {
                    let asked: crate::places::Suggestion = xlarge_platform::wire::read(input)?;
                    to_output(&serde_json::json!({
                        "items": crate::places::suggestions(asked).await?
                    }))
                })
            },
        },
        ActionDef {
            name: "partners.map",
            permission: "partners.read",
            kind: ActionKind::Read,
            confirm: false,
            script_safe: true,
            summary: "The partners with a place, and the tile address this server's map page uses",
            personal: &[],
            handler: |ctx, _input| Box::pin(async move { crate::places::page(ctx.handle()).await }),
        },
        // The mail add-in's look-up (spec 192, group E): a sender's address,
        // and the partner it belongs to.
        ActionDef {
            name: "partners.set_auto_post",
            permission: "partners.write",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: true,
            summary: "Let the daily job post this partner's future drafts on their own day, or stop it",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let args: AutoPostArgs = xlarge_platform::wire::read(input)?;
                    ctx.remember(&get(ctx.handle(), &args.id).await?);
                    let partner =
                        set_auto_post(ctx.handle(), &args.id, args.version, args.auto_post).await?;
                    to_output(&partner)
                })
            },
        },
        ActionDef {
            name: "partners.by_email",
            permission: "partners.read",
            kind: ActionKind::Read,
            confirm: false,
            script_safe: true,
            summary: "The partner whose e-mail address this is, for the mail add-in",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let sender: crate::addin::Sender = xlarge_platform::wire::read(input)?;
                    to_output(&crate::addin::by_email(ctx.handle(), &sender).await?)
                })
            },
        },
    ];
    actions.push(
        xlarge_platform::similar::definition("partners")
            .expect("partners declares a similar source"),
    );
    actions.extend([
        ActionDef {
            name: "partners.tags",
            permission: "partners.read",
            kind: ActionKind::Read,
            confirm: false,
            script_safe: true,
            summary: "The tags a partner can carry",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let page: Page = xlarge_platform::wire::read(input)?;
                    let rows = depth::tags(ctx.handle(), page.searched()).await?;
                    to_output(&serde_json::json!({ "rows": rows }))
                })
            },
        },
        ActionDef {
            name: "partners.add_tag",
            permission: "partners.write",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: true,
            summary: "Add a tag a partner can carry",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let input: NewPartnerTag = xlarge_platform::wire::read(input)?;
                    to_output(&depth::add_tag(ctx.handle(), input).await?)
                })
            },
        },
        ActionDef {
            name: "partners.update_tag",
            permission: "partners.write",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: true,
            summary: "Rename or archive a partner tag",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let change: PartnerTagChange = xlarge_platform::wire::read(input)?;
                    ctx.remember(&depth::tag(ctx.handle(), &change.id).await?);
                    to_output(&depth::update_tag(ctx.handle(), change).await?)
                })
            },
        },
        ActionDef {
            name: "partners.set_tags",
            permission: "partners.write",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: true,
            summary: "Set the tags a partner carries, replacing the ones it had",
            personal: PERSONAL,
            handler: |ctx, input| {
                Box::pin(async move {
                    let input: PartnerTagSet = xlarge_platform::wire::read(input)?;
                    ctx.remember(&get(ctx.handle(), &input.id).await?);
                    to_output(
                        &depth::set_tags(ctx.handle(), &input.id, input.version, input.tags)
                            .await?,
                    )
                })
            },
        },
        ActionDef {
            name: "partners.add_place",
            permission: "partners.write",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: true,
            summary: "Add a contact or an invoice or delivery address under a company",
            personal: PERSONAL,
            handler: |ctx, input| {
                Box::pin(async move {
                    let input: NewPlace = xlarge_platform::wire::read(input)?;
                    to_output(&depth::add_place(ctx.handle(), input).await?)
                })
            },
        },
        ActionDef {
            name: "partners.places",
            permission: "partners.read",
            kind: ActionKind::Read,
            confirm: false,
            script_safe: true,
            summary: "The contacts and addresses under a company",
            personal: PERSONAL,
            handler: |ctx, input| {
                Box::pin(async move {
                    let args: ById = xlarge_platform::wire::read(input)?;
                    let rows = depth::places(ctx.handle(), &args.id).await?;
                    to_output(&serde_json::json!({ "rows": rows }))
                })
            },
        },
        ActionDef {
            name: "partners.add_bank",
            permission: "partners.write",
            kind: ActionKind::Write,
            confirm: false,
            // Behind the money gate (`[gates]`): the account a supplier is
            // paid into.
            script_safe: false,
            summary: "Record a bank account for a partner",
            personal: BANK_PERSONAL,
            handler: |ctx, input| {
                Box::pin(async move {
                    let input: NewPartnerBank = xlarge_platform::wire::read(input)?;
                    to_output(&depth::add_bank(ctx.handle(), input).await?)
                })
            },
        },
        ActionDef {
            name: "partners.banks",
            permission: "partners.read",
            kind: ActionKind::Read,
            confirm: false,
            script_safe: true,
            summary: "The bank accounts recorded for a partner",
            personal: BANK_PERSONAL,
            handler: |ctx, input| {
                Box::pin(async move {
                    let args: ById = xlarge_platform::wire::read(input)?;
                    let rows = depth::banks(ctx.handle(), &args.id).await?;
                    to_output(&serde_json::json!({ "rows": rows }))
                })
            },
        },
        ActionDef {
            name: "partners.archive_bank",
            permission: "partners.write",
            kind: ActionKind::Write,
            confirm: true,
            script_safe: false,
            summary: "Put a partner's bank account away without deleting it",
            personal: BANK_PERSONAL,
            handler: |ctx, input| {
                Box::pin(async move {
                    let args: ArchiveArgs = xlarge_platform::wire::read(input)?;
                    ctx.remember(&depth::bank(ctx.handle(), &args.id).await?);
                    to_output(&depth::archive_bank(ctx.handle(), &args.id, args.version).await?)
                })
            },
        },
    ]);
    actions
}

#[derive(serde::Deserialize)]
struct ById {
    id: String,
}

#[derive(serde::Deserialize)]
struct ListArgs {
    #[serde(flatten, default)]
    page: Page,
    #[serde(default)]
    include_archived: bool,
}

#[derive(serde::Deserialize)]
struct UpdateArgs {
    id: String,
    #[serde(flatten)]
    edit: PartnerEdit,
}

#[derive(serde::Deserialize)]
struct MergeArgs {
    id: String,
    other: String,
}

#[derive(serde::Deserialize)]
struct ArchiveArgs {
    id: String,
    version: i64,
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct AutoPostArgs {
    id: String,
    version: i64,
    auto_post: bool,
}

fn to_output<T: serde::Serialize>(value: &T) -> Result<serde_json::Value> {
    serde_json::to_value(value).map_err(|_| AppError::internal("action.bad_output"))
}
