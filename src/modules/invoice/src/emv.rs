//! A TR QR payment code (spec 191).
//!
//! EMVCo merchant-presented mode. The country is TR and the currency is 949.
//! The caller passes the merchant name, the city, the category code, the
//! amount in whole kuruş and the bill number. No merchant-scheme id is stored
//! or written. [`picture`] draws that string with the same SVG a ticket uses.

/// What the caller passes. Country and currency are not among them: they are
/// always TR and 949.
pub struct Fields<'a> {
    pub name: &'a str,
    pub city: &'a str,
    /// Four digits. This product does not keep a category of its own.
    /// The page passes [`CATEGORY`].
    pub category: &'a str,
    /// Whole kuruş, written as lira with two decimal places.
    pub amount_kurus: i64,
    /// The invoice number, carried as the bill number.
    pub bill: &'a str,
}

/// The merchant name, clipped by the page. Longer than this is not written.
pub const NAME_MAX: usize = 25;
/// The merchant city, clipped by the page. Longer than this is not written.
pub const CITY_MAX: usize = 15;

/// The category the invoice page passes.
///
/// Spec 191: no category is stored, and no card-scheme id is stored. The
/// payload still needs four digits. The only ones the spec pins are these,
/// from the test vector, so a TRY invoice can draw a code.
pub const CATEGORY: &str = "5411";

/// The payload and the SVG the page shows. The PDF draws the payload again
/// with the same QR function, so the two pictures match.
pub struct Picture {
    pub payload: String,
    pub svg: String,
}

/// The picture, or nothing when the payload cannot be written or is too long
/// for a QR code. The SVG is [`xlarge_platform::report::qr_svg`], the one a
/// ticket draws.
pub fn picture(fields: &Fields<'_>) -> Option<Picture> {
    let payload = payload(fields)?;
    let bytes = xlarge_platform::report::qr_svg(&payload).ok()?;
    let svg = String::from_utf8(bytes).ok()?;
    Some(Picture { payload, svg })
}

/// A TRY invoice's picture. The name and the city are clipped to the
/// payload's limits. Another currency, or a field that cannot be written,
/// is nothing.
pub fn try_invoice(
    currency: &str,
    name: &str,
    city: &str,
    amount_kurus: i64,
    bill: &str,
) -> Option<Picture> {
    if currency != "TRY" {
        return None;
    }
    let name = clip(name, NAME_MAX);
    let city = clip(city, CITY_MAX);
    picture(&Fields {
        name: &name,
        city: &city,
        category: CATEGORY,
        amount_kurus,
        bill,
    })
}

fn clip(value: &str, max: usize) -> String {
    value.trim().chars().take(max).collect()
}

/// The payload, or nothing when a field cannot be written.
///
/// The checksum is CRC-16/CCITT-FALSE (init `0xFFFF`, polynomial `0x1021`),
/// four upper-case hex digits, over the payload including the checksum's own
/// id and length.
pub fn payload(fields: &Fields<'_>) -> Option<String> {
    let name = ascii(fields.name, NAME_MAX)?;
    let city = ascii(fields.city, CITY_MAX)?;
    let category = four_digits(fields.category)?;
    let bill = ascii(fields.bill, 25)?;
    let amount = amount_text(fields.amount_kurus)?;
    let mut body = String::new();
    push(&mut body, "00", "01");
    push(&mut body, "01", "12");
    push(&mut body, "52", category);
    push(&mut body, "53", "949");
    push(&mut body, "54", &amount);
    push(&mut body, "58", "TR");
    push(&mut body, "59", name);
    push(&mut body, "60", city);
    push(&mut body, "62", &tlv("01", bill));
    body.push_str("6304");
    let sum = crc16(body.as_bytes());
    Some(format!("{body}{sum:04X}"))
}

/// CRC-16/CCITT-FALSE. Public so a test can pin the primitive on its own.
pub fn crc16(bytes: &[u8]) -> u16 {
    let mut crc: u16 = 0xFFFF;
    for &byte in bytes {
        crc ^= u16::from(byte) << 8;
        for _ in 0..8 {
            if crc & 0x8000 != 0 {
                crc = (crc << 1) ^ 0x1021;
            } else {
                crc <<= 1;
            }
        }
    }
    crc
}

fn push(body: &mut String, id: &str, value: &str) {
    body.push_str(&tlv(id, value));
}

fn tlv(id: &str, value: &str) -> String {
    format!("{id}{:02}{value}", value.len())
}

fn amount_text(kurus: i64) -> Option<String> {
    if kurus <= 0 {
        return None;
    }
    let lira = kurus / 100;
    let frac = kurus % 100;
    let text = format!("{lira}.{frac:02}");
    (text.len() <= 13).then_some(text)
}

fn ascii(value: &str, max: usize) -> Option<&str> {
    let value = value.trim();
    if value.is_empty() || value.chars().count() > max {
        return None;
    }
    value
        .chars()
        .all(|letter| letter.is_ascii() && !letter.is_ascii_control())
        .then_some(value)
}

fn four_digits(value: &str) -> Option<&str> {
    let value = value.trim();
    (value.len() == 4 && value.chars().all(|letter| letter.is_ascii_digit())).then_some(value)
}
