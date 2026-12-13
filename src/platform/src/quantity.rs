//! A quantity, and the unit it is in.
//!
//! The mistake this exists to refuse is adding twelve kilograms to three
//! litres. It reads as absurd written out, and it is exactly what a bare number
//! plus a `unit` column somewhere else allows: the `+` is in one file and the
//! unit is in another, and nothing brings them together.
//!
//! Two units of the same **category** can be added, because one can be
//! converted into the other: kilograms and grams are both mass. Two categories
//! cannot, ever, and no conversion factor exists that would make them so. That
//! is the line this type draws.
//!
//! The conversion itself belongs to the `uom` module, which owns the table of
//! units a workspace has defined. The platform holds the category, because the
//! refusal has to exist before any module does — a module cannot be the thing
//! that decides whether mass and volume are the same kind of number.

use std::fmt;

use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};

use crate::error::{AppError, Result};
use crate::money::Rounding;

/// What kind of thing is being measured.
///
/// Deliberately short. A workspace defines its own units — `kg`, `g`, `ton`,
/// `bag` — and each names one of these; the list here is the set of kinds
/// between which no conversion can exist.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Category {
    /// Pieces, boxes, pallets. Whole things, counted.
    Count,
    Mass,
    Volume,
    Length,
    Area,
    /// Hours of work, machine time.
    Time,
    /// Degrees, for a measurement that is a reading rather than an amount.
    Temperature,
    // A laboratory's readings (phase 3). Each is its own kind because no factor
    // turns one into another: a pH is not a concentration, and a turbidity is
    // not a percentage.
    /// pH, a reading on its own scale.
    Acidity,
    /// Nephelometric turbidity, a reading on its own scale.
    Turbidity,
    /// How much of something is in a volume: mg/L, g/L.
    Concentration,
    /// µS/cm, mS/cm.
    Conductivity,
    /// A part of a whole: percent, per mille.
    Ratio,
}

impl Category {
    /// Every kind, in the order the list above gives them: what the database's
    /// own copy of the list is checked against.
    pub const ALL: [Category; 12] = [
        Self::Count,
        Self::Mass,
        Self::Volume,
        Self::Length,
        Self::Area,
        Self::Time,
        Self::Temperature,
        Self::Acidity,
        Self::Turbidity,
        Self::Concentration,
        Self::Conductivity,
        Self::Ratio,
    ];
}

impl fmt::Display for Category {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let name = match self {
            Self::Count => "count",
            Self::Mass => "mass",
            Self::Volume => "volume",
            Self::Length => "length",
            Self::Area => "area",
            Self::Time => "time",
            Self::Temperature => "temperature",
            Self::Acidity => "acidity",
            Self::Turbidity => "turbidity",
            Self::Concentration => "concentration",
            Self::Conductivity => "conductivity",
            Self::Ratio => "ratio",
        };
        f.write_str(name)
    }
}

/// A unit a workspace has defined: its code, and what it measures.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Unit {
    pub code: String,
    pub category: Category,
}

impl Unit {
    pub fn new(code: impl Into<String>, category: Category) -> Self {
        Self {
            code: code.into(),
            category,
        }
    }
}

impl fmt::Display for Unit {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.code)
    }
}

/// An amount of something, in a unit.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Quantity {
    pub amount: Decimal,
    pub unit: Unit,
}

impl Quantity {
    pub fn new(amount: Decimal, unit: Unit) -> Self {
        Self { amount, unit }
    }

    /// From text, never from a float: `"1.5"`, not `1.5f64`.
    pub fn parse(amount: &str, unit: Unit) -> Result<Self> {
        let amount: Decimal = amount.parse().map_err(|_| {
            AppError::new("quantity.amount_invalid")
                .with("amount", amount)
                .on_field("quantity")
        })?;
        Ok(Self { amount, unit })
    }

    /// Two quantities added.
    ///
    /// Refused outright across categories. Refused across two units of the same
    /// category too, but with a different code: that one is a conversion
    /// somebody has not done yet, and `uom` can do it. Telling them apart
    /// matters — one is a bug and the other is a missing step.
    pub fn plus(self, other: Self) -> Result<Self> {
        self.same_unit(&other)?;
        Ok(Self {
            amount: self.amount + other.amount,
            unit: self.unit,
        })
    }

    pub fn minus(self, other: Self) -> Result<Self> {
        self.same_unit(&other)?;
        Ok(Self {
            amount: self.amount - other.amount,
            unit: self.unit,
        })
    }

    /// To `places` decimal places, by a named rule. A quantity issued to work
    /// is normally `Rounding::Down`: claiming more than there is, is how a
    /// stock figure goes wrong.
    pub fn round(self, places: u32, how: Rounding) -> Self {
        Self {
            amount: how.apply(self.amount, places),
            unit: self.unit,
        }
    }

    pub fn is_negative(&self) -> bool {
        self.amount.is_sign_negative() && !self.amount.is_zero()
    }

    fn same_unit(&self, other: &Self) -> Result<()> {
        if self.unit.category != other.unit.category {
            return Err(AppError::new("quantity.category_mismatch")
                .with("left", format!("{} ({})", self.unit, self.unit.category))
                .with("right", format!("{} ({})", other.unit, other.unit.category)));
        }
        if self.unit.code != other.unit.code {
            return Err(AppError::new("quantity.unit_mismatch")
                .with("left", &self.unit.code)
                .with("right", &other.unit.code));
        }
        Ok(())
    }
}

impl fmt::Display for Quantity {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} {}", self.amount, self.unit)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kg(amount: &str) -> Quantity {
        Quantity::parse(amount, Unit::new("kg", Category::Mass)).expect("a mass")
    }

    #[test]
    fn quantity_refuses_two_unit_categories() {
        let mass = kg("12");
        let volume = Quantity::parse("3", Unit::new("l", Category::Volume)).expect("a volume");
        let err = mass.clone().plus(volume.clone()).unwrap_err();
        assert_eq!(err.code, "quantity.category_mismatch");
        assert_eq!(
            err.params.get("left").map(String::as_str),
            Some("kg (mass)")
        );
        assert_eq!(
            err.params.get("right").map(String::as_str),
            Some("l (volume)")
        );
        assert_eq!(
            mass.minus(volume).unwrap_err().code,
            "quantity.category_mismatch"
        );
    }

    #[test]
    fn two_units_of_one_category_are_a_conversion_not_a_bug() {
        // Both mass, so no absurdity — just a step nobody has taken. The code
        // says which of the two it is, because one is fixed by converting and
        // the other by stopping.
        let grams = Quantity::parse("500", Unit::new("g", Category::Mass)).expect("a mass");
        let err = kg("1").plus(grams).unwrap_err();
        assert_eq!(err.code, "quantity.unit_mismatch");
        assert_eq!(err.params.get("left").map(String::as_str), Some("kg"));
        assert_eq!(err.params.get("right").map(String::as_str), Some("g"));
    }

    #[test]
    fn the_same_unit_adds_so_the_refusals_are_about_units() {
        assert_eq!(
            kg("1.5").plus(kg("2.25")).expect("one unit").amount,
            "3.75".parse::<Decimal>().expect("a decimal")
        );
    }

    #[test]
    fn a_quantity_issued_to_work_rounds_down_rather_than_up() {
        // 2.9 units issued is 2, never 3: the difference is stock claimed to
        // exist that does not.
        assert_eq!(kg("2.9").round(0, Rounding::Down).amount, Decimal::from(2));
        assert_eq!(kg("2.1").round(0, Rounding::Up).amount, Decimal::from(3));
    }

    #[test]
    fn a_quantity_knows_when_it_has_gone_below_zero() {
        assert!(kg("-0.5").is_negative());
        assert!(!kg("0").is_negative());
        assert!(!kg("0.5").is_negative());
    }

    /// A fixed seed, so a failure is the same bytes every time.
    struct Rng(u64);

    impl Rng {
        fn next(&mut self) -> u64 {
            let mut x = self.0;
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            self.0 = x;
            x
        }

        fn below(&mut self, n: usize) -> usize {
            (self.next() % n as u64) as usize
        }
    }

    fn text(rng: &mut Rng, len: usize) -> String {
        (0..len)
            .map(|_| char::from(rng.next() as u8))
            .collect::<String>()
    }

    fn hostile_amount(rng: &mut Rng, which: usize) -> String {
        match which % 6 {
            0 => String::new(),
            1 => {
                let len = rng.below(64);
                format!("x{}", text(rng, len))
            }
            2 => "9".repeat(64 + rng.below(8192)),
            3 => format!("{}e{}", rng.next(), 1_000_000 + rng.below(1_000_000)),
            4 => {
                let len = rng.below(32);
                let mut out = String::from("12.");
                out.push_str(&text(rng, len));
                out.push('x');
                out
            }
            _ => {
                let mut out = String::from("12.34");
                out.push(char::from(rng.next() as u8));
                out.push('x');
                out
            }
        }
    }

    #[test]
    fn hostile_text_is_refused_and_never_panic_the_quantity_reader() {
        let started = std::time::Instant::now();
        let mut rng = Rng(0xA24B_AED4_963E_E407);
        let unit = Unit::new("kg", Category::Mass);
        for which in 0..2_000 {
            let amount = hostile_amount(&mut rng, which);
            let why = Quantity::parse(&amount, unit.clone()).expect_err("an amount");
            assert_eq!(why.code, "quantity.amount_invalid", "{amount:?}");
        }
        assert!(
            started.elapsed() < crate::db::TEST_BUDGET,
            "the hostile run took {:?}",
            started.elapsed()
        );
    }
}
