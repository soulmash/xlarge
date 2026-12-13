//! Properties of invoice line and document totals, over thousands of inputs.
//!
//! A document is its lines: each line is rounded once at the currency places,
//! the totals are the sums of the rounded lines, and a document rounded once
//! leaves the drift on the last line so the lines still add up. VAT and the
//! withholding on it are two parts that recompose to the same gross. The
//! rounding direction is the documented one: half up, away from zero on a tie.
//!
//! Zero and negative amounts are worked out by the same arithmetic, and an
//! amount the decimal cannot hold is a named error rather than a wrapped one.

use proptest::prelude::*;
use rust_decimal::Decimal;
use xlarge_module_invoice::rounding;
use xlarge_module_invoice::tax_engine::{
    Charge, Policy, Price, RoundAt, TaxLine, compute, kdv_line, withheld,
};
use xlarge_platform::money::Rounding as MoneyRounding;

fn d(text: &str) -> Decimal {
    Decimal::from_str_exact(text).expect("a number")
}

/// A money amount with two places: nought to a hundred thousand.
fn money() -> impl Strategy<Value = Decimal> {
    (0i64..=10_000_000i64).prop_map(|value| Decimal::new(value, 2))
}

/// A quantity with two places: nought to a hundred.
fn quantity() -> impl Strategy<Value = Decimal> {
    (0i64..=10_000i64).prop_map(|value| Decimal::new(value, 2))
}

/// A per cent with two places: nought to a hundred.
fn percent() -> impl Strategy<Value = Decimal> {
    (0i64..=10_000i64).prop_map(|value| Decimal::new(value, 2))
}

/// A withholding fraction with four places: nought to one.
fn fraction() -> impl Strategy<Value = Decimal> {
    (0i64..=10_000i64).prop_map(|value| Decimal::new(value, 4))
}

/// A discount with two places, below a hundred per cent.
fn discount() -> impl Strategy<Value = Decimal> {
    (0i64..=9_999i64).prop_map(|value| Decimal::new(value, 2))
}

/// A value for the overflow case: any signed 64-bit number, with a small scale.
fn wide() -> impl Strategy<Value = Decimal> {
    (any::<i64>(), 0u32..=2).prop_map(|(value, scale)| Decimal::new(value, scale))
}

fn line(quantity: Decimal, price: Decimal, discount: Decimal, rate: Decimal) -> TaxLine {
    TaxLine {
        qty: quantity,
        unit_price: price,
        discount,
        weight: Decimal::ZERO,
        volume: Decimal::ZERO,
        category: Decimal::ZERO,
        charges: vec![Charge {
            code: "kdv".into(),
            group: "kdv".into(),
            percent: rate,
            per_unit: Decimal::ZERO,
            sequence: 10,
            on_taxes: false,
            slices: Vec::new(),
            formula: None,
        }],
    }
}

fn half_up(value: Decimal, places: u32) -> Decimal {
    let mut rounded = MoneyRounding::HalfUp.apply(value, places);
    rounded.rescale(places);
    rounded
}

/// The unrounded net an excluded-price line carries.
fn raw_net(line: &TaxLine) -> Decimal {
    line.qty * line.unit_price * (Decimal::ONE_HUNDRED - line.discount) / Decimal::ONE_HUNDRED
}

fn raw_vat(line: &TaxLine) -> Decimal {
    raw_net(line) * line.charges[0].percent / Decimal::ONE_HUNDRED
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 2_000, .. ProptestConfig::default() })]

    #[test]
    fn a_document_is_the_sum_of_its_rounded_lines(
        rows in prop::collection::vec((quantity(), money(), discount(), percent()), 1..25),
    ) {
        let lines: Vec<TaxLine> = rows
            .into_iter()
            .map(|(quantity, price, discount, rate)| line(quantity, price, discount, rate))
            .collect();
        for policy in [
            Policy::today(),
            Policy { price: Price::Excluded, round_at: RoundAt::Total },
        ] {
            let worked = compute(&lines, &policy, 2).expect("a document within the decimal");
            let net_sum: Decimal = worked.iter().map(|line| line.net).sum();
            let vat_sum: Decimal = worked.iter().map(|line| line.of_group("kdv")).sum();
            let (expected_net, expected_vat) = match policy.round_at {
                RoundAt::Line => (
                    lines.iter().map(|line| half_up(raw_net(line), 2)).sum(),
                    lines
                        .iter()
                        .map(|line| {
                            let net = half_up(raw_net(line), 2);
                            half_up(net * line.charges[0].percent / Decimal::ONE_HUNDRED, 2)
                        })
                        .sum(),
                ),
                RoundAt::Total => (
                    half_up(lines.iter().map(raw_net).sum(), 2),
                    half_up(lines.iter().map(raw_vat).sum(), 2),
                ),
            };
            prop_assert_eq!(net_sum, expected_net);
            prop_assert_eq!(vat_sum, expected_vat);
            for line in &worked {
                prop_assert_eq!(line.gross, line.net + line.of_group("kdv"));
            }
            let gross_sum: Decimal = worked.iter().map(|line| line.gross).sum();
            prop_assert_eq!(gross_sum, net_sum + vat_sum);
        }
    }

    #[test]
    fn withholding_is_half_up_and_recomposes_with_the_vat(
        price in money(),
        rate in percent(),
        fraction in fraction(),
    ) {
        let vat_charge = Charge {
            code: "kdv".into(),
            group: "kdv".into(),
            percent: rate,
            per_unit: Decimal::ZERO,
            sequence: 10,
            on_taxes: false,
            slices: Vec::new(),
            formula: None,
        };
        let withholding_charge = Charge {
            code: "withholding".into(),
            group: "withholding".into(),
            percent: fraction * Decimal::ONE_HUNDRED,
            per_unit: Decimal::ZERO,
            sequence: 20,
            on_taxes: true,
            slices: Vec::new(),
            formula: None,
        };
        let one = TaxLine {
            qty: Decimal::ONE,
            unit_price: price,
            discount: Decimal::ZERO,
            weight: Decimal::ZERO,
            volume: Decimal::ZERO,
            category: Decimal::ZERO,
            charges: vec![vat_charge, withholding_charge],
        };
        let worked = compute(&[one], &Policy::today(), 2).expect("an invoice line");
        let line = &worked[0];
        let vat = line.of_group("kdv");
        let held = line.of_group("withholding");
        prop_assert_eq!(held, half_up(vat * fraction, 2));
        prop_assert_eq!(held, withheld(vat, fraction, 2).expect("the same withholding"));
        prop_assert_eq!(line.gross, line.net + vat);
        prop_assert_eq!((line.gross - held) + held, line.gross);
        prop_assert!(held <= vat);
    }

    #[test]
    fn cash_rounding_is_half_up_and_away_from_zero_on_a_tie(
        step in prop::sample::select(vec![d("0.10"), d("0.50"), d("1.00")]),
        n in 0u32..100_000u32,
        negative in any::<bool>(),
    ) {
        let tie = step * Decimal::from(n) + step / Decimal::from(2);
        let exact = if negative { -tie } else { tie };
        let gap = rounding::difference(exact, step, 2);
        let expected = if negative { -(step / Decimal::from(2)) } else { step / Decimal::from(2) };
        prop_assert_eq!(gap, expected);
    }

    #[test]
    fn an_included_price_still_adds_up_to_its_gross(price in money(), rate in percent()) {
        let policy = Policy { price: Price::Included, round_at: RoundAt::Line };
        let one = line(Decimal::ONE, price, Decimal::ZERO, rate);
        let worked = compute(&[one], &policy, 2).expect("an included price");
        let line = &worked[0];
        prop_assert_eq!(line.net + line.of_group("kdv"), half_up(price, 2));
    }

    #[test]
    fn a_zero_amount_comes_to_zero(price in money(), rate in percent()) {
        let (net, vat) = kdv_line(Decimal::ONE, Decimal::ZERO, Decimal::ZERO, rate, 2)
            .expect("a zero line");
        prop_assert!(net.is_zero());
        prop_assert!(vat.is_zero());
        let (net, vat) = kdv_line(Decimal::ZERO, price, Decimal::ZERO, rate, 2)
            .expect("a zero quantity");
        prop_assert!(net.is_zero());
        prop_assert!(vat.is_zero());
    }

    #[test]
    fn negating_the_price_negates_the_net_and_the_vat(price in money(), rate in percent()) {
        let (net, vat) = kdv_line(Decimal::ONE, price, Decimal::ZERO, rate, 2)
            .expect("a positive line");
        let (neg_net, neg_vat) = kdv_line(Decimal::ONE, -price, Decimal::ZERO, rate, 2)
            .expect("a negative line");
        prop_assert_eq!(neg_net, -net);
        prop_assert_eq!(neg_vat, -vat);
    }

    #[test]
    fn an_amount_too_large_for_the_decimal_is_an_error_not_a_wrap(
        quantity in wide(),
        price in wide(),
        rate in percent(),
    ) {
        match kdv_line(quantity, price, Decimal::ZERO, rate, 2) {
            Ok((net, vat)) => {
                prop_assert!(net.scale() <= 2);
                prop_assert!(vat.scale() <= 2);
            }
            Err(refused) => prop_assert!(
                matches!(refused.code.as_str(), "formula.overflow" | "formula.too_small")
            ),
        }
    }
}
