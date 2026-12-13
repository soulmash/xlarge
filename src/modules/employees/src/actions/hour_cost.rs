use xlarge_platform::db::Handle;
use xlarge_platform::error::{AppError, Result};
use xlarge_platform::ids;

use crate::model::{HourCost, HourCostNow, HourCostOn, SetHourCost};

use super::*;

// ───────────────────────────── hourly cost ───────────────────────────

// turkish-on-purpose: "kurus" with its cedilla is the name of the currency unit; moved verbatim from actions.rs.
/// Record what one hour of this person's time costs from a day.
///
/// The amount is what was typed, in whole kuruş. The same day again
/// corrects that row. Nothing here reads a pay card.
pub async fn set_hour_cost(handle: &Handle, input: SetHourCost) -> Result<HourCost> {
    if input.kurus < 0 {
        return Err(AppError::new("employees.hour_cost_negative").on_field("kurus"));
    }
    let employee = input
        .employee
        .trim()
        .trim_start_matches("employees:")
        .to_string();
    get(handle, &employee).await?;
    let valid_from = day(&input.valid_from, "validFrom")?;
    if let Some(row) = hour_cost_on_day(handle, &employee, &valid_from).await? {
        if row.kurus != input.kurus {
            let wrote = touched(
                handle
                    .guarded(
                        "UPDATE type::record('employee_hour_cost', $id)
                             SET kurus = $kurus, version = version + 1
                             WHERE version = $version
                             RETURN VALUE record::id(id)",
                    )
                    .bind("id", &row.id)
                    .bind("kurus", input.kurus)
                    .bind("version", row.version),
            )
            .await?;
            if !wrote {
                return Err(stale(&row.id));
            }
        }
    } else {
        let id = ids::new_id();
        handle
            .guarded(
                "CREATE type::record('employee_hour_cost', $id) SET
                     employee = type::record('employees', $employee),
                     kurus = $kurus,
                     valid_from = $valid_from",
            )
            .bind("id", &id)
            .bind("employee", &employee)
            .bind("kurus", input.kurus)
            .bind("valid_from", &valid_from)
            .run()
            .await
            .map_err(|err| {
                if err.code == "db.duplicate" {
                    stale(&employee)
                } else {
                    err
                }
            })?;
    }
    Ok(HourCost {
        employee,
        kurus: input.kurus,
        valid_from,
    })
}

/// The rate in force on a day, for a person asking through the door.
pub async fn hour_cost(handle: &Handle, asked: HourCostOn) -> Result<HourCostNow> {
    let employee = asked
        .employee
        .trim()
        .trim_start_matches("employees:")
        .to_string();
    get(handle, &employee).await?;
    let on = day(&asked.on, "on")?;
    let kurus = crate::published::hour_cost(handle, &employee, &on).await?;
    Ok(HourCostNow {
        employee,
        on,
        kurus,
    })
}
