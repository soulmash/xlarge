//! Simple mode (spec 153): the menu a person sees first, how often they open
//! each screen, and the screens they star.
//!
//! The workspace has a default, simple or advanced. The owner sets it. A person
//! who has never tapped follows it. Their tap is their own, kept on them, and
//! a later change of the default does not overwrite it. No row for the default
//! means advanced, so a workspace that already exists keeps today's menu. A
//! workspace being born is given simple by `identity::migrate`.
//!
//! The count is one number per person per screen. It is not a log of when, and
//! it is not written into the audit chain. Erasure removes that person's
//! numbers with the person. The stars are the same kind of fact: one list on
//! the person, newest last, gone with the account and with the sandbox.

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use surrealdb::types::SurrealValue;

use crate::db::Handle;
use crate::error::{AppError, Result};

/// Which menu a person sees first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    /// Favourites, the suggested list and show-all.
    Simple,
    /// Today's menu, stars first.
    Advanced,
}

impl Mode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Simple => "simple",
            Self::Advanced => "advanced",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "simple" => Some(Self::Simple),
            "advanced" => Some(Self::Advanced),
            _ => None,
        }
    }
}

/// Whether `user` is an account's id, and so a safe record id for a choice.
///
/// A portal, a guest, a script and the machine are not accounts. Their names
/// carry punctuation a record id is not, and they have no menu of their own.
pub fn is_account(user: &str) -> bool {
    user.len() == 26 && user.chars().all(|c| c.is_ascii_alphanumeric())
}

#[derive(Debug, Deserialize, SurrealValue)]
struct Row {
    mode: String,
}

fn read_mode(row: Option<Row>, missing: Mode) -> Mode {
    row.and_then(|row| Mode::parse(&row.mode))
        .unwrap_or(missing)
}

/// The workspace's default. No row is advanced.
pub async fn default_of(handle: &Handle) -> Result<Mode> {
    let mut response = handle
        .conn()
        .query("SELECT mode FROM ONLY type::record('menu_default', 'current')")
        .await
        .map_err(AppError::from)?;
    let found: Option<Row> = response.take(0).map_err(AppError::from)?;
    Ok(read_mode(found, Mode::Advanced))
}

/// Keep the workspace's default. The caller is the one who may, and the chain
/// is the caller's to write: this only stores the word.
pub async fn set_default(handle: &Handle, mode: Mode) -> Result<()> {
    handle
        .guarded("UPSERT type::record('menu_default', 'current') SET mode = $mode;")
        .bind("mode", mode.as_str())
        .run()
        .await?;
    Ok(())
}

/// A workspace being born starts on simple. An upgrade does not call this.
pub async fn born(handle: &Handle) -> Result<()> {
    set_default(handle, Mode::Simple).await
}

/// This person's own tap, when they have made one.
pub async fn choice_of(handle: &Handle, user: &str) -> Result<Option<Mode>> {
    if !is_account(user) {
        return Ok(None);
    }
    let mut response = handle
        .conn()
        .query("SELECT mode FROM ONLY type::record('menu_choice', $user)")
        .bind(("user", user.to_string()))
        .await
        .map_err(AppError::from)?;
    let found: Option<Row> = response.take(0).map_err(AppError::from)?;
    Ok(found.and_then(|row| Mode::parse(&row.mode)))
}

/// Remember this person's tap. A later change of the default does not write
/// this row.
pub async fn choose(handle: &Handle, user: &str, mode: Mode) -> Result<()> {
    if !is_account(user) {
        return Ok(());
    }
    handle
        .guarded("UPSERT type::record('menu_choice', $user) SET mode = $mode;")
        .bind("user", user.to_string())
        .bind("mode", mode.as_str())
        .run()
        .await?;
    Ok(())
}

/// What this person sees: their tap, or the workspace's default.
pub async fn effective(handle: &Handle, user: &str) -> Result<Mode> {
    if let Some(choice) = choice_of(handle, user).await? {
        return Ok(choice);
    }
    default_of(handle).await
}

/// A screen name the count may store: the surface id, or the same id with the
/// `screen:` prefix a client sends when it opens one.
///
/// A segment is a lowercase word, with digits, underscores and hyphens. Two
/// segments at least, and no longer than the column allows. Anything else is
/// not a screen, and nothing is written.
pub fn screen_of(text: &str) -> Option<&str> {
    let name = text.strip_prefix("screen:").unwrap_or(text);
    let bytes = name.as_bytes();
    let shaped = (3..=80).contains(&bytes.len())
        && name.contains('.')
        && name.split('.').all(|part| {
            let mut chars = part.chars();
            matches!(chars.next(), Some(c) if c.is_ascii_lowercase())
                && chars
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '-')
        });
    shaped.then_some(name)
}

/// One number this person has for one screen.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, SurrealValue)]
pub struct Opened {
    pub screen: String,
    pub count: i64,
}

fn row_id(person: &str, screen: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(person.as_bytes());
    hasher.update([0]);
    hasher.update(screen.as_bytes());
    hex::encode(hasher.finalize())
}

/// Add one to this person's count for this screen. A name that is not a
/// screen, and a caller who is not an account, change nothing.
pub async fn note(handle: &Handle, user: &str, screen: &str) -> Result<Option<i64>> {
    let Some(screen) = screen_of(screen) else {
        return Ok(None);
    };
    if !is_account(user) {
        return Ok(None);
    }
    let id = row_id(user, screen);
    let mut committed = handle
        .guarded(
            "UPSERT type::record('screen_open', $id) SET
                 person = $person, screen = $screen, times = (times ?? 0) + 1;
             SELECT VALUE times FROM ONLY type::record('screen_open', $id);",
        )
        .bind("id", id)
        .bind("person", user.to_string())
        .bind("screen", screen.to_string())
        .run()
        .await?;
    committed.answer()
}

/// This person's counts, one per screen they have opened. Nobody else's.
pub async fn opened_by(handle: &Handle, user: &str) -> Result<Vec<Opened>> {
    if !is_account(user) {
        return Ok(Vec::new());
    }
    let mut response = handle
        .conn()
        .query(
            "SELECT screen, times AS count FROM screen_open
             WHERE person = $person ORDER BY screen",
        )
        .bind(("person", user.to_string()))
        .await
        .map_err(AppError::from)?;
    let rows: Vec<Opened> = response.take(0).map_err(AppError::from)?;
    Ok(rows)
}

/// How many stars one person keeps. Past this, the oldest are the ones that go.
pub const STAR_LIMIT: usize = 200;

#[derive(Debug, Deserialize, SurrealValue)]
struct StarRow {
    screens: Vec<String>,
}

/// The stars this person keeps, newest last. `None` is no row yet: the first
/// sign-in may copy this browser's list. An empty list is a row, and is not
/// copied over.
pub async fn stars_of(handle: &Handle, user: &str) -> Result<Option<Vec<String>>> {
    if !is_account(user) {
        return Ok(None);
    }
    let mut response = handle
        .conn()
        .query("SELECT screens FROM ONLY type::record('menu_star', $user)")
        .bind(("user", user.to_string()))
        .await
        .map_err(AppError::from)?;
    let found: Option<StarRow> = response.take(0).map_err(AppError::from)?;
    Ok(found.map(|row| row.screens))
}

/// The names worth keeping, in the order given, newest last. A name that is
/// not a screen is dropped. A repeat keeps its first place. Past the limit,
/// the oldest go.
pub fn kept_names(screens: &[String]) -> Vec<String> {
    let mut kept = Vec::new();
    for screen in screens {
        let Some(name) = screen_of(screen) else {
            continue;
        };
        if kept.iter().any(|have: &String| have == name) {
            continue;
        }
        kept.push(name.to_string());
    }
    if kept.len() > STAR_LIMIT {
        kept.drain(0..kept.len() - STAR_LIMIT);
    }
    kept
}

/// Remember this person's stars. A caller who is not an account changes
/// nothing. The list replaces the previous one; it is not merged.
pub async fn keep(handle: &Handle, user: &str, screens: &[String]) -> Result<Option<Vec<String>>> {
    if !is_account(user) {
        return Ok(None);
    }
    let kept = kept_names(screens);
    handle
        .guarded("UPSERT type::record('menu_star', $user) SET screens = $screens;")
        .bind("user", user.to_string())
        .bind("screens", &kept)
        .run()
        .await?;
    Ok(Some(kept))
}

/// The schema version that introduced the tour. An upgrade from before it
/// marks everyone who already has an account, so they are not interrupted.
pub const TOUR_VERSION: u32 = 57;

/// At most this many steps. A laboratory has five, a kind with none has four.
pub const TOUR_MOST: usize = 5;

#[derive(Debug, Deserialize, SurrealValue)]
struct SeenRow {
    seen: bool,
}

/// Whether this person should be shown the tour on their own.
///
/// No row means yes, for an account. A row means they were shown it, or they
/// were already here when the tour shipped. A caller who is not an account
/// is not shown it.
pub async fn tour_due(handle: &Handle, user: &str) -> Result<bool> {
    if !is_account(user) {
        return Ok(false);
    }
    let mut response = handle
        .conn()
        .query("SELECT seen FROM ONLY type::record('menu_tour', $user)")
        .bind(("user", user.to_string()))
        .await
        .map_err(AppError::from)?;
    let found: Option<SeenRow> = response.take(0).map_err(AppError::from)?;
    Ok(found.is_none())
}

/// Remember that this person was shown the tour. A caller who is not an
/// account changes nothing. Saying it again leaves the same row.
pub async fn note_tour(handle: &Handle, user: &str) -> Result<bool> {
    if !is_account(user) {
        return Ok(false);
    }
    handle
        .guarded("UPSERT type::record('menu_tour', $user) SET seen = true;")
        .bind("user", user.to_string())
        .run()
        .await?;
    Ok(true)
}

/// Mark everyone who already has an account, so an upgrade does not open the
/// tour on top of work. A person invited afterwards has no row.
pub async fn mark_tours_seen(handle: &Handle) -> Result<()> {
    let mut response = handle
        .conn()
        .query("SELECT VALUE record::id(id) FROM app_user WHERE state != 'deleted'")
        .await
        .map_err(AppError::from)?;
    let people: Vec<String> = response.take(0).map_err(AppError::from)?;
    for person in people {
        note_tour(handle, &person).await?;
    }
    Ok(())
}
