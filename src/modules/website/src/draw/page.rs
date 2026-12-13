//! A stored page as HTML: its chrome, its blocks, the contact and newsletter
//! forms, and the cookies bar.

use maud::{DOCTYPE, Markup, PreEscaped, html};
use serde_json::Value;

use crate::model::Block;
use crate::published::Shown;

use super::shared::{
    BASE, FACE, frame, image_src, level_of, text_of, theme_name, theme_vars, word,
};

/// The page a visitor reads. `language` is `en`, `tr` or `de`. A form block
/// draws the contact form, and `puzzle` is the sum that form asks.
pub fn page(shown: &Shown, language: &str, puzzle: Option<&crate::captcha::Puzzle>) -> String {
    page_chrome(shown, language, puzzle, None)
}

/// The same page with a favicon, head and footer code, a menu and a cookies
/// bar. `None` is [`page`].
pub fn page_chrome(
    shown: &Shown,
    language: &str,
    puzzle: Option<&crate::captcha::Puzzle>,
    chrome: Option<&crate::parity::SiteChrome<'_>>,
) -> String {
    let theme = theme_name(&shown.theme);
    let css = format!("{}{}{}", FACE, theme_vars(theme), BASE);
    let language = match language {
        "tr" | "de" => language,
        _ => "en",
    };
    let source = crate::published::path_of(&shown.page.slug);
    html! {
        (DOCTYPE)
        html lang=(language) data-theme=(theme) {
            head {
                meta charset="utf-8";
                title { (shown.page.title) }
                @if let Some(description) = &shown.page.description {
                    meta name="description" content=(description);
                }
                @if let Some(canonical) = &shown.page.canonical {
                    link rel="canonical" href=(canonical);
                }
                @if let Some(alternates) = &shown.page.hreflang {
                    @for alternate in alternates {
                        link rel="alternate" hreflang=(alternate.lang) href=(alternate.href);
                    }
                }
                @for code in crate::published::LANGUAGES {
                    link rel="alternate" hreflang=(code) href=(crate::published::language_path(code, &shown.page.slug));
                }
                @if shown.page.noindex {
                    meta name="robots" content="noindex";
                }
                @if let Some(chrome) = chrome {
                    @if let Some(icon) = chrome.favicon {
                        link rel="icon" href=(icon);
                    }
                    @if let Some(head) = chrome.head {
                        (PreEscaped(head.to_string()))
                    }
                }
                style { (PreEscaped(css)) }
            }
            body {
                main {
                    @if let Some(chrome) = chrome {
                        @if !chrome.menu.is_empty() {
                            nav {
                                @for item in chrome.menu {
                                    @if item.mega {
                                        a class="mega" href=(item.path) target=(if item.new_window { "_blank" } else { "_self" }) rel="noopener" { (item.label) }
                                        " "
                                    } @else if item.new_window {
                                        a href=(item.path) target="_blank" rel="noopener" { (item.label) }
                                        " "
                                    } @else {
                                        a href=(item.path) { (item.label) }
                                        " "
                                    }
                                }
                            }
                        }
                    }
                    @for block in &shown.blocks {
                        (render_block(block, language, puzzle, &source))
                    }
                    @if let Some(chrome) = chrome {
                        @if let Some(footer) = chrome.footer {
                            footer { (PreEscaped(footer.to_string())) }
                        }
                        @if chrome.cookies {
                            (cookie_bar(language))
                        }
                    }
                }
            }
        }
    }
    .into_string()
}

fn render_block(
    block: &Block,
    language: &str,
    puzzle: Option<&crate::captcha::Puzzle>,
    source: &str,
) -> Markup {
    match block.kind.as_str() {
        "heading" => heading(&block.body),
        "richText" => rich_text(&block.body),
        "image" => image(&block.body),
        "productGrid" => note("website.block.products", language),
        "form" => contact_form(language, puzzle),
        "subscribe" => subscribe_form(language, source),
        _ => html! {},
    }
}

/// The newsletter form. It posts the address and the page it stood on.
/// Confirming happens from the mail, not from this form.
fn subscribe_form(language: &str, source: &str) -> Markup {
    let heading = word(language, "website.block.subscribe");
    let email = word(language, "website.form.email");
    let send = word(language, "website.newsletter.send");
    html! {
        section class="form" {
            h2 { (heading) }
            form method="post" action="/newsletter/subscribe" {
                label { (email) input name="email" type="email" autocomplete="email" required; }
                input type="hidden" name="source" value=(source);
                button type="submit" { (send) }
            }
        }
    }
}

/// A short page after a newsletter step: asked, already confirmed, confirmed, stopped.
pub fn newsletter_done(theme: &str, language: &str, code: &str) -> String {
    let text = word(language, code);
    frame(theme, language, &text, None, None, html! { p { (text) } })
}

/// The page a signed link opens. It does not write until the button is posted.
pub fn newsletter_gate(
    theme: &str,
    language: &str,
    action: &str,
    token: &str,
    title_code: &str,
    button_code: &str,
) -> String {
    let title = word(language, title_code);
    let button = word(language, button_code);
    frame(
        theme,
        language,
        &title,
        None,
        None,
        html! {
            h1 { (title) }
            form method="post" action=(action) {
                input type="hidden" name="t" value=(token);
                button type="submit" { (button) }
            }
        },
    )
}

/// The contact form, posted to the inquiry door. The sum is ours: the page
/// names no other host and carries no script.
fn contact_form(language: &str, puzzle: Option<&crate::captcha::Puzzle>) -> Markup {
    let heading = word(language, "website.block.form");
    let name = word(language, "website.form.name");
    let email = word(language, "website.form.email");
    let message = word(language, "website.form.message");
    let country = word(language, "website.form.country");
    let city = word(language, "website.form.city");
    let province = word(language, "website.form.province");
    let send = word(language, "website.form.send");
    let (ask, token) = match puzzle {
        Some(puzzle) => (
            captcha_question(language, puzzle.left, puzzle.right),
            puzzle.token.clone(),
        ),
        None => (String::new(), String::new()),
    };
    html! {
        section class="form" {
            h2 { (heading) }
            form method="post" action="/form/inquiry" {
                label { (name) input name="name" type="text" autocomplete="name" required; }
                label { (email) input name="email" type="email" autocomplete="email" required; }
                label { (message) textarea name="message" rows="5" {} }
                label { (country) input name="country" type="text" autocomplete="country"; }
                label { (city) input name="city" type="text" autocomplete="address-level2"; }
                label { (province) input name="province" type="text" autocomplete="address-level1"; }
                label class="unseen" aria-hidden="true" {
                    "website"
                    input name="website" tabindex="-1" autocomplete="off";
                }
                label { (ask) input name="captcha" inputmode="numeric" autocomplete="off" required; }
                input type="hidden" name="captcha_token" value=(token);
                button type="submit" { (send) }
            }
        }
    }
}

/// The sentence above the sum, in the visitor's language.
pub fn captcha_question(language: &str, left: u8, right: u8) -> String {
    word(language, "website.captcha.ask")
        .replace("{a}", &left.to_string())
        .replace("{b}", &right.to_string())
}

fn heading(body: &Value) -> Markup {
    let text = text_of(body, "text");
    match level_of(body) {
        1 => html! { h1 { (text) } },
        3 => html! { h3 { (text) } },
        _ => html! { h2 { (text) } },
    }
}

fn rich_text(body: &Value) -> Markup {
    let clean = ammonia::clean(text_of(body, "html"));
    html! { div class="rich" { (PreEscaped(clean)) } }
}

fn image(body: &Value) -> Markup {
    let Some(src) = image_src(text_of(body, "src")) else {
        return html! {};
    };
    let alt = text_of(body, "alt");
    html! { img src=(src) alt=(alt); }
}

fn note(code: &str, language: &str) -> Markup {
    let class = if code.ends_with("products") {
        "products"
    } else {
        "form"
    };
    let label = word(language, code);
    html! { section class=(class) { p { (label) } } }
}

/// The cookies bar. It posts back to this site. No outside script is loaded,
/// whatever the visitor chooses.
fn cookie_bar(language: &str) -> Markup {
    html! {
        form method="post" action="/cookies" {
            p { (word(language, "website.cookies.title")) }
            p { (word(language, "website.cookies.necessary")) }
            p {
                label {
                    input type="checkbox" name="statistics" value="yes";
                    " "
                    (word(language, "website.cookies.statistics"))
                }
            }
            p {
                label {
                    input type="checkbox" name="marketing" value="yes";
                    " "
                    (word(language, "website.cookies.marketing"))
                }
            }
            p { button type="submit" { (word(language, "website.cookies.accept")) } }
        }
    }
}
