//! Booth types and sponsors (spec 188). A booth type is a price in whole
//! kuruş and how many of that type the event has. A sponsor is a name, a
//! level and an optional logo address. An exhibitor of that sponsor (spec
//! 190) also has a description, a website link and one booth, and a public
//! page.

use serde::Deserialize;
use surrealdb::types::SurrealValue;
use xlarge_platform::context::Ctx;
use xlarge_platform::db::Handle;
use xlarge_platform::error::{AppError, Result};
use xlarge_platform::ids;
use xlarge_platform::wire::tidy;

use crate::model::{BoothType, ExhibitorChange, NewBooth, NewSponsor, Sponsor};

const BOOTH_FIELDS: &str = "record::id(id) AS id, record::id(event) AS event, name, \
     price_kurus, count, created_at";

const SPONSOR_FIELDS: &str = "record::id(id) AS id, record::id(event) AS event, name, \
     level, logo, description, website, \
     IF booth = NONE THEN NONE ELSE record::id(booth) END AS booth, created_at";

/// The booth types of an event, the one added first first.
pub async fn booths(handle: &Handle, event: &str) -> Result<Vec<BoothType>> {
    let mut found = handle
        .conn()
        .query(format!(
            "SELECT {BOOTH_FIELDS} FROM event_booth_type
             WHERE event = type::record('event', $event) ORDER BY created_at, id"
        ))
        .bind(("event", event.to_string()))
        .await
        .map_err(AppError::from)?;
    found.take(0).map_err(AppError::from)
}

/// The sponsors of an event, the one added first first.
pub async fn sponsors(handle: &Handle, event: &str) -> Result<Vec<Sponsor>> {
    let mut found = handle
        .conn()
        .query(format!(
            "SELECT {SPONSOR_FIELDS} FROM event_sponsor
             WHERE event = type::record('event', $event) ORDER BY created_at, id"
        ))
        .bind(("event", event.to_string()))
        .await
        .map_err(AppError::from)?;
    found.take(0).map_err(AppError::from)
}

/// Add a booth type while the event is planned. The organiser, or a manager.
pub async fn add_booth(ctx: &Ctx, input: NewBooth) -> Result<BoothType> {
    planned(ctx, &input.id).await?;
    let name = tidy(Some(input.name))
        .ok_or_else(|| AppError::new("company_events.booth_name_needed").on_field("name"))?;
    if name.chars().count() > 120 {
        return Err(AppError::new("company_events.booth_name_long").on_field("name"));
    }
    if input.price_kurus < 0 {
        return Err(AppError::new("company_events.bad_price").on_field("priceKurus"));
    }
    if input.count < 1 {
        return Err(AppError::new("company_events.bad_booth_count").on_field("count"));
    }
    let id = ids::new_id();
    ctx.handle()
        .guarded(
            "CREATE type::record('event_booth_type', $id) SET
                 event = type::record('event', $event), name = $name,
                 price_kurus = $price, count = $count;",
        )
        .bind("id", &id)
        .bind("event", input.id)
        .bind("name", name)
        .bind("price", input.price_kurus)
        .bind("count", input.count)
        .run()
        .await?;
    one_booth(ctx.handle(), &id).await
}

/// Add a sponsor while the event is planned. The organiser, or a manager.
pub async fn add_sponsor(ctx: &Ctx, input: NewSponsor) -> Result<Sponsor> {
    planned(ctx, &input.id).await?;
    let name = tidy(Some(input.name))
        .ok_or_else(|| AppError::new("company_events.sponsor_name_needed").on_field("name"))?;
    if name.chars().count() > 120 {
        return Err(AppError::new("company_events.sponsor_name_long").on_field("name"));
    }
    let level = tidy(Some(input.level))
        .ok_or_else(|| AppError::new("company_events.sponsor_level_needed").on_field("level"))?;
    if level.chars().count() > 40 {
        return Err(AppError::new("company_events.bad_level").on_field("level"));
    }
    let logo = logo_of(input.logo)?;
    let id = ids::new_id();
    ctx.handle()
        .guarded(
            "CREATE type::record('event_sponsor', $id) SET
                 event = type::record('event', $event), name = $name,
                 level = $level, logo = $logo ?? NONE;",
        )
        .bind("id", &id)
        .bind("event", input.id)
        .bind("name", name)
        .bind("level", level)
        .bind("logo", logo)
        .run()
        .await?;
    one_sponsor(ctx.handle(), &id).await
}

/// Write the exhibitor's description, website and booth. The organiser, or
/// a manager, while the event is open. An empty value clears that part.
pub async fn describe(ctx: &Ctx, input: ExhibitorChange) -> Result<Sponsor> {
    let event = planned(ctx, &input.id).await?;
    let sponsor = one_sponsor(ctx.handle(), &input.sponsor).await?;
    if sponsor.event != event.id {
        return Err(
            AppError::not_found("company_events.no_such_sponsor").with("id", &input.sponsor)
        );
    }
    let description = description_of(input.description)?;
    let website = website_of(input.website)?;
    let booth = booth_of(ctx.handle(), &event.id, input.booth).await?;
    ctx.handle()
        .guarded(
            "UPDATE type::record('event_sponsor', $id) SET
                 description = IF $description = '' THEN NONE ELSE $description END,
                 website = IF $website = '' THEN NONE ELSE $website END,
                 booth = IF $booth = '' THEN NONE ELSE type::record('event_booth', $booth) END;",
        )
        .bind("id", sponsor.id)
        .bind("description", description.unwrap_or_default())
        .bind("website", website.unwrap_or_default())
        .bind("booth", booth.unwrap_or_default())
        .run()
        .await?;
    one_sponsor(ctx.handle(), &input.sponsor).await
}

/// The public list of exhibitors. A cancelled event is nothing.
pub async fn index(handle: &Handle, event: &str) -> Result<Option<ExhibitorIndex>> {
    let Some(row) = open_event(handle, event).await? else {
        return Ok(None);
    };
    let rows = sponsors(handle, &row.id).await?;
    Ok(Some(ExhibitorIndex {
        event_id: row.id,
        event_title: row.title,
        rows: rows
            .into_iter()
            .map(|sponsor| ExhibitorLink {
                id: sponsor.id,
                name: sponsor.name,
                level: sponsor.level,
            })
            .collect(),
    }))
}

/// One exhibitor's public page. Missing when the event is cancelled or the
/// sponsor is not on it.
pub async fn card(handle: &Handle, event: &str, sponsor: &str) -> Result<Option<ExhibitorCard>> {
    let Some(row) = open_event(handle, event).await? else {
        return Ok(None);
    };
    let sponsor = match one_sponsor(handle, sponsor).await {
        Ok(sponsor) if sponsor.event == row.id => sponsor,
        Ok(_) => return Ok(None),
        Err(err) if err.code == "company_events.no_such_sponsor" => return Ok(None),
        Err(err) => return Err(err),
    };
    let booth = match sponsor.booth {
        Some(id) => booth_name(handle, &id).await?,
        None => None,
    };
    Ok(Some(ExhibitorCard {
        event_id: row.id,
        event_title: row.title,
        id: sponsor.id,
        name: sponsor.name,
        level: sponsor.level,
        description: sponsor.description,
        website: sponsor.website,
        booth,
    }))
}

/// The list of exhibitors, each name linking to its page.
pub fn index_html(language: &str, page: &ExhibitorIndex) -> String {
    let language = language_of(language);
    let title = escape(&page.event_title);
    let heading = escape(&word(language, "company_events.exhibitors.title"));
    let mut body = format!(
        "<!DOCTYPE html><html lang=\"{language}\"><head><meta charset=\"utf-8\"><title>{title}</title></head><body><h1>{heading}</h1><p>{title}</p>"
    );
    if page.rows.is_empty() {
        let empty = escape(&word(language, "company_events.exhibitors.empty"));
        body.push_str(&format!("<p>{empty}</p>"));
    } else {
        body.push_str("<ul>");
        for row in &page.rows {
            let href = escape(&format!("/events/{}/exhibitors/{}", page.event_id, row.id));
            let name = escape(&row.name);
            let level = escape(&row.level);
            body.push_str(&format!("<li><a href=\"{href}\">{name}</a> {level}</li>"));
        }
        body.push_str("</ul>");
    }
    body.push_str("</body></html>");
    body
}

/// One exhibitor: the description, the website and the booth.
pub fn card_html(language: &str, page: &ExhibitorCard) -> String {
    let language = language_of(language);
    let name = escape(&page.name);
    let level = escape(&page.level);
    let mut body = format!(
        "<!DOCTYPE html><html lang=\"{language}\"><head><meta charset=\"utf-8\"><title>{name}</title></head><body><h1>{name}</h1><p>{level}</p>"
    );
    if let Some(description) = &page.description {
        let text = escape(description);
        body.push_str(&format!("<p>{text}</p>"));
    }
    if let Some(website) = &page.website
        && link_ok(website)
    {
        let href = escape(website);
        let label = escape(&word(language, "company_events.exhibitors.website"));
        body.push_str(&format!("<p><a href=\"{href}\">{label}</a></p>"));
    }
    if let Some(booth) = &page.booth {
        let label = escape(&word(language, "company_events.exhibitors.booth"));
        let booth = escape(booth);
        body.push_str(&format!("<p>{label} {booth}</p>"));
    }
    body.push_str("</body></html>");
    body
}

/// What the public list shows.
#[derive(Debug, Clone)]
pub struct ExhibitorIndex {
    pub event_id: String,
    pub event_title: String,
    pub rows: Vec<ExhibitorLink>,
}

/// One line of that list.
#[derive(Debug, Clone)]
pub struct ExhibitorLink {
    pub id: String,
    pub name: String,
    pub level: String,
}

/// What one exhibitor's page shows. `booth` is the booth's name.
#[derive(Debug, Clone)]
pub struct ExhibitorCard {
    pub event_id: String,
    pub event_title: String,
    pub id: String,
    pub name: String,
    pub level: String,
    pub description: Option<String>,
    pub website: Option<String>,
    pub booth: Option<String>,
}

async fn planned(ctx: &Ctx, event: &str) -> Result<crate::model::EventRow> {
    let was = crate::agenda::row(ctx.handle(), event).await?;
    crate::agenda::may_change(ctx, &was)?;
    if !crate::agenda::is_open(&was.state) {
        return Err(AppError::new("company_events.while_planned").on_field("id"));
    }
    Ok(was)
}

fn logo_of(text: Option<String>) -> Result<Option<String>> {
    let Some(logo) = tidy(text) else {
        return Ok(None);
    };
    if logo.chars().count() > 500 {
        return Err(AppError::new("company_events.bad_logo").on_field("logo"));
    }
    Ok(Some(logo))
}

async fn one_booth(handle: &Handle, id: &str) -> Result<BoothType> {
    let mut found = handle
        .conn()
        .query(format!(
            "SELECT {BOOTH_FIELDS} FROM type::record('event_booth_type', $id)"
        ))
        .bind(("id", id.to_string()))
        .await
        .map_err(AppError::from)?;
    let row: Option<BoothType> = found.take(0).map_err(AppError::from)?;
    row.ok_or_else(|| AppError::not_found("company_events.no_such_booth").with("id", id))
}

fn description_of(text: Option<String>) -> Result<Option<String>> {
    let Some(text) = tidy(text) else {
        return Ok(None);
    };
    if text.chars().count() > 2000 {
        return Err(AppError::new("company_events.bad_description").on_field("description"));
    }
    Ok(Some(text))
}

fn website_of(text: Option<String>) -> Result<Option<String>> {
    let Some(site) = tidy(text) else {
        return Ok(None);
    };
    if !link_ok(&site) {
        return Err(AppError::new("company_events.bad_website").on_field("website"));
    }
    Ok(Some(site))
}

fn link_ok(site: &str) -> bool {
    if site.chars().count() > 500 || site.chars().any(char::is_whitespace) {
        return false;
    }
    let lower = site.to_ascii_lowercase();
    let rest = if let Some(rest) = lower.strip_prefix("https://") {
        rest
    } else if let Some(rest) = lower.strip_prefix("http://") {
        rest
    } else {
        return false;
    };
    !rest.is_empty()
}

async fn booth_of(handle: &Handle, event: &str, booth: Option<String>) -> Result<Option<String>> {
    let Some(booth) = tidy(booth) else {
        return Ok(None);
    };
    let spots = crate::booths::spots(handle, event).await?;
    if !spots.iter().any(|spot| spot.id == booth) {
        return Err(AppError::new("company_events.booth_not_on_event").on_field("booth"));
    }
    Ok(Some(booth))
}

async fn booth_name(handle: &Handle, id: &str) -> Result<Option<String>> {
    let mut found = handle
        .conn()
        .query("SELECT name FROM ONLY type::record('event_booth', $id)")
        .bind(("id", id.to_string()))
        .await
        .map_err(AppError::from)?;
    let row: Option<BoothName> = found.take(0).map_err(AppError::from)?;
    Ok(row.map(|row| row.name))
}

async fn open_event(handle: &Handle, event: &str) -> Result<Option<crate::model::EventRow>> {
    match crate::agenda::row(handle, event).await {
        Ok(row) if row.state == "cancelled" => Ok(None),
        Ok(row) => Ok(Some(row)),
        Err(err) if err.code == "company_events.no_such_event" => Ok(None),
        Err(err) => Err(err),
    }
}

/// The language a page is written in: one the platform ships, or English.
fn language_of(language: &str) -> &str {
    if xlarge_platform::i18n::LANGUAGES.contains(&language) {
        language
    } else {
        "en"
    }
}

fn word(language: &str, code: &str) -> String {
    xlarge_platform::i18n::say_from(crate::dictionary, language, code, &[])
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

#[derive(Debug, Deserialize, SurrealValue)]
struct BoothName {
    name: String,
}

async fn one_sponsor(handle: &Handle, id: &str) -> Result<Sponsor> {
    let mut found = handle
        .conn()
        .query(format!(
            "SELECT {SPONSOR_FIELDS} FROM type::record('event_sponsor', $id)"
        ))
        .bind(("id", id.to_string()))
        .await
        .map_err(AppError::from)?;
    let row: Option<Sponsor> = found.take(0).map_err(AppError::from)?;
    row.ok_or_else(|| AppError::not_found("company_events.no_such_sponsor").with("id", id))
}

#[cfg(test)]
mod tests {
    use super::language_of;

    /// What an exhibitor's page wrote in for each language before it read the
    /// platform's registry (spec 210 step 1); the move keeps every answer.
    #[test]
    fn an_exhibitor_page_s_language_answers_what_it_answered_before() {
        for (asked, answered) in [
            ("en", "en"),
            ("tr", "tr"),
            ("de", "de"),
            ("", "en"),
            ("fr", "en"),
            ("TR", "en"),
            ("tr-TR", "en"),
            ("pt-BR", "en"),
        ] {
            assert_eq!(language_of(asked), answered, "{asked:?}");
        }
    }
}
