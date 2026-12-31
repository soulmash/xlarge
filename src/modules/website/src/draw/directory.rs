//! The public directory pages: resellers and job postings.

use maud::html;

use super::shared::{frame, word};

/// One listed reseller, as the public page names it. The tier is the code.
pub struct ResellerShown<'a> {
    pub id: &'a str,
    pub name: &'a str,
    pub city: &'a str,
    pub tier: &'a str,
}

fn tier_word(language: &str, tier: &str) -> String {
    word(language, &format!("website.reseller.tier.{tier}"))
}

/// A value inside a link's query: every byte but a letter, a digit and `-._~`
/// is written as `%XX`.
fn in_a_query(text: &str) -> String {
    text.bytes()
        .map(|byte| match byte {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                char::from(byte).to_string()
            }
            _ => format!("%{byte:02X}"),
        })
        .collect()
}

/// The reseller list. A city filter and no map. A price is not drawn. `next`
/// is where this page stopped, when there are more.
pub fn reseller_list(
    theme: &str,
    language: &str,
    city: &str,
    rows: &[ResellerShown<'_>],
    next: Option<&str>,
) -> String {
    let title = word(language, "website.reseller.title");
    let empty = word(language, "website.reseller.empty");
    frame(
        theme,
        language,
        &title,
        None,
        Some("/resellers"),
        html! {
            h1 { (title) }
            form method="get" action="/resellers" {
                label {
                    (word(language, "website.reseller.city"))
                    input name="city" type="text" value=(city);
                }
                button type="submit" { (word(language, "website.reseller.filter")) }
            }
            @if rows.is_empty() {
                p { (empty) }
            } @else {
                ul {
                    @for row in rows {
                        li {
                            a href=(format!("/resellers/{}", row.id)) { (row.name) }
                            " "
                            span { (row.city) }
                            " "
                            span { (tier_word(language, row.tier)) }
                        }
                    }
                }
            }
            @if let Some(next) = next {
                p {
                    a rel="next" href=(format!("/resellers?city={}&after={}", in_a_query(city), in_a_query(next))) {
                        (word(language, "website.reseller.more"))
                    }
                }
            }
        },
    )
}

/// One reseller: the name, the level and the city. No price.
pub fn reseller_page(theme: &str, language: &str, row: &ResellerShown<'_>) -> String {
    let back = word(language, "website.reseller.title");
    let level = word(language, "website.reseller.level");
    let city_label = word(language, "website.reseller.city");
    let canonical = format!("/resellers/{}", row.id);
    frame(
        theme,
        language,
        row.name,
        None,
        Some(&canonical),
        html! {
            p { a href="/resellers" { (back) } }
            h1 { (row.name) }
            p { (level) " " (tier_word(language, row.tier)) }
            @if !row.city.is_empty() {
                p { (city_label) " " (row.city) }
            }
        },
    )
}

/// The postings a visitor may open.
pub fn job_list(theme: &str, language: &str, postings: &[crate::model::Posting]) -> String {
    let title = word(language, "website.jobs.title");
    let empty = word(language, "website.jobs.empty");
    frame(
        theme,
        language,
        &title,
        None,
        None,
        html! {
            h1 { (title) }
            @if postings.is_empty() {
                p { (empty) }
            } @else {
                ul {
                    @for posting in postings {
                        li {
                            a href=(format!("/jobs/{}", posting.slug)) { (posting.position) }
                        }
                    }
                }
            }
        },
    )
}

/// One posting and the form a visitor uses to apply. No file is asked.
pub fn job_page(
    theme: &str,
    language: &str,
    posting: &crate::model::Posting,
    sent: bool,
) -> String {
    let back = word(language, "website.jobs.title");
    let action = format!("/jobs/{}/apply", posting.slug);
    frame(
        theme,
        language,
        &posting.position,
        posting.description.as_deref(),
        None,
        html! {
            p { a href="/jobs" { (back) } }
            h1 { (posting.position) }
            @if let Some(text) = &posting.description {
                p { (text) }
            }
            @if sent {
                p { (word(language, "website.jobs.sent")) }
            }
            form method="post" action=(action) enctype="multipart/form-data" {
                input type="hidden" name="intent" value="apply";
                label { (word(language, "website.jobs.name")) input name="name" type="text" autocomplete="name" required; }
                label { (word(language, "website.jobs.email")) input name="email" type="text" autocomplete="email"; }
                label { (word(language, "website.jobs.phone")) input name="phone" type="text" autocomplete="tel"; }
                label { (word(language, "website.jobs.notes")) textarea name="notes" rows="4" {} }
                label { (word(language, "website.jobs.cv")) input name="cv" type="file" accept=".pdf,.docx,application/pdf,application/vnd.openxmlformats-officedocument.wordprocessingml.document"; }
                button type="submit" { (word(language, "website.jobs.apply")) }
            }
        },
    )
}
