//! The same blocks as a page, as mail-safe HTML.

use maud::{DOCTYPE, Markup, PreEscaped, html};
use serde_json::Value;

use crate::model::{Block, BlockInput};

use super::shared::{image_src, level_of, text_of, word};

/// The same blocks as a page, as mail-safe HTML. Styles are inline. There is
/// no script, no stylesheet and no form: a form block is its heading, and a
/// product grid is the same note the page shows.
pub fn mail_document(language: &str, blocks: &[BlockInput]) -> String {
    let language = match language {
        "tr" | "de" => language,
        _ => "en",
    };
    let rows: Vec<Block> = blocks
        .iter()
        .enumerate()
        .map(|(index, block)| Block {
            id: index.to_string(),
            position: index as i64,
            kind: block.kind.clone(),
            body: block.body.clone(),
        })
        .collect();
    html! {
        (DOCTYPE)
        html lang=(language) {
            body style="margin:0;background:#fafaf9;color:#1c1917;font-family:ui-sans-serif,sans-serif;line-height:1.5" {
                table role="presentation" width="100%" cellpadding="0" cellspacing="0" border="0" {
                    tr {
                        td align="center" {
                            table role="presentation" width="600" cellpadding="0" cellspacing="0" border="0" style="width:100%;max-width:600px" {
                                tr {
                                    td style="padding:24px" {
                                        @for block in &rows {
                                            (mail_block(block, language))
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    .into_string()
}

fn mail_block(block: &Block, language: &str) -> Markup {
    match block.kind.as_str() {
        "heading" => mail_heading(&block.body),
        "richText" => {
            let clean = ammonia::clean(text_of(&block.body, "html"));
            html! { div style="margin:0 0 16px" { (PreEscaped(clean)) } }
        }
        "image" => mail_image(&block.body),
        "productGrid" => html! {
            p style="margin:0 0 16px" { (word(language, "website.block.products")) }
        },
        "form" => html! {
            p style="margin:0 0 16px" { (word(language, "website.block.form")) }
        },
        "subscribe" => html! {
            p style="margin:0 0 16px" { (word(language, "website.block.subscribe")) }
        },
        _ => html! {},
    }
}

fn mail_heading(body: &Value) -> Markup {
    let text = text_of(body, "text");
    let style = "margin:0 0 12px;font-weight:600";
    match level_of(body) {
        1 => html! { h1 style=(style) { (text) } },
        3 => html! { h3 style=(style) { (text) } },
        _ => html! { h2 style=(style) { (text) } },
    }
}

fn mail_image(body: &Value) -> Markup {
    let Some(src) = image_src(text_of(body, "src")) else {
        return html! {};
    };
    let alt = text_of(body, "alt");
    html! {
        img src=(src) alt=(alt) width="552" style="display:block;max-width:100%;height:auto;border:0";
    }
}
