//! Plain sentences in three languages (spec 159).

use std::collections::HashMap;
use std::sync::OnceLock;

const EN: &str = include_str!("../i18n/en.toml");
const TR: &str = include_str!("../i18n/tr.toml");
const DE: &str = include_str!("../i18n/de.toml");

/// The dictionary key for a refusal.
pub const REVOKED: &str = "qualified.revoked";
pub const NOT_SIGNER: &str = "qualified.not_signer";
pub const REVOCATION_UNKNOWN: &str = "qualified.revocation_unknown";
pub const NOT_QUALIFIED: &str = "qualified.not_qualified";
pub const NOT_ON_THE_LIST: &str = "qualified.not_on_the_list";
pub const OUTSIDE_DATES: &str = "qualified.outside_dates";
/// What a qualified signature is, in plain words.
pub const MEANING: &str = "qualified.meaning";
/// The card did not answer.
pub const NO_CARD: &str = "qualified.no_card";
/// Signing was refused because the timestamp account is missing.
pub const NO_TIMESTAMP_ACCOUNT: &str = "qualified.no_timestamp_account";
/// Neither timestamp provider returned a stamp.
pub const NO_TIMESTAMP: &str = "qualified.no_timestamp";

fn table(file: &'static str) -> &'static HashMap<String, String> {
    static EN_MAP: OnceLock<HashMap<String, String>> = OnceLock::new();
    static TR_MAP: OnceLock<HashMap<String, String>> = OnceLock::new();
    static DE_MAP: OnceLock<HashMap<String, String>> = OnceLock::new();
    let cell = match file {
        TR => &TR_MAP,
        DE => &DE_MAP,
        _ => &EN_MAP,
    };
    cell.get_or_init(|| toml::from_str(file).expect("the qualified dictionary"))
}

/// The sentence for `key` in `language` (`tr`, `en`, `de`).
pub fn sentence(key: &str, language: &str) -> &'static str {
    let file = match language {
        "tr" => TR,
        "de" => DE,
        _ => EN,
    };
    table(file).get(key).map(String::as_str).unwrap_or("")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_screen_says_the_refusals_and_the_meaning_in_three_languages() {
        // turkish-on-purpose: spec 159 names these three refusals; the test measures them.
        assert_eq!(
            sentence(REVOKED, "tr"),
            "Bu sertifika iptal edilmiş. İmza alınmadı."
        );
        assert_eq!(
            sentence(NOT_SIGNER, "tr"),
            "Bu kişi bu belge için imzacı değil. İmza alınmadı."
        );
        assert_eq!(
            sentence(REVOCATION_UNKNOWN, "tr"),
            "İptal durumu kontrol edilemedi. İmza alınmadı."
        );
        for key in [MEANING, NO_CARD, NO_TIMESTAMP_ACCOUNT, NO_TIMESTAMP] {
            let english = sentence(key, "en");
            let turkish = sentence(key, "tr");
            let german = sentence(key, "de");
            assert!(!english.is_empty(), "{key}");
            assert!(!turkish.is_empty(), "{key}");
            assert!(!german.is_empty(), "{key}");
            assert_ne!(english, turkish, "{key}");
            assert_ne!(english, german, "{key}");
        }
    }
}
