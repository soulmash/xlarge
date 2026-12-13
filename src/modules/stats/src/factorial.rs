//! A 2^k full factorial (spec 109, decisions 1 and 2).
//!
//! Each factor is low (−1) or high (+1). An effect is the contrast of one
//! subset of the factors, divided by half the runs. The mean is the average
//! response. Nothing here is stored.

use rust_decimal::Decimal;
use rust_decimal::RoundingStrategy;

/// One run. `levels` lines up with the factor names, each −1 or +1.
#[derive(Debug, Clone)]
pub struct Run {
    pub response: Decimal,
    pub levels: Vec<i64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExperimentError {
    TooFew,
    TooManyFactors,
    BadLevel,
    Unbalanced,
}

/// One effect, already at the printed four decimal places.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Contrast {
    pub name: String,
    pub estimate: Decimal,
}

/// The mean and every main effect and interaction.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Design {
    pub mean: Decimal,
    pub effects: Vec<Contrast>,
}

const MIN_FACTORS: usize = 2;
const MAX_FACTORS: usize = 6;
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

fn pattern(levels: &[i64]) -> Result<u32, ExperimentError> {
    let mut bits = 0_u32;
    for (index, level) in levels.iter().enumerate() {
        match *level {
            1 => bits |= 1 << index,
            -1 => {}
            _ => return Err(ExperimentError::BadLevel),
        }
    }
    Ok(bits)
}

fn effect_name(names: &[String], mask: u32) -> String {
    let mut name = String::new();
    for (index, factor) in names.iter().enumerate() {
        if mask & (1 << index) != 0 {
            name.push_str(factor);
        }
    }
    name
}

/// Mean, main effects and interactions of one full factorial.
///
/// Every combination must appear, and the same number of times. Replicates
/// are that repeated count. The divisor is N/2, which is r·2^(k−1).
pub fn design(names: &[String], runs: &[Run]) -> Result<Design, ExperimentError> {
    let k = names.len();
    if k < MIN_FACTORS {
        return Err(ExperimentError::TooFew);
    }
    if k > MAX_FACTORS {
        return Err(ExperimentError::TooManyFactors);
    }
    let cells = 1_usize << k;
    let mut counts = vec![0_u32; cells];
    for run in runs {
        if run.levels.len() != k {
            return Err(ExperimentError::BadLevel);
        }
        let cell = pattern(&run.levels)?;
        counts[cell as usize] += 1;
    }
    let copies = counts[0];
    if copies == 0 || counts.iter().any(|count| *count != copies) {
        return Err(ExperimentError::Unbalanced);
    }
    let mut sum = Decimal::ZERO;
    for run in runs {
        sum += run.response;
    }
    let mean = sum / Decimal::from(runs.len() as u32);
    let half = Decimal::from((runs.len() / 2) as u32);
    let mut effects = Vec::with_capacity(cells - 1);
    for mask in 1..cells as u32 {
        let mut contrast = Decimal::ZERO;
        for run in runs {
            let mut sign = Decimal::ONE;
            // One level per factor: `levels` was checked to be `k` long.
            for (index, level) in run.levels.iter().enumerate() {
                if mask & (1 << index) != 0 {
                    sign *= Decimal::from(*level);
                }
            }
            contrast += run.response * sign;
        }
        effects.push(Contrast {
            name: effect_name(names, mask),
            estimate: round_to(contrast / half, PLACES),
        });
    }
    Ok(Design {
        mean: round_to(mean, PLACES),
        effects,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(levels: [i64; 3], response: i64) -> Run {
        Run {
            response: Decimal::from(response),
            levels: levels.to_vec(),
        }
    }

    fn named(study: &Design, name: &str) -> String {
        study
            .effects
            .iter()
            .find(|effect| effect.name == name)
            .unwrap_or_else(|| panic!("{name}"))
            .estimate
            .to_string()
    }

    /// DTU course 02411, sections 7.12 and 7.13. Two replicates of a 2^3.
    /// The slide prints the mean 1.00 and the effects 3.00, 2.25, 0.75,
    /// 1.75, 0.25, 0.50 and 0.50.
    #[test]
    fn the_textbook_2_3_prints_the_effects() {
        let runs = vec![
            run([-1, -1, -1], -3),
            run([-1, -1, -1], -1),
            run([1, -1, -1], 0),
            run([1, -1, -1], 1),
            run([-1, 1, -1], -1),
            run([-1, 1, -1], 0),
            run([1, 1, -1], 2),
            run([1, 1, -1], 3),
            run([-1, -1, 1], -1),
            run([-1, -1, 1], 0),
            run([1, -1, 1], 2),
            run([1, -1, 1], 1),
            run([-1, 1, 1], 1),
            run([-1, 1, 1], 1),
            run([1, 1, 1], 6),
            run([1, 1, 1], 5),
        ];
        let names = ["A", "B", "C"].map(str::to_string);
        let study = design(&names, &runs).expect("design");
        assert_eq!(study.mean.to_string(), "1.0000");
        assert_eq!(named(&study, "A"), "3.0000");
        assert_eq!(named(&study, "B"), "2.2500");
        assert_eq!(named(&study, "AB"), "0.7500");
        assert_eq!(named(&study, "C"), "1.7500");
        assert_eq!(named(&study, "AC"), "0.2500");
        assert_eq!(named(&study, "BC"), "0.5000");
        assert_eq!(named(&study, "ABC"), "0.5000");
    }

    #[test]
    fn a_missing_cell_a_bad_level_and_seven_factors_are_refused() {
        let names = ["A", "B"].map(str::to_string);
        let missing = vec![
            Run {
                response: Decimal::ONE,
                levels: vec![-1, -1],
            },
            Run {
                response: Decimal::ONE,
                levels: vec![1, -1],
            },
            Run {
                response: Decimal::ONE,
                levels: vec![-1, 1],
            },
        ];
        assert_eq!(design(&names, &missing), Err(ExperimentError::Unbalanced));
        let bad = vec![Run {
            response: Decimal::ONE,
            levels: vec![0, 1],
        }];
        assert_eq!(design(&names, &bad), Err(ExperimentError::BadLevel));
        let seven = ["A", "B", "C", "D", "E", "F", "G"].map(str::to_string);
        assert_eq!(design(&seven, &[]), Err(ExperimentError::TooManyFactors));
        assert_eq!(
            design(&["A".to_string()], &[]),
            Err(ExperimentError::TooFew)
        );
    }
}
