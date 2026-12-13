//! Turkish statutory annual-leave entitlement on the hire anniversary (spec 205).

use chrono::{Datelike, Months, NaiveDate};
use serde::{Deserialize, Serialize};
use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DateOutOfRange;

impl fmt::Display for DateOutOfRange {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("the annual-leave anniversary is outside the supported date range")
    }
}

impl std::error::Error for DateOutOfRange {}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AgeBand {
    EighteenOrYounger,
    From19To49,
    FiftyOrOlder,
}

impl AgeBand {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::EighteenOrYounger => "18_or_younger",
            Self::From19To49 => "19_to_49",
            Self::FiftyOrOlder => "50_or_older",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Service {
    pub anniversary: NaiveDate,
    pub completed_years: u32,
    pub base_days: u16,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Grant {
    pub service: Service,
    pub age_band: AgeBand,
    pub age_minimum_days: u16,
    pub final_days: u16,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", tag = "state")]
pub enum Entitlement {
    NotDue,
    NeedsBirthDate { service: Service },
    Due { grant: Grant },
}

fn after_years(day: NaiveDate, years: u32) -> Result<NaiveDate, DateOutOfRange> {
    let months = years.checked_mul(12).ok_or(DateOutOfRange)?;
    day.checked_add_months(Months::new(months))
        .ok_or(DateOutOfRange)
}

pub fn anniversary(
    hire_date: NaiveDate,
    completed_years: u32,
) -> Result<NaiveDate, DateOutOfRange> {
    after_years(hire_date, completed_years)
}

pub fn entitlement(
    hire_date: NaiveDate,
    birth_date: Option<NaiveDate>,
    on: NaiveDate,
) -> Result<Entitlement, DateOutOfRange> {
    if on < hire_date {
        return Ok(Entitlement::NotDue);
    }
    let completed_years =
        u32::try_from(on.year() - hire_date.year()).map_err(|_| DateOutOfRange)?;
    let anniversary = anniversary(hire_date, completed_years)?;
    if completed_years == 0 || on != anniversary {
        return Ok(Entitlement::NotDue);
    }
    let base_days = match completed_years {
        1..=5 => 14,
        6..=14 => 20,
        _ => 26,
    };
    let service = Service {
        anniversary,
        completed_years,
        base_days,
    };
    let Some(birth_date) = birth_date else {
        return Ok(Entitlement::NeedsBirthDate { service });
    };
    let age_band = if on < after_years(birth_date, 19)? {
        AgeBand::EighteenOrYounger
    } else if on >= after_years(birth_date, 50)? {
        AgeBand::FiftyOrOlder
    } else {
        AgeBand::From19To49
    };
    let age_minimum_days = match age_band {
        AgeBand::EighteenOrYounger | AgeBand::FiftyOrOlder => 20,
        AgeBand::From19To49 => 0,
    };
    Ok(Entitlement::Due {
        grant: Grant {
            service,
            age_band,
            age_minimum_days,
            final_days: base_days.max(age_minimum_days),
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day(text: &str) -> NaiveDate {
        NaiveDate::parse_from_str(text, "%Y-%m-%d").expect("a worked date")
    }

    fn granted(hire: &str, birth: &str, on: &str) -> Grant {
        match entitlement(day(hire), Some(day(birth)), day(on)).expect("supported dates") {
            Entitlement::Due { grant } => grant,
            other => panic!("expected a grant on {on}, got {other:?}"),
        }
    }

    #[test]
    fn nothing_is_due_before_the_first_hire_anniversary() {
        let hire = day("2025-04-10");
        for on in ["2025-04-10", "2026-04-09", "2026-04-11"] {
            assert_eq!(
                entitlement(hire, Some(day("1990-01-01")), day(on)).expect("supported dates"),
                Entitlement::NotDue
            );
        }
    }

    #[test]
    fn article_53_service_bands_include_their_stated_boundaries() {
        for (on, years, days) in [
            ("2021-06-15", 1, 14),
            ("2025-06-15", 5, 14),
            ("2026-06-15", 6, 20),
            ("2034-06-15", 14, 20),
            ("2035-06-15", 15, 26),
            ("2050-06-15", 30, 26),
        ] {
            let grant = granted("2020-06-15", "1990-01-01", on);
            assert_eq!(grant.service.completed_years, years);
            assert_eq!(grant.service.base_days, days);
            assert_eq!(grant.final_days, days);
        }
    }

    #[test]
    fn article_53_includes_eighteen_and_ends_the_age_minimum_at_nineteen() {
        for (birth, expected_band, expected_minimum, expected_days) in [
            ("2008-06-16", AgeBand::EighteenOrYounger, 20, 20),
            ("2008-06-15", AgeBand::EighteenOrYounger, 20, 20),
            ("2007-06-16", AgeBand::EighteenOrYounger, 20, 20),
            ("2007-06-15", AgeBand::From19To49, 0, 14),
        ] {
            let grant = granted("2025-06-15", birth, "2026-06-15");
            assert_eq!(grant.age_band, expected_band, "birth date {birth}");
            assert_eq!(grant.service.base_days, 14, "birth date {birth}");
            assert_eq!(
                grant.age_minimum_days, expected_minimum,
                "birth date {birth}"
            );
            assert_eq!(grant.final_days, expected_days, "birth date {birth}");
        }
    }

    #[test]
    fn the_fiftieth_birthday_starts_the_twenty_day_minimum() {
        let at_forty_nine = granted("2021-06-15", "1976-06-16", "2026-06-15");
        assert_eq!(at_forty_nine.age_band, AgeBand::From19To49);
        assert_eq!(at_forty_nine.final_days, 14);

        let at_fifty = granted("2021-06-15", "1976-06-15", "2026-06-15");
        assert_eq!(at_fifty.age_band, AgeBand::FiftyOrOlder);
        assert_eq!(at_fifty.age_minimum_days, 20);
        assert_eq!(at_fifty.final_days, 20);
    }

    #[test]
    fn the_age_minimum_never_reduces_the_twenty_six_day_grant() {
        let grant = granted("2010-06-15", "1975-06-15", "2025-06-15");
        assert_eq!(grant.age_band, AgeBand::FiftyOrOlder);
        assert_eq!(grant.service.base_days, 26);
        assert_eq!(grant.age_minimum_days, 20);
        assert_eq!(grant.final_days, 26);
    }

    #[test]
    fn a_missing_birth_date_is_incomplete_and_never_guessed() {
        let result =
            entitlement(day("2020-06-15"), None, day("2025-06-15")).expect("supported dates");
        let Entitlement::NeedsBirthDate { service } = result else {
            panic!("a missing birth date must be visible");
        };
        assert_eq!(service.completed_years, 5);
        assert_eq!(service.base_days, 14);
    }

    #[test]
    fn a_leap_day_hire_uses_the_last_day_of_february_in_common_years() {
        let grant = granted("2024-02-29", "1990-01-01", "2025-02-28");
        assert_eq!(grant.service.anniversary, day("2025-02-28"));
        assert_eq!(grant.final_days, 14);
        assert_eq!(
            entitlement(
                day("2024-02-29"),
                Some(day("1990-01-01")),
                day("2028-02-29")
            )
            .expect("supported dates"),
            Entitlement::Due {
                grant: Grant {
                    service: Service {
                        anniversary: day("2028-02-29"),
                        completed_years: 4,
                        base_days: 14,
                    },
                    age_band: AgeBand::From19To49,
                    age_minimum_days: 0,
                    final_days: 14,
                },
            }
        );
    }
}
