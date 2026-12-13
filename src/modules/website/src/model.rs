//! The website records as they cross the wire (spec 179).

use serde::{Deserialize, Serialize};
use serde_json::Value;
use surrealdb::types::SurrealValue;

/// One alternate language of a page.
#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
pub struct LangHref {
    pub lang: String,
    pub href: String,
}

/// A page. The home page's slug is empty.
#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct Page {
    pub id: String,
    pub slug: String,
    pub title: String,
    pub description: Option<String>,
    pub canonical: Option<String>,
    pub hreflang: Option<Vec<LangHref>>,
    pub published: bool,
    /// Left out of the sitemap and of robots.txt.
    #[serde(default)]
    pub noindex: bool,
    pub archived: bool,
    pub version: i64,
}

/// What creating a page may set. Published stays false until an update says so.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewPage {
    pub slug: String,
    pub title: String,
}

/// What a caller may change, and which of those they actually mentioned.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PageChange {
    pub version: i64,
    #[serde(default, deserialize_with = "xlarge_platform::wire::mentioned")]
    pub slug: Option<String>,
    #[serde(default, deserialize_with = "xlarge_platform::wire::mentioned")]
    pub title: Option<String>,
    #[serde(default, deserialize_with = "xlarge_platform::wire::mentioned")]
    pub description: Option<Option<String>>,
    #[serde(default, deserialize_with = "xlarge_platform::wire::mentioned")]
    pub canonical: Option<Option<String>>,
    #[serde(default, deserialize_with = "xlarge_platform::wire::mentioned")]
    pub hreflang: Option<Option<Vec<LangHref>>>,
    #[serde(default, deserialize_with = "xlarge_platform::wire::mentioned")]
    pub published: Option<bool>,
    #[serde(default, deserialize_with = "xlarge_platform::wire::mentioned")]
    pub noindex: Option<bool>,
}

/// The DNS TXT record that proves a custom domain is this workspace's.
#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
pub struct DomainRecord {
    pub name: String,
    pub value: String,
}

/// The site itself. One row, id `site`.
#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct Site {
    pub id: String,
    pub title: String,
    pub description: Option<String>,
    pub domain: Option<String>,
    /// Whether this server saw the domain's proof. Never the caller's word.
    pub domain_verified: bool,
    /// What to publish, then save the domain again. None once it is proved.
    #[serde(default)]
    pub domain_record: Option<DomainRecord>,
    pub theme: String,
    #[serde(default)]
    pub cookies_bar: bool,
    #[serde(default)]
    pub favicon: Option<String>,
    #[serde(default)]
    pub head_code: Option<String>,
    #[serde(default)]
    pub footer_code: Option<String>,
    pub archived: bool,
    pub version: i64,
}

/// A save of the site. No version yet means the row is being created.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SiteChange {
    #[serde(default)]
    pub version: Option<i64>,
    pub title: String,
    #[serde(default, deserialize_with = "xlarge_platform::wire::mentioned")]
    pub description: Option<Option<String>>,
    #[serde(default, deserialize_with = "xlarge_platform::wire::mentioned")]
    pub domain: Option<Option<String>>,
    #[serde(default, deserialize_with = "xlarge_platform::wire::mentioned")]
    pub theme: Option<String>,
    #[serde(default, deserialize_with = "xlarge_platform::wire::mentioned")]
    pub cookies_bar: Option<bool>,
    /// A path on this site, or blank to clear it.
    #[serde(default, deserialize_with = "xlarge_platform::wire::mentioned")]
    pub favicon: Option<Option<String>>,
    #[serde(default, deserialize_with = "xlarge_platform::wire::mentioned")]
    pub head_code: Option<Option<String>>,
    #[serde(default, deserialize_with = "xlarge_platform::wire::mentioned")]
    pub footer_code: Option<Option<String>>,
}

/// One line of the menu, in the order it is shown.
#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct MenuItem {
    pub label: String,
    pub path: String,
    #[serde(default)]
    pub new_window: bool,
    #[serde(default)]
    pub mega: bool,
}

/// The menu, replaced whole.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MenuSave {
    pub items: Vec<MenuItem>,
}

/// A path that moves.
#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct Redirect {
    pub from_path: String,
    pub to_path: String,
    #[serde(default = "permanent")]
    pub permanent: bool,
    /// 301, 302, 404 or 308. Zero means the permanent flag decides.
    #[serde(default)]
    pub status: i64,
}

fn permanent() -> bool {
    true
}

/// Every redirect, replaced whole.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RedirectSave {
    pub items: Vec<Redirect>,
}

/// One block. `body` is the kind's own object: a heading's text and level,
/// rich text, an image, or an empty object for a placeholder.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BlockInput {
    pub kind: String,
    pub body: Value,
}

/// A stored block.
#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct Block {
    pub id: String,
    pub position: i64,
    pub kind: String,
    pub body: Value,
}

/// Replace a page's blocks, at the version the caller read.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BlocksSave {
    pub id: String,
    pub version: i64,
    pub blocks: Vec<BlockInput>,
}

/// What a list may be widened to.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Filter {
    #[serde(default)]
    pub include_archived: bool,
}

/// One page by id.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ById {
    pub id: String,
}

/// One page, at the version the caller read it at.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct At {
    pub id: String,
    pub version: i64,
}

/// A web category.
#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct ShopCategory {
    pub id: String,
    pub name: String,
    pub slug: String,
    /// Another category this one sits under. None is a root.
    #[serde(default)]
    pub parent: Option<String>,
    pub archived: bool,
    pub version: i64,
}

/// What creating a category may set.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewCategory {
    pub name: String,
    pub slug: String,
    /// Another live category. Omitted means a root.
    #[serde(default)]
    pub parent: Option<String>,
}

/// What a caller may change on a category, and which of those they mentioned.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CategoryChange {
    pub version: i64,
    #[serde(default, deserialize_with = "xlarge_platform::wire::mentioned")]
    pub name: Option<String>,
    #[serde(default, deserialize_with = "xlarge_platform::wire::mentioned")]
    pub slug: Option<String>,
    /// Set, or clear with null. A category under itself is refused.
    #[serde(default, deserialize_with = "xlarge_platform::wire::mentioned")]
    pub parent: Option<Option<String>>,
    #[serde(default, deserialize_with = "xlarge_platform::wire::mentioned")]
    pub archived: Option<bool>,
}

/// One category in the public tree. `href` is `/shop/category/{slug}`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CategoryNode {
    pub name: String,
    pub href: String,
    pub children: Vec<CategoryNode>,
}

/// One step above the page. `href` is none for the page the visitor is on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Crumb {
    pub name: String,
    pub href: Option<String>,
}

/// A price the catalogue list may show. `from` is a variant's lowest price.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShownPrice {
    pub kurus: i64,
    pub from: bool,
    /// Struck through when it is higher than `kurus`.
    pub compare: Option<i64>,
}

/// A product as the shop shows it. The name and the code are the product's,
/// read through the link, not copied onto this row.
#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct ShopListing {
    pub id: String,
    pub product: String,
    pub sku: String,
    pub name: String,
    pub slug: String,
    pub description: Option<String>,
    pub images: Vec<String>,
    pub category: Option<String>,
    pub category_name: Option<String>,
    pub published: bool,
    pub seo_title: Option<String>,
    pub seo_description: Option<String>,
    pub canonical: Option<String>,
    pub archived: bool,
    pub version: i64,
    /// Whole kurus. None stays off the product feed and off the product page.
    pub price_kurus: Option<i64>,
    /// `new`, `sale`, `sold_out`, or a short word. None draws nothing.
    #[serde(default)]
    pub ribbon: Option<String>,
    /// How many of the product's own unit one shop unit holds. None draws no
    /// base-unit price.
    #[serde(default)]
    pub content_qty: Option<i64>,
    /// The compare-at price, in whole kurus. None draws no struck-through price.
    #[serde(default)]
    pub compare_kurus: Option<i64>,
}

/// A price per kilogram, per litre or per piece (spec 191).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BaseUnit {
    pub kurus: i64,
    /// `kg`, `l` or `piece`.
    pub per: String,
}

/// An accessory offered when a product is added to the cart.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OptionalPick {
    pub listing: String,
    pub name: String,
}

/// The product's own shop words, pictures and neighbours (spec 191).
///
/// These are the product's, not the listing's. An empty gallery draws nothing.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ShopShowroom {
    pub description: Option<String>,
    pub images: Vec<String>,
    pub alternatives: Vec<ShopRelated>,
    pub accessories: Vec<ShopRelated>,
}

/// Another product on the shop page. `href` is set when that product has a
/// published listing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShopRelated {
    pub name: String,
    pub href: Option<String>,
}

/// One attribute on the shop list (spec 191). The name is the attribute's.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShopFilter {
    pub name: String,
    pub values: Vec<ShopFilterValue>,
}

/// One value. `href` reloads `/shop` with this value added or taken off.
/// `selected` is the value the address already names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShopFilterValue {
    pub label: String,
    pub href: String,
    pub selected: bool,
}

/// The shop picker's choice for one product that varies (spec 187).
///
/// `variant` is set when the chosen combination exists and has a price. None
/// means that combination is not for sale. `on_hand` is set only when the
/// workspace counts stock.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VariantOffer {
    pub price: Option<String>,
    pub on_hand: Option<String>,
    pub variant: Option<String>,
    pub axes: Vec<VariantAxis>,
}

/// One attribute, and a link for each of its values.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VariantAxis {
    pub name: String,
    pub values: Vec<VariantLink>,
}

/// One value. `href` reloads the product page with this value chosen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VariantLink {
    pub label: String,
    pub href: String,
    pub selected: bool,
}

/// Variants a visitor set side by side (spec 187, B20). `rows` are the
/// attribute names, in the order the columns first named them. A cell is
/// that column's value, or none when the variant has no such attribute.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ComparePage {
    pub columns: Vec<CompareColumn>,
    pub rows: Vec<String>,
}

/// One variant on the comparison page. `price` is the listing's kurus plus
/// the variant's extra, and none when that sum is not a price.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompareColumn {
    pub listing: String,
    pub variant: String,
    pub name: String,
    pub href: String,
    pub price: Option<i64>,
    pub on_hand: Option<String>,
    pub cells: Vec<Option<String>>,
}

/// What creating a listing may set. It stays unpublished until an update says so.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewListing {
    pub sku: String,
    pub slug: String,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub images: Vec<String>,
    #[serde(default)]
    pub category: Option<String>,
    #[serde(default)]
    pub seo_title: Option<String>,
    #[serde(default)]
    pub seo_description: Option<String>,
    #[serde(default)]
    pub canonical: Option<String>,
    /// Whole kurus. Omitted means the listing has no feed price.
    #[serde(default)]
    pub price_kurus: Option<i64>,
}

/// What a caller may change on a listing, and which of those they mentioned.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ListingChange {
    pub version: i64,
    #[serde(default, deserialize_with = "xlarge_platform::wire::mentioned")]
    pub slug: Option<String>,
    #[serde(default, deserialize_with = "xlarge_platform::wire::mentioned")]
    pub description: Option<Option<String>>,
    #[serde(default, deserialize_with = "xlarge_platform::wire::mentioned")]
    pub images: Option<Vec<String>>,
    #[serde(default, deserialize_with = "xlarge_platform::wire::mentioned")]
    pub category: Option<Option<String>>,
    #[serde(default, deserialize_with = "xlarge_platform::wire::mentioned")]
    pub published: Option<bool>,
    #[serde(default, deserialize_with = "xlarge_platform::wire::mentioned")]
    pub seo_title: Option<Option<String>>,
    #[serde(default, deserialize_with = "xlarge_platform::wire::mentioned")]
    pub seo_description: Option<Option<String>>,
    #[serde(default, deserialize_with = "xlarge_platform::wire::mentioned")]
    pub canonical: Option<Option<String>>,
    #[serde(default, deserialize_with = "xlarge_platform::wire::mentioned")]
    pub archived: Option<bool>,
    /// Set, or clear with null. A negative number is refused.
    #[serde(default, deserialize_with = "xlarge_platform::wire::mentioned")]
    pub price_kurus: Option<Option<i64>>,
    /// Set, or clear with null. A preset or a short word.
    #[serde(default, deserialize_with = "xlarge_platform::wire::mentioned")]
    pub ribbon: Option<Option<String>>,
    /// How many of the product's unit. Set, or clear with null.
    #[serde(default, deserialize_with = "xlarge_platform::wire::mentioned")]
    pub content_qty: Option<Option<i64>>,
    /// The compare-at price. Set, or clear with null.
    #[serde(default, deserialize_with = "xlarge_platform::wire::mentioned")]
    pub compare_kurus: Option<Option<i64>>,
}

/// A blog. Posts hang off it.
#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct Blog {
    pub id: String,
    pub name: String,
    pub slug: String,
    pub description: Option<String>,
    pub updated_at: String,
    pub archived: bool,
    pub version: i64,
}

/// What creating a blog may set.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewBlog {
    pub name: String,
    pub slug: String,
    #[serde(default)]
    pub description: Option<String>,
}

/// What a caller may change on a blog, and which of those they mentioned.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BlogChange {
    pub version: i64,
    #[serde(default, deserialize_with = "xlarge_platform::wire::mentioned")]
    pub name: Option<String>,
    #[serde(default, deserialize_with = "xlarge_platform::wire::mentioned")]
    pub slug: Option<String>,
    #[serde(default, deserialize_with = "xlarge_platform::wire::mentioned")]
    pub description: Option<Option<String>>,
    #[serde(default, deserialize_with = "xlarge_platform::wire::mentioned")]
    pub archived: Option<bool>,
}

/// A tag a post may carry.
#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct BlogTag {
    pub id: String,
    pub name: String,
    pub slug: String,
    pub archived: bool,
    pub version: i64,
}

/// What creating a tag may set.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewTag {
    pub name: String,
    pub slug: String,
}

/// What a caller may change on a tag, and which of those they mentioned.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TagChange {
    pub version: i64,
    #[serde(default, deserialize_with = "xlarge_platform::wire::mentioned")]
    pub name: Option<String>,
    #[serde(default, deserialize_with = "xlarge_platform::wire::mentioned")]
    pub slug: Option<String>,
    #[serde(default, deserialize_with = "xlarge_platform::wire::mentioned")]
    pub archived: Option<bool>,
}

/// A post. `published_at` is absent on a draft. The name and address of the
/// blog are read through the link.
#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct Post {
    pub id: String,
    pub blog: String,
    pub blog_slug: String,
    pub blog_name: String,
    pub title: String,
    pub slug: String,
    pub body: String,
    pub published_at: Option<String>,
    pub archived: bool,
    pub version: i64,
}

/// What creating a post may set. It stays a draft until a publish date is set.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewPost {
    pub blog: String,
    pub title: String,
    pub slug: String,
    pub body: String,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub published_at: Option<String>,
}

/// What a caller may change on a post, and which of those they mentioned.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PostChange {
    pub version: i64,
    #[serde(default, deserialize_with = "xlarge_platform::wire::mentioned")]
    pub title: Option<String>,
    #[serde(default, deserialize_with = "xlarge_platform::wire::mentioned")]
    pub slug: Option<String>,
    #[serde(default, deserialize_with = "xlarge_platform::wire::mentioned")]
    pub body: Option<String>,
    #[serde(default, deserialize_with = "xlarge_platform::wire::mentioned")]
    pub tags: Option<Vec<String>>,
    #[serde(default, deserialize_with = "xlarge_platform::wire::mentioned")]
    pub published_at: Option<Option<String>>,
    #[serde(default, deserialize_with = "xlarge_platform::wire::mentioned")]
    pub archived: Option<bool>,
}

/// A published post as the site shows it, with its tags and the comments a
/// visitor may read (approved ones).
#[derive(Debug, Clone)]
pub struct Article {
    pub post: Post,
    pub tags: Vec<String>,
    pub comments: Vec<Comment>,
}

/// A comment. `status` is pending, approved or rejected. The name and the
/// text are that person's.
#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct Comment {
    pub id: String,
    pub post: String,
    pub author: String,
    pub body: String,
    pub status: String,
    pub created_at: String,
    pub version: i64,
}

/// What moderating a comment may set, at the version the caller read.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CommentChange {
    pub version: i64,
    pub status: String,
}

/// One fee rule. `from_value` is grams when `kind` is weight, kurus when it
/// is amount, and zero when it is flat. `fee_kurus` is a whole number of kurus.
#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct DeliveryBand {
    pub kind: String,
    pub from_value: i64,
    pub fee_kurus: i64,
}

/// A delivery method and the fee rules the product page shows. No order.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeliveryMethod {
    pub id: String,
    pub name: String,
    pub region: Option<String>,
    pub published: bool,
    pub archived: bool,
    pub version: i64,
    pub bands: Vec<DeliveryBand>,
}

/// What creating a delivery method may set. It stays unpublished.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewDelivery {
    pub name: String,
    #[serde(default)]
    pub region: Option<String>,
    pub bands: Vec<DeliveryBand>,
}

/// What a caller may change on a delivery method, and which they mentioned.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeliveryChange {
    pub version: i64,
    #[serde(default, deserialize_with = "xlarge_platform::wire::mentioned")]
    pub name: Option<String>,
    #[serde(default, deserialize_with = "xlarge_platform::wire::mentioned")]
    pub region: Option<Option<String>>,
    #[serde(default, deserialize_with = "xlarge_platform::wire::mentioned")]
    pub published: Option<bool>,
    #[serde(default, deserialize_with = "xlarge_platform::wire::mentioned")]
    pub archived: Option<bool>,
    #[serde(default, deserialize_with = "xlarge_platform::wire::mentioned")]
    pub bands: Option<Vec<DeliveryBand>>,
}

/// A place a customer collects a product. It hangs off a delivery method.
/// The product page offers a published one. No fee lives here.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PickupPoint {
    pub id: String,
    pub method: String,
    pub method_name: String,
    pub name: String,
    pub city: String,
    pub address: String,
    pub published: bool,
    pub archived: bool,
    pub version: i64,
}

/// What creating a pickup point may set. It stays unpublished.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewPickup {
    pub method: String,
    pub name: String,
    pub city: String,
    pub address: String,
}

/// What a caller may change on a pickup point, and which they mentioned.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PickupChange {
    pub version: i64,
    #[serde(default, deserialize_with = "xlarge_platform::wire::mentioned")]
    pub name: Option<String>,
    #[serde(default, deserialize_with = "xlarge_platform::wire::mentioned")]
    pub city: Option<String>,
    #[serde(default, deserialize_with = "xlarge_platform::wire::mentioned")]
    pub address: Option<String>,
    #[serde(default, deserialize_with = "xlarge_platform::wire::mentioned")]
    pub published: Option<bool>,
    #[serde(default, deserialize_with = "xlarge_platform::wire::mentioned")]
    pub archived: Option<bool>,
}

/// What choosing a pickup point names: the product, the point and the order.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CollectChoiceInput {
    pub listing: String,
    pub point: String,
    pub order: String,
}

/// The place chosen for one order, as the product page recorded it.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CollectChoice {
    pub id: String,
    pub listing: String,
    pub point: String,
    pub order: String,
    pub name: String,
    pub city: String,
    pub address: String,
}

/// What the order screen shows. `point` is absent when nothing was chosen.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OrderCollect {
    pub chosen: bool,
    pub point: Option<PickupPoint>,
}

/// The order a screen was opened about. The order screen names the field `order`.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OfOrder {
    #[serde(alias = "id")]
    pub order: String,
}

/// Pickup points the product page may offer, and the order already chosen.
pub struct CollectOffer<'a> {
    pub points: &'a [PickupPoint],
    pub chosen: Option<&'a str>,
    pub order: &'a str,
}

/// A published listing a portal customer kept. The subject stays off the wire.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SavedWish {
    pub id: String,
    pub listing: String,
    pub slug: String,
    pub name: String,
    /// Whether this customer asked to be told when it is back (gap B19).
    pub notify: bool,
}

/// The listing a portal customer wants to keep or leave.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WishTarget {
    pub listing: String,
}

/// A forum. Questions hang off a published one.
#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct Forum {
    pub id: String,
    pub name: String,
    pub slug: String,
    pub description: Option<String>,
    pub published: bool,
    pub archived: bool,
    pub version: i64,
}

/// What creating a forum may set. It stays unpublished.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewForum {
    pub name: String,
    pub slug: String,
    #[serde(default)]
    pub description: Option<String>,
}

/// What a caller may change on a forum, and which of those they mentioned.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ForumChange {
    pub version: i64,
    #[serde(default, deserialize_with = "xlarge_platform::wire::mentioned")]
    pub name: Option<String>,
    #[serde(default, deserialize_with = "xlarge_platform::wire::mentioned")]
    pub description: Option<Option<String>>,
    #[serde(default, deserialize_with = "xlarge_platform::wire::mentioned")]
    pub published: Option<bool>,
    #[serde(default, deserialize_with = "xlarge_platform::wire::mentioned")]
    pub archived: Option<bool>,
}

/// A question. The author is the portal customer, and stays off the public page.
#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct ForumQuestion {
    pub id: String,
    pub forum: String,
    pub title: String,
    pub slug: String,
    pub body: String,
    pub author: String,
    /// At most five, each a lowercase word or hyphenated phrase (gap B25).
    #[serde(default)]
    pub tags: Vec<String>,
    pub accepted: Option<String>,
    pub hidden: bool,
    pub version: i64,
}

/// An answer. The author is the portal customer, and stays off the public page.
#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct ForumAnswer {
    pub id: String,
    pub question: String,
    pub body: String,
    pub author: String,
    pub hidden: bool,
    pub version: i64,
}

/// A portal customer asks on a forum. An empty slug is taken from the title.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Ask {
    pub forum: String,
    pub title: String,
    pub body: String,
    #[serde(default)]
    pub slug: Option<String>,
    #[serde(default)]
    pub tags: Vec<String>,
}

/// A portal customer answers a question.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Reply {
    pub question: String,
    pub body: String,
}

/// One vote. `kind` is question or answer. `direction` is 1 or -1.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ForumBallot {
    pub kind: String,
    pub target: String,
    pub direction: i64,
}

/// The vote that was stored, without the person who cast it.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CastVote {
    pub id: String,
    pub kind: String,
    pub target: String,
    pub direction: i64,
    pub score: i64,
}

/// The question's author accepts one of its answers, at the version they read.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AcceptAnswer {
    pub question: String,
    pub answer: String,
    pub version: i64,
}

/// Hide or show a question or an answer, at the version the moderator read.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModeratePost {
    pub id: String,
    pub version: i64,
    pub hidden: bool,
}

/// A published forum and the questions a visitor may read.
#[derive(Debug, Clone)]
pub struct ForumBoard {
    pub forum: Forum,
    pub questions: Vec<ForumLine>,
}

/// One question on the board: its address, its score and how many answers show.
#[derive(Debug, Clone)]
pub struct ForumLine {
    pub id: String,
    pub slug: String,
    pub title: String,
    pub tags: Vec<String>,
    pub score: i64,
    pub replies: i64,
}

/// One question and the answers a visitor may read. `mine` is the asker.
#[derive(Debug, Clone)]
pub struct ForumThread {
    pub forum_name: String,
    pub forum_slug: String,
    pub question_id: String,
    pub question_slug: String,
    pub title: String,
    pub body: String,
    pub tags: Vec<String>,
    pub score: i64,
    pub version: i64,
    pub mine: bool,
    pub answers: Vec<ForumReply>,
}

/// An answer a visitor may read.
#[derive(Debug, Clone)]
pub struct ForumReply {
    pub id: String,
    pub body: String,
    pub score: i64,
    pub accepted: bool,
}

/// A job posting. `opening` is the recruitment opening's id, as text.
#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct Posting {
    pub id: String,
    pub position: String,
    pub slug: String,
    pub description: Option<String>,
    pub opening: String,
    pub published: bool,
    pub archived: bool,
    pub version: i64,
}

/// What creating a posting may set. It stays unpublished.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewPosting {
    pub position: String,
    pub slug: String,
    #[serde(default)]
    pub description: Option<String>,
    pub opening: String,
}

/// What a caller may change on a posting, and which of those they mentioned.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PostingChange {
    pub version: i64,
    #[serde(default, deserialize_with = "xlarge_platform::wire::mentioned")]
    pub position: Option<String>,
    #[serde(default, deserialize_with = "xlarge_platform::wire::mentioned")]
    pub description: Option<Option<String>>,
    #[serde(default, deserialize_with = "xlarge_platform::wire::mentioned")]
    pub opening: Option<String>,
    #[serde(default, deserialize_with = "xlarge_platform::wire::mentioned")]
    pub published: Option<bool>,
    #[serde(default, deserialize_with = "xlarge_platform::wire::mentioned")]
    pub archived: Option<bool>,
}

/// A saved mail. The blocks are the same five a page uses.
#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct MailTemplate {
    pub id: String,
    pub name: String,
    pub language: String,
    pub theme: String,
    pub version: i64,
}

/// A saved mail and the mail-safe HTML it previews as.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MailView {
    #[serde(flatten)]
    pub template: MailTemplate,
    pub blocks: Vec<Block>,
    pub html: String,
}

/// What creating a mail may set.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewMail {
    pub name: String,
    #[serde(default)]
    pub language: String,
    #[serde(default)]
    pub theme: String,
    #[serde(default)]
    pub blocks: Vec<BlockInput>,
}

/// What a mail's change names, and only that.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct MailChange {
    pub id: String,
    pub version: i64,
    #[serde(default, deserialize_with = "xlarge_platform::wire::mentioned")]
    pub name: Option<String>,
    #[serde(default, deserialize_with = "xlarge_platform::wire::mentioned")]
    pub language: Option<String>,
    #[serde(default, deserialize_with = "xlarge_platform::wire::mentioned")]
    pub theme: Option<String>,
    #[serde(default, deserialize_with = "xlarge_platform::wire::mentioned")]
    pub blocks: Option<Vec<BlockInput>>,
}

/// One ready mail theme the block designer offers (gap B36).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MailTheme {
    pub key: String,
    pub name: String,
    pub blocks: Vec<BlockInput>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MailThemeAsk {
    #[serde(default)]
    pub language: Option<String>,
}

/// A preview that is not saved.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MailDraft {
    #[serde(default)]
    pub language: String,
    #[serde(default)]
    pub blocks: Vec<BlockInput>,
}

/// The mail-safe HTML of a draft or a saved mail.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MailHtml {
    pub html: String,
}

/// A partner the workspace chose to show on the public site (spec 178, B18).
#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct PublicPartner {
    pub id: String,
    pub name: String,
    pub slug: String,
    pub partner: Option<String>,
    pub description: Option<String>,
    pub website: Option<String>,
    pub logo: Option<String>,
    pub published: bool,
    pub version: i64,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PartnerSave {
    #[serde(default)]
    pub id: Option<String>,
    #[serde(default)]
    pub version: i64,
    pub name: String,
    pub slug: String,
    #[serde(default)]
    pub partner: Option<String>,
    #[serde(default, deserialize_with = "xlarge_platform::wire::mentioned")]
    pub description: Option<Option<String>>,
    #[serde(default, deserialize_with = "xlarge_platform::wire::mentioned")]
    pub website: Option<Option<String>>,
    #[serde(default, deserialize_with = "xlarge_platform::wire::mentioned")]
    pub logo: Option<Option<String>>,
    #[serde(default)]
    pub published: Option<bool>,
}

/// A customer's words the workspace chose to show (spec 178, B19).
#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct CustomerReference {
    pub id: String,
    pub name: String,
    pub slug: String,
    pub partner: Option<String>,
    pub quote: String,
    pub logo: Option<String>,
    pub position: i64,
    pub published: bool,
    pub version: i64,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReferenceSave {
    #[serde(default)]
    pub id: Option<String>,
    #[serde(default)]
    pub version: i64,
    pub name: String,
    pub slug: String,
    #[serde(default)]
    pub partner: Option<String>,
    pub quote: String,
    #[serde(default, deserialize_with = "xlarge_platform::wire::mentioned")]
    pub logo: Option<Option<String>>,
    #[serde(default)]
    pub position: Option<i64>,
    #[serde(default)]
    pub published: Option<bool>,
}
