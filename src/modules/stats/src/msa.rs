//! Crossed ANOVA gauge R&R (spec 109, decisions 1 and 2).
//!
//! AIAG MSA pools the operator-by-part interaction into the equipment term
//! when its F is below the 5% critical value, then reads repeatability,
//! reproducibility, %GRR and ndc from the variance components. The number of
//! distinct categories is the truncation of 1.41 × part variation / GRR, the
//! factor the manual prints, not a freshly rounded square root of two.
//! Nothing here is stored. The caller reads it from the readings.

use std::collections::{BTreeMap, BTreeSet};
use std::str::FromStr;

use rust_decimal::Decimal;
use rust_decimal::MathematicalOps;
use rust_decimal::RoundingStrategy;
use rust_decimal::prelude::ToPrimitive;

/// One cell of a parts × operators × repeats study.
#[derive(Debug, Clone)]
pub struct Observation {
    pub operator: String,
    pub part: String,
    pub trial: i64,
    pub value: Decimal,
}

/// Why a study has no gauge figure.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GaugeError {
    /// A cell is missing, or a repeat count is not the same in every cell.
    Unbalanced,
    /// Fewer than two operators, two parts, or two repeats.
    TooFew,
    /// The same operator, part and repeat was given twice.
    Repeat,
    /// Every reading is the same, so a percentage of variation is not defined.
    NoVariation,
    /// The F critical value, or a square root, could not be computed.
    NotComputable,
}

/// One row of the ANOVA table, before any pooling. Sums of squares are at
/// four decimal places, which is how the manual prints them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AnovaLine {
    pub source: &'static str,
    pub df: u32,
    pub ss: Decimal,
}

/// The figures a study shows. Variances were combined in full precision and
/// only these printed digits are handed back.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Gauge {
    pub pooled: bool,
    pub anova: Vec<AnovaLine>,
    /// Equipment variation, 6σ, six decimal places.
    pub repeatability: Decimal,
    /// Appraiser variation, 6σ, including the interaction when it was not pooled.
    pub reproducibility: Decimal,
    /// Percent of total variation, one decimal place.
    pub percent_grr: Decimal,
    /// Truncated. Absent when the gauge variation is zero.
    pub ndc: Option<i64>,
    /// `acceptable` below 10, `conditional` through 30, otherwise `unacceptable`.
    pub band: &'static str,
}

const SIX: u32 = 6;
const FOUR: u32 = 4;

fn literal(text: &str) -> Decimal {
    Decimal::from_str(text).expect(text)
}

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

fn div(left: Decimal, right: Decimal) -> Option<Decimal> {
    if right.is_zero() {
        None
    } else {
        Some(left / right)
    }
}

fn non_negative(value: Decimal) -> Decimal {
    if value.is_sign_negative() {
        Decimal::ZERO
    } else {
        value
    }
}

/// Lanczos ln Γ(z) for z ≥ 1, the range a gauge study's degrees of freedom
/// produce (df / 2 ≥ 1). The coefficients are the g = 7 series, written as
/// decimals so the F comparison never passes through a float.
fn ln_gamma(z: Decimal) -> Option<Decimal> {
    const COEF: [&str; 9] = [
        "0.99999999999980993",
        "676.5203681218851",
        "-1259.1392167224028",
        "771.32342877765313",
        "-176.61502916214059",
        "12.507343278686905",
        "-0.13857109526572012",
        "0.0000099843695780195716",
        "0.00000015056327351493116",
    ];
    let g = literal("7");
    let half = literal("0.5");
    let argument = z - Decimal::ONE;
    let mut series = literal(COEF[0]);
    for (index, coef) in COEF.iter().enumerate().skip(1) {
        let term = div(literal(coef), argument + Decimal::from(index as u32))?;
        series += term;
    }
    let t = argument + g + half;
    let ln_sqrt_2pi = literal("0.91893853320467274178032973640562");
    let ln_series = series.checked_ln()?;
    let ln_t = t.checked_ln()?;
    Some(ln_sqrt_2pi + (argument + half) * ln_t - t + ln_series)
}

/// Lentz's continued fraction for the incomplete beta (Numerical Recipes).
fn beta_cf(a: Decimal, b: Decimal, x: Decimal) -> Option<Decimal> {
    let eps = literal("0.00000000000001");
    let tiny = literal("0.0000000000000000000000000001");
    let qab = a + b;
    let qap = a + Decimal::ONE;
    let qam = a - Decimal::ONE;
    let mut c = Decimal::ONE;
    let mut d = Decimal::ONE - div(qab * x, qap)?;
    if d.abs() < tiny {
        d = tiny;
    }
    d = div(Decimal::ONE, d)?;
    let mut h = d;
    for m in 1..=200 {
        let m = Decimal::from(m);
        let two_m = Decimal::from(2) * m;
        let even = div(m * (b - m) * x, (qam + two_m) * (a + two_m))?;
        d = Decimal::ONE + even * d;
        if d.abs() < tiny {
            d = tiny;
        }
        c = Decimal::ONE + div(even, c)?;
        if c.abs() < tiny {
            c = tiny;
        }
        d = div(Decimal::ONE, d)?;
        h *= d * c;
        let odd = div(-(a + m) * (qab + m) * x, (a + two_m) * (qap + two_m))?;
        d = Decimal::ONE + odd * d;
        if d.abs() < tiny {
            d = tiny;
        }
        c = Decimal::ONE + div(odd, c)?;
        if c.abs() < tiny {
            c = tiny;
        }
        d = div(Decimal::ONE, d)?;
        let delta = d * c;
        h *= delta;
        if (delta - Decimal::ONE).abs() < eps {
            return Some(h);
        }
    }
    Some(h)
}

/// Regularised incomplete beta I_x(a, b).
fn regularized_beta(x: Decimal, a: Decimal, b: Decimal) -> Option<Decimal> {
    if x <= Decimal::ZERO {
        return Some(Decimal::ZERO);
    }
    if x >= Decimal::ONE {
        return Some(Decimal::ONE);
    }
    let threshold = div(a + Decimal::ONE, a + b + Decimal::from(2))?;
    let ln_beta = ln_gamma(a + b)? - ln_gamma(a)? - ln_gamma(b)?;
    let front_ln = ln_beta + a * x.checked_ln()? + b * (Decimal::ONE - x).checked_ln()?;
    // A far tail underflows the front factor. That tail is already 0, and the
    // complement branch below turns the same 0 into 1. The 5% point, where the
    // factor is ordinary, is untouched.
    let front = match front_ln.checked_exp() {
        Some(value) => value,
        None if front_ln.is_sign_negative() => Decimal::ZERO,
        None => return None,
    };
    if x < threshold {
        Some(div(front * beta_cf(a, b, x)?, a)?)
    } else {
        Some(Decimal::ONE - div(front * beta_cf(b, a, Decimal::ONE - x)?, b)?)
    }
}

/// Upper-tail probability of an F variate with the given degrees of freedom.
fn f_survival(f: Decimal, d1: u32, d2: u32) -> Option<Decimal> {
    let numerator = Decimal::from(d1);
    let denominator = Decimal::from(d2);
    let x = div(denominator, denominator + numerator * f)?;
    regularized_beta(
        x,
        denominator / Decimal::from(2),
        numerator / Decimal::from(2),
    )
}

/// The 5% critical value. Eighty bisections is far past the digit that decides
/// whether an interaction is pooled.
fn f_critical(d1: u32, d2: u32) -> Option<Decimal> {
    let alpha = literal("0.05");
    let mut lo = literal("0.0000001");
    let mut hi = literal("100000");
    if f_survival(lo, d1, d2)? <= alpha {
        return Some(lo);
    }
    if f_survival(hi, d1, d2)? > alpha {
        return None;
    }
    for _ in 0..80 {
        let mid = (lo + hi) / Decimal::from(2);
        if f_survival(mid, d1, d2)? > alpha {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    Some((lo + hi) / Decimal::from(2))
}

fn mean_of(values: &[Decimal]) -> Option<Decimal> {
    if values.is_empty() {
        return None;
    }
    let mut sum = Decimal::ZERO;
    for value in values {
        sum += *value;
    }
    div(sum, Decimal::from(values.len() as u32))
}

struct Squares {
    appraiser: Decimal,
    part: Decimal,
    interaction: Decimal,
    equipment: Decimal,
    operators: u32,
    parts: u32,
    trials: u32,
}

fn squares(readings: &[Observation]) -> Result<Squares, GaugeError> {
    let mut seen: BTreeMap<(String, String, i64), Decimal> = BTreeMap::new();
    let mut operators = BTreeSet::new();
    let mut parts = BTreeSet::new();
    let mut trials = BTreeSet::new();
    for reading in readings {
        operators.insert(reading.operator.clone());
        parts.insert(reading.part.clone());
        trials.insert(reading.trial);
        if seen
            .insert(
                (
                    reading.operator.clone(),
                    reading.part.clone(),
                    reading.trial,
                ),
                reading.value,
            )
            .is_some()
        {
            return Err(GaugeError::Repeat);
        }
    }
    if operators.len() < 2 || parts.len() < 2 || trials.len() < 2 {
        return Err(GaugeError::TooFew);
    }
    if operators.len() * parts.len() * trials.len() != seen.len() {
        return Err(GaugeError::Unbalanced);
    }
    let n_operators = operators.len() as u32;
    let n_parts = parts.len() as u32;
    let n_trials = trials.len() as u32;
    let mut all = Vec::with_capacity(seen.len());
    let mut by_operator: BTreeMap<&str, Vec<Decimal>> = BTreeMap::new();
    let mut by_part: BTreeMap<&str, Vec<Decimal>> = BTreeMap::new();
    let mut by_cell: BTreeMap<(&str, &str), Vec<Decimal>> = BTreeMap::new();
    for ((operator, part, _), value) in &seen {
        all.push(*value);
        by_operator
            .entry(operator.as_str())
            .or_default()
            .push(*value);
        by_part.entry(part.as_str()).or_default().push(*value);
        by_cell
            .entry((operator.as_str(), part.as_str()))
            .or_default()
            .push(*value);
    }
    let grand = mean_of(&all).ok_or(GaugeError::NotComputable)?;
    let mut operator_mean = BTreeMap::new();
    for (operator, values) in &by_operator {
        operator_mean.insert(*operator, mean_of(values).ok_or(GaugeError::NotComputable)?);
    }
    let mut part_mean = BTreeMap::new();
    for (part, values) in &by_part {
        part_mean.insert(*part, mean_of(values).ok_or(GaugeError::NotComputable)?);
    }
    let mut cell_mean = BTreeMap::new();
    for (cell, values) in &by_cell {
        cell_mean.insert(*cell, mean_of(values).ok_or(GaugeError::NotComputable)?);
    }
    let mut ss_appraiser = Decimal::ZERO;
    for mean in operator_mean.values() {
        let delta = *mean - grand;
        ss_appraiser += delta * delta;
    }
    ss_appraiser *= Decimal::from(n_parts * n_trials);
    let mut ss_part = Decimal::ZERO;
    for mean in part_mean.values() {
        let delta = *mean - grand;
        ss_part += delta * delta;
    }
    ss_part *= Decimal::from(n_operators * n_trials);
    let mut ss_interaction = Decimal::ZERO;
    for operator in &operators {
        for part in &parts {
            let cell = cell_mean[&(operator.as_str(), part.as_str())];
            let delta = cell - operator_mean[operator.as_str()] - part_mean[part.as_str()] + grand;
            ss_interaction += delta * delta;
        }
    }
    ss_interaction *= Decimal::from(n_trials);
    let mut ss_equipment = Decimal::ZERO;
    for ((operator, part, _), value) in &seen {
        let delta = *value - cell_mean[&(operator.as_str(), part.as_str())];
        ss_equipment += delta * delta;
    }
    Ok(Squares {
        appraiser: ss_appraiser,
        part: ss_part,
        interaction: ss_interaction,
        equipment: ss_equipment,
        operators: n_operators,
        parts: n_parts,
        trials: n_trials,
    })
}

fn band_of(percent: Decimal) -> &'static str {
    if percent < Decimal::from(10) {
        "acceptable"
    } else if percent <= Decimal::from(30) {
        "conditional"
    } else {
        "unacceptable"
    }
}

/// The gauge figures of a balanced study.
pub fn gauge(readings: &[Observation]) -> Result<Gauge, GaugeError> {
    let squares = squares(readings)?;
    let df_appraiser = squares.operators - 1;
    let df_part = squares.parts - 1;
    let df_interaction = df_appraiser * df_part;
    let df_equipment = squares.operators * squares.parts * (squares.trials - 1);
    let ms_appraiser =
        div(squares.appraiser, Decimal::from(df_appraiser)).ok_or(GaugeError::NotComputable)?;
    let ms_part = div(squares.part, Decimal::from(df_part)).ok_or(GaugeError::NotComputable)?;
    let ms_interaction =
        div(squares.interaction, Decimal::from(df_interaction)).ok_or(GaugeError::NotComputable)?;
    let ms_equipment =
        div(squares.equipment, Decimal::from(df_equipment)).ok_or(GaugeError::NotComputable)?;
    let pooled = if ms_equipment.is_zero() {
        ms_interaction.is_zero()
    } else {
        let ratio = div(ms_interaction, ms_equipment).ok_or(GaugeError::NotComputable)?;
        let critical = f_critical(df_interaction, df_equipment).ok_or(GaugeError::NotComputable)?;
        ratio < critical
    };
    let (variance_equipment, variance_appraiser, variance_interaction, variance_part) = if pooled {
        let df_error = df_interaction + df_equipment;
        let ms_error = div(
            squares.interaction + squares.equipment,
            Decimal::from(df_error),
        )
        .ok_or(GaugeError::NotComputable)?;
        let per_appraiser = Decimal::from(squares.parts * squares.trials);
        let per_part = Decimal::from(squares.operators * squares.trials);
        (
            ms_error,
            non_negative(
                div(ms_appraiser - ms_error, per_appraiser).ok_or(GaugeError::NotComputable)?,
            ),
            Decimal::ZERO,
            non_negative(div(ms_part - ms_error, per_part).ok_or(GaugeError::NotComputable)?),
        )
    } else {
        let per_trial = Decimal::from(squares.trials);
        let per_appraiser = Decimal::from(squares.parts * squares.trials);
        let per_part = Decimal::from(squares.operators * squares.trials);
        (
            ms_equipment,
            non_negative(
                div(ms_appraiser - ms_interaction, per_appraiser)
                    .ok_or(GaugeError::NotComputable)?,
            ),
            non_negative(
                div(ms_interaction - ms_equipment, per_trial).ok_or(GaugeError::NotComputable)?,
            ),
            non_negative(div(ms_part - ms_interaction, per_part).ok_or(GaugeError::NotComputable)?),
        )
    };
    let variance_reproducibility = variance_appraiser + variance_interaction;
    let variance_grr = variance_equipment + variance_reproducibility;
    let variance_total = variance_grr + variance_part;
    if variance_total.is_zero() {
        return Err(GaugeError::NoVariation);
    }
    let sigma_equipment = variance_equipment.sqrt().ok_or(GaugeError::NotComputable)?;
    let sigma_reproducibility = variance_reproducibility
        .sqrt()
        .ok_or(GaugeError::NotComputable)?;
    let sigma_grr = variance_grr.sqrt().ok_or(GaugeError::NotComputable)?;
    let sigma_part = variance_part.sqrt().ok_or(GaugeError::NotComputable)?;
    let sigma_total = variance_total.sqrt().ok_or(GaugeError::NotComputable)?;
    let six = Decimal::from(6);
    let percent = div(literal("100") * sigma_grr, sigma_total).ok_or(GaugeError::NotComputable)?;
    let percent_grr = round_to(percent, 1);
    let ndc = if sigma_grr.is_zero() {
        None
    } else {
        let ratio =
            div(literal("1.41") * sigma_part, sigma_grr).ok_or(GaugeError::NotComputable)?;
        // Truncated, as the manual defines ndc: the ratio is never negative,
        // so toward zero is its floor.
        xlarge_platform::Rounding::Down.apply(ratio, 0).to_i64()
    };
    let total = squares.appraiser + squares.part + squares.interaction + squares.equipment;
    Ok(Gauge {
        pooled,
        anova: vec![
            AnovaLine {
                source: "appraiser",
                df: df_appraiser,
                ss: round_to(squares.appraiser, FOUR),
            },
            AnovaLine {
                source: "part",
                df: df_part,
                ss: round_to(squares.part, FOUR),
            },
            AnovaLine {
                source: "interaction",
                df: df_interaction,
                ss: round_to(squares.interaction, FOUR),
            },
            AnovaLine {
                source: "equipment",
                df: df_equipment,
                ss: round_to(squares.equipment, FOUR),
            },
            AnovaLine {
                source: "total",
                df: squares.operators * squares.parts * squares.trials - 1,
                ss: round_to(total, FOUR),
            },
        ],
        repeatability: round_to(six * sigma_equipment, SIX),
        reproducibility: round_to(six * sigma_reproducibility, SIX),
        percent_grr,
        ndc,
        band: band_of(percent_grr),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn observations(text: &str) -> Vec<Observation> {
        let mut out = Vec::new();
        for line in text.lines() {
            let line = line.trim();
            if line.is_empty() {
                continue;
            }
            let mut bits = line.split(',');
            let operator = bits.next().expect("operator").to_string();
            let trial: i64 = bits.next().expect("trial").parse().expect("trial");
            for (index, value) in bits.enumerate() {
                out.push(Observation {
                    operator: operator.clone(),
                    part: (index + 1).to_string(),
                    trial,
                    value: Decimal::from_str(value).expect(value),
                });
            }
        }
        out
    }

    fn close(got: Decimal, expect: &str) {
        let expect = Decimal::from_str(expect).expect(expect);
        assert_eq!(got, expect, "got {got} expected {expect}");
    }

    #[test]
    fn the_f_critical_value_sits_on_the_printed_table() {
        let gamma_one = ln_gamma(Decimal::ONE).expect("ln gamma 1");
        assert!(gamma_one.abs() < literal("0.000001"), "{gamma_one}");
        let gamma_six = ln_gamma(Decimal::from(6)).expect("ln gamma 6");
        let ln_120 = literal("120").ln();
        assert!(
            (gamma_six - ln_120).abs() < literal("0.000001"),
            "{gamma_six} vs {ln_120}"
        );
        let at_one = f_critical(1, 60).expect("F 1, 60");
        assert!(
            at_one > literal("3.95") && at_one < literal("4.05"),
            "{at_one}"
        );
        let at_interaction = f_critical(18, 60).expect("F 18, 60");
        assert!(
            at_interaction > literal("1.70") && at_interaction < literal("1.80"),
            "{at_interaction}"
        );
    }

    /// AIAG MSA, 4th edition, the crossed example: 3 appraisers, 10 parts,
    /// 3 trials. Table A 4's sums of squares, then the pooled %GRR 27.9 and
    /// ndc 4.
    #[test]
    fn the_aiag_example_prints_27_9_percent_and_ndc_4() {
        let gauge = gauge(&observations(include_str!("../tests/aiag.txt"))).expect("gauge");
        assert!(gauge.pooled);
        let line = |source: &str| {
            gauge
                .anova
                .iter()
                .find(|line| line.source == source)
                .expect(source)
        };
        assert_eq!(line("appraiser").df, 2);
        close(line("appraiser").ss, "3.1673");
        assert_eq!(line("part").df, 9);
        close(line("part").ss, "88.3619");
        assert_eq!(line("interaction").df, 18);
        close(line("interaction").ss, "0.3590");
        assert_eq!(line("equipment").df, 60);
        close(line("equipment").ss, "2.7589");
        assert_eq!(line("total").df, 89);
        close(line("total").ss, "94.6471");
        close(gauge.percent_grr, "27.9");
        assert_eq!(gauge.ndc, Some(4));
        assert_eq!(gauge.band, "conditional");
        close(round_to(gauge.repeatability, 4), "1.1996");
        close(round_to(gauge.reproducibility, 4), "1.3610");
    }

    #[test]
    fn a_missing_cell_and_a_repeated_cell_are_refused() {
        let mut readings = observations(include_str!("../tests/aiag.txt"));
        readings.pop();
        assert_eq!(gauge(&readings), Err(GaugeError::Unbalanced));
        readings = observations(include_str!("../tests/aiag.txt"));
        readings.push(readings[0].clone());
        assert_eq!(gauge(&readings), Err(GaugeError::Repeat));
        assert_eq!(gauge(&readings[..3]), Err(GaugeError::TooFew));
    }
}
