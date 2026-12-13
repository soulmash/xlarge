//! Contacts, addresses, tags and bank accounts on a partner (spec 178).
//!
//! A company is a partner with no parent. A contact, an invoice address and a
//! delivery address are partners under that company. Tags are names a partner
//! carries. A bank account is an IBAN the partner is paid on; recording it
//! does not post anything.

use xlarge_platform::db::Handle;
use xlarge_platform::error::{AppError, Result};
use xlarge_platform::ids;
use xlarge_platform::wire::tidy;

use crate::actions::{self, FIELDS};
use crate::model::{
    Kind, NewPartner, NewPartnerBank, NewPartnerTag, NewPlace, Partner, PartnerBank, PartnerTag,
    PartnerTagChange,
};

const TAGS: &str = "record::id(id) AS id, name, archived, version";
const BANKS: &str = "record::id(id) AS id, record::id(partner) AS partner, iban, holder, bic, \
     archived, version";

pub fn text_box(
    value: Option<String>,
    max: usize,
    code: &'static str,
    field: &'static str,
) -> Result<Option<String>> {
    let Some(text) = tidy(value) else {
        return Ok(None);
    };
    if text.chars().count() > max {
        return Err(AppError::new(code).on_field(field));
    }
    Ok(Some(text))
}

pub fn country_of(value: Option<String>) -> Result<Option<String>> {
    let Some(text) = tidy(value) else {
        return Ok(None);
    };
    let code = text.to_ascii_uppercase();
    if code.len() == 2 && code.chars().all(|c| c.is_ascii_alphabetic()) {
        Ok(Some(code))
    } else {
        Err(AppError::new("partners.bad_country").on_field("country"))
    }
}

/// A GLN is thirteen digits and its GS1 check digit (the last) is right.
pub fn gln_of(value: Option<String>) -> Result<Option<String>> {
    let Some(text) = tidy(value) else {
        return Ok(None);
    };
    let digits: String = text.chars().filter(|c| !c.is_whitespace()).collect();
    if gln_ok(&digits) {
        Ok(Some(digits))
    } else {
        Err(AppError::new("partners.bad_gln").on_field("gln"))
    }
}

fn gln_ok(digits: &str) -> bool {
    if digits.len() != 13 || !digits.chars().all(|c| c.is_ascii_digit()) {
        return false;
    }
    let weights = digits
        .chars()
        .take(12)
        .enumerate()
        .map(|(at, c)| c.to_digit(10).unwrap_or(0) * if at % 2 == 0 { 1 } else { 3 })
        .sum::<u32>();
    let check = (10 - (weights % 10)) % 10;
    digits.as_bytes()[12] == b'0' + check as u8
}

/// An IBAN without its spaces, in capitals, or refused: its shape and the
/// ISO 13616 mod-97 check. A Turkish one is 26 characters.
pub fn iban_of(typed: &str) -> Result<String> {
    let refused = || AppError::new("partners.bad_iban").on_field("iban");
    let iban: String = typed
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect::<String>()
        .to_ascii_uppercase();
    let shaped = iban.len() >= 15
        && iban.len() <= 34
        && iban[..2].chars().all(|c| c.is_ascii_alphabetic())
        && iban[2..4].chars().all(|c| c.is_ascii_digit())
        && iban[4..].chars().all(|c| c.is_ascii_alphanumeric());
    if !shaped || (iban.starts_with("TR") && iban.len() != 26) {
        return Err(refused());
    }
    let rearranged = format!("{}{}", &iban[4..], &iban[..4]);
    let mut rest: u32 = 0;
    for c in rearranged.chars() {
        let value = c.to_digit(36).ok_or_else(refused)?;
        let digits = if value >= 10 { 100 } else { 10 };
        rest = (rest * digits + value) % 97;
    }
    if rest == 1 { Ok(iban) } else { Err(refused()) }
}

pub fn place_of(value: Option<String>) -> Result<String> {
    match tidy(value).as_deref() {
        None | Some("company") => Ok("company".to_string()),
        Some("contact" | "invoice" | "delivery") => {
            Err(AppError::new("partners.place_needs_a_company").on_field("parent"))
        }
        Some(_) => Err(AppError::new("partners.bad_place").on_field("relation")),
    }
}

/// `company` on a create that names no parent. A contact or an address is
/// made by [`add_place`], which sets the parent itself.
pub fn place_for_create(place: Option<String>, parent: Option<&str>) -> Result<String> {
    let place = tidy(place);
    if parent.is_some() {
        return match place.as_deref() {
            Some("contact" | "invoice" | "delivery") => Ok(place.expect("just matched")),
            Some("company") | None => {
                Err(AppError::new("partners.place_has_no_parent").on_field("parent"))
            }
            Some(_) => Err(AppError::new("partners.bad_place").on_field("relation")),
        };
    }
    place_of(place)
}

fn tag_name(name: &str) -> Result<String> {
    let name = name.trim();
    if name.is_empty() || name.chars().count() > 80 {
        Err(AppError::new("partners.tag_name").on_field("name"))
    } else {
        Ok(name.to_string())
    }
}

fn tag_error(err: surrealdb::Error) -> AppError {
    let mapped = AppError::from(err);
    if mapped.code == "db.duplicate"
        && mapped.params.get("index").map(String::as_str) == Some("partner_tag_name")
    {
        return AppError::conflict("partners.tag_taken").on_field("name");
    }
    mapped
}

/// Tags still in use, by name. `query` is the start of a name, in any case:
/// a price-rule picker searches this list the way every other picker does.
/// The table is the groups a workspace names, so the match is read and then
/// kept, not a second index.
pub async fn tags(handle: &Handle, query: Option<&str>) -> Result<Vec<PartnerTag>> {
    let mut response = handle
        .conn()
        .query(format!(
            "SELECT {TAGS} FROM partner_tag WHERE archived = false ORDER BY name"
        ))
        .await
        .map_err(AppError::from)?;
    let rows: Vec<PartnerTag> = response.take(0).map_err(AppError::from)?;
    let Some(query) = query
        .map(xlarge_platform::i18n::fold_key)
        .filter(|text| !text.is_empty())
    else {
        return Ok(rows);
    };
    Ok(rows
        .into_iter()
        .filter(|row| xlarge_platform::i18n::fold_key(&row.name).starts_with(&query))
        .collect())
}

pub async fn add_tag(handle: &Handle, input: NewPartnerTag) -> Result<PartnerTag> {
    let name = tag_name(&input.name)?;
    let id = ids::new_id();
    let mut response = handle
        .conn()
        .query(format!(
            "CREATE type::record('partner_tag', $id) SET name = $name RETURN {TAGS}"
        ))
        .bind(("id", id))
        .bind(("name", name))
        .await
        .map_err(tag_error)?;
    let row: Option<PartnerTag> = response.take(0).map_err(tag_error)?;
    row.ok_or_else(|| AppError::internal("partners.not_created"))
}

pub async fn tag(handle: &Handle, id: &str) -> Result<PartnerTag> {
    let id = id.trim().trim_start_matches("partner_tag:");
    let mut response = handle
        .conn()
        .query(format!(
            "SELECT {TAGS} FROM type::record('partner_tag', $id)"
        ))
        .bind(("id", id.to_string()))
        .await
        .map_err(AppError::from)?;
    let row: Option<PartnerTag> = response.take(0).map_err(AppError::from)?;
    row.ok_or_else(|| AppError::not_found("partners.no_such_tag").on_field("id"))
}

pub async fn update_tag(handle: &Handle, change: PartnerTagChange) -> Result<PartnerTag> {
    let was = tag(handle, &change.id).await?;
    let name = match change.name {
        Some(name) => Some(tag_name(&name)?),
        None => None,
    };
    let mut response = handle
        .conn()
        .query(format!(
            "UPDATE type::record('partner_tag', $id) SET
                 name = IF $set_name THEN $name ELSE name END,
                 archived = $archived ?? archived,
                 version = version + 1
             WHERE version = $version
             RETURN {TAGS}"
        ))
        .bind(("id", was.id.clone()))
        .bind(("version", change.version))
        .bind(("set_name", name.is_some()))
        .bind(("name", name.unwrap_or_default()))
        .bind(("archived", change.archived))
        .await
        .map_err(tag_error)?;
    let rows: Vec<PartnerTag> = response.take(0).map_err(tag_error)?;
    rows.into_iter()
        .next()
        .ok_or_else(|| AppError::conflict("partners.stale").on_field("version"))
}

async fn live_tags(handle: &Handle, ids: &[String]) -> Result<Vec<String>> {
    let mut out = Vec::new();
    for id in ids {
        let id = id.trim().trim_start_matches("partner_tag:");
        if id.is_empty() || out.iter().any(|kept: &String| kept == id) {
            continue;
        }
        let found = tag(handle, id).await.map_err(|_| {
            AppError::not_found("partners.no_such_tag")
                .with("id", id)
                .on_field("tags")
        })?;
        if found.archived {
            return Err(AppError::new("partners.tag_archived")
                .with("id", found.id)
                .on_field("tags"));
        }
        out.push(found.id);
    }
    Ok(out)
}

/// Replace the tags on a partner. The version is the one the caller read.
pub async fn set_tags(
    handle: &Handle,
    partner: &str,
    version: i64,
    tags: Vec<String>,
) -> Result<Partner> {
    let unique = live_tags(handle, &tags).await?;
    let mut response = handle
        .conn()
        .query(
            "UPDATE type::record('partner', $id) SET version = version + 1
             WHERE version = $version RETURN record::id(id) AS id",
        )
        .bind(("id", partner.to_string()))
        .bind(("version", version))
        .await
        .map_err(AppError::from)?;
    let moved: Vec<serde_json::Value> = response.take(0).map_err(AppError::from)?;
    if moved.is_empty() {
        return Err(AppError::conflict("partners.stale").on_field("version"));
    }
    handle
        .guarded(
            "DELETE partner_tag_link WHERE partner = type::record('partner', $id);
             FOR $tag IN $tags {
                 CREATE partner_tag_link SET
                     partner = type::record('partner', $id),
                     tag = type::record('partner_tag', $tag);
             };",
        )
        .bind("id", partner.to_string())
        .bind("tags", unique)
        .run()
        .await?;
    actions::get(handle, partner).await
}

pub async fn add_place(handle: &Handle, input: NewPlace) -> Result<Partner> {
    let parent = actions::get(handle, input.parent.trim()).await?;
    if parent.archived || parent.relation != "company" {
        return Err(AppError::new("partners.place_needs_a_company").on_field("parent"));
    }
    let place = match input.place.trim() {
        "contact" | "invoice" | "delivery" => input.place.trim().to_string(),
        _ => return Err(AppError::new("partners.bad_place").on_field("place")),
    };
    let kind = match parent.kind.as_str() {
        "supplier" => Kind::Supplier,
        "both" => Kind::Both,
        _ => Kind::Customer,
    };
    actions::create(
        handle,
        NewPartner {
            name: input.name,
            kind,
            street: input.street,
            street_number: input.street_number,
            unit: input.unit,
            zip: input.zip,
            city: input.city,
            country: input.country,
            province: input.province,
            gln: input.gln,
            email: input.email,
            phone: input.phone,
            parent: Some(parent.id),
            relation: Some(place),
            ..NewPartner::default()
        },
    )
    .await
}

pub async fn places(handle: &Handle, parent: &str) -> Result<Vec<Partner>> {
    let parent = parent.trim().trim_start_matches("partner:");
    let mut response = handle
        .conn()
        .query(format!(
            "SELECT {FIELDS} FROM partner
             WHERE parent = type::record('partner', $parent) AND archived = false
             ORDER BY relation, name"
        ))
        .bind(("parent", parent.to_string()))
        .await
        .map_err(AppError::from)?;
    response.take(0).map_err(AppError::from)
}

/// One address under a company is the default. The others lose the mark in
/// the same write. An address of another company is not found.
pub async fn prefer_place(handle: &Handle, company: &str, place: &str) -> Result<Partner> {
    let company = company.trim().trim_start_matches("partner:").to_string();
    let place_id = place.trim().trim_start_matches("partner:").to_string();
    let current = actions::get(handle, &place_id).await?;
    if current.parent.as_deref() != Some(company.as_str()) || current.relation == "company" {
        return Err(AppError::not_found("partners.not_found").on_field("id"));
    }
    handle
        .guarded(
            "UPDATE partner SET preferred = false, version = version + 1
             WHERE parent = type::record('partner', $company)
               AND id != type::record('partner', $place)
               AND preferred = true;
             UPDATE type::record('partner', $place)
             SET preferred = true, version = version + 1
             WHERE parent = type::record('partner', $company);",
        )
        .bind("company", company)
        .bind("place", place_id.clone())
        .run()
        .await?;
    let saved = actions::get(handle, &place_id).await?;
    if !saved.preferred {
        return Err(AppError::not_found("partners.not_found").on_field("id"));
    }
    Ok(saved)
}

fn bank_error(err: surrealdb::Error) -> AppError {
    let mapped = AppError::from(err);
    if mapped.code == "db.duplicate"
        && mapped.params.get("index").map(String::as_str) == Some("partner_bank_iban")
    {
        return AppError::conflict("partners.iban_taken").on_field("iban");
    }
    mapped
}

pub async fn add_bank(handle: &Handle, input: NewPartnerBank) -> Result<PartnerBank> {
    let partner = actions::get(handle, input.partner.trim()).await?;
    let iban = iban_of(&input.iban)?;
    let holder = text_box(input.holder, 120, "partners.bad_holder", "holder")?;
    let bic = crate::endpoint::bic_of(input.bic)?;
    let id = ids::new_id();
    let mut response = handle
        .conn()
        .query(format!(
            "CREATE type::record('partner_bank', $id) SET
                 partner = type::record('partner', $partner),
                 iban = $iban, holder = $holder, bic = $bic
             RETURN {BANKS}"
        ))
        .bind(("id", id))
        .bind(("partner", partner.id))
        .bind(("iban", iban))
        .bind(("holder", holder))
        .bind(("bic", bic))
        .await
        .map_err(bank_error)?;
    let row: Option<PartnerBank> = response.take(0).map_err(bank_error)?;
    row.ok_or_else(|| AppError::internal("partners.not_created"))
}

pub async fn banks(handle: &Handle, partner: &str) -> Result<Vec<PartnerBank>> {
    let partner = partner.trim().trim_start_matches("partner:");
    let mut response = handle
        .conn()
        .query(format!(
            "SELECT {BANKS} FROM partner_bank
             WHERE partner = type::record('partner', $partner) AND archived = false
             ORDER BY iban"
        ))
        .bind(("partner", partner.to_string()))
        .await
        .map_err(AppError::from)?;
    response.take(0).map_err(AppError::from)
}

/// One bank account, archived or not: what `partners.archive_bank` keeps as
/// its before-image.
pub async fn bank(handle: &Handle, id: &str) -> Result<PartnerBank> {
    let id = id.trim().trim_start_matches("partner_bank:");
    let mut response = handle
        .conn()
        .query(format!(
            "SELECT {BANKS} FROM type::record('partner_bank', $id)"
        ))
        .bind(("id", id.to_string()))
        .await
        .map_err(AppError::from)?;
    let found: Option<PartnerBank> = response.take(0).map_err(AppError::from)?;
    found.ok_or_else(|| AppError::not_found("partners.no_such_bank").on_field("id"))
}

pub async fn archive_bank(handle: &Handle, id: &str, version: i64) -> Result<PartnerBank> {
    let id = id.trim().trim_start_matches("partner_bank:");
    bank(handle, id).await?;
    let mut response = handle
        .conn()
        .query(format!(
            "UPDATE type::record('partner_bank', $id)
             SET archived = true, version = version + 1
             WHERE version = $version
             RETURN {BANKS}"
        ))
        .bind(("id", id.to_string()))
        .bind(("version", version))
        .await
        .map_err(AppError::from)?;
    let rows: Vec<PartnerBank> = response.take(0).map_err(AppError::from)?;
    rows.into_iter()
        .next()
        .ok_or_else(|| AppError::conflict("partners.stale").on_field("version"))
}
