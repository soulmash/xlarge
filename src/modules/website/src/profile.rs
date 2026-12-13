//! A site member's public profile (spec 178, `website_profile`).
//!
//! The page shows the member's name, picture, the day they joined, their
//! gamification points and their badges. It is on the site only when that
//! member turns it on. The name comes from the account. The points and
//! badges come through the standing port.

use serde::{Deserialize, Serialize};
use surrealdb::types::SurrealValue;
use xlarge_platform::db::Handle;
use xlarge_platform::error::{AppError, Result};
use xlarge_platform::i18n::say_from;
use xlarge_platform::identity;

use crate::standing;

const MOST_PICTURE: usize = 500;

/// What a member may set on their own profile. An omitted picture keeps the
/// one already stored. An empty picture clears it.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ProfileSet {
    pub published: bool,
    #[serde(default)]
    pub picture: Option<String>,
    #[serde(default)]
    pub version: Option<i64>,
}

/// The stored profile, as the action returns it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, SurrealValue)]
#[serde(rename_all = "camelCase")]
pub struct Profile {
    pub id: String,
    pub published: bool,
    pub picture: Option<String>,
    pub version: i64,
}

/// What the public page is drawn from. Absent means the page is not on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PublicMember {
    pub id: String,
    pub name: String,
    pub picture: Option<String>,
    pub joined: String,
    pub points: i64,
    pub badges: Vec<String>,
}

#[derive(Debug, Deserialize, SurrealValue)]
struct Stored {
    id: String,
    published: bool,
    picture: Option<String>,
    version: i64,
}

/// Save the signed-in member's own profile. `user` is that member's id.
pub async fn set(handle: &Handle, user: &str, body: ProfileSet) -> Result<Profile> {
    let id = member_id(user).ok_or_else(|| AppError::not_found("identity.user_not_found"))?;
    identity::get_by_id(handle, id).await?;
    let existing = stored(handle, id).await?;
    let picture = match body.picture {
        Some(text) => picture_of(&text)?,
        None => existing.as_ref().and_then(|row| row.picture.clone()),
    };
    if existing.is_none() {
        let mut response = handle
            .conn()
            .query(
                "CREATE type::record('site_profile', $id) SET
                     published = $published, picture = $picture ?? NONE, version = 1
                 RETURN record::id(id) AS id, published, picture, version",
            )
            .bind(("id", id.to_string()))
            .bind(("published", body.published))
            .bind(("picture", picture))
            .await
            .map_err(AppError::from)?;
        let row: Option<Profile> = response.take(0).map_err(AppError::from)?;
        return row.ok_or_else(|| AppError::internal("website.not_created"));
    }
    let version = body
        .version
        .ok_or_else(|| AppError::new("website.stale").on_field("version"))?;
    let mut response = handle
        .conn()
        .query(
            "UPDATE type::record('site_profile', $id) SET
                 published = $published, picture = $picture ?? NONE,
                 version = version + 1
             WHERE version = $version
             RETURN record::id(id) AS id, published, picture, version",
        )
        .bind(("id", id.to_string()))
        .bind(("published", body.published))
        .bind(("picture", picture))
        .bind(("version", version))
        .await
        .map_err(AppError::from)?;
    let rows: Vec<Profile> = response.take(0).map_err(AppError::from)?;
    rows.into_iter()
        .next()
        .ok_or_else(|| AppError::new("website.stale").on_field("version"))
}

/// The public page's member, or nothing when the profile is off or missing.
pub async fn open(handle: &Handle, id: &str) -> Result<Option<PublicMember>> {
    let Some(id) = member_id(id) else {
        return Ok(None);
    };
    let Some(row) = stored(handle, id).await? else {
        return Ok(None);
    };
    if !row.published {
        return Ok(None);
    }
    let user = match identity::get_by_id(handle, id).await {
        Ok(user) => user,
        Err(err) if err.code == "identity.user_not_found" => return Ok(None),
        Err(err) => return Err(err),
    };
    let standing = standing::of(handle, id).await?;
    Ok(Some(PublicMember {
        id: user.id,
        name: user.name,
        picture: row.picture,
        joined: day_of(&standing.joined),
        points: standing.points,
        badges: standing.badges,
    }))
}

/// The public profile page.
pub fn page(language: &str, member: &PublicMember) -> String {
    let language = match language {
        "tr" | "de" => language,
        _ => "en",
    };
    let title = word(language, "website.profile.title");
    let mut body = format!("<h1>{}</h1>", escape(&member.name));
    if let Some(picture) = &member.picture {
        body.push_str(&format!("<img alt=\"\" src=\"{}\">", escape(picture)));
    }
    if !member.joined.is_empty() {
        body.push_str(&format!(
            "<p>{} {}</p>",
            escape(&word(language, "website.profile.joined")),
            escape(&member.joined)
        ));
    }
    body.push_str(&format!(
        "<p>{} {}</p>",
        escape(&word(language, "website.profile.karma")),
        member.points
    ));
    body.push_str(&format!(
        "<h2>{}</h2>",
        escape(&word(language, "website.profile.badges"))
    ));
    if member.badges.is_empty() {
        body.push_str(&format!(
            "<p>{}</p>",
            escape(&word(language, "website.profile.no_badges"))
        ));
    } else {
        body.push_str("<ul>");
        for badge in &member.badges {
            body.push_str(&format!("<li>{}</li>", escape(badge)));
        }
        body.push_str("</ul>");
    }
    format!(
        "<!doctype html><html lang=\"{language}\"><head><meta charset=\"utf-8\">\
         <title>{title}</title></head><body>{body}</body></html>"
    )
}

/// A picture is empty, a path on this site, or an https address. Anything
/// else, including a `javascript:` address, is refused.
fn picture_of(text: &str) -> Result<Option<String>> {
    let text = text.trim();
    if text.is_empty() {
        return Ok(None);
    }
    let allowed = text.starts_with('/') || text.starts_with("https://");
    let scheme = text.to_ascii_lowercase().starts_with("javascript:");
    if !allowed || scheme || text.chars().count() > MOST_PICTURE {
        return Err(AppError::new("website.bad_picture").on_field("picture"));
    }
    Ok(Some(text.to_string()))
}

fn member_id(id: &str) -> Option<&str> {
    let id = id.trim();
    if id.is_empty()
        || id.len() > 80
        || !id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
    {
        None
    } else {
        Some(id)
    }
}

fn day_of(joined: &str) -> String {
    let bytes = joined.as_bytes();
    if bytes.len() >= 11 && bytes[10] == b'T' && bytes[..10].iter().all(|c| c.is_ascii()) {
        return joined[..10].to_string();
    }
    joined.to_string()
}

fn word(language: &str, code: &str) -> String {
    say_from(crate::dictionary, language, code, &[])
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

async fn stored(handle: &Handle, id: &str) -> Result<Option<Stored>> {
    let mut response = handle
        .conn()
        .query(
            "SELECT record::id(id) AS id, published, picture, version
             FROM type::record('site_profile', $id)",
        )
        .bind(("id", id.to_string()))
        .await
        .map_err(AppError::from)?;
    let row: Option<Stored> = response.take(0).map_err(AppError::from)?;
    Ok(row)
}
