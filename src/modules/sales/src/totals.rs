//! What a line and a quote come to (ADR 0007): half up, at the currency's
//! places, line by line, and a document's totals the sums of its rounded lines,
//! never rounded again.
//!
//! Pure arithmetic over what a line keeps, so the same numbers come out of a
//! quote's screen, its PDF and a list of quotes, and none of them is stored.

use rust_decimal::Decimal;
use xlarge_platform::error::{AppError, Result};
use xlarge_platform::formula;
use xlarge_platform::money::Rounding;

use crate::model::{Line, LineRow, VatShare};

/// A line's net amount and its VAT, each rounded half up to `places`.
///
/// Net is quantity times unit price, less the discount per cent; VAT is the
/// rounded net times the rate per cent. The checked arithmetic answers an
/// amount too large to hold with `formula.overflow` rather than a panic.
pub fn line_amounts(
    qty: Decimal,
    unit_price: Decimal,
    discount: Decimal,
    vat_rate: Decimal,
    places: u32,
) -> Result<(Decimal, Decimal)> {
    let hundred = Decimal::ONE_HUNDRED;
    let before = formula::multiply(qty, unit_price)?;
    let kept = formula::divide(formula::subtract(hundred, discount)?, hundred)?;
    let mut net = Rounding::HalfUp.apply(formula::multiply(before, kept)?, places);
    let mut vat = Rounding::HalfUp.apply(
        formula::divide(formula::multiply(net, vat_rate)?, hundred)?,
        places,
    );
    // Written to the currency's places, trailing noughts kept: 3750.00, not
    // 3750 beside 720.00.
    net.rescale(places);
    vat.rescale(places);
    Ok((net, vat))
}

/// A quote's lines with their amounts, its totals and its VAT by rate.
pub struct Worked {
    pub lines: Vec<Line>,
    pub net: Decimal,
    pub vat: Decimal,
    pub gross: Decimal,
    pub vat_by_rate: Vec<VatShare>,
}

/// Allocate a non-negative discount over positive line grosses, all in whole
/// minor units. Each proportional share is half up; the last positive line
/// takes the remainder, so the shares sum exactly to the capped discount.
pub fn loyalty_shares(grosses: &[i64], discount_minor: i64) -> Result<Vec<i64>> {
    let mut shares = vec![0; grosses.len()];
    if discount_minor <= 0 {
        return Ok(shares);
    }
    let gross_total = grosses.iter().try_fold(0i128, |total, gross| {
        total.checked_add(i128::from((*gross).max(0)))
    });
    let gross_total = gross_total.ok_or_else(|| AppError::new("sales.amount_too_large"))?;
    let Some(last) = grosses.iter().rposition(|gross| *gross > 0) else {
        return Ok(shares);
    };
    let taken = i128::from(discount_minor).min(gross_total);
    let mut allocated = 0i128;
    for (at, gross) in grosses.iter().copied().enumerate() {
        let share = if at == last {
            taken - allocated
        } else if gross > 0 {
            let numerator = taken * i128::from(gross);
            (numerator + gross_total / 2) / gross_total
        } else {
            0
        };
        allocated = allocated
            .checked_add(share)
            .ok_or_else(|| AppError::new("sales.amount_too_large"))?;
        shares[at] = i64::try_from(share).map_err(|_| AppError::new("sales.amount_too_large"))?;
    }
    Ok(shares)
}

/// A document with a loyalty discount in whole minor units taken off across
/// its lines: the discount is spread over the included lines in proportion to
/// what each comes to, the last line takes the rounding remainder, and each
/// line's net and VAT fall by the same share. The VAT breakdown is rebuilt
/// from the reduced lines, so a printed quote still adds up.
pub fn work_out_with_discount(
    rows: Vec<LineRow>,
    places: u32,
    document_discount_minor: i64,
) -> Result<Worked> {
    let mut worked = work_out(rows, places)?;
    let grosses = worked
        .lines
        .iter()
        .map(|line| {
            if line.row.included && line.gross > Decimal::ZERO {
                crate::prepay::minor_of(line.gross, places)
            } else {
                Ok(0)
            }
        })
        .collect::<Result<Vec<_>>>()?;
    let shares = loyalty_shares(&grosses, document_discount_minor)?;
    for (line, share) in worked.lines.iter_mut().zip(shares) {
        take_off(line, crate::prepay::money_of(share, places), places);
    }

    worked.net = Decimal::ZERO;
    worked.vat = Decimal::ZERO;
    let mut shares: Vec<VatShare> = Vec::new();
    for line in &worked.lines {
        if !line.row.included {
            continue;
        }
        worked.net = formula::add(worked.net, line.net)?;
        worked.vat = formula::add(worked.vat, line.vat)?;
        match shares
            .iter_mut()
            .find(|share| share.code == line.row.vat_code && share.rate == line.row.vat_rate)
        {
            Some(share) => {
                share.base = formula::add(share.base, line.net)?;
                share.vat = formula::add(share.vat, line.vat)?;
            }
            None => shares.push(VatShare {
                code: line.row.vat_code.clone(),
                rate: line.row.vat_rate,
                base: line.net,
                vat: line.vat,
            }),
        }
    }
    shares.sort_by(|a, b| b.rate.cmp(&a.rate).then_with(|| a.code.cmp(&b.code)));
    worked.vat_by_rate = shares;
    worked.gross = formula::add(worked.net, worked.vat)?;
    Ok(worked)
}

fn take_off(line: &mut Line, discount: Decimal, places: u32) {
    if discount <= Decimal::ZERO || line.gross <= Decimal::ZERO {
        return;
    }
    let discount = discount.min(line.gross);
    let net_share = if line.gross.is_zero() {
        Decimal::ZERO
    } else {
        Rounding::HalfUp.apply(discount * line.net / line.gross, places)
    }
    .min(line.net);
    let vat_share = (discount - net_share).min(line.vat);
    line.net -= net_share;
    line.vat -= vat_share;
    line.gross = line.net + line.vat;
}

/// Reduce a line's net and VAT by `discount` major units, in proportion to the
/// line's own net and VAT, and return the reduced (net, vat). This is the one
/// rule the order screen and the invoice both use, so an invoice's line comes
/// to the same as the order's (spec 200).
pub fn loyalty_reduction(
    net: Decimal,
    vat: Decimal,
    discount: Decimal,
    places: u32,
) -> (Decimal, Decimal) {
    let gross = net + vat;
    if discount <= Decimal::ZERO || gross <= Decimal::ZERO {
        return (net, vat);
    }
    let discount = discount.min(gross);
    let net_share = if gross.is_zero() {
        Decimal::ZERO
    } else {
        Rounding::HalfUp.apply(discount * net / gross, places)
    }
    .min(net);
    let vat_share = (discount - net_share).min(vat);
    (net - net_share, vat - vat_share)
}

pub fn work_out(rows: Vec<LineRow>, places: u32) -> Result<Worked> {
    let mut lines = Vec::with_capacity(rows.len());
    let (mut net, mut vat) = (Decimal::ZERO, Decimal::ZERO);
    net.rescale(places);
    vat.rescale(places);
    let mut shares: Vec<VatShare> = Vec::new();
    for row in rows {
        let (line_net, line_vat) =
            line_amounts(row.qty, row.unit_price, row.discount, row.vat_rate, places)?;
        // An optional line that nobody has added is still shown, with its own
        // amount, and left out of the document's totals.
        if row.included {
            net = formula::add(net, line_net)?;
            vat = formula::add(vat, line_vat)?;
            match shares
                .iter_mut()
                .find(|share| share.code == row.vat_code && share.rate == row.vat_rate)
            {
                Some(share) => {
                    share.base = formula::add(share.base, line_net)?;
                    share.vat = formula::add(share.vat, line_vat)?;
                }
                None => shares.push(VatShare {
                    code: row.vat_code.clone(),
                    rate: row.vat_rate,
                    base: line_net,
                    vat: line_vat,
                }),
            }
        }
        lines.push(Line {
            net: line_net,
            vat: line_vat,
            gross: formula::add(line_net, line_vat)?,
            // The cost is asked where a screen reads the line. Until then the
            // margin is unknown, and unknown is never a nought.
            margin: None,
            margin_known: false,
            margin_text: crate::cost::UNKNOWN.to_string(),
            to_invoice: row.qty,
            row,
        });
    }
    shares.sort_by(|a, b| b.rate.cmp(&a.rate).then_with(|| a.code.cmp(&b.code)));
    Ok(Worked {
        lines,
        gross: formula::add(net, vat)?,
        net,
        vat,
        vat_by_rate: shares,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(text: &str) -> Decimal {
        Decimal::from_str_exact(text).expect("a number")
    }

    fn line(position: i64, code: &str, rate: &str) -> LineRow {
        LineRow {
            id: format!("l{position}"),
            quote: "q".into(),
            position,
            kind: "text".into(),
            item: None,
            panel: None,
            product: None,
            variant: None,
            description: "A test".into(),
            qty: d("1"),
            unit: None,
            unit_price: d("3.35"),
            discount: Decimal::ZERO,
            vat_code: code.into(),
            vat_rate: d(rate),
            version: 1,
            dropship: false,
            product_id: None,
            optional: false,
            included: true,
            invoice_policy: "ordered".into(),
        }
    }

    /// Worked by hand, the way a customer checks a quote with a calculator.
    #[test]
    fn a_line_comes_to_what_a_calculator_says() {
        // qty, unit price, discount %, VAT %, places → net, VAT
        let cases = [
            ("1", "1000", "0", "20", 2, "1000.00", "200.00"),
            ("3", "450", "0", "20", 2, "1350.00", "270.00"),
            ("2", "99.99", "10", "20", 2, "179.98", "36.00"),
            ("1", "0.125", "0", "0", 2, "0.13", "0.00"),
            ("1", "10.005", "0", "10", 2, "10.01", "1.00"),
            ("7", "13.33", "0", "1", 2, "93.31", "0.93"),
            ("1", "0.045", "0", "20", 2, "0.05", "0.01"),
            ("1", "1000", "100", "20", 2, "0.00", "0.00"),
            ("1.5", "1234.567", "12.5", "20", 2, "1620.37", "324.07"),
            ("3", "1999", "0", "10", 0, "5997", "600"),
            ("2", "12.3456", "0", "20", 3, "24.691", "4.938"),
        ];
        for (qty, price, discount, rate, places, net, vat) in cases {
            let (got_net, got_vat) =
                line_amounts(d(qty), d(price), d(discount), d(rate), places).expect("fits");
            assert_eq!(
                (got_net, got_vat),
                (d(net), d(vat)),
                "{qty} × {price} less {discount}% at {rate}% to {places} places"
            );
        }
    }

    /// A total is the sum of rounded lines, not the rounding of a sum: three
    /// lines of 0.335 VAT each are 1.02, not 1.01.
    #[test]
    fn a_total_is_the_sum_of_its_rounded_lines() {
        let worked = work_out(
            vec![
                line(1, "KDV10", "10"),
                line(2, "KDV10", "10"),
                line(3, "KDV10", "10"),
            ],
            2,
        )
        .expect("fits");
        assert_eq!(worked.net, d("10.05"));
        assert_eq!(worked.vat, d("1.02"));
        assert_eq!(worked.gross, d("11.07"));
        assert_eq!(worked.vat_by_rate.len(), 1);
        assert_eq!(worked.vat_by_rate[0].base, d("10.05"));

        let mixed = work_out(vec![line(1, "KDV20", "20"), line(2, "KDV1", "1")], 2).expect("fits");
        assert_eq!(
            mixed
                .vat_by_rate
                .iter()
                .map(|share| share.code.as_str())
                .collect::<Vec<_>>(),
            ["KDV20", "KDV1"]
        );
    }

    /// The customer sees the optional line's price. The total does not have it
    /// until it is added.
    #[test]
    fn an_optional_line_that_is_not_added_is_shown_and_left_out_of_the_total() {
        let mut held = line(2, "KDV20", "20");
        held.optional = true;
        held.included = false;
        let worked = work_out(vec![line(1, "KDV20", "20"), held], 2).expect("fits");
        assert_eq!(worked.lines.len(), 2);
        assert_eq!(worked.lines[1].gross, d("4.02"));
        assert!(!worked.lines[1].row.included);
        assert_eq!(worked.net, d("3.35"));
        assert_eq!(worked.vat, d("0.67"));
        assert_eq!(worked.gross, d("4.02"));
        assert_eq!(worked.vat_by_rate.len(), 1);
        assert_eq!(worked.vat_by_rate[0].base, d("3.35"));
    }

    #[test]
    fn loyalty_shares_are_half_up_and_sum_to_whole_minor_units() {
        let shares = loyalty_shares(&[100, 100], 1).expect("two lines");
        assert_eq!(shares, [1, 0]);
        assert_eq!(shares.iter().sum::<i64>(), 1);

        let capped = loyalty_shares(&[0, 100, 100], 300).expect("capped");
        assert_eq!(capped, [0, 100, 100]);
    }

    #[test]
    fn an_amount_too_large_to_hold_is_named_not_a_panic() {
        let refused = line_amounts(Decimal::MAX, Decimal::MAX, Decimal::ZERO, d("20"), 2)
            .expect_err("too large");
        assert_eq!(refused.code, "formula.overflow");
    }
}
