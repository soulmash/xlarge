//! The product's own system prompt (spec 148, part G), in the three languages
//! the product speaks.
//!
//! One prompt explains the blind contract to every model: it sees references,
//! never values, it answers by choosing tools, a confirm action is put in
//! front of the person and never taken, and it says it cannot see values when
//! asked for them. The files are versioned in their first line; a turn records
//! the version and the language it used beside what the model was sent.
//!
//! The text is product text, not a workspace's: the leak guard exempts it as
//! one exact segment (`rig.rs`), and a test reads every seeded value and fails
//! if one appears in a prompt or in a tool's description.

use std::sync::LazyLock;

use super::Level;

/// The prompt one turn sends: its version, language and text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Prompt {
    pub version: &'static str,
    pub language: &'static str,
    pub text: &'static str,
}

/// One file, read once.
struct File {
    version: &'static str,
    text: &'static str,
}

static TR: LazyLock<File> = LazyLock::new(|| split(include_str!("prompt.tr.md")));
static EN: LazyLock<File> = LazyLock::new(|| split(include_str!("prompt.en.md")));
static DE: LazyLock<File> = LazyLock::new(|| split(include_str!("prompt.de.md")));

/// The first line is the version (`version: 148.1`); the rest is the prompt.
fn split(raw: &'static str) -> File {
    let (line, text) = raw.split_once('\n').unwrap_or((raw, ""));
    let version = line
        .strip_prefix("version: ")
        .unwrap_or(line)
        .trim_end_matches('\r');
    File {
        version,
        text: text.trim_start_matches(['\n', '\r']),
    }
}

fn of_file(file: &'static File, language: &'static str) -> Prompt {
    Prompt {
        version: file.version,
        language,
        text: file.text,
    }
}

/// The blind prompt in a person's language: `tr`, `en` or `de`; anything else
/// is English, as the rest of the product falls back.
pub fn blind(language: &str) -> Prompt {
    match language {
        "tr" => of_file(&TR, "tr"),
        "de" => of_file(&DE, "de"),
        _ => of_file(&EN, "en"),
    }
}

/// The prompt for a turn at this level: the blind one, or the shown prompt the
/// product still carries for a workspace's own model at masked and full.
pub fn of(level: Level, language: &str) -> Prompt {
    match level {
        Level::Blind => blind(language),
        _ => Prompt {
            version: "shown",
            language: match language {
                "tr" => "tr",
                "de" => "de",
                _ => "en",
            },
            text: super::turn::SHOWN,
        },
    }
}

/// Every prompt file and its version, for the build test that reads them.
pub fn files() -> [(&'static str, Prompt); 3] {
    [
        ("tr", of_file(&TR, "tr")),
        ("en", of_file(&EN, "en")),
        ("de", of_file(&DE, "de")),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_prompt_is_versioned_and_says_what_the_blind_turn_is() {
        for (language, prompt) in files() {
            assert_eq!(prompt.language, language);
            assert!(!prompt.version.is_empty(), "{language}");
            assert!(!prompt.text.trim().is_empty(), "{language}");
            assert!(!prompt.text.starts_with("version:"), "{language}");
            for word in [
                "@n1",
                "@p1",
                "@r1",
                "report.run",
                "similar",
                "qty",
                "screen.open",
            ] {
                assert!(prompt.text.contains(word), "{language}: {word}");
            }
        }
        assert_ne!(blind("tr").text, blind("en").text);
        assert_ne!(blind("de").text, blind("en").text);
        assert_eq!(blind("fr").language, "en");
    }

    #[test]
    fn the_panels_sentence_stays_within_eighty_tokens_of_the_previous_prompt() {
        // Bytes of these files before the panels and guide sentence. Spec 148
        // counts tokens as bytes divided by three, and allows eighty.
        let previous = [("en", 1883usize), ("tr", 1892usize), ("de", 2154usize)];
        for (language, before) in previous {
            let now = match language {
                "en" => include_str!("prompt.en.md").len(),
                "tr" => include_str!("prompt.tr.md").len(),
                "de" => include_str!("prompt.de.md").len(),
                _ => 0,
            };
            let delta = now.abs_diff(before);
            assert!(
                delta <= 240,
                "{language} moved by {delta} bytes (was {before}, now {now})"
            );
        }
    }
}
