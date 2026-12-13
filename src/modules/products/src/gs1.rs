//! A GS1-128 or DataMatrix element string, and an in-store weight or price
//! barcode (spec 178). Pure: a code is either one of those, or the text a
//! person scanned, unchanged.
//!
//! Element strings carry application identifiers 01 (GTIN, 14 digits), 10
//! (lot), 17 (expiry, `YYMMDD`), 21 (serial) and 30 (quantity). A variable
//! identifier runs to the next group separator (ASCII 29) or to the end.
//! Parentheses, as `(01)…(10)…`, are the same string written for a person.
//! A leading symbology identifier (`]C1`, `]d2`) is ignored.
//!
//! An EAN-13 whose prefix is `21` is a weight and whose prefix is `23` is a
//! price: the first seven digits name the product, and the next five are
//! `NNNDD` (three whole digits and two decimals). The check digit has to be
//! right, or the code is an ordinary barcode.

use rust_decimal::Decimal;

/// What a scan carried, besides the keys to look the product up by.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Barcode {
    /// Folded against `sku_key` and `barcode_key`. A GTIN-14 also offers the
    /// EAN-13 it is when the indicator digit is zero, because that is how the
    /// barcode is usually kept.
    pub keys: Vec<String>,
    pub lot: Option<String>,
    pub expiry: Option<String>,
    pub serial: Option<String>,
    pub qty: Option<Decimal>,
    pub weight: Option<Decimal>,
    pub price: Option<Decimal>,
}

/// Read `code`. Anything that is not a GS1 element string or an embedded
/// weight or price barcode comes back as that text, trimmed, and nothing else.
pub fn read(code: &str) -> Barcode {
    let text = strip_aim(code.trim());
    parenthesized(text)
        .or_else(|| element_string(text))
        .or_else(|| embedded(text))
        .unwrap_or_else(|| plain(text))
}

fn plain(text: &str) -> Barcode {
    Barcode {
        keys: vec![text.to_string()],
        lot: None,
        expiry: None,
        serial: None,
        qty: None,
        weight: None,
        price: None,
    }
}

fn strip_aim(text: &str) -> &str {
    let bytes = text.as_bytes();
    if bytes.len() >= 3
        && bytes[0] == b']'
        && bytes[1].is_ascii_alphanumeric()
        && bytes[2].is_ascii_digit()
    {
        let rest = text[3..].trim_start_matches('\u{001d}');
        if rest.starts_with("01") || rest.starts_with("(01)") {
            return rest;
        }
    }
    text.trim_start_matches('\u{001d}')
}

fn parenthesized(text: &str) -> Option<Barcode> {
    if !text.contains("(01)") {
        return None;
    }
    let mut out = plain("");
    out.keys.clear();
    let mut rest = text;
    let mut saw_gtin = false;
    while let Some(start) = rest.find('(') {
        let after = &rest[start + 1..];
        let end = after.find(')')?;
        let ai = &after[..end];
        if !ai.chars().all(|c| c.is_ascii_digit()) || !(2..=4).contains(&ai.len()) {
            return None;
        }
        let value_from = &after[end + 1..];
        let value_end = value_from.find('(').unwrap_or(value_from.len());
        let value = value_from[..value_end].trim().trim_matches('\u{001d}');
        if !apply(&mut out, ai, value, &mut saw_gtin) {
            return None;
        }
        rest = &value_from[value_end..];
    }
    if saw_gtin { Some(out) } else { None }
}

fn element_string(text: &str) -> Option<Barcode> {
    if !text.starts_with("01") {
        return None;
    }
    let bytes = text.as_bytes();
    let mut out = plain("");
    out.keys.clear();
    let mut i = 0;
    let mut saw_gtin = false;
    while i < bytes.len() {
        if bytes[i] == 0x1d {
            i += 1;
            continue;
        }
        if i + 2 > bytes.len() {
            return None;
        }
        let ai = &text[i..i + 2];
        match ai {
            "01" | "17" => {
                let width: usize = if ai == "01" { 14 } else { 6 };
                let value = digits(text, i + 2, width)?;
                if !apply(&mut out, ai, &value, &mut saw_gtin) {
                    return None;
                }
                i += 2 + width;
            }
            "10" | "21" | "30" => {
                let start = i + 2;
                let mut end = start;
                while end < bytes.len() && bytes[end] != 0x1d {
                    end += 1;
                }
                let value = &text[start..end];
                if !apply(&mut out, ai, value, &mut saw_gtin) {
                    return None;
                }
                i = end;
            }
            _ => return None,
        }
    }
    if saw_gtin { Some(out) } else { None }
}

fn apply(out: &mut Barcode, ai: &str, value: &str, saw_gtin: &mut bool) -> bool {
    match ai {
        "01" => {
            if value.len() != 14 || !value.chars().all(|c| c.is_ascii_digit()) {
                return false;
            }
            out.keys = gtin_keys(value);
            *saw_gtin = true;
            true
        }
        "17" => {
            out.expiry = expiry(value);
            out.expiry.is_some()
        }
        "10" | "21" => {
            if value.is_empty() || value.len() > 20 || value.chars().any(|c| c.is_control()) {
                return false;
            }
            let kept = Some(value.to_string());
            if ai == "10" {
                out.lot = kept;
            } else {
                out.serial = kept;
            }
            true
        }
        "30" => {
            if value.is_empty() || value.len() > 8 || !value.chars().all(|c| c.is_ascii_digit()) {
                return false;
            }
            let Ok(qty) = value.parse::<i64>() else {
                return false;
            };
            out.qty = Some(Decimal::from(qty));
            true
        }
        _ => true,
    }
}

fn gtin_keys(gtin14: &str) -> Vec<String> {
    let mut keys = vec![gtin14.to_string()];
    if let Some(ean) = gtin14.strip_prefix('0')
        && ean.len() == 13
    {
        keys.push(ean.to_string());
    }
    keys
}

fn digits(text: &str, at: usize, width: usize) -> Option<String> {
    let value = text.get(at..at + width)?;
    if value.chars().all(|c| c.is_ascii_digit()) {
        Some(value.to_string())
    } else {
        None
    }
}

/// `YYMMDD`. A day of `00` is the last day of that month. Years `00`–`49`
/// are 2000–2049 and `50`–`99` are 1950–1999, which is the GS1 window.
fn expiry(value: &str) -> Option<String> {
    if value.len() != 6 || !value.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let yy: i32 = value[0..2].parse().ok()?;
    let month: u32 = value[2..4].parse().ok()?;
    let day: u32 = value[4..6].parse().ok()?;
    if !(1..=12).contains(&month) {
        return None;
    }
    let year = if yy <= 49 { 2000 + yy } else { 1900 + yy };
    let last = last_day(year, month)?;
    let day = if day == 0 { last } else { day };
    if day < 1 || day > last {
        return None;
    }
    Some(format!("{year:04}-{month:02}-{day:02}"))
}

fn last_day(year: i32, month: u32) -> Option<u32> {
    Some(match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if year % 4 == 0 && (year % 100 != 0 || year % 400 == 0) => 29,
        2 => 28,
        _ => return None,
    })
}

fn embedded(text: &str) -> Option<Barcode> {
    if text.len() != 13 || !text.chars().all(|c| c.is_ascii_digit()) || !ean13_ok(text) {
        return None;
    }
    let kind = &text[..2];
    if kind != "21" && kind != "23" {
        return None;
    }
    let amount: i64 = text[7..12].parse().ok()?;
    let mut out = plain(&text[..7]);
    let number = Decimal::new(amount, 2);
    if kind == "21" {
        out.weight = Some(number);
    } else {
        out.price = Some(number);
    }
    Some(out)
}

fn ean13_ok(digits: &str) -> bool {
    let mut sum: u32 = 0;
    for (at, ch) in digits.chars().enumerate() {
        let Some(n) = ch.to_digit(10) else {
            return false;
        };
        sum += if at % 2 == 0 { n } else { n * 3 };
    }
    sum.is_multiple_of(10)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_parenthesised_element_string_keeps_the_gtin_the_lot_and_the_day() {
        let read = read("(01)08690000000017(17)271231(10)LOT-9(21)SN1(30)4");
        assert_eq!(
            read.keys,
            vec!["08690000000017".to_string(), "8690000000017".to_string()]
        );
        assert_eq!(read.lot.as_deref(), Some("LOT-9"));
        assert_eq!(read.serial.as_deref(), Some("SN1"));
        assert_eq!(read.expiry.as_deref(), Some("2027-12-31"));
        assert_eq!(read.qty, Some(Decimal::from(4)));
    }

    #[test]
    fn a_raw_element_string_and_a_datamatrix_prefix_read_the_same() {
        let raw = read("01086900000000171727020010LOT-9\u{001d}21SN1");
        let matrix = read("]d201086900000000171727020010LOT-9\u{001d}21SN1");
        assert_eq!(raw, matrix);
        assert_eq!(raw.expiry.as_deref(), Some("2027-02-28"));
        assert_eq!(raw.lot.as_deref(), Some("LOT-9"));
        assert_eq!(raw.serial.as_deref(), Some("SN1"));
    }

    #[test]
    fn an_ordinary_code_is_left_alone_and_a_weight_or_a_price_is_split() {
        assert_eq!(
            read(" 8690000000017 ").keys,
            vec!["8690000000017".to_string()]
        );
        assert!(read("8690000000017").weight.is_none());
        // 2112345 + 00150 (1.50) + a check digit of 0.
        let weight = read("2112345001500");
        assert_eq!(weight.keys, vec!["2112345".to_string()]);
        assert_eq!(weight.weight, Some(Decimal::new(150, 2)));
        // 2312345 + 01999 (19.99). Check digit computed below.
        let price = read(&price_code());
        assert_eq!(price.keys, vec!["2312345".to_string()]);
        assert_eq!(price.price, Some(Decimal::new(1999, 2)));
        assert!(
            read("2112345001501").weight.is_none(),
            "a wrong check digit is a plain code"
        );
    }

    fn price_code() -> String {
        let body = "231234501999";
        let mut sum: u32 = 0;
        for (at, ch) in body.chars().enumerate() {
            let n = ch.to_digit(10).expect("a digit");
            sum += if at % 2 == 0 { n } else { n * 3 };
        }
        format!("{body}{}", (10 - (sum % 10)) % 10)
    }
}
