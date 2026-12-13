//! The product record as it crosses the wire.

use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use surrealdb::types::SurrealValue;

/// serde names the fields for the wire, `SurrealValue` for the database.
#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct Record {
    pub id: String,
    /// As it was typed. The SKU somebody's labels already say.
    pub sku: String,
    /// The folded SKU the unique index and the list's order are built on.
    ///
    /// Carried because the list is paged by it: a cursor has to be the value
    /// the database sorted by, and folding the SKU a second time in Rust is a
    /// different answer for a Turkish code.
    #[serde(skip_serializing)]
    pub sku_key: String,
    pub name: String,
    pub barcode: Option<String>,
    /// The customs tariff code (GTIP), twelve digits or nothing.
    pub customs_code: Option<String>,
    /// `stocked`, `consumable` or `service` (spec 015): a service never
    /// touches a shelf, and only a stocked product is reserved.
    pub kind: String,
    /// What this is counted in, as the uom's code rather than its id: a caller
    /// reading a product wants `KG`, and an id is a thing to look up.
    pub unit: String,
    /// One unit of another kind this product can be counted in, and how many
    /// of its own unit one of those is (ADR 0020). `None` for most products.
    pub conversion: Option<Conversion>,
    /// Put away rather than deleted: the row is still here, and a list that
    /// asks for it still has it (docs/invariants.md 196).
    pub archived: bool,
    pub version: i64,
    /// The category it sits in, when it has one. The id.
    #[serde(default)]
    pub category: Option<String>,
    /// Kilograms a tax formula reads as `weight`. Zero until set (spec 196).
    #[serde(default)]
    pub weight: Decimal,
    /// Cubic metres a tax formula reads as `volume`. Zero until set.
    #[serde(default)]
    pub volume: Decimal,
    /// The income account in force: this product's own, else its category's.
    /// A code, not a row of the chart.
    #[serde(default)]
    pub income_account: Option<String>,
    /// The expense account in force, the same way.
    #[serde(default)]
    pub expense_account: Option<String>,
    /// The tax code in force, the same way. A code, not a row of the tax table.
    #[serde(default)]
    pub tax: Option<String>,
    /// The tags on this product, as their ids (spec 178).
    #[serde(default)]
    pub tags: Vec<String>,
    /// How many variants this product may have (spec 187). 200 unless it says
    /// otherwise; a combination is written when it is first used and refused
    /// beyond this, so a ten-by-ten grid is not a hundred rows nobody sells.
    #[serde(default = "the_default_variant_limit")]
    pub variant_limit: i64,
    /// `ordered` or `delivered` (spec 191). A product written before the field
    /// existed reads as ordered.
    #[serde(default = "ordered_policy")]
    pub invoice_policy: String,
    /// The shop's own words. None when the product has none (spec 191).
    #[serde(default)]
    pub website_description: Option<String>,
    /// Picture addresses. Empty shows nothing on the shop page.
    #[serde(default)]
    pub website_images: Vec<String>,
    /// Products named as alternatives, from either side of the link.
    #[serde(default)]
    pub alternatives: Vec<String>,
    /// Products named as accessories, from either side of the link.
    #[serde(default)]
    pub accessories: Vec<String>,
    /// Set when a scan named a variant's own code or barcode. Absent on
    /// every other read, and left off the wire then.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[surreal(default)]
    pub scanned_variant: Option<String>,
}

fn ordered_policy() -> String {
    "ordered".into()
}

fn the_default_variant_limit() -> i64 {
    200
}

/// A unit of another kind, and a formula with no names in it saying how many
/// of the product's own unit one of that unit is: `{unit: "L", formula:
/// "1.84"}` on a product kept in kilograms.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Conversion {
    pub unit: String,
    pub formula: String,
}

/// A quantity somebody counted in some unit, to be said in the product's own.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Converting {
    pub sku: String,
    pub qty: rust_decimal::Decimal,
    pub unit: String,
}

/// That quantity, in the product's own unit. Worked out, never stored.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InOwnUnit {
    pub sku: String,
    pub qty: rust_decimal::Decimal,
    pub unit: String,
}

/// What a caller may set. Deliberately not the same type as the record: a
/// client cannot choose an id, a version, or whether the row is archived.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewRecord {
    pub sku: String,
    pub name: String,
    #[serde(default)]
    pub barcode: Option<String>,
    #[serde(default)]
    pub customs_code: Option<String>,
    /// The unit's code, not its id. A caller says `KG`.
    pub unit: String,
    /// `stocked` when left out (spec 015).
    #[serde(default)]
    pub kind: Option<String>,
}

/// What a caller may change, and — the point of this type — which of those they
/// actually mentioned.
///
/// The SKU is not here: it is `READONLY` in the schema, because an invoice
/// printed last year names it. A product whose SKU was wrong is archived and a
/// new one is made, which leaves the old documents saying what they always said.
///
/// | The caller sent | `barcode` is | What happens |
/// |---|---|---|
/// | nothing | `None` | the stored value is kept |
/// | `null` | `Some(None)` | it is cleared, because they said so |
/// | a value | `Some(Some(..))` | it is replaced |
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Change {
    /// The version the caller read. Contract rule 5: no silent overwrite.
    pub version: i64,
    #[serde(default, deserialize_with = "xlarge_platform::wire::mentioned")]
    pub name: Option<String>,
    #[serde(default, deserialize_with = "xlarge_platform::wire::mentioned")]
    pub barcode: Option<Option<String>>,
    #[serde(default, deserialize_with = "xlarge_platform::wire::mentioned")]
    pub customs_code: Option<Option<String>>,
    #[serde(default, deserialize_with = "xlarge_platform::wire::mentioned")]
    pub unit: Option<String>,
    #[serde(default, deserialize_with = "xlarge_platform::wire::mentioned")]
    pub kind: Option<String>,
    /// Absent keeps it, `null` clears it, a value replaces it (rule 17).
    #[serde(default, deserialize_with = "xlarge_platform::wire::mentioned")]
    pub conversion: Option<Option<Conversion>>,
    /// The category's id. Absent keeps it, `null` clears it.
    #[serde(default, deserialize_with = "xlarge_platform::wire::mentioned")]
    pub category: Option<Option<String>>,
    /// Weight. Absent keeps it, `null` or an empty box stores zero (spec 196).
    #[serde(default, deserialize_with = "xlarge_platform::wire::mentioned_decimal")]
    pub weight: Option<Option<Decimal>>,
    /// Volume, the same way.
    #[serde(default, deserialize_with = "xlarge_platform::wire::mentioned_decimal")]
    pub volume: Option<Option<Decimal>>,
    /// This product's own income account. Absent keeps it, `null` means the
    /// category's applies again.
    #[serde(default, deserialize_with = "xlarge_platform::wire::mentioned")]
    pub income_account: Option<Option<String>>,
    #[serde(default, deserialize_with = "xlarge_platform::wire::mentioned")]
    pub expense_account: Option<Option<String>>,
    #[serde(default, deserialize_with = "xlarge_platform::wire::mentioned")]
    pub tax: Option<Option<String>>,
    /// `ordered` or `delivered` (spec 191). Absent leaves the stored policy.
    #[serde(default)]
    pub invoice_policy: Option<String>,
    /// The shop's words. Absent keeps them, `null` or a blank clears them.
    #[serde(default, deserialize_with = "xlarge_platform::wire::mentioned")]
    pub website_description: Option<Option<String>>,
    /// Picture addresses, replacing the gallery. Absent keeps it. An empty
    /// list clears it.
    #[serde(default, deserialize_with = "xlarge_platform::wire::mentioned")]
    pub website_images: Option<Vec<String>>,
    /// Alternative products, replacing the ones this product names. Absent
    /// keeps them. The other side of a link still reads it.
    #[serde(default, deserialize_with = "xlarge_platform::wire::mentioned")]
    pub alternatives: Option<Vec<String>>,
    /// Accessory products, the same way.
    #[serde(default, deserialize_with = "xlarge_platform::wire::mentioned")]
    pub accessories: Option<Vec<String>>,
}

/// A category a product can sit in, with the accounts and the tax a product
/// without its own takes.
#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct Category {
    pub id: String,
    pub name: String,
    pub income_account: Option<String>,
    pub expense_account: Option<String>,
    pub tax: Option<String>,
    /// The number a tax formula reads as `category`. Zero until set (spec 196).
    #[serde(default)]
    pub formula_code: Decimal,
    pub version: i64,
}

/// What a caller may set on a new category. An account or a tax left out is
/// none: a product in this category then has none either, until it sets its own.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewCategory {
    pub name: String,
    #[serde(default)]
    pub income_account: Option<String>,
    #[serde(default)]
    pub expense_account: Option<String>,
    #[serde(default)]
    pub tax: Option<String>,
}

/// What a caller may change on a category, and which of those they mentioned.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CategoryChange {
    pub id: String,
    pub version: i64,
    #[serde(default, deserialize_with = "xlarge_platform::wire::mentioned")]
    pub name: Option<String>,
    #[serde(default, deserialize_with = "xlarge_platform::wire::mentioned")]
    pub income_account: Option<Option<String>>,
    #[serde(default, deserialize_with = "xlarge_platform::wire::mentioned")]
    pub expense_account: Option<Option<String>>,
    #[serde(default, deserialize_with = "xlarge_platform::wire::mentioned")]
    pub tax: Option<Option<String>>,
    /// The category code a tax formula reads. Absent keeps it, `null` stores zero.
    #[serde(default, deserialize_with = "xlarge_platform::wire::mentioned_decimal")]
    pub formula_code: Option<Option<Decimal>>,
}

/// A name a product can carry. A product carries several (spec 178).
#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct Tag {
    pub id: String,
    pub name: String,
    pub archived: bool,
    pub version: i64,
}

/// What a caller may set on a new tag.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewTag {
    pub name: String,
}

/// What a caller may change on a tag, and which of those they mentioned.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TagChange {
    pub id: String,
    pub version: i64,
    #[serde(default, deserialize_with = "xlarge_platform::wire::mentioned")]
    pub name: Option<String>,
    #[serde(default)]
    pub archived: Option<bool>,
}

/// The tags a product should carry, replacing whatever it carried. The
/// product's version is the one the caller read.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProductTags {
    pub id: String,
    pub version: i64,
    pub tags: Vec<String>,
}

/// What a list may be widened to, alongside the page.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Filter {
    #[serde(default)]
    pub include_archived: bool,
}

/// One row by id.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ById {
    pub id: String,
}

/// One row, at the version the caller read it at.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct At {
    pub id: String,
    pub version: i64,
}

/// What a scanner read, or what somebody typed into the box.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Scanned {
    pub code: String,
}

/// An attribute a product may vary by — size, colour, material — with its
/// values (spec 187).
#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct Attribute {
    pub id: String,
    pub name: String,
    pub sequence: i64,
    pub archived: bool,
    pub version: i64,
    /// The values this attribute offers, in their order.
    #[serde(default)]
    pub values: Vec<AttributeValue>,
}

/// One value of one attribute: `M` of size, `Red` of colour.
#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct AttributeValue {
    pub id: String,
    /// The attribute it belongs to, as an id.
    pub attribute: String,
    pub value: String,
    pub sequence: i64,
    pub archived: bool,
    pub version: i64,
}

/// What a caller may set on a new attribute. Values left out make an attribute
/// with none, which can be given some later.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewAttribute {
    pub name: String,
    #[serde(default)]
    pub values: Vec<String>,
    #[serde(default)]
    pub sequence: Option<i64>,
}

/// One more value on an attribute that already exists.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewAttributeValue {
    pub attribute: String,
    pub value: String,
    #[serde(default)]
    pub sequence: Option<i64>,
}

/// The attributes a product varies by, in their order. Replaces the set it had.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProductAttributes {
    pub id: String,
    pub version: i64,
    pub attributes: Vec<String>,
}

/// A variant of a product: one combination of its attributes, with its own
/// code, barcode, price extra in whole kuruş and cost (spec 187). Stock will
/// count by this row's id.
#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct Variant {
    pub id: String,
    /// The product it belongs to, as an id.
    pub product: String,
    pub code: String,
    /// The folded code the list is paged by; never handed to a caller.
    #[serde(skip_serializing)]
    pub code_key: String,
    pub barcode: Option<String>,
    pub values: Vec<VariantValue>,
    /// Added to the product's price, in whole kuruş.
    pub price_extra: i64,
    /// What one of this variant costs, in whole kuruş.
    pub cost: i64,
    /// The combination with no values: the product itself.
    pub is_default: bool,
    pub archived: bool,
    pub version: i64,
}

/// One value of a variant: what it says and which attribute it belongs to.
#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct VariantValue {
    pub id: String,
    pub value: String,
    pub attribute: String,
}

/// A combination to write, or to find if it is already written.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewVariant {
    pub product: String,
    /// Left out: made from the product's SKU and the values it names.
    #[serde(default)]
    pub code: Option<String>,
    #[serde(default)]
    pub barcode: Option<String>,
    /// The attribute values this variant is, as ids.
    #[serde(default)]
    pub values: Vec<String>,
    /// In whole kuruş, added to the product's price.
    #[serde(default)]
    pub price_extra: Option<i64>,
    /// In whole kuruş.
    #[serde(default)]
    pub cost: Option<i64>,
}

/// A combination to find, or to write the first time it is used.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VariantPick {
    pub product: String,
    pub values: Vec<String>,
}

/// What a list of variants may be narrowed to.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VariantFilter {
    /// One product's variants; every product's when left out.
    #[serde(default)]
    pub product: Option<String>,
    #[serde(default)]
    pub include_archived: bool,
}
