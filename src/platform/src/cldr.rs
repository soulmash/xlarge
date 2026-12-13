//! Numbers, dates and amounts as a reader's language writes them (spec 210,
//! Design 5).
//!
//! The web client formats with the browser's `Intl`; what the server writes
//! itself (mail, PDFs, CSV, the agent's sentences) is formatted here, from
//! CLDR's data through ICU4X, compiled into the binary. Three things and no
//! more: a number, a date and an amount.
//!
//! The reader's language arrives as a BCP 47 tag (`tr`, `de-CH`, `ar`), so
//! whatever chooses the language (`i18n::negotiate`, a person's or a
//! workspace's setting) hands its answer over as it is. A tag that does not
//! parse, or names a language CLDR does not know, is read as `en`: a sentence
//! in the wrong language's digits is a nuisance, a panic in a mail job is an
//! outage.
//!
//! **An amount's currency comes from the money's ISO code, never from the
//! language.** A lira amount read in German still says lira; a euro amount read
//! in Turkish still says euro. The language decides only how the number is
//! written and where the symbol goes. Taking the currency from the language
//! is how an invoice for 1,000 euros reads as 1,000 lira.
//!
//! An amount is shown at the places its caller names, which are the books'
//! (the currency module's ISO 4217 list), not at CLDR's: CLDR shows IQD with
//! none where ISO writes three, and an invoice must show what was booked.

use chrono::{DateTime, Datelike, Utc};
use icu_datetime::DateTimeFormatter;
use icu_datetime::fieldsets::YMD;
use icu_datetime::input::Date;
use icu_datetime::preferences::CalendarAlgorithm;
use icu_decimal::DecimalFormatter;
use icu_decimal::input::Decimal as Digits;
use icu_experimental::dimension::currency::CurrencyType;
use icu_experimental::dimension::currency::formatter::{
    CurrencyFormatter, CurrencyFormatterPreferences,
};
use icu_experimental::dimension::provider::currency::essentials::CurrencyEssentialsV1;
use icu_experimental::dimension::provider::currency::fractions::{
    CurrencyFractions, CurrencyFractionsV1, FractionInfo,
};
use icu_experimental::dimension::provider::currency::no_currency::CurrencyPatternsNoCurrencyV1;
use icu_experimental::dimension::provider::currency::symbols::{
    CurrencyDecimalSymbolsV1, CurrencySymbolsV1,
};
use icu_locale::extensions::unicode::Value;
use icu_locale::{LanguageIdentifier, Locale, LocaleExpander, TransformResult, locale};
use icu_provider::prelude::*;
use rust_decimal::Decimal;

use crate::money::{Money, Rounding};

/// How much of a date is written out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DateLength {
    /// Digits only: `1/9/26`, `9.01.2026`. For a table or a CSV column.
    Short,
    /// The month by name: `January 9, 2026`. For a sentence or a letter.
    Long,
}

/// The locale a tag names, or `en` when it names none CLDR knows.
///
/// "Knows" is CLDR's likely-subtags table: every language CLDR has data for
/// has an entry there (`tr` is `tr-Latn-TR`), and a made-up one (`xx`) has
/// none. Without this check an unknown language would get CLDR's root
/// formats, which are no reader's.
pub fn locale_of(tag: &str) -> Locale {
    let Ok(parsed) = Locale::try_from_str(tag.trim()) else {
        return locale!("en");
    };
    let language = parsed.id.language;
    if language.is_unknown() {
        return locale!("en");
    }
    let mut bare = LanguageIdentifier::from((language, None, None));
    match LocaleExpander::new_extended().maximize(&mut bare) {
        TransformResult::Modified => parsed,
        TransformResult::Unmodified => locale!("en"),
    }
}

/// A number, grouped and with the decimal separator of the reader's language:
/// `1,234,567.891` in English, `1.234.567,891` in Turkish and German.
///
/// Every digit it is given is written: rounding is the caller's, by a named
/// rule (`money::Rounding`).
pub fn number(tag: &str, value: Decimal) -> String {
    let Some(digits) = digits_of(value) else {
        return value.to_string();
    };
    match decimal_formatter(&locale_of(tag)) {
        Some(formatter) => formatter.format(&digits).to_string(),
        None => value.to_string(),
    }
}

/// The day an instant falls on in `zone` (an IANA name such as
/// `Europe/Istanbul`), written in the reader's language.
///
/// The zone is the caller's: a workspace's day begins where the workspace is,
/// not where the server is, and an unknown zone name is read as UTC, as the
/// rest of the platform reads one. The calendar is always the Gregorian one,
/// whatever the tag says (`-u-ca-`): a document's date is the books' date.
pub fn date(tag: &str, at: DateTime<Utc>, zone: &str, length: DateLength) -> String {
    let zone: chrono_tz::Tz = zone.parse().unwrap_or(chrono_tz::UTC);
    let day = at.with_timezone(&zone).date_naive();
    let fallback = || day.format("%Y-%m-%d").to_string();
    let (Ok(month), Ok(dom)) = (u8::try_from(day.month()), u8::try_from(day.day())) else {
        return fallback();
    };
    let Ok(iso) = Date::try_new_iso(day.year(), month, dom) else {
        return fallback();
    };
    let fields = match length {
        DateLength::Short => YMD::short(),
        DateLength::Long => YMD::long(),
    };
    let formatter = [locale_of(tag), locale!("en")]
        .into_iter()
        .find_map(|locale| {
            let mut prefs = icu_datetime::DateTimeFormatterPreferences::from(&locale);
            prefs.calendar_algorithm = Some(CalendarAlgorithm::Gregory);
            DateTimeFormatter::try_new(prefs, fields).ok()
        });
    match formatter {
        Some(formatter) => formatter.format(&iso).to_string(),
        None => fallback(),
    }
}

/// An amount in the reader's language, its currency from its own ISO code.
///
/// `places` is how many decimal places the currency is written to, as the
/// books keep it (the currency module's `places`: JPY 0, TRY 2, KWD 3). The
/// amount is rounded half-up to them, as a person reads a price, and shown
/// with exactly that many: TRY 5 is `₺5,00`. A currency CLDR has no symbol
/// for is written with its code.
pub fn amount(tag: &str, money: Money, places: u32) -> String {
    let places = places.min(MOST_PLACES);
    let shown = money.round(places, Rounding::HalfUp);
    let plain = || format!("{} {}", shown.amount, shown.currency);
    let Some(digits) = digits_of(shown.amount) else {
        return plain();
    };
    let Some(currency) = currency_type(&shown) else {
        return plain();
    };
    let provider = AtPlaces(u8::try_from(places).unwrap_or(2));
    let formatter = [locale_of(tag), locale!("en")]
        .into_iter()
        .find_map(|locale| {
            CurrencyFormatter::try_new_symbol_unstable(
                &provider,
                CurrencyFormatterPreferences::from(&locale),
                currency,
                Default::default(),
            )
            .ok()
        });
    match formatter {
        Some(formatter) => formatter.format_fixed_decimal(&digits).to_string(),
        None => plain(),
    }
}

/// More places than any currency has; `rust_decimal` holds 28.
const MOST_PLACES: u32 = 12;

fn digits_of(value: Decimal) -> Option<Digits> {
    // Decimal's text is plain digits, a sign and a point, never an exponent,
    // so it reads back exactly: no float on the way.
    value.to_string().parse().ok()
}

fn decimal_formatter(locale: &Locale) -> Option<DecimalFormatter> {
    DecimalFormatter::try_new(locale.into(), Default::default())
        .or_else(|_| DecimalFormatter::try_new((&locale!("en")).into(), Default::default()))
        .ok()
}

/// The money's own code as ICU's currency: never the language's.
fn currency_type(money: &Money) -> Option<CurrencyType> {
    let code = money.currency.as_str().to_ascii_lowercase();
    let value = Value::try_from_str(&code).ok()?;
    CurrencyType::try_from(&value).ok()
}

/// CLDR's currency data with the books' places in place of CLDR's.
///
/// ICU's currency formatter rounds every amount to CLDR's digits for its
/// currency. Where those differ from ISO 4217's (IQD, RSD, LBP and others)
/// the printed amount would differ from the booked one, so the one table it
/// reads the digits from is answered here, with the caller's places; every
/// other table is ICU's own compiled data.
struct AtPlaces(u8);

impl DataProvider<CurrencyFractionsV1> for AtPlaces {
    fn load(&self, _req: DataRequest) -> Result<DataResponse<CurrencyFractionsV1>, DataError> {
        Ok(DataResponse {
            metadata: Default::default(),
            payload: DataPayload::from_owned(CurrencyFractions {
                fractions: Default::default(),
                default: FractionInfo {
                    digits: self.0,
                    ..Default::default()
                },
            }),
        })
    }
}

macro_rules! compiled {
    ($baked:path => $($marker:ty),+) => {$(
        impl DataProvider<$marker> for AtPlaces {
            fn load(&self, req: DataRequest) -> Result<DataResponse<$marker>, DataError> {
                DataProvider::<$marker>::load(&$baked, req)
            }
        }
    )+};
}

compiled!(icu_experimental::provider::Baked =>
    CurrencyEssentialsV1,
    CurrencySymbolsV1,
    CurrencyPatternsNoCurrencyV1,
    CurrencyDecimalSymbolsV1
);
compiled!(icu_decimal::provider::Baked =>
    icu_decimal::provider::DecimalSymbolsV1,
    icu_decimal::provider::DecimalDigitsV1
);

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    // Every string below is what ICU4X 2.4.0's compiled CLDR data gave when it
    // was written (2026-11-29), not what anybody expected. \u{a0} is a
    // no-break space, \u{200f} the right-to-left mark and \u{200e} the
    // left-to-right mark CLDR puts around Arabic amounts.

    fn decimal(text: &str) -> Decimal {
        text.parse().expect("a decimal")
    }

    fn money(amount: &str, currency: &str) -> Money {
        Money::parse(amount, currency).expect("an amount")
    }

    /// 22:30 on 9 January in UTC, which is already the 10th in Istanbul.
    fn late_on_the_ninth() -> DateTime<Utc> {
        Utc.with_ymd_and_hms(2026, 1, 9, 22, 30, 0)
            .single()
            .expect("a time")
    }

    #[test]
    fn a_number_is_grouped_and_pointed_as_the_language_writes_it() {
        let n = decimal("1234567.891");
        assert_eq!(number("en", n), "1,234,567.891");
        assert_eq!(number("tr", n), "1.234.567,891");
        assert_eq!(number("de", n), "1.234.567,891");
        // Bare `ar` writes Latin digits in CLDR 48 (its default numbering
        // system is `latn`); a region that writes Arabic-Indic digits gets
        // them, with the Arabic thousands and decimal separators.
        assert_eq!(number("ar", n), "1,234,567.891");
        assert_eq!(number("ar-EG", n), "١٬٢٣٤٬٥٦٧٫٨٩١");
        assert_eq!(number("de-CH", n), "1'234'567.891");
    }

    #[test]
    fn a_date_is_written_short_and_long_as_the_language_writes_it() {
        let at = late_on_the_ninth();
        let both = |tag| {
            (
                date(tag, at, "UTC", DateLength::Short),
                date(tag, at, "UTC", DateLength::Long),
            )
        };
        assert_eq!(both("en"), ("1/9/26".into(), "January 9, 2026".into()));
        assert_eq!(both("tr"), ("9.01.2026".into(), "9 Ocak 2026".into()));
        assert_eq!(both("de"), ("09.01.26".into(), "9. Januar 2026".into()));
        assert_eq!(
            both("ar"),
            ("9\u{200f}/1\u{200f}/2026".into(), "9 يناير 2026".into())
        );
    }

    #[test]
    fn a_date_is_the_day_in_the_zone_the_caller_names() {
        let at = late_on_the_ninth();
        assert_eq!(
            date("tr", at, "Europe/Istanbul", DateLength::Long),
            "10 Ocak 2026"
        );
        assert_eq!(date("tr", at, "UTC", DateLength::Long), "9 Ocak 2026");
        // A zone nobody has is UTC, as everywhere else in the platform.
        assert_eq!(
            date("tr", at, "Mars/Olympus", DateLength::Long),
            "9 Ocak 2026"
        );
    }

    #[test]
    fn a_lira_amount_says_lira_in_every_language() {
        let lira = money("1234.5", "TRY");
        assert_eq!(amount("en", lira, 2), "TRY\u{a0}1,234.50");
        assert_eq!(amount("tr", lira, 2), "₺1.234,50");
        // German has no symbol for the lira: the code, never the euro.
        assert_eq!(amount("de", lira, 2), "1.234,50\u{a0}TRY");
        assert_eq!(amount("ar", lira, 2), "\u{200f}1,234.50\u{a0}TRY");
    }

    #[test]
    fn a_euro_amount_says_euro_in_every_language() {
        let euro = money("1234.5", "EUR");
        assert_eq!(amount("en", euro, 2), "€1,234.50");
        // Read in Turkish, still euros: the language never picks the currency.
        assert_eq!(amount("tr", euro, 2), "€1.234,50");
        assert_eq!(amount("de", euro, 2), "1.234,50\u{a0}€");
        assert_eq!(amount("ar", euro, 2), "\u{200f}1,234.50\u{a0}€");
    }

    #[test]
    fn an_amount_is_written_to_its_currencys_places() {
        // The yen has none: 1234.5 is rounded half-up to 1235.
        assert_eq!(amount("tr", money("1234.5", "JPY"), 0), "¥1.235");
        assert_eq!(amount("de", money("1234.5", "JPY"), 0), "1.235\u{a0}¥");
        // The lira has two, and a whole amount still shows them.
        assert_eq!(amount("tr", money("5", "TRY"), 2), "₺5,00");
        assert_eq!(amount("tr", money("0.125", "TRY"), 2), "₺0,13");
        // The books' places, not CLDR's: CLDR writes the dinar with none,
        // ISO 4217 and the currency module with three.
        assert_eq!(
            amount("en", money("1234.5", "IQD"), 3),
            "IQD\u{a0}1,234.500"
        );
    }

    #[test]
    fn a_negative_amount_keeps_its_sign_where_the_language_puts_it() {
        assert_eq!(amount("en", money("-1234.5", "EUR"), 2), "-€1,234.50");
        assert_eq!(amount("tr", money("-1234.5", "TRY"), 2), "-₺1.234,50");
        assert_eq!(amount("de", money("-1234.5", "EUR"), 2), "-1.234,50\u{a0}€");
        assert_eq!(
            amount("ar", money("-1234.5", "TRY"), 2),
            "\u{200f}\u{200e}-1,234.50\u{a0}TRY"
        );
        assert_eq!(number("de", decimal("-0.5")), "-0,5");
    }

    #[test]
    fn an_unknown_or_malformed_tag_is_read_as_english() {
        let n = decimal("1234567.891");
        let at = late_on_the_ninth();
        let lira = money("1234.5", "TRY");
        for tag in ["xx", "", "not a tag", "12-!!"] {
            assert_eq!(locale_of(tag), locale!("en"), "{tag:?}");
            assert_eq!(number(tag, n), number("en", n), "{tag:?}");
            assert_eq!(
                date(tag, at, "UTC", DateLength::Long),
                "January 9, 2026",
                "{tag:?}"
            );
            assert_eq!(amount(tag, lira, 2), amount("en", lira, 2), "{tag:?}");
        }
        // A tag CLDR knows keeps its region, so the chain can use it.
        assert_eq!(locale_of("de-CH"), locale!("de-CH"));
    }
}
