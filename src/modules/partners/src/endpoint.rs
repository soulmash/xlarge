//! A Leitweg-ID, one Peppol electronic address, and a BIC (spec 191).
//!
//! The check digits are enforced here. The schema only keeps the shape.

use xlarge_platform::error::{AppError, Result};
use xlarge_platform::wire::tidy;

use crate::depth;

/// A Leitweg-ID with its check digits, or none. Letters are stored as capitals.
pub fn leitweg_of(value: Option<String>) -> Result<Option<String>> {
    let Some(text) = tidy(value) else {
        return Ok(None);
    };
    let text = text.to_ascii_uppercase();
    if leitweg_ok(&text) {
        Ok(Some(text))
    } else {
        Err(AppError::new("partners.bad_leitweg").on_field("leitwegId"))
    }
}

/// ISO 7064 MOD 97-10. The last hyphen splits off the two check digits.
pub fn leitweg_ok(raw: &str) -> bool {
    let Some((body, check)) = raw.rsplit_once('-') else {
        return false;
    };
    if check.len() != 2 || !check.chars().all(|c| c.is_ascii_digit()) {
        return false;
    }
    let mut parts = body.split('-');
    let Some(coarse) = parts.next() else {
        return false;
    };
    if !(2..=12).contains(&coarse.len()) || !coarse.chars().all(|c| c.is_ascii_digit()) {
        return false;
    }
    let mut folded = coarse.to_string();
    match parts.next() {
        None => {}
        Some(fine)
            if !fine.is_empty()
                && fine.len() <= 30
                && fine.chars().all(|c| c.is_ascii_alphanumeric())
                && parts.next().is_none() =>
        {
            folded.push_str(fine);
        }
        _ => return false,
    }
    let expanded = match expand(&format!("{folded}{check}")) {
        Some(number) => number,
        None => return false,
    };
    mod97(&expanded) == 1
}

/// Both ends of one address, or neither. One without the other is refused.
pub fn pair(
    scheme: Option<String>,
    id: Option<String>,
) -> Result<(Option<String>, Option<String>)> {
    let scheme = tidy(scheme);
    let id = tidy(id);
    match (scheme, id) {
        (None, None) => Ok((None, None)),
        (None, Some(_)) | (Some(_), None) => {
            Err(AppError::new("partners.endpoint_pair").on_field("endpointScheme"))
        }
        (Some(scheme), Some(id)) => {
            let scheme = scheme.as_str();
            if !matches!(scheme, "0088" | "0204" | "0106" | "0208" | "9952") {
                return Err(AppError::new("partners.bad_endpoint").on_field("endpointScheme"));
            }
            let id = normalize(scheme, &id)?;
            Ok((Some(scheme.to_string()), Some(id)))
        }
    }
}

fn normalize(scheme: &str, id: &str) -> Result<String> {
    let ok = match scheme {
        "0088" => depth::gln_of(Some(id.to_string()))?.is_some(),
        "0204" => leitweg_ok(&id.to_ascii_uppercase()),
        "0106" => id.len() == 8 && id.chars().all(|c| c.is_ascii_digit()),
        "0208" => kbo_ok(id),
        "9952" => {
            id.len() == 10 && crate::actions::tax_number_checked(Some(id.to_string())).is_ok()
        }
        _ => false,
    };
    if ok {
        Ok(if scheme == "0204" {
            id.to_ascii_uppercase()
        } else {
            id.to_string()
        })
    } else {
        Err(AppError::new("partners.bad_endpoint").on_field("endpointId"))
    }
}

/// 10 digits. The last two are 97 minus the first eight modulo 97.
pub fn kbo_ok(digits: &str) -> bool {
    if digits.len() != 10 || !digits.chars().all(|c| c.is_ascii_digit()) {
        return false;
    }
    let Ok(head) = digits[..8].parse::<u32>() else {
        return false;
    };
    let Ok(check) = digits[8..].parse::<u32>() else {
        return false;
    };
    check == 97 - (head % 97)
}

/// A BIC, or none. Eight or eleven letters and digits.
pub fn bic_of(value: Option<String>) -> Result<Option<String>> {
    let Some(text) = tidy(value) else {
        return Ok(None);
    };
    let bic = text.to_ascii_uppercase();
    let ok = matches!(bic.len(), 8 | 11)
        && bic.chars().all(|c| c.is_ascii_alphanumeric())
        && bic.chars().take(6).all(|c| c.is_ascii_alphabetic());
    if ok {
        Ok(Some(bic))
    } else {
        Err(AppError::new("partners.bad_bic").on_field("bic"))
    }
}

fn expand(raw: &str) -> Option<String> {
    let mut out = String::new();
    for letter in raw.chars() {
        if letter.is_ascii_digit() {
            out.push(letter);
        } else if letter.is_ascii_alphabetic() {
            let value = u32::from(letter.to_ascii_uppercase() as u8 - b'A') + 10;
            out.push_str(&value.to_string());
        } else {
            return None;
        }
    }
    Some(out)
}

fn mod97(digits: &str) -> u32 {
    let mut rest = 0u32;
    for letter in digits.chars() {
        rest = (rest * 10 + letter.to_digit(10).unwrap_or(0)) % 97;
    }
    rest
}

#[cfg(test)]
mod tests {
    use super::{bic_of, kbo_ok, leitweg_ok, pair};

    #[test]
    fn the_check_digits_accept_the_samples_and_refuse_a_neighbour() {
        assert!(leitweg_ok("04011000-12345-03"));
        assert!(leitweg_ok("991-33333TEST-33"));
        assert!(!leitweg_ok("04011000-12345-04"));
        assert!(kbo_ok("0123456749"));
        assert!(!kbo_ok("0123456750"));
        assert!(pair(Some("0106".into()), Some("12345678".into())).is_ok());
        assert!(pair(Some("9952".into()), Some("1234567890".into())).is_ok());
        assert!(pair(Some("9952".into()), Some("1111111114".into())).is_ok());
        assert!(pair(Some("0208".into()), Some("0123456749".into())).is_ok());
        assert!(pair(Some("0204".into()), Some("04011000-12345-03".into())).is_ok());
        assert!(pair(Some("0088".into()), None).is_err());
        assert_eq!(
            bic_of(Some("cobadeffxxx".into())).unwrap().as_deref(),
            Some("COBADEFFXXX")
        );
        assert!(bic_of(Some("NOPE".into())).is_err());
    }
}
