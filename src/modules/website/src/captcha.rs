//! A sum we draw ourselves (spec 179, gap B12). The answer stays in this
//! process, under a token the page carries. A right answer is spent, so the
//! same token does not send a second message. The map keeps at most 4096
//! live puzzles and drops the oldest. Nothing here loads a script.

use std::collections::HashMap;
use std::collections::hash_map::RandomState;
use std::hash::{BuildHasher, Hasher};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

use xlarge_platform::ids;

struct Held {
    answer: u8,
    until: Instant,
    seq: u64,
}

static HELD: LazyLock<Mutex<HashMap<String, Held>>> = LazyLock::new(|| Mutex::new(HashMap::new()));

/// A process-local salt. The sum is drawn from this, not from the token, so
/// a client that only has the hidden field cannot add the token's bytes.
static SALT: LazyLock<RandomState> = LazyLock::new(RandomState::new);
static DRAWN: AtomicU64 = AtomicU64::new(0);
static ISSUED: AtomicU64 = AtomicU64::new(0);

const LIFE: Duration = Duration::from_secs(30 * 60);

/// How many live puzzles one process keeps. Past this, the oldest is dropped.
const MOST_HELD: usize = 4096;

/// The puzzle a page shows. `left` and `right` are the two numbers. The
/// token is what the form posts back; the sum is not in the page.
pub struct Puzzle {
    pub token: String,
    pub left: u8,
    pub right: u8,
}

/// A number from 2 to 9. Each draw moves `DRAWN`, so two calls do not share
/// an input, and the token is not one of the inputs.
fn roll() -> u8 {
    let mut hasher = SALT.build_hasher();
    hasher.write_u64(DRAWN.fetch_add(1, Ordering::Relaxed));
    2 + (hasher.finish() % 8) as u8
}

/// A new puzzle. The numbers are between 2 and 9, so the sum is a small
/// whole number a person can do and a script that posts the form empty cannot.
/// The answer is only the value kept under the token.
pub fn issue() -> Puzzle {
    let id = ids::new_id();
    let left = roll();
    let right = roll();
    let mut held = HELD
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let now = Instant::now();
    held.retain(|_, row| row.until > now);
    let seq = ISSUED.fetch_add(1, Ordering::Relaxed);
    held.insert(
        id.clone(),
        Held {
            answer: left + right,
            until: now + LIFE,
            seq,
        },
    );
    bound_held(&mut held, &id, MOST_HELD);
    Puzzle {
        token: id,
        left,
        right,
    }
}

/// Whether this answer is the sum for this token. A wrong answer, a second
/// try, an unknown token and a blank all say no. The token is spent either way.
pub fn accepts(token: &str, answer: &str) -> bool {
    let wanted = answer.trim().parse::<u8>().ok();
    let mut held = HELD
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let Some(row) = held.remove(token) else {
        return false;
    };
    row.until > Instant::now() && wanted == Some(row.answer)
}

/// Keep at most `most` puzzles. The one just issued stays. The oldest of the
/// rest goes, so a flood cannot grow the map for the whole half hour.
fn bound_held(held: &mut HashMap<String, Held>, keep: &str, most: usize) {
    while held.len() > most {
        let oldest = held
            .iter()
            .filter(|(key, _)| key.as_str() != keep)
            .min_by_key(|(_, row)| row.seq)
            .map(|(key, _)| key.clone());
        let Some(oldest) = oldest else {
            break;
        };
        held.remove(&oldest);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_captcha_map_drops_the_oldest_past_the_cap() {
        let first = issue();
        let sum = (first.left + first.right).to_string();
        for _ in 0..MOST_HELD {
            issue();
        }
        assert!(
            !accepts(&first.token, &sum),
            "the oldest puzzle is dropped once the map is full"
        );
        let fresh = issue();
        assert!(accepts(
            &fresh.token,
            &(fresh.left + fresh.right).to_string()
        ));
    }
}
