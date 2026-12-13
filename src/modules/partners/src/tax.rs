//! Foreign tax-number shapes, and a check against the EU VAT register (spec 178).
//!
//! Türkiye keeps the check digits in `tax_number_checked`. Every other country
//! is a shape: the characters the number is written with, not a ruling that
//! the authority issued it. The EU check is a function that asks a transport
//! the caller supplies. This file opens no connection.

use serde_json::Value;
use xlarge_platform::error::{AppError, Result};
use xlarge_platform::wire::tidy;

/// What the EU register said about one number. `valid` is false when the
/// register was reached and does not know the number; that is an answer, not
/// a failure of the check.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ViesAnswer {
    pub country: String,
    pub number: String,
    pub valid: bool,
    pub name: Option<String>,
    pub address: Option<String>,
}

/// The register could not be reached. The reason stays with the transport.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ViesUnreachable;

/// The body the register returned, or a failure to reach it. The body is the
/// JSON object `{"valid": bool, "name": string, "address": string}`.
pub trait ViesTransport {
    fn ask(&self, country: &str, number: &str) -> std::result::Result<String, ViesUnreachable>;
}

/// A tax number for a country that is not Türkiye, or nothing when the box
/// was empty. Stored uppercase, with the EU prefix when the country has one.
pub fn foreign_tax_id(country: &str, text: Option<String>) -> Result<Option<String>> {
    let Some(text) = tidy(text) else {
        return Ok(None);
    };
    let compact = compact_of(&text);
    if compact.is_empty() {
        return Err(foreign());
    }
    let country = country.to_ascii_uppercase();
    if let Some(prefix) = eu_prefix(&country) {
        return shaped(prefix, &compact);
    }
    match country.as_str() {
        "GB" => shaped("GB", &compact),
        "US" => us_id(&compact),
        "CH" => ch_id(&compact),
        _ => loose(&compact),
    }
}

/// Ask the EU register about one VAT number. A country outside the register,
/// or a number that is not that country's shape, never reaches the transport.
pub fn vies_check(
    country: &str,
    number: &str,
    transport: &impl ViesTransport,
) -> Result<ViesAnswer> {
    let country = country.to_ascii_uppercase();
    let Some(prefix) = eu_prefix(&country) else {
        return Err(AppError::new("partners.vies_not_eu").on_field("country"));
    };
    let stored = foreign_tax_id(&country, Some(number.to_string()))?.ok_or_else(foreign)?;
    let national = stored.strip_prefix(prefix).ok_or_else(foreign)?.to_string();
    let body = transport
        .ask(prefix, &national)
        .map_err(|_| AppError::new("partners.vies_unavailable"))?;
    read_answer(prefix, &national, &body)
}

fn foreign() -> AppError {
    AppError::new("partners.not_a_foreign_tax_number").on_field("taxNumber")
}

fn compact_of(text: &str) -> String {
    text.chars()
        .filter(|c| !matches!(c, ' ' | '.' | '-' | '/'))
        .collect::<String>()
        .to_ascii_uppercase()
}

fn shaped(prefix: &str, compact: &str) -> Result<Option<String>> {
    let body = compact.strip_prefix(prefix).unwrap_or(compact);
    if national(prefix, body) {
        Ok(Some(format!("{prefix}{body}")))
    } else {
        Err(foreign())
    }
}

fn us_id(compact: &str) -> Result<Option<String>> {
    let body = compact.strip_prefix("US").unwrap_or(compact);
    if digits(body, 9) {
        Ok(Some(body.to_string()))
    } else {
        Err(foreign())
    }
}

fn ch_id(compact: &str) -> Result<Option<String>> {
    let body = compact.strip_prefix("CHE").unwrap_or(compact);
    if digits(body, 9) {
        Ok(Some(format!("CHE{body}")))
    } else {
        Err(foreign())
    }
}

/// A country with no shape of its own keeps letters and digits, four to
/// twenty of them. That is a shape, not a claim the number was issued.
fn loose(compact: &str) -> Result<Option<String>> {
    if (4..=20).contains(&compact.len()) && compact.chars().all(|c| c.is_ascii_alphanumeric()) {
        Ok(Some(compact.to_string()))
    } else {
        Err(foreign())
    }
}

fn eu_prefix(country: &str) -> Option<&'static str> {
    Some(match country {
        "AT" => "AT",
        "BE" => "BE",
        "BG" => "BG",
        "CY" => "CY",
        "CZ" => "CZ",
        "DE" => "DE",
        "DK" => "DK",
        "EE" => "EE",
        "GR" | "EL" => "EL",
        "ES" => "ES",
        "FI" => "FI",
        "FR" => "FR",
        "HR" => "HR",
        "HU" => "HU",
        "IE" => "IE",
        "IT" => "IT",
        "LT" => "LT",
        "LU" => "LU",
        "LV" => "LV",
        "MT" => "MT",
        "NL" => "NL",
        "PL" => "PL",
        "PT" => "PT",
        "RO" => "RO",
        "SE" => "SE",
        "SI" => "SI",
        "SK" => "SK",
        _ => return None,
    })
}

fn national(prefix: &str, body: &str) -> bool {
    match prefix {
        "AT" => body.len() == 9 && body.starts_with('U') && digits(&body[1..], 8),
        "BE" => digits_len(body, &[9, 10]),
        "BG" => digits_len(body, &[9, 10]),
        "CY" => {
            body.len() == 9 && digits(&body[..8], 8) && body.as_bytes()[8].is_ascii_alphabetic()
        }
        "CZ" => digits_between(body, 8, 10),
        "DE" => digits(body, 9),
        "DK" => digits(body, 8),
        "EE" => digits(body, 9),
        "EL" => digits(body, 9),
        "ES" => spanish(body),
        "FI" => digits(body, 8),
        "FR" => body.len() == 11 && alnum(&body[..2]) && digits(&body[2..], 9),
        "HR" => digits(body, 11),
        "HU" => digits(body, 8),
        "IE" => irish(body),
        "IT" => digits(body, 11),
        "LT" => digits_len(body, &[9, 12]),
        "LU" => digits(body, 8),
        "LV" => digits(body, 11),
        "MT" => digits(body, 8),
        "NL" => dutch(body),
        "PL" => digits(body, 10),
        "PT" => digits(body, 9),
        "RO" => digits_between(body, 2, 10),
        "SE" => digits(body, 12),
        "SI" => digits(body, 8),
        "SK" => digits(body, 10),
        "GB" => digits_len(body, &[9, 12]),
        _ => false,
    }
}

fn spanish(body: &str) -> bool {
    let bytes = body.as_bytes();
    if bytes.len() != 9 {
        return false;
    }
    let letter = |b: u8| b.is_ascii_alphabetic();
    let digit = |b: u8| b.is_ascii_digit();
    (letter(bytes[0])
        && bytes[1..8].iter().all(|b| digit(*b))
        && (letter(bytes[8]) || digit(bytes[8])))
        || (bytes[..8].iter().all(|b| digit(*b)) && letter(bytes[8]))
}

fn irish(body: &str) -> bool {
    let bytes = body.as_bytes();
    let digit = |b: u8| b.is_ascii_digit();
    let letter = |b: u8| b.is_ascii_alphabetic();
    match bytes.len() {
        8 => {
            (bytes[..7].iter().all(|b| digit(*b)) && letter(bytes[7]))
                || (digit(bytes[0])
                    && letter(bytes[1])
                    && bytes[2..7].iter().all(|b| digit(*b))
                    && letter(bytes[7]))
        }
        9 => bytes[..7].iter().all(|b| digit(*b)) && letter(bytes[7]) && letter(bytes[8]),
        _ => false,
    }
}

fn dutch(body: &str) -> bool {
    let bytes = body.as_bytes();
    bytes.len() == 12
        && bytes[..9].iter().all(|b| b.is_ascii_digit())
        && bytes[9] == b'B'
        && bytes[10].is_ascii_digit()
        && bytes[11].is_ascii_digit()
}

fn digits(body: &str, len: usize) -> bool {
    body.len() == len && body.bytes().all(|b| b.is_ascii_digit())
}

fn digits_len(body: &str, lengths: &[usize]) -> bool {
    lengths.contains(&body.len()) && body.bytes().all(|b| b.is_ascii_digit())
}

fn digits_between(body: &str, least: usize, most: usize) -> bool {
    (least..=most).contains(&body.len()) && body.bytes().all(|b| b.is_ascii_digit())
}

fn alnum(body: &str) -> bool {
    body.chars().all(|c| c.is_ascii_alphanumeric())
}

fn read_answer(country: &str, number: &str, body: &str) -> Result<ViesAnswer> {
    let value: Value =
        serde_json::from_str(body).map_err(|_| AppError::new("partners.vies_answer"))?;
    let Some(valid) = value.get("valid").and_then(Value::as_bool) else {
        return Err(AppError::new("partners.vies_answer"));
    };
    Ok(ViesAnswer {
        country: country.to_string(),
        number: number.to_string(),
        valid,
        name: text_of(&value, "name"),
        address: text_of(&value, "address"),
    })
}

fn text_of(value: &Value, key: &str) -> Option<String> {
    value
        .get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .map(str::to_string)
}

#[cfg(test)]
mod tests {
    use super::{ViesTransport, ViesUnreachable, foreign_tax_id, vies_check};

    struct Scripted {
        answer: std::result::Result<String, ViesUnreachable>,
        calls: std::cell::Cell<usize>,
        last: std::cell::RefCell<(String, String)>,
    }

    impl ViesTransport for Scripted {
        fn ask(&self, country: &str, number: &str) -> std::result::Result<String, ViesUnreachable> {
            self.calls.set(self.calls.get() + 1);
            *self.last.borrow_mut() = (country.to_string(), number.to_string());
            self.answer.clone()
        }
    }

    #[test]
    fn each_country_keeps_a_number_in_its_own_shape() {
        let good = [
            ("AT", "U12345678", "ATU12345678"),
            ("BE", "0123456789", "BE0123456789"),
            ("BG", "123456789", "BG123456789"),
            ("CY", "12345678A", "CY12345678A"),
            ("CZ", "12345678", "CZ12345678"),
            ("DE", "de 123 456 789", "DE123456789"),
            ("DK", "12345678", "DK12345678"),
            ("EE", "123456789", "EE123456789"),
            ("GR", "123456789", "EL123456789"),
            ("ES", "A1234567B", "ESA1234567B"),
            ("FI", "12345678", "FI12345678"),
            ("FR", "AB123456789", "FRAB123456789"),
            ("HR", "12345678901", "HR12345678901"),
            ("HU", "12345678", "HU12345678"),
            ("IE", "1234567T", "IE1234567T"),
            ("IT", "12345678901", "IT12345678901"),
            ("LT", "123456789", "LT123456789"),
            ("LU", "12345678", "LU12345678"),
            ("LV", "12345678901", "LV12345678901"),
            ("MT", "12345678", "MT12345678"),
            ("NL", "123456789B01", "NL123456789B01"),
            ("PL", "1234567890", "PL1234567890"),
            ("PT", "123456789", "PT123456789"),
            ("RO", "12", "RO12"),
            ("SE", "123456789012", "SE123456789012"),
            ("SI", "12345678", "SI12345678"),
            ("SK", "1234567890", "SK1234567890"),
            ("GB", "123456789", "GB123456789"),
            ("US", "12-3456789", "123456789"),
            ("CH", "CHE-123.456.789", "CHE123456789"),
            ("JP", "12345", "12345"),
        ];
        for (country, raw, kept) in good {
            let found = foreign_tax_id(country, Some(raw.into())).unwrap_or_else(|err| {
                panic!("{country} {raw}: {err:?}");
            });
            assert_eq!(found.as_deref(), Some(kept), "{country}");
        }
        for (country, raw) in [
            ("DE", "12345678"),
            ("US", "1234"),
            ("NL", "123456789"),
            ("JP", "12"),
        ] {
            assert!(
                foreign_tax_id(country, Some(raw.into())).is_err(),
                "{country} {raw} was taken"
            );
        }
    }

    #[test]
    fn the_register_is_asked_through_the_transport_and_nowhere_else() {
        let yes = Scripted {
            answer: Ok(r#"{"valid":true,"name":"Acme","address":"Berlin"}"#.into()),
            calls: std::cell::Cell::new(0),
            last: std::cell::RefCell::new((String::new(), String::new())),
        };
        let answer = vies_check("de", "123456789", &yes).expect("an answer");
        assert_eq!(yes.calls.get(), 1);
        assert_eq!(yes.last.borrow().0, "DE");
        assert_eq!(yes.last.borrow().1, "123456789");
        assert!(answer.valid);
        assert_eq!(answer.name.as_deref(), Some("Acme"));
        assert_eq!(answer.country, "DE");

        let greece = Scripted {
            answer: Ok(r#"{"valid":false,"name":null}"#.into()),
            calls: std::cell::Cell::new(0),
            last: std::cell::RefCell::new((String::new(), String::new())),
        };
        let answer = vies_check("GR", "123456789", &greece).expect("an answer");
        assert!(!answer.valid);
        assert_eq!(greece.last.borrow().0, "EL");
        assert!(answer.name.is_none());

        let down = Scripted {
            answer: Err(ViesUnreachable),
            calls: std::cell::Cell::new(0),
            last: std::cell::RefCell::new((String::new(), String::new())),
        };
        assert_eq!(
            vies_check("DE", "123456789", &down).expect_err("down").code,
            "partners.vies_unavailable"
        );

        let odd = Scripted {
            answer: Ok("not json".into()),
            calls: std::cell::Cell::new(0),
            last: std::cell::RefCell::new((String::new(), String::new())),
        };
        assert_eq!(
            vies_check("DE", "123456789", &odd).expect_err("shape").code,
            "partners.vies_answer"
        );

        let idle = Scripted {
            answer: Ok("{}".into()),
            calls: std::cell::Cell::new(0),
            last: std::cell::RefCell::new((String::new(), String::new())),
        };
        assert_eq!(
            vies_check("TR", "1234567890", &idle)
                .expect_err("not in the register")
                .code,
            "partners.vies_not_eu"
        );
        assert_eq!(
            idle.calls.get(),
            0,
            "a country outside the register is not asked"
        );
        assert_eq!(
            vies_check("DE", "123", &idle).expect_err("bad shape").code,
            "partners.not_a_foreign_tax_number"
        );
        assert_eq!(idle.calls.get(), 0, "a bad shape is not asked");
    }
}
