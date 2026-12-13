//! The door's count of what it turned away, per caller.

use chrono::{Duration, TimeZone, Utc};
use xlarge_platform::db::{Db, Handle, TenantId};
use xlarge_platform::door::{self, REFUSALS, WINDOW_MINUTES};
use xlarge_platform::error::{AppError, Result};
use xlarge_platform::identity;

async fn ready() -> Result<Handle> {
    let db = Db::in_memory().await?;
    let handle = db.tenant(&TenantId::parse("acme")?).await?;
    identity::migrate(&handle).await?;
    Ok(handle)
}

#[tokio::test]
async fn a_caller_turned_away_often_enough_is_shut_out_until_the_quarter_turns() -> Result<()> {
    let handle = ready().await?;
    let now = Utc
        .with_ymd_and_hms(2026, 9, 23, 18, 31, 0)
        .single()
        .expect("a moment");
    let stranger = "203.0.113.7";

    for _ in 0..REFUSALS - 1 {
        door::turned_away(&handle, stranger, now).await?;
    }
    assert!(
        !door::is_shut(&handle, stranger, now).await?,
        "one short of the limit"
    );
    door::turned_away(&handle, stranger, now).await?;
    assert!(door::is_shut(&handle, stranger, now).await?, "at the limit");

    // Somebody else, at the same moment, is not.
    assert!(!door::is_shut(&handle, "198.51.100.2", now).await?);

    // And the next quarter starts again.
    let later = now + Duration::minutes(WINDOW_MINUTES);
    assert!(!door::is_shut(&handle, stranger, later).await?);
    Ok(())
}

/// A count lives for its quarter of an hour: one from a window gone by is not
/// counted, and is removed by the read that finds it — not left for the next
/// refusal, which may be days away (yerly, 2026-10-05).
#[tokio::test]
async fn a_count_from_a_window_gone_by_is_not_counted_and_goes_at_the_sweep() -> Result<()> {
    let handle = ready().await?;
    let then = Utc
        .with_ymd_and_hms(2026, 9, 21, 9, 0, 0)
        .single()
        .expect("a moment");
    for _ in 0..REFUSALS {
        door::turned_away(&handle, "203.0.113.7", then).await?;
    }
    assert!(door::is_shut(&handle, "203.0.113.7", then).await?);
    let next_day = then + Duration::days(1);
    assert!(!door::is_shut(&handle, "203.0.113.7", next_day).await?);
    // A read clears nothing: a request writes only its own row.
    door::sweep(&handle, next_day).await?;
    let mut response = handle
        .conn()
        .query("SELECT VALUE since FROM door_count")
        .await
        .map_err(AppError::from)?;
    let kept: Vec<surrealdb::types::Datetime> = response.take(0).map_err(AppError::from)?;
    assert!(kept.is_empty(), "swept, and gone: {kept:?}");
    Ok(())
}

/// A caller is kept as an HMAC under the server's secret and the day: never
/// the address, never its plain SHA-256 (undone in minutes by trying every
/// IPv4 address), and one caller on two days is two digests.
#[tokio::test]
async fn a_caller_on_two_days_is_two_digests_and_never_the_address_s_hash() -> Result<()> {
    use sha2::Digest;
    let handle = ready().await?;
    let monday = Utc
        .with_ymd_and_hms(2026, 10, 5, 12, 0, 0)
        .single()
        .expect("a moment");
    let keys = |handle: Handle| async move {
        let mut response = handle
            .conn()
            .query("SELECT VALUE record::id(id) FROM door_count")
            .await
            .map_err(AppError::from)?;
        let keys: Vec<String> = response.take(0).map_err(AppError::from)?;
        Ok::<Vec<String>, AppError>(keys)
    };
    door::turned_away(&handle, "203.0.113.7", monday).await?;
    let first = keys(handle.clone()).await?;
    door::turned_away(&handle, "203.0.113.7", monday + Duration::days(1)).await?;
    door::sweep(&handle, monday + Duration::days(1)).await?;
    let second = keys(handle.clone()).await?;
    let digest = |key: &str| {
        key.split_once('-')
            .map(|(_, d)| d.to_string())
            .expect("a key")
    };
    assert_eq!((first.len(), second.len()), (1, 1));
    assert_ne!(
        digest(&first[0]),
        digest(&second[0]),
        "two days, two strangers"
    );
    let plain = hex::encode(sha2::Sha256::digest(b"203.0.113.7"));
    for key in first.iter().chain(&second) {
        assert!(
            !key.contains("203.0.113.7") && !key.contains(&plain),
            "{key}"
        );
    }
    Ok(())
}

/// Every call of a stranger or a guest is counted per caller (spec 032): one
/// caller past the limit is refused, another at the same moment is not, the
/// next quarter starts again, and the count holds no address and its quarter
/// of an hour at most.
#[tokio::test]
async fn every_call_is_counted_per_caller_and_kept_as_a_digest() -> Result<()> {
    let handle = ready().await?;
    let now = Utc
        .with_ymd_and_hms(2026, 10, 5, 19, 2, 0)
        .single()
        .expect("a moment");
    for _ in 0..3 {
        door::called(&handle, "public:203.0.113.7", 3, now).await?;
    }
    let refused = door::called(&handle, "public:203.0.113.7", 3, now)
        .await
        .expect_err("past the limit");
    assert_eq!(refused.code, "door.slow_down");
    assert_eq!(refused.status, 429);
    assert_eq!(
        refused.params.get("minutes").map(String::as_str),
        Some("13"),
        "the quarter that began at 19:00 turns at 19:15"
    );

    // Two guests behind that same address are two callers.
    door::called(&handle, "guest:01ONE", 3, now).await?;
    door::called(&handle, "public:198.51.100.2", 3, now).await?;
    // And the next quarter starts again.
    door::called(
        &handle,
        "public:203.0.113.7",
        3,
        now + Duration::minutes(WINDOW_MINUTES),
    )
    .await?;
    // A day later, the first quarter is gone.
    door::called(&handle, "public:203.0.113.7", 3, now + Duration::days(2)).await?;
    door::sweep(&handle, now + Duration::days(2)).await?;

    let mut response = handle
        .conn()
        .query("SELECT * FROM call_count")
        .await
        .map_err(AppError::from)?;
    let rows: Vec<serde_json::Value> = response.take(0).map_err(AppError::from)?;
    let text = serde_json::to_string(&rows).expect("text");
    assert!(
        !text.contains("203.0.113.7") && !text.contains("01ONE"),
        "{text}"
    );
    assert_eq!(rows.len(), 1, "only the last day's window: {text}");
    Ok(())
}

/// **Many callers at once are all counted, and none is answered with a
/// conflict** (Yerly, 2026-10-06): people signing in together, strangers
/// reading together, guests at one table sharing a pass, with counts of a
/// window gone by still in the table — round after round. A request writes
/// its own row; only the sweeper clears the rest.
#[tokio::test(flavor = "multi_thread", worker_threads = 8)]
async fn many_callers_at_once_are_all_counted_and_none_conflicts() -> Result<()> {
    let handle = ready().await?;
    let start = Utc
        .with_ymd_and_hms(2026, 9, 23, 18, 31, 0)
        .single()
        .expect("a moment");
    for round in 0..5i64 {
        let now = start + Duration::minutes(WINDOW_MINUTES * round);
        // What the window before left behind, for a sweep that no longer runs.
        door::called(&handle, "public:192.0.2.1", 600, now - Duration::days(1)).await?;
        let mut asking = Vec::new();
        for n in 0..32 {
            let handle = handle.clone();
            asking.push(tokio::spawn(async move {
                match n % 4 {
                    0 => door::called(&handle, &format!("public:203.0.113.{n}"), 600, now).await,
                    1 => door::called(&handle, "guest:ONE-TABLE", 600, now).await,
                    2 => door::turned_away(&handle, &format!("198.51.100.{n}"), now).await,
                    _ => door::is_shut(&handle, &format!("198.51.100.{n}"), now)
                        .await
                        .map(|_| ()),
                }
            }));
        }
        for asked in asking {
            asked.await.expect("joined")?;
        }
        door::sweep(&handle, now).await?;
    }
    Ok(())
}

/// No count is kept anywhere near a day: the window and the sweeper's turn
/// together are well inside the day the privacy pages promise.
#[test]
fn a_count_is_kept_well_inside_a_day() {
    let longest = door::SWEEP_SECONDS + u64::try_from(WINDOW_MINUTES * 60).expect("minutes");
    assert!(longest < 24 * 60 * 60, "{longest} seconds");
    assert!(longest <= 60 * 60, "an hour at most: {longest} seconds");
}

/// An attempt is counted before it is checked (spec 080): two hundred at once
/// from one caller let twenty through and turn the rest away; a right one is
/// taken back, so twenty-five right sign-ins in a row from one address are
/// all let in; and the caller shut out by wrong ones is shut out from
/// `is_shut` too, the pair a product calls today.
#[tokio::test]
async fn an_attempt_is_counted_before_it_is_checked() -> Result<()> {
    let handle = ready().await?;
    let now = Utc::now();
    let office = "203.0.113.50";
    for n in 1..=25 {
        assert!(
            !door::attempt(&handle, office, now).await?,
            "right sign-in {n} from one address"
        );
        door::came_in(&handle, office, now).await?;
    }

    let stranger = "203.0.113.7";
    let burst = (0..200).map(|_| {
        let handle = handle.clone();
        tokio::spawn(async move { door::attempt(&handle, stranger, now).await })
    });
    let mut let_through = 0;
    for shut in futures::future::join_all(burst).await {
        if !shut.expect("joined")? {
            let_through += 1;
        }
    }
    assert_eq!(let_through, REFUSALS, "twenty let through to be checked");
    assert!(door::is_shut(&handle, stranger, now).await?);
    assert!(!door::is_shut(&handle, office, now).await?);
    Ok(())
}
