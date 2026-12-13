//! ISO 4217, as this build carries it: every currency in circulation, its name
//! and how many places an amount in it is written to (`data/iso-4217.csv`).
//!
//! The platform deliberately carries no such list (`money::Currency` checks
//! three letters and nothing more); this module does, and keeping it current
//! is its job: a new list from the maintenance agency replaces the file whole.

use std::sync::OnceLock;

/// One currency of the list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IsoCurrency {
    pub code: &'static str,
    pub name: &'static str,
    pub places: u32,
}

const LIST: &str = include_str!("../data/iso-4217.csv");

/// Every currency on the list, by code.
pub fn all() -> &'static [IsoCurrency] {
    static PARSED: OnceLock<Vec<IsoCurrency>> = OnceLock::new();
    PARSED.get_or_init(|| {
        LIST.lines()
            .filter(|line| !line.starts_with('#') && !line.trim().is_empty())
            .skip(1)
            .filter_map(|line| {
                let mut parts = line.splitn(3, ',');
                let code = parts.next()?;
                let name = parts.next()?;
                let places = parts.next()?.trim().parse().ok()?;
                Some(IsoCurrency { code, name, places })
            })
            .collect()
    })
}

/// The currency a code names, whatever case it was typed in.
pub fn find(code: &str) -> Option<&'static IsoCurrency> {
    let code = code.trim().to_ascii_uppercase();
    all().iter().find(|currency| currency.code == code)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_list_is_whole_and_says_what_the_places_are() {
        assert_eq!(all().len(), 155);
        assert_eq!(find("try").map(|c| c.places), Some(2));
        assert_eq!(find("JPY").map(|c| c.places), Some(0));
        assert_eq!(find("KWD").map(|c| c.places), Some(3));
        assert!(find("XYZ").is_none());
        for currency in all() {
            assert_eq!(currency.code.len(), 3, "{currency:?}");
            assert!(
                currency.code.chars().all(|c| c.is_ascii_uppercase()),
                "{currency:?}"
            );
            assert!(currency.places <= 4, "{currency:?}");
        }
    }
}
