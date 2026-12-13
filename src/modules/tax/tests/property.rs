//! Properties of a rate formula, over thousands of generated inputs.
//!
//! The tax amount a formula names is the platform engine arithmetic, exact
//! until the decimal runs out of digits. These tests hold that rule to random
//! bases, per cents, quantities and product facts: the formula is the
//! arithmetic, a name outside the closed list is refused, and an amount the
//! decimal cannot hold is a named refusal rather than a wrapped number.
//!
//! The sign cases are deliberate. A refund is a negative amount, and the
//! engine works it out with the same rounding as a sale; a zero is zero. A
//! generated number is never trusted to be small.

use proptest::prelude::*;
use rust_decimal::Decimal;
use xlarge_module_tax::formula::{NAMES, accept};
use xlarge_module_tax::published::{ProductFacts, formula_amount, formula_amount_of};

/// A money amount with two places: nought to a hundred thousand.
fn money() -> impl Strategy<Value = Decimal> {
    (0i64..=10_000_000i64).prop_map(|value| Decimal::new(value, 2))
}

/// A quantity with two places: nought to a hundred.
fn quantity() -> impl Strategy<Value = Decimal> {
    (0i64..=10_000i64).prop_map(|value| Decimal::new(value, 2))
}

/// A per cent with two places: nought to a hundred, the schema range.
fn percent() -> impl Strategy<Value = Decimal> {
    (0i64..=10_000i64).prop_map(|value| Decimal::new(value, 2))
}

/// A value for the overflow case: any signed 64-bit number, with a small scale.
fn wide() -> impl Strategy<Value = Decimal> {
    (any::<i64>(), 0u32..=2).prop_map(|(value, scale)| Decimal::new(value, scale))
}

fn known_name(name: &str) -> bool {
    NAMES.contains(&name)
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 2_000, .. ProptestConfig::default() })]

    #[test]
    fn a_percent_formula_is_the_exact_arithmetic_on_the_net(
        base in money(),
        rate in percent(),
    ) {
        let got = formula_amount(
            "base * rate / 100",
            base,
            Decimal::ZERO,
            Decimal::ZERO,
            rate,
        )
        .expect("a formula within the decimal");
        let expected = (base * rate / Decimal::ONE_HUNDRED).normalize();
        prop_assert_eq!(got, expected);
    }

    #[test]
    fn every_named_value_reaches_the_formula(
        base in money(),
        quantity in quantity(),
        price in money(),
        rate in percent(),
        weight in money(),
        volume in quantity(),
        category in quantity(),
    ) {
        let facts = ProductFacts { weight, volume, category };
        let got = formula_amount_of(
            "base + quantity * unit_price + rate + weight + volume + category",
            base,
            quantity,
            price,
            rate,
            facts,
        )
        .expect("a formula within the decimal");
        let expected =
            (base + quantity * price + rate + weight + volume + category).normalize();
        prop_assert_eq!(got, expected);
    }

    #[test]
    fn a_rate_only_formula_is_checked_when_the_rate_is_saved(rate in percent()) {
        let kept = accept(Some("  rate * 2 + 1  ".into()), rate)
            .expect("a formula that needs only the rate");
        prop_assert_eq!(kept.as_deref(), Some("rate * 2 + 1"));

        let broken = accept(Some("1 / 0".into()), rate)
            .expect_err("division by zero is refused at save");
        prop_assert_eq!(broken.code, "formula.division_by_zero");
    }

    #[test]
    fn a_name_outside_the_closed_list_is_refused(
        name in "[a-z][a-z0-9_]{0,15}".prop_filter("a name the tax does not know", |name| !known_name(name)),
    ) {
        let text = format!("base + {name}");
        let refused = accept(Some(text), Decimal::new(2_000, 2))
            .expect_err("a name outside the closed list");
        prop_assert_eq!(refused.code, "tax.formula_name");
        prop_assert_eq!(
            refused.params.get("name").map(String::as_str),
            Some(name.as_str())
        );
    }

    #[test]
    fn a_negative_base_is_the_same_arithmetic_with_the_other_sign(
        base in money(),
        rate in percent(),
    ) {
        let positive = formula_amount(
            "base * rate / 100",
            base,
            Decimal::ZERO,
            Decimal::ZERO,
            rate,
        )
        .expect("positive");
        let negative = formula_amount(
            "base * rate / 100",
            -base,
            Decimal::ZERO,
            Decimal::ZERO,
            rate,
        )
        .expect("negative");
        prop_assert_eq!(negative, -positive);
    }

    #[test]
    fn an_amount_too_large_for_the_decimal_is_refused_not_wrapped(
        base in wide(),
        quantity in wide(),
    ) {
        match formula_amount("base * quantity", base, quantity, Decimal::ZERO, Decimal::ZERO) {
            Ok(got) => {
                let expected = base
                    .checked_mul(quantity)
                    .expect("a product that fit")
                    .normalize();
                prop_assert_eq!(got, expected);
            }
            Err(refused) => prop_assert_eq!(refused.code, "formula.overflow"),
        }
    }
}
