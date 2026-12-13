//! The formula engine's rules, each broken on purpose once (ADR 0020).

use std::collections::BTreeMap;
use std::str::FromStr;

use rust_decimal::Decimal;
use xlarge_platform::error::AppError;
use xlarge_platform::formula::{self, Expression};
use xlarge_platform::money::Rounding;

fn d(text: &str) -> Decimal {
    Decimal::from_str(text).expect("a decimal")
}

fn with(pairs: &[(&str, &str)]) -> BTreeMap<String, Decimal> {
    pairs
        .iter()
        .map(|(name, value)| (name.to_string(), d(value)))
        .collect()
}

/// What an expression with no names comes to.
fn of(text: &str) -> Result<Decimal, AppError> {
    Expression::parse(text)?.evaluate(&BTreeMap::new())
}

fn refused(result: Result<impl std::fmt::Debug, AppError>, text: &str) -> AppError {
    result.expect_err(&format!("{text} must be refused"))
}

// Spec 003: the names a formula needs are known before it is run.
#[test]
fn an_expression_can_be_asked_which_variables_it_needs_before_it_is_run() {
    let loss_on_drying =
        Expression::parse("(m_wet - m_dry) / (m_wet - m_tare) * 100").expect("parses");
    assert_eq!(
        loss_on_drying.variables().into_iter().collect::<Vec<_>>(),
        vec!["m_dry", "m_tare", "m_wet"],
        "sorted, and each once"
    );
    assert!(
        Expression::parse("2 * 3")
            .expect("parses")
            .variables()
            .is_empty()
    );
    // Case matters: `M` and `m` are two inputs.
    assert_eq!(
        Expression::parse("M * m")
            .expect("parses")
            .variables()
            .len(),
        2
    );
    assert_eq!(
        loss_on_drying
            .evaluate(&with(&[
                ("m_wet", "10.5"),
                ("m_dry", "10.2"),
                ("m_tare", "0.5")
            ]))
            .expect("works out"),
        d("3")
    );
}

// Spec 003: a missing variable is named, and is not a zero.
#[test]
fn a_missing_variable_is_named_in_the_refusal() {
    let titration = Expression::parse("v * n * eq * dil / mass").expect("parses");
    let err = refused(
        titration.evaluate(&with(&[
            ("v", "12.5"),
            ("n", "0.1"),
            ("eq", "36.46"),
            ("dil", "1"),
        ])),
        "no mass",
    );
    assert_eq!(err.code, "formula.missing_variable");
    assert_eq!(err.params.get("name").map(String::as_str), Some("mass"));

    // Zero is a value, not an absence: this one is a division by zero.
    let err = refused(
        titration.evaluate(&with(&[
            ("v", "12.5"),
            ("n", "0.1"),
            ("eq", "36.46"),
            ("dil", "1"),
            ("mass", "0"),
        ])),
        "mass 0",
    );
    assert_eq!(err.code, "formula.division_by_zero");

    // Missing is asked before any arithmetic, so it is what is said even
    // where the arithmetic would also have failed — and the division comes
    // first, because an evaluator that looked names up as it went would reach
    // `x` last and answer division by zero. `x + 1 / 0` could not tell the two
    // apart: measured by removing the check, and it still passed.
    let err = refused(of("1 / 0 + x"), "1 / 0 + x with no x");
    assert_eq!(err.code, "formula.missing_variable");
    assert_eq!(err.params.get("name").map(String::as_str), Some("x"));
}

// Spec 003: nothing in the grammar loops, recurses or reaches outside, and the
// file itself holds nothing that could.
#[test]
fn an_expression_cannot_loop_recurse_or_reach_outside_itself() {
    for (text, code) in [
        ("x = 1", "formula.syntax"),
        ("a; b", "formula.syntax"),
        ("math::sqrt(4)", "formula.syntax"),
        ("\"a\"", "formula.syntax"),
        ("x.y", "formula.syntax"),
        ("1,5", "formula.syntax"),
        ("1e3", "formula.syntax"),
        ("2 ^ 3", "formula.syntax"),
        ("(1 + 2", "formula.syntax"),
        ("1 +", "formula.syntax"),
        ("f(x)", "formula.unknown_function"),
        ("sqrt(4)", "formula.unknown_function"),
        ("", "formula.empty"),
        ("   ", "formula.empty"),
    ] {
        let err = refused(Expression::parse(text), text);
        assert_eq!(err.code, code, "{text}");
    }
    // Where the text went wrong, counted from 1 — and for a text that stopped
    // too soon, one past its last character, not inside its last word: this
    // pointed at the `_` of `m_tare` until a reviewer measured it.
    // turkish-on-purpose: a letter outside ASCII is what is being placed.
    for (text, at) in [
        ("x = 1", "3"),
        ("(abc", "5"),
        ("(1.84", "6"),
        ("(1 + 234", "9"),
        ("(1 + 2", "7"),
        ("1 +   ", "4"),
        ("(m_wet - m_dry) / (m_wet - m_tare", "34"),
        ("2 * ğ", "5"),
    ] {
        let err = refused(Expression::parse(text), text);
        assert_eq!(err.code, "formula.syntax", "{text}");
        assert_eq!(err.params.get("at").map(String::as_str), Some(at), "{text}");
    }
    // A keyword is only a name, and a name with no value is missing.
    assert_eq!(
        refused(of("while"), "while").code,
        "formula.missing_variable"
    );

    // Depth and length are bounded: deeper was a stack overflow that took the
    // previous system's process with it.
    let deep = format!("{}1{}", "(".repeat(33), ")".repeat(33));
    assert_eq!(
        refused(Expression::parse(&deep), "33 brackets").code,
        "formula.too_deep"
    );
    let negated = format!("{}1", "-".repeat(33));
    assert_eq!(
        refused(Expression::parse(&negated), "33 minuses").code,
        "formula.too_deep"
    );
    let fine = format!("{}1{}", "(".repeat(32), ")".repeat(32));
    assert_eq!(of(&fine).expect("32 is allowed"), d("1"));
    let long = format!("{}1{}", "(".repeat(10_000), ")".repeat(10_000));
    assert_eq!(
        refused(Expression::parse(&long), "10,000 brackets").code,
        "formula.too_long"
    );
    // Depth is nesting, not a count: forty brackets side by side are one deep.
    let siblings = format!("{}1", "(1)+".repeat(40));
    assert_eq!(of(&siblings).expect("forty siblings, one deep"), d("41"));
    let minuses = "- -1".repeat(40);
    assert_eq!(of(&minuses).expect("forty terms, two deep"), d("40"));
    // The cap counts characters, which is what its words say: 251 Turkish
    // letters are 502 bytes, not too long, and refused for what they are.
    // turkish-on-purpose: two-byte letters are the thing being counted.
    let turkish = "ı".repeat(251);
    let err = refused(Expression::parse(&turkish), "251 dotless i");
    assert_eq!(err.code, "formula.syntax");
    assert_eq!(err.params.get("at").map(String::as_str), Some("1"));

    // And the file reaches nothing. An allow list, not a ban list: a list of
    // forbidden words let `crate::ids::new_id()`, `std::time::SystemTime`,
    // `hash_map::RandomState`, `println!` and `mod elsewhere;` through, each
    // of which reads a clock, randomness, a terminal or another file. So the
    // engine may name only what it uses, and a new name here is a decision.
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/formula.rs");
    let source = std::fs::read_to_string(&path).expect("the engine's source");
    let code = xlarge_platform::scan::code_only(&xlarge_platform::scan::without_its_tests(&source));
    let (mut uses, body): (Vec<&str>, Vec<&str>) = code
        .split([';', '\n'])
        .map(str::trim)
        .filter(|piece| !piece.is_empty())
        .partition(|piece| piece.starts_with("use ") || piece.starts_with("pub use "));
    uses.sort_unstable();
    assert_eq!(
        uses,
        vec![
            "use crate::error::{AppError, Result}",
            "use rust_decimal::Decimal",
            "use std::collections::{BTreeMap, BTreeSet}",
        ],
        "the engine imports something new"
    );
    let body = body.join("\n");
    let characters: Vec<char> = body.chars().collect();
    let is_word = |c: char| c.is_ascii_alphanumeric() || c == '_';
    // The word that ends at `end`, if it starts a path: `a::b::c` is judged by
    // `a`, and a word right after `::` is a later segment, not a first one.
    let word_before = |end: usize| -> String {
        let mut start = end;
        while start > 0 && is_word(characters[start - 1]) {
            start -= 1;
        }
        if start >= 2 && characters[start - 1] == ':' && characters[start - 2] == ':' {
            return String::new();
        }
        characters[start..end].iter().collect()
    };
    let mut paths = std::collections::BTreeSet::new();
    let mut macros = std::collections::BTreeSet::new();
    for i in 0..characters.len() {
        if characters[i] == ':' && characters.get(i + 1) == Some(&':') {
            let first = word_before(i);
            if !first.is_empty() {
                paths.insert(first);
            }
        }
        if characters[i] == '!' && characters.get(i + 1) != Some(&'=') {
            let name = word_before(i);
            if !name.is_empty() {
                macros.insert(name);
            }
        }
    }
    let allowed: std::collections::BTreeSet<String> = [
        "AppError", "BTreeMap", "BTreeSet", "Box", "Decimal", "Node", "Op", "Token", "Self",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    let stray: Vec<&String> = paths.difference(&allowed).collect();
    assert!(
        stray.is_empty(),
        "the engine names a path it has no business with: {stray:?}"
    );
    let stray: Vec<&String> = macros.iter().filter(|m| m.as_str() != "vec").collect();
    assert!(
        stray.is_empty(),
        "the engine uses a macro it has no business with: {stray:?}"
    );
    let words: Vec<&str> = body
        .split(|c: char| !is_word(c))
        .filter(|w| !w.is_empty())
        .collect();
    for banned in [
        "mod",
        "extern",
        "include",
        "macro_rules",
        "unsafe",
        "static",
        "thread_local",
        "async",
        "await",
        "HashMap",
        "HashSet",
        "RandomState",
    ] {
        assert!(!words.contains(&banned), "the engine mentions `{banned}`");
    }
}

// Spec 003: a division by zero is a named refusal.
#[test]
fn a_division_by_zero_produces_a_named_code() {
    for text in ["1 / 0", "1 / (0.5 - 0.5)", "0 / 0"] {
        assert_eq!(
            refused(of(text), text).code,
            "formula.division_by_zero",
            "{text}"
        );
    }
    let err = refused(
        Expression::parse("x / y")
            .expect("parses")
            .evaluate(&with(&[("x", "1"), ("y", "0")])),
        "y = 0",
    );
    assert_eq!(err.code, "formula.division_by_zero");
}

#[test]
fn arithmetic_is_exact_where_a_float_is_not() {
    for (text, answer) in [
        ("0.1 + 0.2", "0.3"),
        ("3 * 1.1", "3.3"),
        ("2 + 3 * 4", "14"),
        ("(2 + 3) * 4", "20"),
        ("10 - 4 - 3", "3"),
        ("8 / 4 / 2", "1"),
        ("-3 - -3", "0"),
        ("-2 * -3", "6"),
        ("1 / 8", "0.125"),
        ("(212 - 32) * 5 / 9", "100"),
    ] {
        assert_eq!(of(text).expect(text), d(answer), "{text}");
    }
}

/// The one rounding the engine does is the decimal's own: the last kept
/// place, half to even. Pinned with real ties, which half-up would answer
/// differently — a test of `2/3` alone would pass under either.
#[test]
fn a_result_longer_than_the_decimal_keeps_its_last_digit_rounded_half_to_even() {
    assert_eq!(
        of("2 / 3").expect("2/3"),
        d("0.6666666666666666666666666667")
    );
    // Ties: 2.5 and 6.5 in the last place go to 2 and 6 under half to even,
    // where half up would give 3 and 7; and 1.5 goes to 2, where half down or
    // cutting would give 1.
    assert_eq!(
        of("0.0000000000000000000000000003 * 0.5").expect("an odd tie"),
        d("0.0000000000000000000000000002")
    );
    assert_eq!(
        of("0.0000000000000000000000000003 / 2").expect("an odd tie"),
        d("0.0000000000000000000000000002")
    );
    assert_eq!(
        of("0.0000000000000000000000000005 * 0.5").expect("a tie"),
        d("0.0000000000000000000000000002")
    );
    assert_eq!(
        of("0.0000000000000000000000000013 * 0.5").expect("a tie"),
        d("0.0000000000000000000000000006")
    );
    assert_eq!(
        of("0.0000000000000000000000000005 / 2").expect("a tie"),
        d("0.0000000000000000000000000002")
    );
    // Above about 7.92 the whole number cuts first: about 29 significant
    // digits, not 28 places.
    assert_eq!(
        of("2 * 3.9999999999999999999999999999").expect("a big one"),
        d("8")
    );
    assert_eq!(
        of("100 / 3").expect("100/3"),
        d("33.333333333333333333333333333")
    );
    // The consequence ADR 0020 names: the order of operations can move the
    // last digit, and only a final rounding that cuts shows it.
    let divided_first = of("1 / 3 * 3").expect("1/3*3");
    assert_eq!(divided_first, d("0.9999999999999999999999999999"));
    assert_eq!(of("1 * 3 / 3").expect("1*3/3"), d("1"));
    assert_eq!(Rounding::HalfUp.apply(divided_first, 2), d("1.00"));
    assert_eq!(Rounding::Down.apply(divided_first, 2), d("0.99"));
}

#[test]
fn a_result_too_large_or_too_small_to_hold_is_refused_by_name() {
    for text in [
        "79228162514264337593543950335 + 1",
        "-79228162514264337593543950335 - 1",
        "79228162514264337593543950335 * 2",
        "79228162514264337593543950335 / 0.5",
    ] {
        assert_eq!(refused(of(text), text).code, "formula.overflow", "{text}");
    }
    for text in [
        "0.0000000000000000000000000001 * 0.1",
        "0.0000000000000000000000000001 / 10",
    ] {
        assert_eq!(refused(of(text), text).code, "formula.too_small", "{text}");
    }
    for text in [
        "79228162514264337593543950336",
        "0.00000000000000000000000000001",
    ] {
        let err = refused(of(text), text);
        assert_eq!(err.code, "formula.number_invalid", "{text}");
    }
    // Zero is not too small: a result is refused only when two numbers that
    // are not zero come to one the decimal can hold only as zero.
    for text in ["0 * 5", "5 * 0", "0 / 5", "0.5 - 0.5"] {
        assert_eq!(of(text).expect(text), d("0"), "{text}");
    }
    assert_eq!(
        formula::multiply(Decimal::ZERO, d("5")).expect("0 x 5"),
        Decimal::ZERO
    );
    assert_eq!(
        formula::divide(Decimal::ZERO, d("5")).expect("0 / 5"),
        Decimal::ZERO
    );
    // The checked operations are the ones other modules use, with the same
    // codes: nothing that converts an amount panics.
    assert_eq!(
        formula::multiply(Decimal::MAX, d("2"))
            .expect_err("too large")
            .code,
        "formula.overflow"
    );
    assert_eq!(
        formula::divide(d("1"), Decimal::ZERO)
            .expect_err("by zero")
            .code,
        "formula.division_by_zero"
    );
}

/// Small values keep 28 decimal places, not 28 significant digits: for them
/// the cut is absolute. ADR 0020 says so, and this is the number it quotes, so the day
/// phase 7 squares an uncertainty it knows what it is holding.
#[test]
fn the_cut_is_at_twenty_eight_places_not_twenty_eight_digits() {
    let squared = of("0.0000000001234567 * 0.0000000001234567").expect("small");
    assert_eq!(squared, d("0.0000000000000000000152415568"));
}

/// A formula that parsed before function calls still parses and comes to the
/// same number. Calls are a growth: `f(x)` is still unknown, and `1,5` is
/// still not a number.
#[test]
fn an_old_formula_parses_and_evaluates_as_it_did() {
    let same = [
        ("1+2*3", "7"),
        ("(1+2)*3", "9"),
        ("- -1", "1"),
        ("10 / 2", "5"),
        ("2 * 3", "6"),
        ("(1)", "1"),
    ];
    for (text, expected) in same {
        assert_eq!(of(text).expect(text), d(expected), "{text}");
        assert!(
            Expression::parse(text).expect(text).calls().is_empty(),
            "{text}"
        );
    }
    let loss = Expression::parse("(m_wet - m_dry) / (m_wet - m_tare) * 100").expect("parses");
    assert_eq!(
        loss.variables().into_iter().collect::<Vec<_>>(),
        vec!["m_dry", "m_tare", "m_wet"]
    );
    assert_eq!(
        loss.evaluate(&with(&[
            ("m_wet", "10.5"),
            ("m_dry", "10.2"),
            ("m_tare", "0.5"),
        ]))
        .expect("works out"),
        d("3")
    );
    assert_eq!(
        Expression::parse("M * m")
            .expect("parses")
            .variables()
            .len(),
        2
    );
    assert_eq!(
        refused(Expression::parse("1,5"), "1,5").code,
        "formula.syntax"
    );
    assert_eq!(
        refused(Expression::parse("f(x)"), "f(x)").code,
        "formula.unknown_function"
    );
    assert_eq!(
        refused(Expression::parse("\"a\""), "a string on its own").code,
        "formula.syntax"
    );
}

/// `BALANCE`, `DEBIT` and `CREDIT` parse as calls. The engine does not run
/// them: a caller substitutes a decimal, and only then is the formula pure.
#[test]
fn an_account_call_is_substituted_before_the_formula_is_pure() {
    let text = "BALANCE(\"100\", \"2026-01-01\", \"2026-12-31\") - DEBIT(cash, \"2026-01-01\", \"2026-01-31\")";
    let parsed = Expression::parse(text).expect("parses");
    assert!(
        parsed.variables().is_empty(),
        "an argument is not a variable"
    );
    let calls = parsed.calls();
    assert_eq!(calls.len(), 2);
    assert_eq!(calls[0].name, "BALANCE");
    assert_eq!(
        calls[0].args,
        vec![
            "100".to_string(),
            "2026-01-01".to_string(),
            "2026-12-31".to_string()
        ]
    );
    assert_eq!(calls[1].name, "DEBIT");
    assert_eq!(calls[1].args[0], "cash");
    assert_eq!(
        refused(parsed.evaluate(&BTreeMap::new()), "unsubstituted").code,
        "formula.call_open"
    );
    let mut answers = BTreeMap::new();
    answers.insert(calls[0].clone(), d("10050"));
    answers.insert(calls[1].clone(), d("4000"));
    let pure = parsed.substitute(&answers).expect("both answered");
    assert!(pure.calls().is_empty());
    assert_eq!(pure.evaluate(&BTreeMap::new()).expect("pure"), d("6050"));
    assert_eq!(
        refused(Expression::parse("BALANCE(\"100\")"), "one argument").code,
        "formula.bad_call"
    );
    assert_eq!(
        refused(
            Expression::parse("balance(\"100\", \"2026-01-01\", \"2026-12-31\")"),
            "case"
        )
        .code,
        "formula.unknown_function"
    );
    // Three arguments, not a decimal comma: `1,5` inside a call is two arguments.
    let split = Expression::parse("CREDIT(1, 5, 2)").expect("three arguments");
    assert_eq!(
        split.calls()[0].args,
        vec!["1".to_string(), "5".to_string(), "2".to_string()]
    );
}

/// Every code the engine answers with has words, and the source names each in
/// full where it is raised, so the build's own words check finds them.
#[test]
fn every_refusal_the_engine_gives_has_words() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/formula.rs");
    let source = std::fs::read_to_string(&path).expect("the engine's source");
    let codes: std::collections::BTreeSet<String> = source
        .match_indices("AppError::new(\"formula.")
        .map(|(at, _)| {
            let rest = &source[at + "AppError::new(\"".len()..];
            rest[..rest.find('"').expect("a closing quote")].to_string()
        })
        .collect();
    assert_eq!(codes.len(), 12, "{codes:?}");
    for language in xlarge_platform::i18n::LANGUAGES {
        let words: toml::Table = xlarge_platform::i18n::dictionary(language)
            .parse()
            .expect("a dictionary");
        for code in &codes {
            assert!(
                words.get(code).and_then(|v| v.as_str()).is_some(),
                "{code} has no words"
            );
        }
    }
}
