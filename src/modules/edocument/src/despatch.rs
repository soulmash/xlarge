//! The e-İrsaliye file (spec 178): a UBL-TR 1.2 despatch advice written from a
//! delivery, checked the way the invoice file is. Sending it stays with the
//! enterprise module. This build wires no provider.

use std::str::FromStr;

use chrono::NaiveDate;
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use surrealdb::types::SurrealValue;
use xlarge_platform::context::Ctx;
use xlarge_platform::db::Handle;
use xlarge_platform::error::{AppError, Result};
use xlarge_platform::series;

/// The series the file's number is counted from. The letters come from the
/// fiscal identity (`EIR` until changed) and are not this prefix.
const SERIES: &str = "edocument.despatch";

/// One line of the file, in the shape stock publishes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NoteLine {
    pub position: i64,
    pub description: String,
    pub qty: Decimal,
    pub unit: Option<String>,
}

/// What the file is built from. The number is stored, so a second write of
/// the same delivery is the same file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Note {
    pub id: String,
    pub number: String,
    pub shipped_on: String,
    pub partner_name: String,
    pub supplier_name: String,
    pub supplier_tax: Option<String>,
    pub plate: Option<String>,
    pub lines: Vec<NoteLine>,
}

/// The file a download hands back.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DespatchFile {
    pub id: String,
    pub number: String,
    pub xml: String,
    pub filename: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Ask {
    pub id: String,
    #[serde(default)]
    pub plate: Option<String>,
}

/// The UBL-TR 1.2 despatch advice. A note with no line is refused.
pub fn document(note: &Note) -> Result<String> {
    if note.lines.is_empty() {
        return Err(AppError::new("edocument.despatch_needs_lines").on_field("lines"));
    }
    let day = day_of(&note.shipped_on);
    let mut x = String::from(r#"<?xml version="1.0" encoding="UTF-8"?>"#);
    x += r#"<DespatchAdvice xmlns="urn:oasis:names:specification:ubl:schema:xsd:DespatchAdvice-2" xmlns:cac="urn:oasis:names:specification:ubl:schema:xsd:CommonAggregateComponents-2" xmlns:cbc="urn:oasis:names:specification:ubl:schema:xsd:CommonBasicComponents-2">"#;
    x += "<cbc:UBLVersionID>2.1</cbc:UBLVersionID><cbc:CustomizationID>TR1.2</cbc:CustomizationID>";
    x += "<cbc:ProfileID>TEMELIRSALIYE</cbc:ProfileID>";
    x += &format!("<cbc:ID>{}</cbc:ID>", esc(&note.number));
    x += "<cbc:CopyIndicator>false</cbc:CopyIndicator>";
    x += &format!("<cbc:UUID>{}</cbc:UUID>", uuid_of(&note.id));
    x += &format!("<cbc:IssueDate>{day}</cbc:IssueDate><cbc:IssueTime>00:00:00</cbc:IssueTime>");
    x += "<cbc:DespatchAdviceTypeCode>SEVK</cbc:DespatchAdviceTypeCode>";
    x += "<cac:DespatchSupplierParty><cac:Party>";
    if let Some(tax) = note
        .supplier_tax
        .as_deref()
        .map(str::trim)
        .filter(|tax| !tax.is_empty())
    {
        let scheme = if tax.len() == 11 { "TCKN" } else { "VKN" };
        x += &format!(
            r#"<cac:PartyIdentification><cbc:ID schemeID="{scheme}">{}</cbc:ID></cac:PartyIdentification>"#,
            esc(tax)
        );
    }
    x += &format!(
        "<cac:PartyName><cbc:Name>{}</cbc:Name></cac:PartyName></cac:Party></cac:DespatchSupplierParty>",
        esc(&note.supplier_name)
    );
    x += &format!(
        "<cac:DeliveryCustomerParty><cac:Party><cac:PartyName><cbc:Name>{}</cbc:Name></cac:PartyName></cac:Party></cac:DeliveryCustomerParty>",
        esc(&note.partner_name)
    );
    x += "<cac:Shipment><cbc:ID>1</cbc:ID>";
    if let Some(plate) = note
        .plate
        .as_deref()
        .map(str::trim)
        .filter(|plate| !plate.is_empty())
    {
        x += &format!(
            "<cac:ShipmentStage><cac:TransportMeans><cac:RoadTransport><cbc:LicensePlateID>{}</cbc:LicensePlateID></cac:RoadTransport></cac:TransportMeans></cac:ShipmentStage>",
            esc(plate)
        );
    }
    x += &format!(
        "<cac:Delivery><cac:Despatch><cbc:ActualDespatchDate>{day}</cbc:ActualDespatchDate></cac:Despatch></cac:Delivery></cac:Shipment>"
    );
    for line in &note.lines {
        x += "<cac:DespatchLine>";
        x += &format!("<cbc:ID>{}</cbc:ID>", line.position);
        x += &format!(
            r#"<cbc:DeliveredQuantity unitCode="{}">{}</cbc:DeliveredQuantity>"#,
            unit_code(line.unit.as_deref()),
            line.qty
        );
        x += &format!(
            "<cac:Item><cbc:Name>{}</cbc:Name></cac:Item></cac:DespatchLine>",
            esc(&line.description)
        );
    }
    x += "</DespatchAdvice>";
    Ok(x)
}

/// Profiles this file writes. `HKSIRSALIYE` is the produce-market profile the
/// same package names beside `TEMELIRSALIYE`.
const PROFILES: [&str; 2] = ["TEMELIRSALIYE", "HKSIRSALIYE"];

/// Types this file writes. `MATBUDAN` is a paper note copied in, beside `SEVK`.
const TYPES: [&str; 2] = ["SEVK", "MATBUDAN"];

/// What a check of a despatch advice answers. The same shape the invoice
/// check answers, plus the trailer plate when the file carries one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Checked {
    pub customization: String,
    pub profile: String,
    pub type_code: String,
    pub number: String,
    pub uuid: String,
    pub day: String,
    pub plate: Option<String>,
}

/// The same checks the invoice file gets, for a despatch advice. A bad
/// customization, profile, type, number, day or line is refused, and so is
/// a file with no line. This is the structural check: the table's own
/// asserts keep the stored number and the plate.
pub fn check(xml: &str) -> Result<Checked> {
    if !xml.contains("<DespatchAdvice") {
        return Err(AppError::new("edocument.bad_despatch"));
    }
    let customization = required(xml, "CustomizationID")?;
    if customization != "TR1.2" {
        return Err(AppError::new("edocument.bad_despatch").on_field("customization"));
    }
    if required(xml, "UBLVersionID")? != "2.1" {
        return Err(AppError::new("edocument.bad_despatch").on_field("version"));
    }
    let profile = required(xml, "ProfileID")?;
    if !PROFILES.contains(&profile.as_str()) {
        return Err(AppError::new("edocument.bad_despatch").on_field("profile"));
    }
    let type_code = required(xml, "DespatchAdviceTypeCode")?;
    if !TYPES.contains(&type_code.as_str()) {
        return Err(AppError::new("edocument.bad_despatch").on_field("type"));
    }
    let number = required(xml, "ID")?;
    if !number_ok(&number) {
        return Err(AppError::new("edocument.bad_despatch").on_field("number"));
    }
    let uuid = required(xml, "UUID")?;
    if !uuid_ok(&uuid) {
        return Err(AppError::new("edocument.bad_despatch").on_field("uuid"));
    }
    if required(xml, "CopyIndicator")? != "false" {
        return Err(AppError::new("edocument.bad_despatch").on_field("copy"));
    }
    let day = required(xml, "IssueDate")?;
    if NaiveDate::parse_from_str(&day, "%Y-%m-%d").is_err() {
        return Err(AppError::new("edocument.bad_despatch").on_field("day"));
    }
    if !clock_ok(&required(xml, "IssueTime")?) {
        return Err(AppError::new("edocument.bad_despatch").on_field("time"));
    }
    if !party_names(xml, "DespatchSupplierParty") || !party_names(xml, "DeliveryCustomerParty") {
        return Err(AppError::new("edocument.bad_despatch").on_field("party"));
    }
    let moved = required(xml, "ActualDespatchDate")?;
    if NaiveDate::parse_from_str(&moved, "%Y-%m-%d").is_err() {
        return Err(AppError::new("edocument.bad_despatch").on_field("day"));
    }
    let plate = plate_of(xml)?;
    let lines = xml.matches("<cac:DespatchLine>").count();
    if lines == 0 || lines != xml.matches("</cac:DespatchLine>").count() {
        return Err(AppError::new("edocument.despatch_needs_lines").on_field("lines"));
    }
    for line in xml.split("<cac:DespatchLine>").skip(1) {
        line_ok(line)?;
    }
    Ok(Checked {
        customization,
        profile,
        type_code,
        number,
        uuid,
        day,
        plate,
    })
}

/// The file for one delivery. The number is taken once and kept, so a second
/// download is the same bytes. A missing delivery is stock's own refusal.
pub async fn file(ctx: &Ctx, ask: Ask) -> Result<DespatchFile> {
    let handle = ctx.handle();
    let source = xlarge_module_stock::published::despatch_source(handle, ask.id.trim()).await?;
    if source.lines.is_empty() {
        return Err(AppError::new("edocument.despatch_needs_lines").on_field("lines"));
    }
    let plate = tidy_plate(ask.plate)?;
    let (supplier_name, supplier_tax, letters) = seller_of(ctx).await?;
    let (number, plate) = number_for(
        handle,
        &source.id,
        &letters,
        &year_of(&source.shipped_on, ctx),
        plate,
    )
    .await?;
    let note = Note {
        id: source.id.clone(),
        number: number.clone(),
        shipped_on: source.shipped_on,
        partner_name: source.partner_name,
        supplier_name,
        supplier_tax,
        plate,
        lines: source
            .lines
            .into_iter()
            .map(|line| NoteLine {
                position: line.position,
                description: line.description,
                qty: line.qty,
                unit: line.unit,
            })
            .collect(),
    };
    let xml = document(&note)?;
    check(&xml)?;
    Ok(DespatchFile {
        id: source.id,
        filename: format!("{number}.xml"),
        number,
        xml,
    })
}

fn tidy_plate(plate: Option<String>) -> Result<Option<String>> {
    let Some(plate) = plate else {
        return Ok(None);
    };
    let plate = plate.trim().to_string();
    if plate.is_empty() {
        return Ok(None);
    }
    if plate.chars().count() > 20 {
        return Err(AppError::new("edocument.bad_despatch").on_field("plate"));
    }
    Ok(Some(plate))
}

async fn seller_of(ctx: &Ctx) -> Result<(String, Option<String>, String)> {
    if !ctx.workspace_has("invoice") {
        return Ok((String::new(), None, "EIR".into()));
    }
    let seller = xlarge_module_invoice::published::seller(ctx.handle()).await?;
    let letters = xlarge_module_invoice::published::despatch_letters(ctx.handle()).await?;
    let letters = if letters.len() == 3 && letters.chars().all(|ch| ch.is_ascii_uppercase()) {
        letters
    } else {
        "EIR".into()
    };
    Ok((
        seller.legal_name.unwrap_or_default(),
        seller.tax_number,
        letters,
    ))
}

#[derive(Debug, Deserialize, SurrealValue)]
struct Kept {
    number: String,
    plate: Option<String>,
}

async fn number_for(
    handle: &Handle,
    id: &str,
    letters: &str,
    year: &str,
    plate: Option<String>,
) -> Result<(String, Option<String>)> {
    let mut response = handle
        .conn()
        .query("SELECT number, plate FROM type::record('edocument_despatch', $id)")
        .bind(("id", id.to_string()))
        .await
        .map_err(AppError::from)?;
    let kept: Option<Kept> = response.take(0).map_err(AppError::from)?;
    if let Some(kept) = kept {
        return Ok((kept.number, kept.plate));
    }
    series::ensure_fixed(
        handle,
        series::NewSeries {
            key: SERIES.into(),
            prefix: String::new(),
            padding: 9,
            reset: series::Reset::Yearly,
            show_period: false,
        },
    )
    .await?;
    // Held while the number is taken, the same way an invoice number is: the
    // in-memory engine can lose an update when two writers meet on the series.
    let _turn = series::hold(handle).await;
    // Named in capitals so the tenant-boundary scan can see this is the SQL
    // `series::taking` returns, not a caller's text.
    #[allow(non_snake_case)]
    let TAKE = series::taking(SERIES, year, "sequence")?;
    handle
        .guarded(format!(
            "{TAKE}
             LET $number = $letters + $year + $sequence;
             CREATE type::record('edocument_despatch', $id) SET
                 number = $number,
                 plate = IF $set_plate THEN $plate ELSE NONE END;"
        ))
        .bind("id", id.to_string())
        .bind("letters", letters.to_string())
        .bind("year", year.to_string())
        .bind("set_plate", plate.is_some())
        .bind("plate", plate.clone().unwrap_or_default())
        .run()
        .await?;
    let mut response = handle
        .conn()
        .query("SELECT number, plate FROM type::record('edocument_despatch', $id)")
        .bind(("id", id.to_string()))
        .await
        .map_err(AppError::from)?;
    let kept: Option<Kept> = response.take(0).map_err(AppError::from)?;
    let kept = kept.ok_or_else(|| AppError::new("edocument.bad_despatch").on_field("number"))?;
    Ok((kept.number, kept.plate))
}

fn year_of(shipped_on: &str, ctx: &Ctx) -> String {
    let year: String = shipped_on.chars().take(4).collect();
    if year.len() == 4 && year.chars().all(|ch| ch.is_ascii_digit()) {
        year
    } else {
        series::period_at(series::Reset::Yearly, ctx.now(), ctx.timezone())
    }
}

fn day_of(shipped_on: &str) -> String {
    let day: String = shipped_on.chars().take(10).collect();
    if day.len() == 10 && day.as_bytes().get(4) == Some(&b'-') {
        day
    } else {
        shipped_on.to_string()
    }
}

fn uuid_of(id: &str) -> String {
    let bits = ulid::Ulid::from_string(id).map(|ulid| ulid.0).unwrap_or(0);
    let hex = format!("{bits:032x}");
    format!(
        "{}-{}-{}-{}-{}",
        &hex[0..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..32]
    )
}

fn unit_code(unit: Option<&str>) -> &'static str {
    match unit.unwrap_or("").to_ascii_uppercase().as_str() {
        "KG" => "KGM",
        "L" => "LTR",
        "M" => "MTR",
        _ => "C62",
    }
}

fn esc(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            c if (c as u32) < 0x20 && !matches!(c, '\t' | '\n' | '\r') => {}
            c => out.push(c),
        }
    }
    out
}

fn required(xml: &str, tag: &str) -> Result<String> {
    text_of(xml, tag).ok_or_else(|| AppError::new("edocument.bad_despatch").on_field(tag))
}

/// The first exact `<cbc:tag>…</cbc:tag>`. A tag that carries an attribute
/// (`schemeID`, `unitCode`) is a different element and is not this one.
fn text_of(xml: &str, tag: &str) -> Option<String> {
    let open = format!("<cbc:{tag}>");
    let close = format!("</cbc:{tag}>");
    let start = xml.find(&open)?;
    let rest = &xml[start + open.len()..];
    let end = rest.find(&close)?;
    let text = unescape(rest[..end].trim());
    (!text.is_empty()).then_some(text)
}

fn number_ok(number: &str) -> bool {
    let bytes = number.as_bytes();
    bytes.len() == 16
        && bytes[..3].iter().all(|byte| byte.is_ascii_uppercase())
        && bytes[3..].iter().all(|byte| byte.is_ascii_digit())
}

fn uuid_ok(uuid: &str) -> bool {
    let parts: Vec<&str> = uuid.split('-').collect();
    parts.len() == 5
        && [8, 4, 4, 4, 12]
            .iter()
            .zip(parts.iter())
            .all(|(len, part)| part.len() == *len && part.chars().all(|c| c.is_ascii_hexdigit()))
}

fn clock_ok(text: &str) -> bool {
    let bytes = text.as_bytes();
    bytes.len() == 8
        && bytes[2] == b':'
        && bytes[5] == b':'
        && bytes
            .iter()
            .enumerate()
            .all(|(at, byte)| matches!(at, 2 | 5) || byte.is_ascii_digit())
}

fn party_names(xml: &str, tag: &str) -> bool {
    let start = format!("<cac:{tag}>");
    let end = format!("</cac:{tag}>");
    let Some(at) = xml.find(&start) else {
        return false;
    };
    let rest = &xml[at..];
    let Some(stop) = rest.find(&end) else {
        return false;
    };
    rest[..stop].contains("<cbc:Name>")
}

fn plate_of(xml: &str) -> Result<Option<String>> {
    if xml.contains("<cbc:LicensePlateID>") || xml.contains("<cbc:LicensePlateID ") {
        let plate = text_of(xml, "LicensePlateID")
            .ok_or_else(|| AppError::new("edocument.bad_despatch").on_field("plate"))?;
        if plate.chars().count() > 20 {
            return Err(AppError::new("edocument.bad_despatch").on_field("plate"));
        }
        return Ok(Some(plate));
    }
    Ok(None)
}

fn line_ok(line: &str) -> Result<()> {
    let refuse = || AppError::new("edocument.bad_despatch").on_field("lines");
    let Some(id) = text_of(line, "ID") else {
        return Err(refuse());
    };
    if id.parse::<i64>().is_err() {
        return Err(refuse());
    }
    let open = "<cbc:DeliveredQuantity";
    let Some(at) = line.find(open) else {
        return Err(refuse());
    };
    let rest = &line[at + open.len()..];
    let Some(gt) = rest.find('>') else {
        return Err(refuse());
    };
    let unit = attribute(&rest[..gt], "unitCode").ok_or_else(refuse)?;
    if unit.is_empty() {
        return Err(refuse());
    }
    let body = &rest[gt + 1..];
    let Some(stop) = body.find("</cbc:DeliveredQuantity>") else {
        return Err(refuse());
    };
    let qty = Decimal::from_str(body[..stop].trim()).map_err(|_| refuse())?;
    if qty.is_sign_negative() {
        return Err(refuse());
    }
    let Some(name) = text_of(line, "Name") else {
        return Err(refuse());
    };
    if name.trim().is_empty() {
        return Err(refuse());
    }
    Ok(())
}

fn attribute(attrs: &str, name: &str) -> Option<String> {
    let key = format!("{name}=\"");
    let at = attrs.find(&key)?;
    let rest = &attrs[at + key.len()..];
    let end = rest.find('"')?;
    Some(unescape(rest[..end].trim()))
}

fn unescape(text: &str) -> String {
    text.replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn note() -> Note {
        Note {
            id: "01ARZ3NDEKTSV4RRFFQ69G5FAV".into(),
            number: "EIR2026000000001".into(),
            shipped_on: "2026-09-30".into(),
            partner_name: "Deniz Su".into(),
            supplier_name: "Acme Laboratuvar".into(),
            supplier_tax: Some("1234567890".into()),
            plate: Some("34 ABC 34".into()),
            lines: vec![NoteLine {
                position: 1,
                description: "Kit".into(),
                qty: Decimal::ONE,
                unit: None,
            }],
        }
    }

    #[test]
    fn a_despatch_file_checks_and_a_second_write_is_the_same() {
        let xml = document(&note()).expect("the file");
        let checked = check(&xml).expect("it checks");
        assert_eq!(checked.customization, "TR1.2");
        assert_eq!(checked.profile, "TEMELIRSALIYE");
        assert_eq!(checked.type_code, "SEVK");
        assert_eq!(checked.number, "EIR2026000000001");
        assert_eq!(checked.day, "2026-09-30");
        assert_eq!(checked.plate.as_deref(), Some("34 ABC 34"));
        assert!(xml.contains(r#"schemeID="VKN""#));
        assert!(xml.contains("<cbc:LicensePlateID>34 ABC 34</cbc:LicensePlateID>"));
        assert!(xml.contains(r#"unitCode="C62""#));
        assert_eq!(document(&note()).unwrap(), xml);

        let refuse = |xml: &str, field: &str| {
            let err = check(xml).expect_err(field);
            assert_eq!(err.code, "edocument.bad_despatch");
            assert_eq!(err.field.as_deref(), Some(field));
        };
        refuse(&xml.replace("TR1.2", "TR1.0"), "customization");
        refuse(&xml.replace("TEMELIRSALIYE", "TEMELFATURA"), "profile");
        refuse(&xml.replace(">SEVK<", ">SATIS<"), "type");
        refuse(&xml.replace("EIR2026000000001", "EIR2026"), "number");
        refuse(&xml.replace(&checked.uuid, "not-a-uuid"), "uuid");
        refuse(&xml.replace("2026-09-30", "2026-13-40"), "day");
        refuse(
            &xml.replace(
                r#"<cbc:DeliveredQuantity unitCode="C62">1</cbc:DeliveredQuantity>"#,
                r#"<cbc:DeliveredQuantity unitCode="C62">-1</cbc:DeliveredQuantity>"#,
            ),
            "lines",
        );
        let head = xml.split("<cac:DespatchLine>").next().unwrap();
        assert_eq!(
            check(&format!("{head}</DespatchAdvice>")).unwrap_err().code,
            "edocument.despatch_needs_lines"
        );
    }
}
