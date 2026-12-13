use crate::db::Handle;
use crate::error::{AppError, Result};

use super::{MOST_CHANNEL_YEARS, PAIR_YEARS, RECORD_YEARS};

/// How many years this workspace keeps two people's messages: two, or fewer
/// where the owner said.
pub async fn pair_years(handle: &Handle) -> Result<i64> {
    Ok(setting(handle, "pairs")
        .await?
        .unwrap_or(PAIR_YEARS)
        .min(PAIR_YEARS))
}

/// How many years this workspace keeps a record's conversation: ten, or what
/// the owner said, and never fewer than `floor`, the longest the workspace
/// keeps any record (A33).
pub async fn record_years(handle: &Handle, floor: i64) -> Result<i64> {
    Ok(setting(handle, "records")
        .await?
        .unwrap_or(RECORD_YEARS)
        .max(floor))
}

async fn setting(handle: &Handle, which: &str) -> Result<Option<i64>> {
    let mut response = handle
        .conn()
        .query("SELECT VALUE years FROM ONLY type::record('talk_setting', $which)")
        .bind(("which", which.to_string()))
        .await
        .map_err(AppError::from)?;
    response.take(0).map_err(AppError::from)
}

/// The owner says how many years each kind of conversation is kept: two
/// people's one or two; a record's from `floor`, the longest the workspace
/// keeps a record, to ten, or to that floor where it is longer.
pub async fn set_years(
    handle: &Handle,
    pairs: i64,
    records: i64,
    floor: i64,
) -> Result<(i64, i64)> {
    if !(1..=PAIR_YEARS).contains(&pairs) {
        return Err(AppError::new("talk.years_out_of_range")
            .with("least", 1)
            .with("most", PAIR_YEARS)
            .on_field("pairs"));
    }
    let most = RECORD_YEARS.max(floor);
    if !(floor..=most).contains(&records) {
        return Err(AppError::new("talk.years_out_of_range")
            .with("least", floor)
            .with("most", most)
            .on_field("records"));
    }
    handle
        .guarded(
            "UPSERT talk_setting:pairs SET years = $pairs;
             UPSERT talk_setting:records SET years = $records;",
        )
        .bind("pairs", pairs)
        .bind("records", records)
        .run()
        .await?;
    Ok((pairs, records))
}

// How many years this workspace keeps a channel's messages; none means no
/// end, which is the default.
pub async fn channel_years(handle: &Handle) -> Result<Option<i64>> {
    setting(handle, "channels").await
}

/// A workspace admin sets, or clears, the channel retention. Clearing it
/// keeps what is there: a retention deletes only on the night's sweep.
pub async fn set_channel_years(handle: &Handle, years: Option<i64>) -> Result<Option<i64>> {
    match years {
        Some(years) if !(1..=MOST_CHANNEL_YEARS).contains(&years) => {
            Err(AppError::new("talk.channel_years_out_of_range")
                .with("least", 1)
                .with("most", MOST_CHANNEL_YEARS)
                .on_field("years"))
        }
        Some(years) => {
            handle
                .guarded("UPSERT talk_setting:channels SET years = $years;")
                .bind("years", years)
                .run()
                .await?;
            Ok(Some(years))
        }
        None => {
            handle
                .guarded("DELETE talk_setting:channels;")
                .run()
                .await?;
            Ok(None)
        }
    }
}
