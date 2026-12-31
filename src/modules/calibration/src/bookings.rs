//! An instrument's bookings and its calibration (spec 034).
//!
//! Booking is equipment's; whether an instrument may be used on a day is this
//! module's lock. So the check is a before-hook of this module on
//! `equipment.book`: where calibration is granted, a booking that starts on a
//! day the lock denies is refused with the lock's own code and due day. An
//! instrument nobody put under calibration is booked, and result entry's lock
//! stays the hard gate for a measurement.
//!
//! And where it is cheap, a warning that refuses nothing: the coming bookings
//! during which an instrument's calibration falls due, hung in the bookings
//! screen (ADR 0025). A booking that runs past the due day is accepted; the
//! measurement taken after it is refused at entry.
//!
//! The hook runs before the write and outside its transaction ("two
//! before-hooks are two calls"). A reading recorded or a programme retired
//! between the two is not seen; by day, that matters only at midnight.

use chrono::{DateTime, Duration, Utc};
use serde::Serialize;
use xlarge_platform::clock::{self, LocalDay};
use xlarge_platform::db::Handle;
use xlarge_platform::error::{AppError, Result};
use xlarge_platform::registry::{ActionDef, ActionKind, HookDef, When};

use crate::published::{self, Lock};

/// How far ahead the warning looks: as far as the bookings screen does.
const AHEAD_DAYS: i64 = 30;

/// Refuses a booking of `equipment` (an id) that starts on `on_day` when the
/// lock denies the instrument that day; says nothing for one never enrolled.
pub async fn refuse_a_booking(handle: &Handle, equipment: &str, on_day: &str) -> Result<()> {
    match published::lock_status(handle, equipment, on_day).await? {
        Lock::Denied {
            code,
            due_on,
            parent,
            ..
        } => Err(AppError::new(&code)
            .with("dueOn", due_on.unwrap_or_default())
            .with("parent", parent.unwrap_or_default())
            .on_field("startsAt")),
        Lock::Allowed { .. } | Lock::NotConfigured { .. } => Ok(()),
    }
}

/// A coming booking during which its instrument's calibration falls due.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DueInBooking {
    pub id: String,
    pub equipment: String,
    pub purpose: String,
    pub starts_at: DateTime<Utc>,
    pub ends_at: DateTime<Utc>,
    pub due_on: String,
}

/// The live bookings of the coming thirty days whose instrument's
/// calibration, in force on the booking's first day, falls due before its
/// last: the instrument is fine when the booking begins and overdue before it
/// ends. Days are the workspace's.
pub async fn due_in_bookings(
    handle: &Handle,
    now: DateTime<Utc>,
    timezone: &str,
) -> Result<Vec<DueInBooking>> {
    let slots = xlarge_module_equipment::published::coming_bookings(
        handle,
        now,
        now + Duration::days(AHEAD_DAYS),
    )
    .await?;
    let mut due = Vec::new();
    for slot in slots {
        let first = LocalDay::of(slot.starts_at, timezone).to_string();
        // A booking runs up to its end and not including it, so its last day
        // is the day of the instant just before.
        let last = LocalDay::of(slot.ends_at - Duration::nanoseconds(1), timezone).to_string();
        if first == last {
            continue;
        }
        if let Lock::Allowed { due_on, .. } =
            published::lock_status(handle, &slot.equipment_id, &first).await?
            && due_on < last
        {
            due.push(DueInBooking {
                id: slot.id,
                equipment: slot.code,
                purpose: slot.purpose,
                starts_at: slot.starts_at,
                ends_at: slot.ends_at,
                due_on,
            });
        }
    }
    Ok(due)
}

pub fn hooks() -> Vec<HookDef> {
    vec![HookDef {
        name: "calibration.a_booking_starts_in_date",
        action: "equipment.book",
        when: When::Before,
        summary: "An instrument the calibration lock denies on a booking's first day is not booked",
        handler: |ctx, input, _| {
            Box::pin(async move {
                // What the action itself cannot read, it refuses itself.
                let Some(starts) = input["startsAt"].as_str() else {
                    return Ok(());
                };
                let Some(at) = clock::instant(starts, ctx.timezone()) else {
                    return Ok(());
                };
                // By its id from its own screen, or by its code.
                let id = match (input["id"].as_str(), input["equipment"].as_str()) {
                    (Some(id), _) => id.to_string(),
                    (None, Some(code)) => {
                        match xlarge_module_equipment::published::by_code(ctx.handle(), code)
                            .await?
                        {
                            Some(found) => found.id,
                            None => return Ok(()),
                        }
                    }
                    (None, None) => return Ok(()),
                };
                let day = LocalDay::of(at, ctx.timezone()).to_string();
                refuse_a_booking(ctx.handle(), &id, &day).await
            })
        },
    }]
}

pub fn definitions() -> Vec<ActionDef> {
    vec![ActionDef {
        name: "calibration.due_in_bookings",
        permission: "calibration.read",
        kind: ActionKind::Read,
        confirm: false,
        script_safe: true,
        summary: "The coming bookings during which an instrument's calibration falls due",
        personal: &[],
        handler: |ctx, _input| {
            Box::pin(async move {
                let due = due_in_bookings(ctx.handle(), ctx.now(), ctx.timezone()).await?;
                serde_json::to_value(due).map_err(|_| AppError::internal("action.bad_output"))
            })
        },
    }]
}
