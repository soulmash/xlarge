//! The shop catalogue (spec 179, gap B15). A listing points at a product.
//! The product's name and code are read through that link. A price is not
//! stored here.

use rust_decimal::Decimal;
use xlarge_module_products::published::{self as products, ShopAxis, ShopVariant};
use xlarge_platform::db::Handle;
use xlarge_platform::error::{AppError, Result};
use xlarge_platform::ids;

use crate::base;
use crate::draw;
use crate::model::{
    BaseUnit, CategoryChange, CategoryNode, Crumb, ListingChange, NewCategory, NewListing,
    OptionalPick, ShopCategory, ShopFilter, ShopListing, ShownPrice, VariantAxis, VariantLink,
    VariantOffer,
};

const CATEGORY_FIELDS: &str = "record::id(id) AS id, name, slug, IF parent = NONE THEN NONE ELSE record::id(parent) END AS parent, archived, version";

const LIST_FIELDS: &str = "record::id(id) AS id, record::id(product) AS product, product.sku AS sku, product.name AS name, slug, description, images, IF category = NONE THEN NONE ELSE record::id(category) END AS category, IF category = NONE THEN NONE ELSE category.name END AS category_name, published, seo_title, seo_description, canonical, archived, version, price_kurus, ribbon, content_qty, compare_kurus";

pub async fn create_category(handle: &Handle, input: NewCategory) -> Result<ShopCategory> {
    let name = required(&input.name, "name")?;
    let slug = shop_slug(&input.slug)?;
    let parent = match input.parent {
        Some(id) => Some(live_category(handle, &id).await?),
        None => None,
    };
    let id = ids::new_id();
    handle
        .conn()
        .query(
            "CREATE type::record('shop_category', $id) SET
                 name = $name,
                 slug = $slug,
                 parent = IF $parent = NONE THEN NONE ELSE type::record('shop_category', $parent) END",
        )
        .bind(("id", id.clone()))
        .bind(("name", name))
        .bind(("slug", slug))
        .bind(("parent", parent))
        .await
        .map_err(translate)?
        .check()
        .map_err(translate)?;
    category(handle, &id).await
}

pub async fn category(handle: &Handle, id: &str) -> Result<ShopCategory> {
    let mut response = handle
        .conn()
        .query(format!(
            "SELECT {CATEGORY_FIELDS} FROM type::record('shop_category', $id)"
        ))
        .bind(("id", id.to_string()))
        .await
        .map_err(AppError::from)?;
    let row: Option<ShopCategory> = response.take(0).map_err(AppError::from)?;
    row.ok_or_else(|| AppError::not_found("website.not_found"))
}

pub async fn update_category(
    handle: &Handle,
    id: &str,
    change: CategoryChange,
) -> Result<ShopCategory> {
    let name = change
        .name
        .as_deref()
        .map(|name| required(name, "name"))
        .transpose()?;
    let slug = change.slug.as_deref().map(shop_slug).transpose()?;
    let parent = match change.parent.clone() {
        Some(Some(raw)) => {
            let parent = live_category(handle, &raw).await?;
            refuse_cycle(handle, id, &parent).await?;
            Some(Some(parent))
        }
        Some(None) => Some(None),
        None => None,
    };
    let mut response = handle
        .conn()
        .query(format!(
            "UPDATE type::record('shop_category', $id)
             SET name = IF $set_name THEN $name ELSE name END,
                 slug = IF $set_slug THEN $slug ELSE slug END,
                 parent = IF $set_parent = false THEN parent ELSE IF $parent = NONE THEN NONE ELSE type::record('shop_category', $parent) END,
                 archived = IF $set_archived THEN $archived ELSE archived END,
                 version = version + 1
             WHERE version = $version
             RETURN {CATEGORY_FIELDS}"
        ))
        .bind(("id", id.to_string()))
        .bind(("version", change.version))
        .bind(("set_name", name.is_some()))
        .bind(("name", name.unwrap_or_default()))
        .bind(("set_slug", slug.is_some()))
        .bind(("slug", slug.unwrap_or_default()))
        .bind(("set_parent", parent.is_some()))
        .bind(("parent", parent.unwrap_or_default()))
        .bind(("set_archived", change.archived.is_some()))
        .bind(("archived", change.archived.unwrap_or(false)))
        .await
        .map_err(translate)?;
    let rows: Vec<ShopCategory> = response.take(0).map_err(translate)?;
    rows.into_iter().next().ok_or_else(|| stale(id))
}

pub async fn create_listing(handle: &Handle, input: NewListing) -> Result<ShopListing> {
    let product = xlarge_module_products::published::by_sku(handle, &input.sku)
        .await?
        .ok_or_else(|| AppError::new("website.no_such_product").on_field("sku"))?;
    let slug = shop_slug(&input.slug)?;
    let images = images_of(&input.images)?;
    let description = optional_text(input.description);
    let seo_title = optional_text(input.seo_title);
    let seo_description = optional_text(input.seo_description);
    let canonical = match optional_text(input.canonical) {
        Some(value) => Some(web_address(&value, "canonical")?),
        None => None,
    };
    let category = match input.category {
        Some(id) => Some(live_category(handle, &id).await?),
        None => None,
    };
    let price_kurus = whole_price(input.price_kurus)?;
    let id = ids::new_id();
    handle
        .conn()
        .query(
            "CREATE type::record('shop_listing', $id) SET
                 product = type::record('product', $product),
                 slug = $slug,
                 description = $description,
                 images = $images,
                 category = IF $category = NONE THEN NONE ELSE type::record('shop_category', $category) END,
                 seo_title = $seo_title,
                 seo_description = $seo_description,
                 canonical = $canonical,
                 price_kurus = $price",
        )
        .bind(("id", id.clone()))
        .bind(("product", product.id))
        .bind(("slug", slug))
        .bind(("description", description))
        .bind(("images", images))
        .bind(("category", category))
        .bind(("seo_title", seo_title))
        .bind(("seo_description", seo_description))
        .bind(("canonical", canonical))
        .bind(("price", price_kurus))
        .await
        .map_err(translate)?
        .check()
        .map_err(translate)?;
    listing(handle, &id).await
}

pub async fn listing(handle: &Handle, id: &str) -> Result<ShopListing> {
    let mut response = handle
        .conn()
        .query(format!(
            "SELECT {LIST_FIELDS} FROM type::record('shop_listing', $id)"
        ))
        .bind(("id", id.to_string()))
        .await
        .map_err(AppError::from)?;
    let row: Option<ShopListing> = response.take(0).map_err(AppError::from)?;
    row.ok_or_else(|| AppError::not_found("website.not_found"))
}

pub async fn update_listing(
    handle: &Handle,
    id: &str,
    change: ListingChange,
) -> Result<ShopListing> {
    let slug = change.slug.as_deref().map(shop_slug).transpose()?;
    let description = change.description.map(optional_text);
    let images = change
        .images
        .as_ref()
        .map(|rows| images_of(rows))
        .transpose()?;
    let seo_title = change.seo_title.clone().map(optional_text);
    let seo_description = change.seo_description.clone().map(optional_text);
    let canonical = match change.canonical.clone() {
        Some(value) => Some(match optional_text(value) {
            Some(text) => Some(web_address(&text, "canonical")?),
            None => None,
        }),
        None => None,
    };
    let category = match change.category.clone() {
        Some(Some(id)) => Some(Some(live_category(handle, &id).await?)),
        Some(None) => Some(None),
        None => None,
    };
    // Putting a listing on the public shop leaves the workspace.
    if change.published == Some(true) {
        xlarge_platform::gate::reached(xlarge_platform::gate::Gate::Outgoing)?;
    }
    let price = match change.price_kurus {
        Some(value) => Some(whole_price(value)?),
        None => None,
    };
    let ribbon = match change.ribbon.clone() {
        Some(value) => Some(ribbon_of(value)?),
        None => None,
    };
    let content = match change.content_qty {
        Some(value) => Some(base::content_qty(value)?),
        None => None,
    };
    let compare = match change.compare_kurus {
        Some(value) => Some(whole_price(value)?),
        None => None,
    };
    let mut response = handle
        .conn()
        .query(format!(
            "UPDATE type::record('shop_listing', $id)
             SET slug = IF $set_slug THEN $slug ELSE slug END,
                 description = IF $set_description THEN $description ELSE description END,
                 images = IF $set_images THEN $images ELSE images END,
                 category = IF $set_category = false THEN category ELSE IF $category = NONE THEN NONE ELSE type::record('shop_category', $category) END,
                 published = IF $set_published THEN $published ELSE published END,
                 seo_title = IF $set_seo_title THEN $seo_title ELSE seo_title END,
                 seo_description = IF $set_seo_description THEN $seo_description ELSE seo_description END,
                 canonical = IF $set_canonical THEN $canonical ELSE canonical END,
                 price_kurus = IF $set_price THEN $price ELSE price_kurus END,
                 ribbon = IF $set_ribbon THEN $ribbon ELSE ribbon END,
                 content_qty = IF $set_content THEN $content ELSE content_qty END,
                 compare_kurus = IF $set_compare THEN $compare ELSE compare_kurus END,
                 archived = IF $set_archived THEN $archived ELSE archived END,
                 version = version + 1
             WHERE version = $version
             RETURN {LIST_FIELDS}"
        ))
        .bind(("id", id.to_string()))
        .bind(("version", change.version))
        .bind(("set_slug", slug.is_some()))
        .bind(("slug", slug.unwrap_or_default()))
        .bind(("set_description", description.is_some()))
        .bind(("description", description.unwrap_or_default()))
        .bind(("set_images", images.is_some()))
        .bind(("images", images.unwrap_or_default()))
        .bind(("set_category", category.is_some()))
        .bind(("category", category.unwrap_or_default()))
        .bind(("set_published", change.published.is_some()))
        .bind(("published", change.published.unwrap_or(false)))
        .bind(("set_seo_title", seo_title.is_some()))
        .bind(("seo_title", seo_title.unwrap_or_default()))
        .bind(("set_seo_description", seo_description.is_some()))
        .bind(("seo_description", seo_description.unwrap_or_default()))
        .bind(("set_canonical", canonical.is_some()))
        .bind(("canonical", canonical.unwrap_or_default()))
        .bind(("set_archived", change.archived.is_some()))
        .bind(("archived", change.archived.unwrap_or(false)))
        .bind(("set_price", price.is_some()))
        .bind(("price", price.unwrap_or(None)))
        .bind(("set_ribbon", ribbon.is_some()))
        .bind(("ribbon", ribbon.clone().unwrap_or(None)))
        .bind(("set_content", content.is_some()))
        .bind(("content", content.unwrap_or(None)))
        .bind(("set_compare", compare.is_some()))
        .bind(("compare", compare.unwrap_or(None)))
        .await
        .map_err(translate)?;
    let rows: Vec<ShopListing> = response.take(0).map_err(translate)?;
    rows.into_iter().next().ok_or_else(|| stale(id))
}

/// Published listings, narrowed by attribute values, and the filters the list
/// can offer (spec 191).
///
/// An empty `values` is the whole catalogue. A product stays when one live
/// variant carries every named value. A product with only its default variant
/// stays until a value is named, and it adds no filter of its own. A value
/// that is not an id is ignored. The filters are built from the whole
/// catalogue, so a chosen value can be taken off again.
pub async fn search(
    handle: &Handle,
    values: &[String],
) -> Result<(Vec<ShopListing>, Vec<crate::model::ShopFilter>)> {
    let listed = catalogue(handle).await?;
    let ids: Vec<String> = listed.iter().map(|item| item.product.clone()).collect();
    let chosen = tidy_filter(values);
    let axes = products::filter_axes(handle, &ids).await?;
    let shown = if chosen.is_empty() {
        listed
    } else {
        let keep = products::carrying(handle, &ids, &chosen).await?;
        listed
            .into_iter()
            .filter(|item| keep.iter().any(|id| id == &item.product))
            .collect()
    };
    let filters = axes
        .into_iter()
        .map(|axis| crate::model::ShopFilter {
            name: axis.name,
            values: axis
                .values
                .into_iter()
                .map(|value| {
                    let selected = chosen.iter().any(|id| id == &value.id);
                    crate::model::ShopFilterValue {
                        href: filter_href(&chosen, &value.id, selected),
                        label: value.label,
                        selected,
                    }
                })
                .collect(),
        })
        .filter(|axis| !axis.values.is_empty())
        .collect();
    Ok((shown, filters))
}

fn tidy_filter(values: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    for value in values {
        let value = value.trim();
        if value.is_empty()
            || !value
                .chars()
                .all(|letter| letter.is_ascii_alphanumeric() || letter == '_' || letter == '-')
        {
            continue;
        }
        if !out.iter().any(|have| have == value) {
            out.push(value.to_string());
        }
    }
    out
}

fn filter_href(chosen: &[String], id: &str, selected: bool) -> String {
    let mut next: Vec<&str> = chosen
        .iter()
        .map(String::as_str)
        .filter(|have| *have != id)
        .collect();
    if !selected {
        next.push(id);
    }
    next.sort_unstable();
    if next.is_empty() {
        return "/shop".to_string();
    }
    let query = next
        .iter()
        .map(|one| format!("a={one}"))
        .collect::<Vec<_>>()
        .join("&");
    format!("/shop?{query}")
}

/// Published listings, in address order. A draft and an archived row are absent.
pub async fn catalogue(handle: &Handle) -> Result<Vec<ShopListing>> {
    let mut response = handle
        .conn()
        .query(format!(
            "SELECT {LIST_FIELDS} FROM shop_listing
             WHERE published = true AND archived = false
             ORDER BY slug"
        ))
        .await
        .map_err(AppError::from)?;
    response.take(0).map_err(AppError::from)
}

/// One published listing by its address. A draft is absent.
pub async fn offering(handle: &Handle, slug: &str) -> Result<Option<ShopListing>> {
    let mut response = handle
        .conn()
        .query(format!(
            "SELECT {LIST_FIELDS} FROM shop_listing
             WHERE slug_key = fn::fold_key($slug) AND published = true AND archived = false
             LIMIT 1"
        ))
        .bind(("slug", slug.to_string()))
        .await
        .map_err(AppError::from)?;
    let rows: Vec<ShopListing> = response.take(0).map_err(AppError::from)?;
    Ok(rows.into_iter().next())
}

/// The product's website description, gallery and neighbours, for its page.
///
/// A neighbour links to its published listing when it has one. An empty
/// gallery is an empty list. A missing product is an empty showroom: the
/// page already decided the listing is there.
pub async fn public_showroom(handle: &Handle, product: &str) -> Result<crate::model::ShopShowroom> {
    let Some(shown) = xlarge_module_products::published::showroom(handle, product).await? else {
        return Ok(crate::model::ShopShowroom::default());
    };
    Ok(crate::model::ShopShowroom {
        description: shown.description,
        images: shown.images,
        alternatives: shop_links(handle, shown.alternatives).await?,
        accessories: shop_links(handle, shown.accessories).await?,
    })
}

async fn shop_links(
    handle: &Handle,
    products: Vec<xlarge_module_products::published::ProductRef>,
) -> Result<Vec<crate::model::ShopRelated>> {
    let mut out = Vec::new();
    for product in products {
        out.push(crate::model::ShopRelated {
            name: product.name,
            href: published_path(handle, &product.id).await?,
        });
    }
    Ok(out)
}

async fn published_path(handle: &Handle, product: &str) -> Result<Option<String>> {
    let mut response = handle
        .conn()
        .query(
            "SELECT VALUE slug FROM shop_listing
             WHERE product = type::record('product', $product)
               AND published = true AND archived = false
             LIMIT 1",
        )
        .bind(("product", product.to_string()))
        .await
        .map_err(AppError::from)?;
    let rows: Vec<String> = response.take(0).map_err(AppError::from)?;
    Ok(rows.into_iter().next().map(|slug| format!("/shop/{slug}")))
}

/// The attribute picker for one listing (spec 187).
///
/// None when the product does not vary: the page stays as it is today. The
/// first real variant is chosen until the visitor picks a value. A value
/// replaces the choice on its own attribute. Price is the listing's kurus
/// plus the variant's extra. Stock, when the workspace has it, is that
/// variant's on hand. A combination with no variant is not for sale, and the
/// shop does not create one.
pub async fn variant_offer(
    handle: &Handle,
    item: &ShopListing,
    chosen: &[String],
    stock: bool,
) -> Result<Option<VariantOffer>> {
    let Some((axes, variants)) = products::for_shop(handle, &item.product).await? else {
        return Ok(None);
    };
    let selected = selection(&axes, &variants, chosen);
    let found = variants
        .iter()
        .find(|variant| !variant.is_default && same_values(&variant.values, &selected));
    let (price, variant_id) = match found {
        Some(variant) => priced(item.price_kurus, variant.price_extra)
            .map(|text| (Some(text), Some(variant.id.clone())))
            .unwrap_or((None, None)),
        None => (None, None),
    };
    let on_hand = match (stock, found) {
        (true, Some(variant)) => {
            let qty = xlarge_module_stock::published::on_hand_of(
                handle,
                &item.product,
                &variant.id,
                variant.is_default,
            )
            .await?;
            Some(shelf(qty))
        }
        _ => None,
    };
    let links = axes
        .iter()
        .enumerate()
        .map(|(index, axis)| VariantAxis {
            name: axis.name.clone(),
            values: axis
                .values
                .iter()
                .map(|value| {
                    let mut next = selected.clone();
                    next[index] = value.id.clone();
                    VariantLink {
                        label: value.label.clone(),
                        href: choice_href(&item.slug, &next),
                        selected: value.id == selected[index],
                    }
                })
                .collect(),
        })
        .collect();
    Ok(Some(VariantOffer {
        price,
        on_hand,
        variant: variant_id,
        axes: links,
    }))
}

fn selection(axes: &[ShopAxis], variants: &[ShopVariant], chosen: &[String]) -> Vec<String> {
    let mut selected: Vec<String> = axes.iter().map(|axis| axis.values[0].id.clone()).collect();
    if let Some(first) = variants.iter().find(|variant| !variant.is_default) {
        for (index, axis) in axes.iter().enumerate() {
            if let Some(id) = first
                .values
                .iter()
                .find(|id| axis.values.iter().any(|value| value.id == **id))
            {
                selected[index] = id.clone();
            }
        }
    }
    for asked in chosen {
        let asked = asked.trim();
        if asked.is_empty() {
            continue;
        }
        if let Some(index) = axes
            .iter()
            .position(|axis| axis.values.iter().any(|value| value.id == asked))
        {
            selected[index] = asked.to_string();
        }
    }
    selected
}

fn same_values(left: &[String], right: &[String]) -> bool {
    if left.len() != right.len() {
        return false;
    }
    let mut left: Vec<&str> = left.iter().map(String::as_str).collect();
    let mut right: Vec<&str> = right.iter().map(String::as_str).collect();
    left.sort_unstable();
    right.sort_unstable();
    left == right
}

fn priced(base: Option<i64>, extra: i64) -> Option<String> {
    let base = base.filter(|price| *price > 0)?;
    let unit = base.checked_add(extra)?;
    (unit > 0).then(|| draw::lira(unit))
}

fn shelf(qty: Decimal) -> String {
    qty.normalize().to_string()
}

fn choice_href(slug: &str, values: &[String]) -> String {
    let query = values
        .iter()
        .map(|id| format!("a={id}"))
        .collect::<Vec<_>>()
        .join("&");
    format!("/shop/{slug}?{query}")
}

/// The listing price, or a variant's lowest price marked `from`.
///
/// No price when the listing has none or it is nought. A product that does
/// not vary shows its listing price. A product that varies shows the lowest
/// positive (listing + extra) of its live non-default variants, with `from`.
/// When none of those is a price, the listing price stands without `from`.
pub async fn shown_price(handle: &Handle, item: &ShopListing) -> Result<Option<ShownPrice>> {
    let Some(base) = item.price_kurus.filter(|price| *price > 0) else {
        return Ok(None);
    };
    let Some((_, variants)) = products::for_shop(handle, &item.product).await? else {
        return Ok(Some(ShownPrice {
            kurus: base,
            from: false,
            compare: item.compare_kurus,
        }));
    };
    let mut lowest: Option<i64> = None;
    for variant in variants {
        if variant.is_default {
            continue;
        }
        let Some(unit) = base.checked_add(variant.price_extra) else {
            continue;
        };
        if unit <= 0 {
            continue;
        }
        lowest = Some(lowest.map_or(unit, |have| have.min(unit)));
    }
    match lowest {
        Some(kurus) => Ok(Some(ShownPrice {
            kurus,
            from: true,
            compare: item.compare_kurus,
        })),
        None => Ok(Some(ShownPrice {
            kurus: base,
            from: false,
            compare: item.compare_kurus,
        })),
    }
}

/// One price per listing, in the same order. A gap is a listing with no price.
pub async fn shown_prices(
    handle: &Handle,
    items: &[ShopListing],
) -> Result<Vec<Option<ShownPrice>>> {
    let mut out = Vec::with_capacity(items.len());
    for item in items {
        out.push(shown_price(handle, item).await?);
    }
    Ok(out)
}

/// Live categories, in address order. An archived row is absent.
pub async fn live_categories(handle: &Handle) -> Result<Vec<ShopCategory>> {
    let mut response = handle
        .conn()
        .query(format!(
            "SELECT {CATEGORY_FIELDS} FROM shop_category
             WHERE archived = false
             ORDER BY slug"
        ))
        .await
        .map_err(AppError::from)?;
    response.take(0).map_err(AppError::from)
}

/// The public tree. A category whose parent is missing or archived is a root.
pub fn arrange(rows: &[ShopCategory]) -> Vec<CategoryNode> {
    fn place(rows: &[ShopCategory], parent: Option<&str>) -> Vec<CategoryNode> {
        let mut out = Vec::new();
        for row in rows {
            if parent_of(rows, row) != parent {
                continue;
            }
            out.push(CategoryNode {
                name: row.name.clone(),
                href: format!("/shop/category/{}", row.slug),
                children: place(rows, Some(row.id.as_str())),
            });
        }
        out
    }
    place(rows, None)
}

fn parent_of<'a>(rows: &'a [ShopCategory], row: &'a ShopCategory) -> Option<&'a str> {
    row.parent
        .as_deref()
        .filter(|id| rows.iter().any(|have| have.id == *id))
}

/// The category tree the shop list draws.
pub async fn category_tree(handle: &Handle) -> Result<Vec<CategoryNode>> {
    Ok(arrange(&live_categories(handle).await?))
}

/// One published category, the products in it and under it, and the crumbs.
pub struct CategoryBrowse {
    pub name: String,
    pub crumbs: Vec<Crumb>,
    pub items: Vec<ShopListing>,
}

/// The category page. None when the address is not a live category.
pub async fn browse_category(handle: &Handle, slug: &str) -> Result<Option<CategoryBrowse>> {
    let rows = live_categories(handle).await?;
    let Some(found) = rows.iter().find(|row| row.slug == slug) else {
        return Ok(None);
    };
    let ids = family(&rows, &found.id);
    let items = catalogue(handle)
        .await?
        .into_iter()
        .filter(|item| {
            item.category
                .as_ref()
                .is_some_and(|id| ids.iter().any(|have| have == id))
        })
        .collect();
    Ok(Some(CategoryBrowse {
        name: found.name.clone(),
        crumbs: crumbs_of(&rows, &found.id, false),
        items,
    }))
}

/// Shop crumbs for a product: ancestors and its category, each a link.
/// Empty when the listing has no live category.
pub async fn product_crumbs(handle: &Handle, category: Option<&str>) -> Result<Vec<Crumb>> {
    let Some(id) = category else {
        return Ok(Vec::new());
    };
    let rows = live_categories(handle).await?;
    if !rows.iter().any(|row| row.id == id) {
        return Ok(Vec::new());
    }
    Ok(crumbs_of(&rows, id, true))
}

fn family(rows: &[ShopCategory], id: &str) -> Vec<String> {
    let mut out = vec![id.to_string()];
    let mut index = 0;
    while index < out.len() {
        let current = out[index].clone();
        for row in rows {
            if row.parent.as_deref() == Some(current.as_str())
                && !out.iter().any(|have| have == &row.id)
            {
                out.push(row.id.clone());
            }
        }
        index += 1;
        if index > 64 {
            break;
        }
    }
    out
}

fn crumbs_of(rows: &[ShopCategory], id: &str, link_self: bool) -> Vec<Crumb> {
    let mut chain: Vec<&ShopCategory> = Vec::new();
    let mut cursor = Some(id.to_string());
    let mut guard = 0;
    while let Some(current) = cursor {
        let Some(row) = rows.iter().find(|row| row.id == current) else {
            break;
        };
        chain.push(row);
        cursor = row.parent.clone();
        guard += 1;
        if guard > 32 {
            break;
        }
    }
    chain.reverse();
    let last = chain.len();
    chain
        .into_iter()
        .enumerate()
        .map(|(index, row)| {
            let here = index + 1 == last;
            Crumb {
                name: row.name.clone(),
                href: if here && !link_self {
                    None
                } else {
                    Some(format!("/shop/category/{}", row.slug))
                },
            }
        })
        .collect()
}

/// `/shop`, each live category, then each published listing.
pub async fn public_paths(handle: &Handle) -> Result<Vec<String>> {
    let mut response = handle
        .conn()
        .query(
            "SELECT VALUE slug FROM shop_listing
             WHERE published = true AND archived = false
             ORDER BY slug",
        )
        .await
        .map_err(AppError::from)?;
    let slugs: Vec<String> = response.take(0).map_err(AppError::from)?;
    let mut paths = vec!["/shop".to_string()];
    for row in live_categories(handle).await? {
        paths.push(format!("/shop/category/{}", row.slug));
    }
    for slug in slugs {
        paths.push(format!("/shop/{slug}"));
    }
    Ok(paths)
}

/// The site's theme, or the default when nobody has saved one.
pub async fn theme(handle: &Handle) -> Result<String> {
    let mut response = handle
        .conn()
        .query("SELECT VALUE theme FROM type::record('site', 'site') WHERE archived = false")
        .await
        .map_err(AppError::from)?;
    let themes: Vec<String> = response.take(0).map_err(AppError::from)?;
    Ok(themes
        .into_iter()
        .next()
        .unwrap_or_else(|| "default".into()))
}

async fn live_category(handle: &Handle, id: &str) -> Result<String> {
    let mut response = handle
        .conn()
        .query(
            "SELECT VALUE record::id(id) FROM type::record('shop_category', $id)
             WHERE archived = false",
        )
        .bind(("id", id.to_string()))
        .await
        .map_err(AppError::from)?;
    let found: Vec<String> = response.take(0).map_err(AppError::from)?;
    found
        .into_iter()
        .next()
        .ok_or_else(|| AppError::new("website.no_such_category").on_field("category"))
}

fn required(raw: &str, field: &str) -> Result<String> {
    let text = raw.trim().to_string();
    if text.is_empty() {
        return Err(AppError::new("website.blank").on_field(field));
    }
    Ok(text)
}

fn optional_text(value: Option<String>) -> Option<String> {
    value.and_then(|text| {
        let text = text.trim().to_string();
        if text.is_empty() { None } else { Some(text) }
    })
}

fn shop_slug(raw: &str) -> Result<String> {
    let slug = raw.trim().to_ascii_lowercase();
    let ok = !slug.is_empty()
        && !slug.starts_with('-')
        && !slug.ends_with('-')
        && !slug.contains("--")
        && slug
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-');
    if ok {
        Ok(slug)
    } else {
        Err(AppError::new("website.bad_slug").on_field("slug"))
    }
}

/// An address the page may request: http, https, or a path on this site.
fn web_address(raw: &str, field: &str) -> Result<String> {
    let text = raw.trim().to_string();
    let ok = text.starts_with("https://")
        || text.starts_with("http://")
        || (text.starts_with('/') && !text.starts_with("//"));
    if ok {
        Ok(text)
    } else {
        let code = if field == "canonical" {
            "website.bad_canonical"
        } else {
            "website.bad_image"
        };
        Err(AppError::new(code).on_field(field))
    }
}

fn images_of(raw: &[String]) -> Result<Vec<String>> {
    let mut images = Vec::new();
    for src in raw {
        if src.trim().is_empty() {
            continue;
        }
        images.push(web_address(src, "images")?);
    }
    Ok(images)
}

fn whole_price(raw: Option<i64>) -> Result<Option<i64>> {
    if raw.is_some_and(|value| value < 0) {
        return Err(AppError::new("website.bad_price").on_field("price"));
    }
    Ok(raw)
}

/// `new`, `sale`, `sold_out`, or a word of letters, digits, spaces and hyphens.
fn ribbon_of(raw: Option<String>) -> Result<Option<String>> {
    let Some(text) = optional_text(raw) else {
        return Ok(None);
    };
    if matches!(text.as_str(), "new" | "sale" | "sold_out") {
        return Ok(Some(text));
    }
    let ok = text.chars().count() <= 40
        && text.len() <= 40
        && text
            .chars()
            .all(|letter| letter.is_alphanumeric() || letter == ' ' || letter == '-');
    if ok {
        Ok(Some(text))
    } else {
        Err(AppError::new("website.bad_ribbon").on_field("ribbon"))
    }
}

/// Walking up from `parent` must not meet `id`.
async fn refuse_cycle(handle: &Handle, id: &str, parent: &str) -> Result<()> {
    let mut cursor = Some(parent.to_string());
    let mut guard = 0;
    while let Some(current) = cursor {
        if current == id {
            return Err(AppError::new("website.category_cycle").on_field("parent"));
        }
        cursor = parent_id(handle, &current).await?;
        guard += 1;
        if guard > 32 {
            return Err(AppError::new("website.category_cycle").on_field("parent"));
        }
    }
    Ok(())
}

async fn parent_id(handle: &Handle, id: &str) -> Result<Option<String>> {
    let mut response = handle
        .conn()
        .query(
            "SELECT VALUE IF parent = NONE THEN NONE ELSE record::id(parent) END
             FROM type::record('shop_category', $id)",
        )
        .bind(("id", id.to_string()))
        .await
        .map_err(AppError::from)?;
    let found: Vec<Option<String>> = response.take(0).map_err(AppError::from)?;
    Ok(found.into_iter().next().flatten())
}

fn stale(id: &str) -> AppError {
    AppError::new("website.stale")
        .with("id", id)
        .on_field("version")
}

/// `view` is `list` or `grid`. `sort` is `name`, `price_asc`, `price_desc`
/// or `newest`. Anything else is the default: a list, by name.
pub fn catalogue_choice(query: &str) -> (&'static str, &'static str) {
    let mut view = "list";
    let mut sort = "name";
    for pair in query.split('&') {
        let Some((key, value)) = pair.split_once('=') else {
            continue;
        };
        let value = value.trim();
        if key == "view" && value == "grid" {
            view = "grid";
        }
        if key == "sort" {
            sort = match value {
                "price_asc" => "price_asc",
                "price_desc" => "price_desc",
                "newest" => "newest",
                "name" => "name",
                _ => sort,
            };
        }
    }
    (view, sort)
}

/// The address of a catalogue page. The default view and the default sort
/// are left off, so a bare `/shop` stays bare.
pub fn catalogue_href(path: &str, attributes: &[String], view: &str, sort: &str) -> String {
    let mut parts: Vec<String> = attributes
        .iter()
        .filter(|value| !value.is_empty())
        .map(|value| format!("a={value}"))
        .collect();
    parts.sort();
    if view == "grid" {
        parts.push("view=grid".to_string());
    }
    if matches!(sort, "price_asc" | "price_desc" | "newest") {
        parts.push(format!("sort={sort}"));
    }
    if parts.is_empty() {
        path.to_string()
    } else {
        format!("{path}?{}", parts.join("&"))
    }
}

/// Keep the attribute choices on `href` and stamp the view and the sort.
pub fn with_choice(href: &str, view: &str, sort: &str) -> String {
    let (path, query) = href.split_once('?').unwrap_or((href, ""));
    let mut attributes = Vec::new();
    for pair in query.split('&') {
        let Some((key, value)) = pair.split_once('=') else {
            continue;
        };
        if key == "a" && !value.is_empty() {
            attributes.push(value.to_string());
        }
    }
    catalogue_href(path, &attributes, view, sort)
}

/// Filter links that keep the visitor's view and sort.
pub fn stamp_filters(filters: &[ShopFilter], view: &str, sort: &str) -> Vec<ShopFilter> {
    filters
        .iter()
        .map(|axis| ShopFilter {
            name: axis.name.clone(),
            values: axis
                .values
                .iter()
                .map(|value| crate::model::ShopFilterValue {
                    label: value.label.clone(),
                    href: with_choice(&value.href, view, sort),
                    selected: value.selected,
                })
                .collect(),
        })
        .collect()
}

/// The category tree, with the view and the sort on each link when they are
/// not the default. The plain tree's addresses stay `/shop/category/{slug}`.
pub async fn category_links(handle: &Handle, view: &str, sort: &str) -> Result<Vec<CategoryNode>> {
    let mut tree = category_tree(handle).await?;
    stamp_tree(&mut tree, view, sort);
    Ok(tree)
}

fn stamp_tree(nodes: &mut [CategoryNode], view: &str, sort: &str) {
    for node in nodes {
        node.href = with_choice(&node.href, view, sort);
        stamp_tree(&mut node.children, view, sort);
    }
}

/// Sort listings. A missing price sorts last. Newest is the listing id,
/// which is a ULID, so a later id is a later row.
pub fn order_catalogue(
    items: Vec<ShopListing>,
    prices: Vec<Option<ShownPrice>>,
    sort: &str,
) -> (Vec<ShopListing>, Vec<Option<ShownPrice>>) {
    let mut rows: Vec<(ShopListing, Option<ShownPrice>)> = items
        .into_iter()
        .enumerate()
        .map(|(index, item)| {
            let price = prices.get(index).cloned().flatten();
            (item, price)
        })
        .collect();
    rows.sort_by(|left, right| match sort {
        "price_asc" => price_order(&left.1, &right.1, false).then_with(|| name_order(left, right)),
        "price_desc" => price_order(&left.1, &right.1, true).then_with(|| name_order(left, right)),
        "newest" => right.0.id.cmp(&left.0.id),
        _ => name_order(left, right),
    });
    let mut items = Vec::new();
    let mut prices_out = Vec::new();
    for (item, price) in rows {
        items.push(item);
        prices_out.push(price);
    }
    (items, prices_out)
}

fn name_order(
    left: &(ShopListing, Option<ShownPrice>),
    right: &(ShopListing, Option<ShownPrice>),
) -> std::cmp::Ordering {
    left.0
        .name
        .cmp(&right.0.name)
        .then_with(|| left.0.slug.cmp(&right.0.slug))
}

fn price_order(
    left: &Option<ShownPrice>,
    right: &Option<ShownPrice>,
    desc: bool,
) -> std::cmp::Ordering {
    match (left, right) {
        (None, None) => std::cmp::Ordering::Equal,
        (None, Some(_)) => std::cmp::Ordering::Greater,
        (Some(_), None) => std::cmp::Ordering::Less,
        (Some(left), Some(right)) => {
            if desc {
                right.kurus.cmp(&left.kurus)
            } else {
                left.kurus.cmp(&right.kurus)
            }
        }
    }
}

/// One base-unit price per listing, in the same order. None when the listing
/// has no selling price or no content quantity.
pub async fn base_units(
    handle: &Handle,
    items: &[ShopListing],
    prices: &[Option<ShownPrice>],
) -> Result<Vec<Option<BaseUnit>>> {
    let mut out = Vec::with_capacity(items.len());
    for (index, item) in items.iter().enumerate() {
        let kurus = prices
            .get(index)
            .and_then(|price| price.as_ref())
            .map(|price| price.kurus);
        let unit = match kurus {
            Some(kurus) => base::of_product(handle, &item.product, kurus, item.content_qty).await?,
            None => None,
        };
        out.push(unit);
    }
    Ok(out)
}

/// The kurus the product page is showing. A variant uses its own price. A
/// combination that is not for sale has none. The page does not print this
/// number; a base-unit line is the only price it may add.
pub fn page_kurus(item: &ShopListing, offer: Option<&VariantOffer>) -> Option<i64> {
    if let Some(offer) = offer {
        offer.variant.as_ref()?;
        return offer.price.as_deref().and_then(kurus_of_shown);
    }
    item.price_kurus.filter(|price| *price > 0)
}

fn kurus_of_shown(text: &str) -> Option<i64> {
    let text = text.trim().strip_suffix(" TRY")?;
    let (whole, frac) = text.split_once('.')?;
    if frac.len() != 2 {
        return None;
    }
    let whole: i64 = whole.parse().ok()?;
    let frac: i64 = frac.parse().ok()?;
    whole.checked_mul(100)?.checked_add(frac)
}

/// Accessories with a published listing, offered when this product is added.
/// An alternative stays on the product page. A product with none is today's
/// add-to-cart.
pub async fn optional_picks(handle: &Handle, listing_id: &str) -> Result<Vec<OptionalPick>> {
    let item = listing(handle, listing_id).await?;
    let Some(shown) = products::showroom(handle, &item.product).await? else {
        return Ok(Vec::new());
    };
    let mut out = Vec::new();
    for product in shown.accessories {
        if let Some(pick) = published_pick(handle, &product.id, &product.name).await? {
            out.push(pick);
        }
    }
    Ok(out)
}

async fn published_pick(
    handle: &Handle,
    product: &str,
    name: &str,
) -> Result<Option<OptionalPick>> {
    let mut response = handle
        .conn()
        .query(
            "SELECT VALUE record::id(id) FROM shop_listing
             WHERE product = type::record('product', $product)
               AND published = true AND archived = false
             LIMIT 1",
        )
        .bind(("product", product.to_string()))
        .await
        .map_err(AppError::from)?;
    let rows: Vec<String> = response.take(0).map_err(AppError::from)?;
    Ok(rows.into_iter().next().map(|id| OptionalPick {
        listing: id,
        name: name.to_string(),
    }))
}

fn translate(err: surrealdb::Error) -> AppError {
    let mapped = AppError::from(err);
    if mapped.code == "db.duplicate" {
        let index = mapped.params.get("index").map(String::as_str);
        if index == Some("shop_listing_product") {
            return AppError::conflict("website.product_listed").on_field("sku");
        }
        if index == Some("shop_listing_slug") || index == Some("shop_category_slug") {
            return AppError::conflict("website.address_taken").on_field("slug");
        }
    }
    mapped
}
