//! Process capability (spec 109, decision 1).
//!
//! Cp and Cpk use the pooled within-subgroup standard deviation. One subgroup,
//! or a list of individuals, has no within-subgroup split, so those two use
//! the sample standard deviation, which is what the NIST handbook uses. Pp and
//! Ppk always use the sample standard deviation of every reading. The
//! histogram is the same readings, counted into ten equal-width bins. None of
//! it is stored.

use std::collections::BTreeMap;

use rust_decimal::Decimal;
use rust_decimal::MathematicalOps;
use rust_decimal::RoundingStrategy;
use rust_decimal::prelude::ToPrimitive;

/// One reading. `subgroup` groups the values whose spread is "within".
#[derive(Debug, Clone)]
pub struct Reading {
    pub subgroup: i64,
    pub value: Decimal,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CapabilityError {
    TooFew,
    NoVariation,
    NotComputable,
}

/// One bar. `from` is included. `to` is excluded, except on the last bar,
/// which includes the maximum.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bar {
    pub from: Decimal,
    pub to: Decimal,
    pub count: i64,
}

/// The figures, already at the printed four decimal places.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Capability {
    pub mean: Decimal,
    pub within: Decimal,
    pub overall: Decimal,
    pub cp: Option<Decimal>,
    pub cpk: Option<Decimal>,
    pub pp: Option<Decimal>,
    pub ppk: Option<Decimal>,
    pub histogram: Vec<Bar>,
}

const BINS: u32 = 10;
const PLACES: u32 = 4;

fn round_to(value: Decimal, places: u32) -> Decimal {
    let mut rounded = value.round_dp_with_strategy(places, RoundingStrategy::MidpointAwayFromZero);
    if rounded.is_zero() {
        rounded = Decimal::ZERO;
    }
    if rounded.scale() < places {
        rounded.rescale(places);
    }
    rounded
}

fn mean_of(values: &[Decimal]) -> Option<Decimal> {
    if values.is_empty() {
        return None;
    }
    let mut sum = Decimal::ZERO;
    for value in values {
        sum += *value;
    }
    Some(sum / Decimal::from(values.len() as u32))
}

/// Sample standard deviation, divisor n − 1.
fn sample_sd(values: &[Decimal], mean: Decimal) -> Option<Decimal> {
    if values.len() < 2 {
        return None;
    }
    let mut squares = Decimal::ZERO;
    for value in values {
        let delta = *value - mean;
        squares += delta * delta;
    }
    let variance = squares / Decimal::from((values.len() - 1) as u32);
    variance.sqrt()
}

fn within_sd(readings: &[Reading], overall: Decimal) -> Option<Decimal> {
    let mut groups: BTreeMap<i64, Vec<Decimal>> = BTreeMap::new();
    for reading in readings {
        groups
            .entry(reading.subgroup)
            .or_default()
            .push(reading.value);
    }
    let mut squares = Decimal::ZERO;
    let mut degrees: u32 = 0;
    for values in groups.values() {
        if values.len() < 2 {
            continue;
        }
        let mean = mean_of(values)?;
        for value in values {
            let delta = *value - mean;
            squares += delta * delta;
        }
        degrees += (values.len() - 1) as u32;
    }
    if degrees == 0 || groups.len() < 2 {
        return Some(overall);
    }
    (squares / Decimal::from(degrees)).sqrt()
}

fn spread(low: Option<Decimal>, high: Option<Decimal>, sigma: Decimal) -> Option<Decimal> {
    match (low, high) {
        (Some(low), Some(high)) if !sigma.is_zero() => {
            Some((high - low) / (Decimal::from(6) * sigma))
        }
        _ => None,
    }
}

fn centered(
    mean: Decimal,
    low: Option<Decimal>,
    high: Option<Decimal>,
    sigma: Decimal,
) -> Option<Decimal> {
    if sigma.is_zero() {
        return None;
    }
    let mut sides = Vec::new();
    if let Some(high) = high {
        sides.push((high - mean) / (Decimal::from(3) * sigma));
    }
    if let Some(low) = low {
        sides.push((mean - low) / (Decimal::from(3) * sigma));
    }
    sides.into_iter().min()
}

fn histogram(values: &[Decimal]) -> Option<Vec<Bar>> {
    let mut lowest = *values.first()?;
    let mut highest = lowest;
    for value in values {
        if *value < lowest {
            lowest = *value;
        }
        if *value > highest {
            highest = *value;
        }
    }
    if lowest == highest {
        return None;
    }
    let width = (highest - lowest) / Decimal::from(BINS);
    if width.is_zero() {
        return None;
    }
    let mut counts = [0i64; BINS as usize];
    for value in values {
        // The bar a value falls in: its distance from the lowest, in whole
        // widths. Never negative, so toward zero is its floor.
        let mut index = xlarge_platform::Rounding::Down
            .apply((*value - lowest) / width, 0)
            .to_i64()
            .unwrap_or(0);
        if index < 0 {
            index = 0;
        }
        if index >= i64::from(BINS) {
            index = i64::from(BINS) - 1;
        }
        counts[index as usize] += 1;
    }
    let mut bars = Vec::with_capacity(BINS as usize);
    for index in 0..BINS {
        let from = lowest + Decimal::from(index) * width;
        let to = if index + 1 == BINS {
            highest
        } else {
            lowest + Decimal::from(index + 1) * width
        };
        bars.push(Bar {
            from,
            to,
            count: counts[index as usize],
        });
    }
    Some(bars)
}

/// Cp, Cpk, Pp, Ppk and the histogram of one study.
pub fn capability(
    readings: &[Reading],
    low: Option<Decimal>,
    high: Option<Decimal>,
) -> Result<Capability, CapabilityError> {
    if readings.len() < 2 {
        return Err(CapabilityError::TooFew);
    }
    let values: Vec<Decimal> = readings.iter().map(|reading| reading.value).collect();
    let mean = mean_of(&values).ok_or(CapabilityError::NotComputable)?;
    let overall = sample_sd(&values, mean).ok_or(CapabilityError::NotComputable)?;
    if overall.is_zero() {
        return Err(CapabilityError::NoVariation);
    }
    let within = within_sd(readings, overall).ok_or(CapabilityError::NotComputable)?;
    if within.is_zero() {
        return Err(CapabilityError::NoVariation);
    }
    let bars = histogram(&values).ok_or(CapabilityError::NoVariation)?;
    Ok(Capability {
        mean: round_to(mean, PLACES),
        within: round_to(within, PLACES),
        overall: round_to(overall, PLACES),
        cp: spread(low, high, within).map(|value| round_to(value, PLACES)),
        cpk: centered(mean, low, high, within).map(|value| round_to(value, PLACES)),
        pp: spread(low, high, overall).map(|value| round_to(value, PLACES)),
        ppk: centered(mean, low, high, overall).map(|value| round_to(value, PLACES)),
        histogram: bars,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn one_group(values: &[i64]) -> Vec<Reading> {
        values
            .iter()
            .map(|value| Reading {
                subgroup: 1,
                value: Decimal::from(*value),
            })
            .collect()
    }

    /// NIST/SEMATECH handbook, section 6.1.6: USL 20, LSL 8, mean 16, s = 2,
    /// Cp = 1 and Cpk = 0.6667. The five readings are that mean and that
    /// sample standard deviation exactly.
    #[test]
    fn the_nist_example_prints_cpk_0_6667() {
        let study = capability(
            &one_group(&[14, 14, 16, 18, 18]),
            Some(Decimal::from(8)),
            Some(Decimal::from(20)),
        )
        .expect("capability");
        assert_eq!(study.mean.to_string(), "16.0000");
        assert_eq!(study.within.to_string(), "2.0000");
        assert_eq!(study.overall.to_string(), "2.0000");
        assert_eq!(study.cp.unwrap().to_string(), "1.0000");
        assert_eq!(study.cpk.unwrap().to_string(), "0.6667");
        assert_eq!(study.pp.unwrap().to_string(), "1.0000");
        assert_eq!(study.ppk.unwrap().to_string(), "0.6667");
        let counted: i64 = study.histogram.iter().map(|bar| bar.count).sum();
        assert_eq!(counted, 5);
        assert_eq!(study.histogram.first().unwrap().from, Decimal::from(14));
        assert_eq!(study.histogram.last().unwrap().to, Decimal::from(18));
    }

    /// Two shifted subgroups: the within spread is smaller than the overall
    /// spread, so Cp is above Pp.
    #[test]
    fn shifted_subgroups_keep_the_drift_out_of_cpk() {
        let readings = vec![
            Reading {
                subgroup: 1,
                value: Decimal::from(10),
            },
            Reading {
                subgroup: 1,
                value: Decimal::from(12),
            },
            Reading {
                subgroup: 2,
                value: Decimal::from(20),
            },
            Reading {
                subgroup: 2,
                value: Decimal::from(22),
            },
        ];
        let study = capability(&readings, Some(Decimal::ZERO), Some(Decimal::from(32)))
            .expect("capability");
        assert_eq!(study.cp.unwrap().to_string(), "3.7712");
        assert_eq!(study.cpk.unwrap().to_string(), "3.7712");
        assert_eq!(study.pp.unwrap().to_string(), "0.9058");
        assert_eq!(study.ppk.unwrap().to_string(), "0.9058");
        assert!(study.cp.unwrap() > study.pp.unwrap());
    }

    #[test]
    fn one_limit_has_no_cp_and_two_equal_readings_are_refused() {
        let upper = capability(
            &one_group(&[14, 14, 16, 18, 18]),
            None,
            Some(Decimal::from(20)),
        )
        .expect("upper");
        assert!(upper.cp.is_none());
        assert_eq!(upper.cpk.unwrap().to_string(), "0.6667");
        assert_eq!(
            capability(
                &one_group(&[5, 5]),
                Some(Decimal::ZERO),
                Some(Decimal::from(10))
            ),
            Err(CapabilityError::NoVariation)
        );
        assert_eq!(
            capability(
                &one_group(&[5]),
                Some(Decimal::ZERO),
                Some(Decimal::from(10))
            ),
            Err(CapabilityError::TooFew)
        );
    }
}
