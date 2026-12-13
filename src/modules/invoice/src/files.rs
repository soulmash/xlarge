//! Invoice files beside UBL-TR (spec 191).
//!
//! Peppol BIS Billing 3.0 and XRechnung 3.0 as UBL are UBL 2.1. UN/CEFACT
//! CII D16B is the CrossIndustryInvoice that XRechnung CII and Factur-X
//! share. Factur-X EN 16931 attaches that CII file to a PDF/A-3b.
//!
//! Measured on typst 0.15.1 and typst-pdf 0.15.1: `pdf.attach` embeds the
//! file, and [`typst_pdf::PdfStandard::A_3b`] is what makes the attachment's
//! relationship count. The Factur-X XMP block is written afterwards with
//! lopdf 0.42, which this product already uses to read PDFs. No new crate.
//!
//! Nothing here is stored. The electronic address is the partner's one
//! Peppol scheme, or a GLN as scheme 0088 when that is all they have. The
//! tax number is the VAT identifier, prefixed with the country when it has
//! none. XRechnung's buyer reference (BT-10) is the partner's Leitweg-ID
//! when one is stored, otherwise the invoice note, otherwise the customer's
//! tax number. Payment means are code 58 with the IBAN copied onto the
//! invoice when it was issued: the company's own bank account in the
//! invoice's currency (crate::payee). Code 1 when no
//! account was copied. A partner's account is never the seller's. The seller's
//! country is TR, which is the country the fiscal identity is for.

use rust_decimal::Decimal;
use rust_decimal::prelude::RoundingStrategy;
use xlarge_platform::db::Handle;
use xlarge_platform::error::{AppError, Result};

use crate::model::{Identity, Invoice, Line};

/// Peppol BIS Billing 3.0 customization (BT-24).
pub const PEPPOL_CUSTOMIZATION: &str =
    "urn:cen.eu:en16931:2017#compliant#urn:fdc:peppol.eu:2017:poacc:billing:3.0";
/// The billing process Peppol BIS and this XRechnung file name (BT-23).
pub const BILLING_PROFILE: &str = "urn:fdc:peppol.eu:2017:poacc:billing:01:1.0";
/// XRechnung 3.0, UBL and CII.
pub const XRECHNUNG_CUSTOMIZATION: &str =
    "urn:cen.eu:en16931:2017#compliant#urn:xeinkauf.de:kosit:xrechnung_3.0";
/// UN/CEFACT CII D16B, the document namespace itself.
pub const CII_GUIDELINE: &str = "urn:un:unece:uncefact:data:standard:CrossIndustryInvoice:100";
/// Factur-X EN 16931 (the COMFORT profile).
pub const FACTURX_GUIDELINE: &str = "urn:cen.eu:en16931:2017#compliant#urn:factur-x.eu:1p0:en16931";

const CII_NS: &str = r#" xmlns:rsm="urn:un:unece:uncefact:data:standard:CrossIndustryInvoice:100" xmlns:ram="urn:un:unece:uncefact:data:standard:ReusableAggregateBusinessInformationEntity:100" xmlns:udt="urn:un:unece:uncefact:data:standard:UnqualifiedDataType:100" xmlns:qdt="urn:un:unece:uncefact:data:standard:QualifiedDataType:100""#;

/// Which file an issued invoice is written as.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Peppol,
    Cii,
    XrechnungUbl,
    XrechnungCii,
    FacturX,
}

/// The commercial fields a reader pulls back out of a file.
#[derive(Debug, PartialEq, Eq)]
pub struct ReadBack {
    pub number: String,
    pub currency: String,
    pub payable: String,
    pub seller: String,
    pub buyer: String,
    pub marker: String,
}

/// The Factur-X PDF, opened back up.
#[derive(Debug)]
pub struct FacturXFile {
    pub xml: String,
    pub relationship: String,
    pub xmp: String,
}

/// The standard's marker this kind writes: a customization or a guideline.
pub fn marker(kind: Kind) -> &'static str {
    match kind {
        Kind::Peppol => PEPPOL_CUSTOMIZATION,
        Kind::Cii => CII_GUIDELINE,
        Kind::XrechnungUbl | Kind::XrechnungCii => XRECHNUNG_CUSTOMIZATION,
        Kind::FacturX => FACTURX_GUIDELINE,
    }
}

/// A download name the export route will accept.
pub fn filename(number: &str, kind: Kind) -> String {
    let stem: String = number
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
        .collect();
    let stem = if stem.is_empty() { "invoice" } else { &stem };
    let suffix = match kind {
        Kind::Peppol => "peppol.xml",
        Kind::Cii => "cii.xml",
        Kind::XrechnungUbl => "xrechnung-ubl.xml",
        Kind::XrechnungCii => "xrechnung-cii.xml",
        Kind::FacturX => "factur-x.xml",
    };
    format!("{stem}-{suffix}")
}

/// One party's electronic address, already checked.
#[derive(Clone, Copy)]
pub struct PartyAddress<'a> {
    pub scheme: &'a str,
    pub id: &'a str,
}

/// What a file may add when the partner stored it. Empty stays the file
/// that names no account and no Leitweg-ID.
pub struct FileExtras<'a> {
    pub supplier: Option<PartyAddress<'a>>,
    pub customer: Option<PartyAddress<'a>>,
    /// The seller's account, as copied onto the invoice when it was issued.
    pub iban: Option<&'a str>,
    pub bic: Option<&'a str>,
    /// XRechnung BT-10. None keeps the note, then the tax number.
    pub buyer_reference: Option<&'a str>,
}

/// The file, with the partner's address and Leitweg-ID when stored, and the
/// seller account the invoice was issued with.
pub async fn written(
    handle: &Handle,
    invoice: &Invoice,
    seller: &Identity,
    kind: Kind,
) -> Result<String> {
    let tax = seller
        .tax_number
        .as_deref()
        .map(str::trim)
        .filter(|number| !number.is_empty());
    let supplier = match tax {
        Some(tax) => {
            xlarge_module_partners::published::electronic_address_for_tax(handle, tax).await?
        }
        None => None,
    };
    let customer =
        xlarge_module_partners::published::electronic_address(handle, &invoice.row.partner).await?;
    let leitweg =
        xlarge_module_partners::published::leitweg_of(handle, &invoice.row.partner).await?;
    let supplier = supplier.as_ref().map(|address| PartyAddress {
        scheme: address.scheme.as_str(),
        id: address.id.as_str(),
    });
    let customer = customer.as_ref().map(|address| PartyAddress {
        scheme: address.scheme.as_str(),
        id: address.id.as_str(),
    });
    Ok(with_parties(
        invoice,
        seller,
        &FileExtras {
            supplier,
            customer,
            // The account copied from the company's own when it was issued,
            // never one typed on a partner.
            iban: invoice.row.seller_iban.as_deref(),
            bic: invoice.row.seller_bic.as_deref(),
            buyer_reference: leitweg.as_deref(),
        },
        kind,
    ))
}

/// The same file from parties the caller already resolved. A GLN is scheme 0088.
pub fn document(
    invoice: &Invoice,
    seller: &Identity,
    supplier_gln: Option<&str>,
    customer_gln: Option<&str>,
    kind: Kind,
) -> String {
    let supplier = gln_address(supplier_gln);
    let customer = gln_address(customer_gln);
    with_parties(
        invoice,
        seller,
        &FileExtras {
            supplier,
            customer,
            iban: None,
            bic: None,
            buyer_reference: None,
        },
        kind,
    )
}

/// The file with a stored address, a Leitweg-ID, or a SEPA account.
pub fn with_parties(
    invoice: &Invoice,
    seller: &Identity,
    extras: &FileExtras<'_>,
    kind: Kind,
) -> String {
    match kind {
        Kind::Peppol => ubl(invoice, seller, extras, false),
        Kind::XrechnungUbl => ubl(invoice, seller, extras, true),
        Kind::Cii => cii(invoice, seller, extras, CiiKind::Plain),
        Kind::XrechnungCii => cii(invoice, seller, extras, CiiKind::Xrechnung),
        Kind::FacturX => cii(invoice, seller, extras, CiiKind::FacturX),
    }
}

fn gln_address(gln: Option<&str>) -> Option<PartyAddress<'_>> {
    let id = gln.map(str::trim).filter(|gln| !gln.is_empty())?;
    Some(PartyAddress { scheme: "0088", id })
}

/// A Factur-X PDF/A-3b with `factur-x.xml` attached and the Factur-X XMP block.
pub async fn facturx_pdf(handle: &Handle, invoice: &Invoice, seller: &Identity) -> Result<Vec<u8>> {
    let xml = written(handle, invoice, seller, Kind::FacturX).await?;
    let (year, month, day) = ymd(invoice)?;
    let seller_name = text(seller.legal_name.as_deref().unwrap_or(""));
    let author = if seller_name.is_empty() {
        "Invoice".to_string()
    } else {
        seller_name
    };
    let number = invoice.row.number.as_deref().unwrap_or("");
    let buyer = invoice.row.customer_name.clone();
    let payable = money(invoice.gross - invoice.withheld);
    let title = format!("Invoice {number}");
    let bytes = typeset(&Sheet {
        xml: &xml,
        title: &title,
        seller: &author,
        buyer: &buyer,
        number,
        total: &payable,
        year,
        month,
        day,
    })?;
    facturx_xmp(bytes)
}

/// UBL read back: the invoice number, the currency, what is payable, the
/// two parties, and the customization.
pub fn read_ubl(xml: &str) -> Option<ReadBack> {
    let supplier = section(
        xml,
        "<cac:AccountingSupplierParty>",
        "</cac:AccountingSupplierParty>",
    )?;
    let customer = section(
        xml,
        "<cac:AccountingCustomerParty>",
        "</cac:AccountingCustomerParty>",
    )?;
    Some(ReadBack {
        number: tag(xml, "cbc:ID")?,
        currency: tag(xml, "cbc:DocumentCurrencyCode")?,
        payable: tag(xml, "cbc:PayableAmount")?,
        seller: tag(supplier, "cbc:RegistrationName")?,
        buyer: tag(customer, "cbc:RegistrationName")?,
        marker: tag(xml, "cbc:CustomizationID")?,
    })
}

/// CII read back, the same fields. The guideline is the marker.
pub fn read_cii(xml: &str) -> Option<ReadBack> {
    let document = section(xml, "<rsm:ExchangedDocument>", "</rsm:ExchangedDocument>")?;
    let agreement = section(
        xml,
        "<ram:ApplicableHeaderTradeAgreement>",
        "</ram:ApplicableHeaderTradeAgreement>",
    )?;
    let seller = section(
        agreement,
        "<ram:SellerTradeParty>",
        "</ram:SellerTradeParty>",
    )?;
    let buyer = section(agreement, "<ram:BuyerTradeParty>", "</ram:BuyerTradeParty>")?;
    Some(ReadBack {
        number: tag(document, "ram:ID")?,
        currency: tag(xml, "ram:InvoiceCurrencyCode")?,
        payable: tag(xml, "ram:DuePayableAmount")?,
        seller: tag(seller, "ram:Name")?,
        buyer: tag(buyer, "ram:Name")?,
        marker: tag(xml, "ram:ID")?,
    })
}

/// The attached `factur-x.xml`, its relationship, and the XMP metadata.
pub fn read_facturx(pdf: &[u8]) -> Option<FacturXFile> {
    let doc = lopdf::Document::load_mem(pdf).ok()?;
    let mut found: Option<(String, String)> = None;
    for object in doc.objects.values() {
        let Ok(dict) = object.as_dict() else { continue };
        let Some(name) = dict
            .get(b"UF")
            .or_else(|_| dict.get(b"F"))
            .ok()
            .and_then(pdf_text)
        else {
            continue;
        };
        if name != "factur-x.xml" {
            continue;
        }
        let relationship = dict
            .get(b"AFRelationship")
            .ok()
            .and_then(|value| value.as_name().ok())
            .map(|name| String::from_utf8_lossy(name).into_owned())
            .unwrap_or_default();
        let Some(id) = dict
            .get(b"EF")
            .ok()
            .and_then(|value| value.as_dict().ok())
            .and_then(|ef| ef.get(b"F").or_else(|_| ef.get(b"UF")).ok())
            .and_then(|value| value.as_reference().ok())
        else {
            continue;
        };
        let Some(bytes) = doc
            .get_object(id)
            .ok()
            .and_then(|value| value.as_stream().ok())
            .and_then(|stream| stream.get_plain_content().ok())
        else {
            continue;
        };
        let Ok(xml) = String::from_utf8(bytes) else {
            continue;
        };
        found = Some((xml, relationship));
        break;
    }
    let (xml, relationship) = found?;
    Some(FacturXFile {
        xml,
        relationship,
        xmp: xmp_of(&doc),
    })
}

#[derive(Clone, Copy)]
enum CiiKind {
    Plain,
    Xrechnung,
    FacturX,
}

fn ubl(invoice: &Invoice, seller: &Identity, extras: &FileExtras<'_>, xrechnung: bool) -> String {
    let row = &invoice.row;
    let currency = row.currency.as_str();
    let number = row.number.as_deref().unwrap_or("");
    let issued = row.issued_on.as_deref().unwrap_or(&row.written_on);
    let customization = if xrechnung {
        XRECHNUNG_CUSTOMIZATION
    } else {
        PEPPOL_CUSTOMIZATION
    };
    let mut x = String::from(r#"<?xml version="1.0" encoding="UTF-8"?>"#);
    x.push_str(
        r#"<Invoice xmlns="urn:oasis:names:specification:ubl:schema:xsd:Invoice-2" xmlns:cac="urn:oasis:names:specification:ubl:schema:xsd:CommonAggregateComponents-2" xmlns:cbc="urn:oasis:names:specification:ubl:schema:xsd:CommonBasicComponents-2">"#,
    );
    x.push_str("<cbc:UBLVersionID>2.1</cbc:UBLVersionID>");
    x.push_str(&format!(
        "<cbc:CustomizationID>{customization}</cbc:CustomizationID>"
    ));
    x.push_str(&format!("<cbc:ProfileID>{BILLING_PROFILE}</cbc:ProfileID>"));
    x.push_str(&format!("<cbc:ID>{}</cbc:ID>", esc(number)));
    x.push_str(&format!("<cbc:IssueDate>{}</cbc:IssueDate>", esc(issued)));
    x.push_str(&format!("<cbc:DueDate>{}</cbc:DueDate>", esc(&row.due_on)));
    x.push_str(&format!(
        "<cbc:InvoiceTypeCode>{}</cbc:InvoiceTypeCode>",
        type_code(invoice)
    ));
    if let Some(note) = row.note.as_deref().filter(|note| !note.trim().is_empty()) {
        x.push_str(&format!("<cbc:Note>{}</cbc:Note>", esc(note.trim())));
    }
    x.push_str(&format!(
        "<cbc:DocumentCurrencyCode>{}</cbc:DocumentCurrencyCode>",
        esc(currency)
    ));
    if xrechnung {
        x.push_str(&format!(
            "<cbc:BuyerReference>{}</cbc:BuyerReference>",
            esc(&buyer_reference(invoice, extras.buyer_reference))
        ));
    }
    if row.kind == "return"
        && let (Some(referred), Some(day)) = (&row.refers_to_number, &row.refers_to_date)
    {
        x.push_str(&format!(
            "<cac:BillingReference><cac:InvoiceDocumentReference><cbc:ID>{}</cbc:ID><cbc:IssueDate>{}</cbc:IssueDate></cac:InvoiceDocumentReference></cac:BillingReference>",
            esc(referred),
            esc(day)
        ));
    }
    x.push_str("<cac:AccountingSupplierParty>");
    x.push_str(&party(
        seller.legal_name.as_deref().unwrap_or(""),
        seller.tax_number.as_deref(),
        seller.address.as_deref(),
        seller.city.as_deref(),
        "TR",
        extras.supplier,
    ));
    x.push_str("</cac:AccountingSupplierParty><cac:AccountingCustomerParty>");
    x.push_str(&party(
        &row.customer_name,
        row.customer_tax_number.as_deref(),
        row.customer_address.as_deref(),
        row.customer_city.as_deref(),
        &row.customer_country,
        extras.customer,
    ));
    x.push_str("</cac:AccountingCustomerParty>");
    x.push_str(&payment_ubl(extras.iban, extras.bic));
    x.push_str(&format!(
        "<cac:PaymentTerms><cbc:PaymentDueDate>{}</cbc:PaymentDueDate></cac:PaymentTerms>",
        esc(&row.due_on)
    ));
    x.push_str(&ubl_tax(invoice, currency));
    let extension = invoice.net + invoice.row.rounding;
    let payable = invoice.gross - invoice.withheld;
    x.push_str("<cac:LegalMonetaryTotal>");
    x.push_str(&amount("LineExtensionAmount", extension, currency));
    x.push_str(&amount("TaxExclusiveAmount", extension, currency));
    x.push_str(&amount("TaxInclusiveAmount", invoice.gross, currency));
    x.push_str(&amount("PayableAmount", payable, currency));
    x.push_str("</cac:LegalMonetaryTotal>");
    for line in &invoice.lines {
        x.push_str(&ubl_line(line, currency));
    }
    if !invoice.row.rounding.is_zero() {
        x.push_str(&ubl_rounding(invoice.row.rounding, currency));
    }
    x.push_str("</Invoice>");
    x
}

fn cii(invoice: &Invoice, seller: &Identity, extras: &FileExtras<'_>, kind: CiiKind) -> String {
    let row = &invoice.row;
    let currency = row.currency.as_str();
    let number = row.number.as_deref().unwrap_or("");
    let issued = compact_date(row.issued_on.as_deref().unwrap_or(&row.written_on));
    let due = compact_date(&row.due_on);
    let guideline = match kind {
        CiiKind::Plain => CII_GUIDELINE,
        CiiKind::Xrechnung => XRECHNUNG_CUSTOMIZATION,
        CiiKind::FacturX => FACTURX_GUIDELINE,
    };
    let mut x = String::from(r#"<?xml version="1.0" encoding="UTF-8"?>"#);
    x.push_str(&format!("<rsm:CrossIndustryInvoice{CII_NS}>"));
    x.push_str("<rsm:ExchangedDocumentContext><ram:GuidelineSpecifiedDocumentContextParameter>");
    x.push_str(&format!("<ram:ID>{}</ram:ID>", esc(guideline)));
    x.push_str("</ram:GuidelineSpecifiedDocumentContextParameter></rsm:ExchangedDocumentContext>");
    x.push_str("<rsm:ExchangedDocument>");
    x.push_str(&format!("<ram:ID>{}</ram:ID>", esc(number)));
    x.push_str(&format!(
        "<ram:TypeCode>{}</ram:TypeCode>",
        type_code(invoice)
    ));
    x.push_str(&format!(
        r#"<ram:IssueDateTime><udt:DateTimeString format="102">{issued}</udt:DateTimeString></ram:IssueDateTime>"#
    ));
    x.push_str("</rsm:ExchangedDocument><rsm:SupplyChainTradeTransaction>");
    for line in &invoice.lines {
        x.push_str(&cii_line(line));
    }
    if !row.rounding.is_zero() {
        x.push_str(&cii_rounding(row.rounding));
    }
    x.push_str("<ram:ApplicableHeaderTradeAgreement>");
    if matches!(kind, CiiKind::Xrechnung) {
        x.push_str(&format!(
            "<ram:BuyerReference>{}</ram:BuyerReference>",
            esc(&buyer_reference(invoice, extras.buyer_reference))
        ));
    }
    x.push_str(&cii_party(
        "SellerTradeParty",
        seller.legal_name.as_deref().unwrap_or(""),
        seller.tax_number.as_deref(),
        seller.address.as_deref(),
        seller.city.as_deref(),
        "TR",
        extras.supplier,
    ));
    x.push_str(&cii_party(
        "BuyerTradeParty",
        &row.customer_name,
        row.customer_tax_number.as_deref(),
        row.customer_address.as_deref(),
        row.customer_city.as_deref(),
        &row.customer_country,
        extras.customer,
    ));
    x.push_str("</ram:ApplicableHeaderTradeAgreement>");
    x.push_str("<ram:ApplicableHeaderTradeDelivery></ram:ApplicableHeaderTradeDelivery>");
    x.push_str("<ram:ApplicableHeaderTradeSettlement>");
    x.push_str(&format!(
        "<ram:InvoiceCurrencyCode>{}</ram:InvoiceCurrencyCode>",
        esc(currency)
    ));
    let means = payment_cii(extras.iban, extras.bic);
    if means.is_empty() {
        if matches!(kind, CiiKind::Xrechnung | CiiKind::FacturX) {
            x.push_str(
                "<ram:SpecifiedTradeSettlementPaymentMeans><ram:TypeCode>1</ram:TypeCode></ram:SpecifiedTradeSettlementPaymentMeans>",
            );
        }
    } else {
        x.push_str(&means);
    }
    for share in shares(invoice) {
        x.push_str(&cii_tax(share));
    }
    x.push_str(&format!(
        r#"<ram:SpecifiedTradePaymentTerms><ram:DueDateDateTime><udt:DateTimeString format="102">{due}</udt:DateTimeString></ram:DueDateDateTime></ram:SpecifiedTradePaymentTerms>"#
    ));
    let extension = invoice.net + row.rounding;
    let payable = invoice.gross - invoice.withheld;
    x.push_str("<ram:SpecifiedTradeSettlementHeaderMonetarySummation>");
    x.push_str(&format!(
        "<ram:LineTotalAmount>{}</ram:LineTotalAmount>",
        money(extension)
    ));
    x.push_str(&format!(
        "<ram:TaxBasisTotalAmount>{}</ram:TaxBasisTotalAmount>",
        money(extension)
    ));
    x.push_str(&format!(
        r#"<ram:TaxTotalAmount currencyID="{}">{}</ram:TaxTotalAmount>"#,
        esc(currency),
        money(invoice.vat)
    ));
    x.push_str(&format!(
        "<ram:GrandTotalAmount>{}</ram:GrandTotalAmount>",
        money(invoice.gross)
    ));
    x.push_str(&format!(
        "<ram:DuePayableAmount>{}</ram:DuePayableAmount>",
        money(payable)
    ));
    x.push_str("</ram:SpecifiedTradeSettlementHeaderMonetarySummation>");
    if row.kind == "return"
        && let Some(referred) = &row.refers_to_number
    {
        x.push_str("<ram:InvoiceReferencedDocument>");
        x.push_str(&format!(
            "<ram:IssuerAssignedID>{}</ram:IssuerAssignedID>",
            esc(referred)
        ));
        if let Some(day) = &row.refers_to_date {
            x.push_str(&format!(
                r#"<ram:FormattedIssueDateTime><qdt:DateTimeString format="102">{}</qdt:DateTimeString></ram:FormattedIssueDateTime>"#,
                compact_date(day)
            ));
        }
        x.push_str("</ram:InvoiceReferencedDocument>");
    }
    x.push_str("</ram:ApplicableHeaderTradeSettlement></rsm:SupplyChainTradeTransaction></rsm:CrossIndustryInvoice>");
    x
}

fn party(
    name: &str,
    tax_number: Option<&str>,
    address: Option<&str>,
    city: Option<&str>,
    country: &str,
    endpoint: Option<PartyAddress<'_>>,
) -> String {
    let mut x = String::from("<cac:Party>");
    if let Some(endpoint) = endpoint {
        x.push_str(&format!(
            r#"<cbc:EndpointID schemeID="{}">{}</cbc:EndpointID>"#,
            esc(endpoint.scheme),
            esc(endpoint.id)
        ));
    }
    x.push_str(&format!(
        "<cac:PartyName><cbc:Name>{}</cbc:Name></cac:PartyName>",
        esc(name.trim())
    ));
    x.push_str(&address_ubl(address, city, country));
    if let Some(vat) = vat_id(tax_number, country) {
        x.push_str(&format!(
            "<cac:PartyTaxScheme><cbc:CompanyID>{}</cbc:CompanyID><cac:TaxScheme><cbc:ID>VAT</cbc:ID></cac:TaxScheme></cac:PartyTaxScheme>",
            esc(&vat)
        ));
    }
    x.push_str(&format!(
        "<cac:PartyLegalEntity><cbc:RegistrationName>{}</cbc:RegistrationName></cac:PartyLegalEntity>",
        esc(name.trim())
    ));
    x.push_str("</cac:Party>");
    x
}

fn address_ubl(address: Option<&str>, city: Option<&str>, country: &str) -> String {
    let mut x = String::from("<cac:PostalAddress>");
    if let Some(street) = address.map(str::trim).filter(|street| !street.is_empty()) {
        x.push_str(&format!("<cbc:StreetName>{}</cbc:StreetName>", esc(street)));
    }
    if let Some(city) = city.map(str::trim).filter(|city| !city.is_empty()) {
        x.push_str(&format!("<cbc:CityName>{}</cbc:CityName>", esc(city)));
    }
    x.push_str(&format!(
        "<cac:Country><cbc:IdentificationCode>{}</cbc:IdentificationCode></cac:Country>",
        esc(&country_code(country))
    ));
    x.push_str("</cac:PostalAddress>");
    x
}

fn ubl_tax(invoice: &Invoice, currency: &str) -> String {
    let mut x = String::from("<cac:TaxTotal>");
    x.push_str(&amount("TaxAmount", invoice.vat, currency));
    for (rate, base, vat, exemption) in shares(invoice) {
        x.push_str("<cac:TaxSubtotal>");
        x.push_str(&amount("TaxableAmount", base, currency));
        x.push_str(&amount("TaxAmount", vat, currency));
        x.push_str(&format!(
            "<cac:TaxCategory><cbc:ID>{}</cbc:ID><cbc:Percent>{}</cbc:Percent><cac:TaxScheme><cbc:ID>VAT</cbc:ID></cac:TaxScheme></cac:TaxCategory>",
            category(rate, exemption),
            rate.normalize()
        ));
        x.push_str("</cac:TaxSubtotal>");
    }
    x.push_str("</cac:TaxTotal>");
    x
}

fn ubl_line(line: &Line, currency: &str) -> String {
    let row = &line.row;
    let mut x = String::from("<cac:InvoiceLine>");
    x.push_str(&format!("<cbc:ID>{}</cbc:ID>", row.position));
    x.push_str(&format!(
        r#"<cbc:InvoicedQuantity unitCode="{}">{}</cbc:InvoicedQuantity>"#,
        unit_code(row.unit.as_deref()),
        row.qty.normalize()
    ));
    x.push_str(&amount("LineExtensionAmount", line.net, currency));
    x.push_str(&format!(
        "<cac:Item><cbc:Name>{}</cbc:Name><cac:ClassifiedTaxCategory><cbc:ID>{}</cbc:ID><cbc:Percent>{}</cbc:Percent><cac:TaxScheme><cbc:ID>VAT</cbc:ID></cac:TaxScheme></cac:ClassifiedTaxCategory></cac:Item>",
        esc(&row.description),
        category(row.vat_rate, row.exemption_code.as_deref()),
        row.vat_rate.normalize()
    ));
    x.push_str("<cac:Price>");
    x.push_str(&amount("PriceAmount", price_of(line), currency));
    x.push_str("</cac:Price></cac:InvoiceLine>");
    x
}

fn ubl_rounding(rounding: Decimal, currency: &str) -> String {
    format!(
        "<cac:InvoiceLine><cbc:ID>Rounding</cbc:ID><cbc:InvoicedQuantity unitCode=\"C62\">1</cbc:InvoicedQuantity>{}<cac:Item><cbc:Name>Rounding</cbc:Name><cac:ClassifiedTaxCategory><cbc:ID>Z</cbc:ID><cbc:Percent>0</cbc:Percent><cac:TaxScheme><cbc:ID>VAT</cbc:ID></cac:TaxScheme></cac:ClassifiedTaxCategory></cac:Item><cac:Price>{}</cac:Price></cac:InvoiceLine>",
        amount("LineExtensionAmount", rounding, currency),
        amount("PriceAmount", rounding, currency)
    )
}

fn cii_line(line: &Line) -> String {
    let row = &line.row;
    format!(
        "<ram:IncludedSupplyChainTradeLineItem><ram:AssociatedDocumentLineDocument><ram:LineID>{}</ram:LineID></ram:AssociatedDocumentLineDocument><ram:SpecifiedTradeProduct><ram:Name>{}</ram:Name></ram:SpecifiedTradeProduct><ram:SpecifiedLineTradeAgreement><ram:NetPriceProductTradePrice><ram:ChargeAmount>{}</ram:ChargeAmount></ram:NetPriceProductTradePrice></ram:SpecifiedLineTradeAgreement><ram:SpecifiedLineTradeDelivery><ram:BilledQuantity unitCode=\"{}\">{}</ram:BilledQuantity></ram:SpecifiedLineTradeDelivery><ram:SpecifiedLineTradeSettlement><ram:ApplicableTradeTax><ram:TypeCode>VAT</ram:TypeCode><ram:CategoryCode>{}</ram:CategoryCode><ram:RateApplicablePercent>{}</ram:RateApplicablePercent></ram:ApplicableTradeTax><ram:SpecifiedTradeSettlementLineMonetarySummation><ram:LineTotalAmount>{}</ram:LineTotalAmount></ram:SpecifiedTradeSettlementLineMonetarySummation></ram:SpecifiedLineTradeSettlement></ram:IncludedSupplyChainTradeLineItem>",
        row.position,
        esc(&row.description),
        money(price_of(line)),
        unit_code(row.unit.as_deref()),
        row.qty.normalize(),
        category(row.vat_rate, row.exemption_code.as_deref()),
        row.vat_rate.normalize(),
        money(line.net)
    )
}

fn cii_rounding(rounding: Decimal) -> String {
    format!(
        "<ram:IncludedSupplyChainTradeLineItem><ram:AssociatedDocumentLineDocument><ram:LineID>Rounding</ram:LineID></ram:AssociatedDocumentLineDocument><ram:SpecifiedTradeProduct><ram:Name>Rounding</ram:Name></ram:SpecifiedTradeProduct><ram:SpecifiedLineTradeAgreement><ram:NetPriceProductTradePrice><ram:ChargeAmount>{}</ram:ChargeAmount></ram:NetPriceProductTradePrice></ram:SpecifiedLineTradeAgreement><ram:SpecifiedLineTradeDelivery><ram:BilledQuantity unitCode=\"C62\">1</ram:BilledQuantity></ram:SpecifiedLineTradeDelivery><ram:SpecifiedLineTradeSettlement><ram:ApplicableTradeTax><ram:TypeCode>VAT</ram:TypeCode><ram:CategoryCode>Z</ram:CategoryCode><ram:RateApplicablePercent>0</ram:RateApplicablePercent></ram:ApplicableTradeTax><ram:SpecifiedTradeSettlementLineMonetarySummation><ram:LineTotalAmount>{}</ram:LineTotalAmount></ram:SpecifiedTradeSettlementLineMonetarySummation></ram:SpecifiedLineTradeSettlement></ram:IncludedSupplyChainTradeLineItem>",
        money(rounding),
        money(rounding)
    )
}

fn cii_party(
    tag: &str,
    name: &str,
    tax_number: Option<&str>,
    address: Option<&str>,
    city: Option<&str>,
    country: &str,
    endpoint: Option<PartyAddress<'_>>,
) -> String {
    let mut x = format!("<ram:{tag}>");
    if let Some(endpoint) = endpoint {
        x.push_str(&format!(
            r#"<ram:GlobalID schemeID="{}">{}</ram:GlobalID>"#,
            esc(endpoint.scheme),
            esc(endpoint.id)
        ));
    }
    x.push_str(&format!("<ram:Name>{}</ram:Name>", esc(name.trim())));
    x.push_str("<ram:PostalTradeAddress>");
    if let Some(street) = address.map(str::trim).filter(|street| !street.is_empty()) {
        x.push_str(&format!("<ram:LineOne>{}</ram:LineOne>", esc(street)));
    }
    if let Some(city) = city.map(str::trim).filter(|city| !city.is_empty()) {
        x.push_str(&format!("<ram:CityName>{}</ram:CityName>", esc(city)));
    }
    x.push_str(&format!(
        "<ram:CountryID>{}</ram:CountryID>",
        esc(&country_code(country))
    ));
    x.push_str("</ram:PostalTradeAddress>");
    if let Some(vat) = vat_id(tax_number, country) {
        x.push_str(&format!(
            r#"<ram:SpecifiedTaxRegistration><ram:ID schemeID="VA">{}</ram:ID></ram:SpecifiedTaxRegistration>"#,
            esc(&vat)
        ));
    }
    x.push_str(&format!("</ram:{tag}>"));
    x
}

fn cii_tax(share: (Decimal, Decimal, Decimal, Option<&str>)) -> String {
    let (rate, base, vat, exemption) = share;
    format!(
        r#"<ram:ApplicableTradeTax><ram:CalculatedAmount>{}</ram:CalculatedAmount><ram:TypeCode>VAT</ram:TypeCode><ram:BasisAmount>{}</ram:BasisAmount><ram:CategoryCode>{}</ram:CategoryCode><ram:RateApplicablePercent>{}</ram:RateApplicablePercent></ram:ApplicableTradeTax>"#,
        money(vat),
        money(base),
        category(rate, exemption),
        rate.normalize(),
    )
}

fn shares(invoice: &Invoice) -> Vec<(Decimal, Decimal, Decimal, Option<&str>)> {
    if !invoice.vat_by_rate.is_empty() {
        return invoice
            .vat_by_rate
            .iter()
            .map(|share| {
                let exemption = invoice
                    .lines
                    .iter()
                    .find(|line| line.row.vat_rate == share.rate)
                    .and_then(|line| line.row.exemption_code.as_deref());
                (share.rate, share.base, share.vat, exemption)
            })
            .collect();
    }
    let rate = invoice
        .lines
        .first()
        .map(|line| line.row.vat_rate)
        .unwrap_or(Decimal::ZERO);
    let exemption = invoice
        .lines
        .first()
        .and_then(|line| line.row.exemption_code.as_deref());
    vec![(rate, invoice.net, invoice.vat, exemption)]
}

/// A sale is 380, a return is 381. A down payment is still a commercial invoice.
fn type_code(invoice: &Invoice) -> &'static str {
    if invoice.row.kind == "return" {
        "381"
    } else {
        "380"
    }
}

/// A stored Leitweg-ID, or the note, or the customer's tax number.
fn buyer_reference(invoice: &Invoice, stored: Option<&str>) -> String {
    if let Some(stored) = stored.map(str::trim).filter(|stored| !stored.is_empty()) {
        return stored.to_string();
    }
    if let Some(note) = invoice
        .row
        .note
        .as_deref()
        .map(str::trim)
        .filter(|note| !note.is_empty())
    {
        return note.to_string();
    }
    if let Some(tax) = invoice
        .row
        .customer_tax_number
        .as_deref()
        .map(str::trim)
        .filter(|tax| !tax.is_empty())
    {
        return tax.to_string();
    }
    invoice.row.number.clone().unwrap_or_default()
}

fn price_of(line: &Line) -> Decimal {
    if line.row.discount.is_zero() || line.row.qty.is_zero() {
        line.row.unit_price
    } else {
        line.net / line.row.qty
    }
}

fn category(rate: Decimal, exemption: Option<&str>) -> &'static str {
    if rate > Decimal::ZERO {
        "S"
    } else if exemption
        .map(str::trim)
        .is_some_and(|code| !code.is_empty())
    {
        "E"
    } else {
        "Z"
    }
}

fn vat_id(tax_number: Option<&str>, country: &str) -> Option<String> {
    let number = tax_number
        .map(str::trim)
        .filter(|number| !number.is_empty())?;
    let country = country_code(country);
    if number.len() >= 2 && number.chars().take(2).all(|c| c.is_ascii_alphabetic()) {
        Some(number.to_string())
    } else {
        Some(format!("{country}{number}"))
    }
}

fn country_code(country: &str) -> String {
    let code = country.trim();
    if code.is_empty() {
        "TR".into()
    } else {
        code.to_ascii_uppercase()
    }
}

fn unit_code(unit: Option<&str>) -> &'static str {
    match unit.unwrap_or("").to_ascii_uppercase().as_str() {
        "KG" => "KGM",
        "G" => "GRM",
        "MG" => "MGM",
        "TON" | "T" => "TNE",
        "L" => "LTR",
        "ML" => "MLT",
        "M" => "MTR",
        "M2" => "MTK",
        "M3" => "MTQ",
        "H" | "HOUR" => "HUR",
        "DAY" => "DAY",
        _ => "C62",
    }
}

fn amount(tag: &str, value: Decimal, currency: &str) -> String {
    format!(
        r#"<cbc:{tag} currencyID="{}">{}</cbc:{tag}>"#,
        esc(currency),
        money(value)
    )
}

/// Two decimal places, half away from zero. A whole number is still written
/// with the two places the currency keeps, so 100 is `100.00`.
fn money(value: Decimal) -> String {
    let scaled = value.round_dp_with_strategy(2, RoundingStrategy::MidpointAwayFromZero);
    let negative = scaled.is_sign_negative();
    let plain = scaled.abs().to_string();
    let (whole, frac) = plain.split_once('.').unwrap_or((plain.as_str(), ""));
    let mut frac = frac.to_string();
    while frac.len() < 2 {
        frac.push('0');
    }
    let body = format!("{whole}.{frac}");
    if negative { format!("-{body}") } else { body }
}

fn compact_date(iso: &str) -> String {
    iso.chars().filter(|c| c.is_ascii_digit()).collect()
}

fn text(value: &str) -> String {
    value.trim().to_string()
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

fn section<'a>(xml: &'a str, start: &str, end: &str) -> Option<&'a str> {
    let rest = xml.split_once(start)?.1;
    Some(rest.split_once(end)?.0)
}

fn tag(xml: &str, name: &str) -> Option<String> {
    let open = format!("<{name}");
    let rest = xml.split_once(&open)?.1;
    let (head, body) = rest.split_once('>')?;
    if head.ends_with('/') {
        return Some(String::new());
    }
    let close = format!("</{name}>");
    Some(unescape(body.split_once(&close)?.0))
}

fn unescape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        let Some(end) = rest.find(';') else {
            out.push_str(rest);
            return out;
        };
        out.push_str(match &rest[..=end] {
            "&amp;" => "&",
            "&lt;" => "<",
            "&gt;" => ">",
            "&quot;" => "\"",
            "&apos;" => "'",
            other => other,
        });
        rest = &rest[end + 1..];
    }
    out.push_str(rest);
    out
}

/// Code 58 when an IBAN is stored, otherwise code 1.
fn payment_ubl(iban: Option<&str>, bic: Option<&str>) -> String {
    let Some(iban) = iban.map(str::trim).filter(|iban| !iban.is_empty()) else {
        return "<cac:PaymentMeans><cbc:PaymentMeansCode>1</cbc:PaymentMeansCode></cac:PaymentMeans>"
            .to_string();
    };
    let mut x = format!(
        "<cac:PaymentMeans><cbc:PaymentMeansCode>58</cbc:PaymentMeansCode><cac:PayeeFinancialAccount><cbc:ID>{}</cbc:ID>",
        esc(iban)
    );
    if let Some(bic) = bic.map(str::trim).filter(|bic| !bic.is_empty()) {
        x.push_str(&format!(
            "<cac:FinancialInstitutionBranch><cbc:ID>{}</cbc:ID></cac:FinancialInstitutionBranch>",
            esc(bic)
        ));
    }
    x.push_str("</cac:PayeeFinancialAccount></cac:PaymentMeans>");
    x
}

/// Code 58 when an IBAN is stored. Empty when there is no account: the caller
/// writes code 1 for the files that always name a means.
fn payment_cii(iban: Option<&str>, bic: Option<&str>) -> String {
    let Some(iban) = iban.map(str::trim).filter(|iban| !iban.is_empty()) else {
        return String::new();
    };
    let mut x = format!(
        "<ram:SpecifiedTradeSettlementPaymentMeans><ram:TypeCode>58</ram:TypeCode><ram:PayeePartyCreditorFinancialAccount><ram:IBANID>{}</ram:IBANID></ram:PayeePartyCreditorFinancialAccount>",
        esc(iban)
    );
    if let Some(bic) = bic.map(str::trim).filter(|bic| !bic.is_empty()) {
        x.push_str(&format!(
            "<ram:PayeeSpecifiedCreditorFinancialInstitution><ram:BICID>{}</ram:BICID></ram:PayeeSpecifiedCreditorFinancialInstitution>",
            esc(bic)
        ));
    }
    x.push_str("</ram:SpecifiedTradeSettlementPaymentMeans>");
    x
}

fn ymd(invoice: &Invoice) -> Result<(i32, u8, u8)> {
    let text = invoice
        .row
        .issued_on
        .as_deref()
        .unwrap_or(invoice.row.written_on.as_str());
    let mut parts = text.split('-');
    let year = parts.next().and_then(|part| part.parse().ok());
    let month = parts.next().and_then(|part| part.parse().ok());
    let day = parts.next().and_then(|part| part.parse().ok());
    match (year, month, day) {
        (Some(year), Some(month), Some(day)) => Ok((year, month, day)),
        _ => Err(AppError::internal("invoice.facturx_failed")),
    }
}

const TEMPLATE: &str = include_str!("../templates/facturx.typ");

/// The human page that carries the attached Factur-X file.
struct Sheet<'a> {
    xml: &'a str,
    title: &'a str,
    seller: &'a str,
    buyer: &'a str,
    number: &'a str,
    total: &'a str,
    year: i32,
    month: u8,
    day: u8,
}

fn typeset(sheet: &Sheet<'_>) -> Result<Vec<u8>> {
    use typst::foundations::{Dict, Value};
    use typst_as_lib::TypstEngine;

    let mut input = Dict::new();
    input.insert("title".into(), Value::Str(sheet.title.into()));
    input.insert("seller".into(), Value::Str(sheet.seller.into()));
    input.insert("buyer".into(), Value::Str(sheet.buyer.into()));
    input.insert("number".into(), Value::Str(sheet.number.into()));
    input.insert("total".into(), Value::Str(sheet.total.into()));
    input.insert(
        "xml".into(),
        Value::Bytes(typst::foundations::Bytes::new(
            sheet.xml.as_bytes().to_vec(),
        )),
    );
    input.insert("year".into(), Value::Int(i64::from(sheet.year)));
    input.insert("month".into(), Value::Int(i64::from(sheet.month)));
    input.insert("day".into(), Value::Int(i64::from(sheet.day)));
    let engine = TypstEngine::builder()
        .main_file(TEMPLATE)
        .fonts(xlarge_platform::fonts::typst())
        .build();
    let document = engine.compile_with_input(input).output.map_err(|err| {
        tracing::error!(error = ?err, "the factur-x page could not be typeset");
        AppError::internal("invoice.facturx_failed")
    })?;
    let when =
        typst::foundations::Datetime::from_ymd_hms(sheet.year, sheet.month, sheet.day, 0, 0, 0)
            .ok_or_else(|| AppError::internal("invoice.facturx_failed"))?;
    let standards =
        typst_pdf::PdfStandards::new(&[typst_pdf::PdfStandard::A_3b]).map_err(|err| {
            tracing::error!(error = ?err, "pdf/a-3b was refused");
            AppError::internal("invoice.facturx_failed")
        })?;
    let options = typst_pdf::PdfOptions {
        standards,
        timestamp: Some(typst_pdf::Timestamp::new_utc(when)),
        ..typst_pdf::PdfOptions::default()
    };
    typst_pdf::pdf(&document, &options).map_err(|err| {
        tracing::error!(error = ?err, "the factur-x page could not be written");
        AppError::internal("invoice.facturx_failed")
    })
}

/// The Factur-X extension, inserted into the PDF/A metadata typst already wrote.
const FACTURX_XMP: &str = r#"<rdf:Description rdf:about="" xmlns:fx="urn:factur-x:pdfa:CrossIndustryDocument:invoice:1p0#"><fx:DocumentType>INVOICE</fx:DocumentType><fx:DocumentFileName>factur-x.xml</fx:DocumentFileName><fx:Version>1.0</fx:Version><fx:ConformanceLevel>EN 16931</fx:ConformanceLevel></rdf:Description>"#;

fn facturx_xmp(pdf: Vec<u8>) -> Result<Vec<u8>> {
    let mut doc = lopdf::Document::load_mem(&pdf).map_err(|err| {
        tracing::error!(error = ?err, "the factur-x pdf could not be opened");
        AppError::internal("invoice.facturx_failed")
    })?;
    let ids: Vec<_> = doc.objects.keys().copied().collect();
    let mut done = false;
    for id in ids {
        let plain = {
            let Ok(stream) = doc.get_object(id).and_then(lopdf::Object::as_stream) else {
                continue;
            };
            let Ok(plain) = stream.get_plain_content() else {
                continue;
            };
            plain
        };
        if !plain
            .windows(b"pdfaid".len())
            .any(|window| window == b"pdfaid")
        {
            continue;
        }
        let Some(at) = plain
            .windows(b"</rdf:RDF>".len())
            .position(|window| window == b"</rdf:RDF>")
        else {
            continue;
        };
        let mut next = Vec::with_capacity(plain.len() + FACTURX_XMP.len());
        next.extend_from_slice(&plain[..at]);
        next.extend_from_slice(FACTURX_XMP.as_bytes());
        next.extend_from_slice(&plain[at..]);
        doc.get_object_mut(id)
            .and_then(lopdf::Object::as_stream_mut)
            .map_err(|_| AppError::internal("invoice.facturx_failed"))?
            .set_plain_content(next);
        done = true;
        break;
    }
    if !done {
        tracing::error!("the factur-x pdf has no pdf/a metadata");
        return Err(AppError::internal("invoice.facturx_failed"));
    }
    let mut out = Vec::new();
    doc.save_to(&mut out).map_err(|err| {
        tracing::error!(error = ?err, "the factur-x pdf could not be saved");
        AppError::internal("invoice.facturx_failed")
    })?;
    Ok(out)
}

fn pdf_text(object: &lopdf::Object) -> Option<String> {
    let bytes = object.as_str().ok()?;
    Some(
        if bytes.len() >= 2 && bytes[0] == 0xFE && bytes[1] == 0xFF {
            let (pairs, _) = bytes[2..].as_chunks::<2>();
            let units: Vec<u16> = pairs.iter().map(|pair| u16::from_be_bytes(*pair)).collect();
            String::from_utf16_lossy(&units)
        } else {
            String::from_utf8_lossy(bytes).into_owned()
        },
    )
}

fn xmp_of(doc: &lopdf::Document) -> String {
    let mut out = String::new();
    for object in doc.objects.values() {
        let Ok(stream) = object.as_stream() else {
            continue;
        };
        let Ok(bytes) = stream.get_plain_content() else {
            continue;
        };
        let Ok(text) = String::from_utf8(bytes) else {
            continue;
        };
        if text.contains("rdf:RDF") || text.contains("pdfaid") {
            out.push_str(&text);
        }
    }
    out
}
