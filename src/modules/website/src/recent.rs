//! Products a visitor looked at, kept in the browser's cookie (spec 191).
//!
//! At most twelve listing ids, most recent first. The cookie is those ids
//! and nothing else: no visitor id and no tracking id. A missing or
//! unpublished listing is left off the page. The current product is not
//! repeated under the list.

use xlarge_platform::db::Handle;
use xlarge_platform::error::Result;

use crate::model::ShopRelated;
use crate::shop;

const MOST: usize = 12;
const COOKIE: &str = "xl_recent=";

/// Listing ids named by a `Cookie` header, most recent first. A piece that
/// is not a listing id is left out, and a thirteenth is left out.
pub fn ids_of(cookie: &str) -> Vec<String> {
    let Some(raw) = cookie
        .split(';')
        .map(str::trim)
        .find_map(|part| part.strip_prefix(COOKIE))
    else {
        return Vec::new();
    };
    let mut ids = Vec::new();
    for piece in raw.split(',') {
        let piece = piece.trim();
        if !id_ok(piece) || ids.iter().any(|have| have == piece) || ids.len() == MOST {
            continue;
        }
        ids.push(piece.to_string());
    }
    ids
}

/// The cookie value for these ids, with no name and no attributes.
pub fn encode(ids: &[String]) -> String {
    ids.join(",")
}

/// Put `listing` first. A repeat moves to the front. Junk is dropped. The
/// twelfth oldest falls off.
pub fn note(ids: &[String], listing: &str) -> Vec<String> {
    let mut out = Vec::new();
    if id_ok(listing) {
        out.push(listing.to_string());
    }
    for id in ids {
        if !id_ok(id) || out.iter().any(|have| have == id) || out.len() == MOST {
            continue;
        }
        out.push(id.clone());
    }
    out
}

/// Published listings for the cookie, except the product the visitor is on.
/// The order is the cookie's order.
pub async fn shown(handle: &Handle, ids: &[String], except: &str) -> Result<Vec<ShopRelated>> {
    let mut out = Vec::new();
    for id in ids {
        if id == except {
            continue;
        }
        let Ok(item) = shop::listing(handle, id).await else {
            continue;
        };
        if !item.published || item.archived {
            continue;
        }
        out.push(ShopRelated {
            name: item.name,
            href: Some(format!("/shop/{}", item.slug)),
        });
    }
    Ok(out)
}

/// A listing id is a ULID: letters and digits, long enough not to be a word.
fn id_ok(value: &str) -> bool {
    let bytes = value.as_bytes();
    (16..=40).contains(&bytes.len()) && bytes.iter().all(|byte| byte.is_ascii_alphanumeric())
}
