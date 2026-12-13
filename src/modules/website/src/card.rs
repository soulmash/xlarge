//! A shareable card for a published product or post (spec 179, gap B39).
//!
//! The workspace has no rasterizer of its own, so the card is SVG. It names
//! the product or the post and nothing of its price.

use xlarge_platform::db::Handle;
use xlarge_platform::error::{AppError, Result};

use crate::blog;
use crate::draw;
use crate::shop;

const MOST: usize = 80;

/// The card. `kind` is `product` or `post`. Text is escaped and clipped.
pub fn svg(language: &str, kind: &str, title: &str, line: &str) -> String {
    let label = draw::word(
        language,
        if kind == "post" {
            "website.card.post"
        } else {
            "website.card.product"
        },
    );
    let label = xml(&label);
    let title = xml(&clip(title));
    let line = xml(&clip(line));
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\
<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"1200\" height=\"630\" viewBox=\"0 0 1200 630\" role=\"img\">\
<rect width=\"1200\" height=\"630\" fill=\"#fafaf9\"/>\
<text x=\"80\" y=\"180\" fill=\"#0f766e\" font-size=\"28\" font-family=\"ui-sans-serif,sans-serif\">{label}</text>\
<text x=\"80\" y=\"280\" fill=\"#1c1917\" font-size=\"64\" font-family=\"ui-sans-serif,sans-serif\">{title}</text>\
<text x=\"80\" y=\"380\" fill=\"#44403c\" font-size=\"32\" font-family=\"ui-sans-serif,sans-serif\">{line}</text>\
</svg>"
    )
}

/// The card of a published listing. A draft is absent. The price is not drawn.
pub async fn for_listing(handle: &Handle, slug: &str, language: &str) -> Result<String> {
    let Some(item) = shop::offering(handle, slug).await? else {
        return Err(AppError::new("website.not_found"));
    };
    let line = item.description.unwrap_or_default();
    Ok(svg(language, "product", &item.name, &line))
}

/// The card of a published post. A draft is absent.
pub async fn for_post(handle: &Handle, blog: &str, slug: &str, language: &str) -> Result<String> {
    let Some(article) = blog::article(handle, blog, slug).await? else {
        return Err(AppError::new("website.not_found"));
    };
    Ok(svg(
        language,
        "post",
        &article.post.title,
        &article.post.blog_name,
    ))
}

fn clip(text: &str) -> String {
    let text = text.trim();
    if text.chars().count() <= MOST {
        return text.to_string();
    }
    let mut out: String = text.chars().take(MOST).collect();
    out.push('…');
    out
}

fn xml(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}
