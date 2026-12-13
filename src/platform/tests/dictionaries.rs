//! Every `i18n` folder says the same keys in every language it ships, with the
//! same `{name}` holes.
//!
//! Spec 210, Design 10: CI fails on a missing key, a placeholder mismatch or a
//! dictionary that does not parse. This test walks every `i18n/en.toml` under
//! `src`; the language files beside it are what the build ships. It reports
//! every problem at once, naming the file, the key and what differs.
//!
//! ICU messages and plural categories are not read here: they arrive with
//! spec 210, Design 4, and have their own checks.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use xlarge_platform::pseudo::en_xa;

/// Findings this test cannot decide on its own, with the reason each one stays.
///
/// A finding is matched by the dictionary file and the key. Add a line only
/// when the fix needs a decision a person must make, and name it in the commit
/// body as well.
const ALLOWED: &[(&str, &str, &str)] = &[
    (
        "src/modules/content_templates/i18n/en.toml",
        "content_templates.example.body",
        "A content template names record fields with dots; texts::fill replaces them.",
    ),
    (
        "src/modules/content_templates/i18n/en.toml",
        "content_templates.example.subject",
        "A content template names record fields with dots; texts::fill replaces them.",
    ),
    (
        "src/modules/content_templates/i18n/tr.toml",
        "content_templates.example.body",
        "A content template names record fields with dots; texts::fill replaces them.",
    ),
    (
        "src/modules/content_templates/i18n/tr.toml",
        "content_templates.example.subject",
        "A content template names record fields with dots; texts::fill replaces them.",
    ),
    (
        "src/modules/content_templates/i18n/de.toml",
        "content_templates.example.body",
        "A content template names record fields with dots; texts::fill replaces them.",
    ),
    (
        "src/modules/content_templates/i18n/de.toml",
        "content_templates.example.subject",
        "A content template names record fields with dots; texts::fill replaces them.",
    ),
    (
        "src/modules/dealers/i18n/en.toml",
        "dealers.bad_claim",
        "An example of the wire shape, braces and all, shown in the refusal.",
    ),
    (
        "src/modules/dealers/i18n/en.toml",
        "dealers.bad_order",
        "An example of the wire shape, braces and all, shown in the refusal.",
    ),
    (
        "src/modules/dealers/i18n/tr.toml",
        "dealers.bad_claim",
        "An example of the wire shape, braces and all, shown in the refusal.",
    ),
    (
        "src/modules/dealers/i18n/tr.toml",
        "dealers.bad_order",
        "An example of the wire shape, braces and all, shown in the refusal.",
    ),
    (
        "src/modules/dealers/i18n/de.toml",
        "dealers.bad_claim",
        "An example of the wire shape, braces and all, shown in the refusal.",
    ),
    (
        "src/modules/dealers/i18n/de.toml",
        "dealers.bad_order",
        "An example of the wire shape, braces and all, shown in the refusal.",
    ),
    (
        "src/platform/i18n/en.toml",
        "scripts.example.input",
        "An example of the script input text, braces and all; no hole is filled here.",
    ),
    (
        "src/platform/i18n/en.toml",
        "scripts.example.text",
        "An example of the script input text, braces and all; no hole is filled here.",
    ),
    (
        "src/platform/i18n/tr.toml",
        "scripts.example.input",
        "An example of the script input text, braces and all; no hole is filled here.",
    ),
    (
        "src/platform/i18n/tr.toml",
        "scripts.example.text",
        "An example of the script input text, braces and all; no hole is filled here.",
    ),
    (
        "src/platform/i18n/de.toml",
        "scripts.example.input",
        "An example of the script input text, braces and all; no hole is filled here.",
    ),
    (
        "src/platform/i18n/de.toml",
        "scripts.example.text",
        "An example of the script input text, braces and all; no hole is filled here.",
    ),
];

#[derive(Debug)]
struct Problem {
    file: String,
    key: String,
    what: String,
}

impl Problem {
    fn line(&self) -> String {
        format!("{}: {}: {}", self.file, self.key, self.what)
    }
}

/// The label a finding uses: the path as the repository shows it for the real
/// tree, and the path under the scratch folder for a test of the checker.
fn label(root: &Path, path: &Path) -> String {
    let base = if root.file_name().and_then(|name| name.to_str()) == Some("src") {
        root.parent().unwrap_or(root)
    } else {
        root
    };
    path.strip_prefix(base)
        .unwrap_or(path)
        .to_string_lossy()
        .to_string()
}

/// A `{name}` placeholder, or the brace group when it is not a plain name.
///
/// `{name}` is a placeholder when `name` is a plain identifier: a letter or an
/// underscore, then letters, digits and underscores. Anything else between
/// braces is handed back for a person to look at; this reader does not guess
/// whether it is ICU, JSON or a sentence. Nested braces end at the first `}`.
fn placeholders(text: &str) -> (BTreeSet<String>, Vec<String>) {
    let bytes = text.as_bytes();
    let mut names = BTreeSet::new();
    let mut odd = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == 123 {
            match bytes[i + 1..].iter().position(|byte| *byte == 125) {
                Some(offset) => {
                    let end = i + 1 + offset;
                    let inner = &text[i + 1..end];
                    if placeholder_name(inner) {
                        names.insert(inner.to_string());
                        if inner.contains(char::from(46)) {
                            odd.push(format!("{{{inner}}}"));
                        }
                    } else {
                        odd.push(format!("{{{inner}}}"));
                    }
                    i = end + 1;
                }
                None => {
                    odd.push(text[i..].to_string());
                    break;
                }
            }
        } else {
            i += 1;
        }
    }
    (names, odd)
}

/// A placeholder name, or a dotted path of plain identifiers. The content
/// templates name record fields with dots (`{quote.code}`), so those are read
/// as placeholders too; each dotted group is still reported for a person to
/// look at, because a dot is not a plain name.
fn placeholder_name(text: &str) -> bool {
    !text.is_empty() && text.split(char::from(46)).all(plain_identifier)
}

fn plain_identifier(text: &str) -> bool {
    let bytes = text.as_bytes();
    match bytes.first() {
        Some(first) if first.is_ascii_alphabetic() || *first == 95 => {}
        _ => return false,
    }
    bytes[1..]
        .iter()
        .all(|byte| byte.is_ascii_alphanumeric() || *byte == 95)
}

fn find_en_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let entries = std::fs::read_dir(dir).unwrap_or_else(|error| {
        panic!("the source tree is readable at {}: {error}", dir.display())
    });
    for entry in entries {
        let path = entry.expect("an entry").path();
        let name = path
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("");
        if path.is_dir() {
            if !matches!(name, "target" | "node_modules" | ".archive") {
                find_en_files(&path, out);
            }
        } else if name == "en.toml"
            && dir.file_name().and_then(|name| name.to_str()) == Some("i18n")
        {
            out.push(path);
        }
    }
}

/// A dictionary word, flattened through TOML tables: `[app.sales] name` is
/// `app.sales.name`, so a structured dictionary is read by the same key check
/// as a flat one.
fn flatten(
    prefix: &str,
    value: toml::Value,
    words: &mut BTreeMap<String, String>,
) -> Result<(), String> {
    match value {
        toml::Value::Table(table) => {
            for (key, value) in table {
                let key = if prefix.is_empty() {
                    key
                } else {
                    format!("{prefix}.{key}")
                };
                flatten(&key, value, words)?;
            }
            Ok(())
        }
        toml::Value::String(text) => {
            words.insert(prefix.to_string(), text);
            Ok(())
        }
        _ => Err(prefix.to_string()),
    }
}

fn read_dictionary(root: &Path, path: &Path) -> Result<BTreeMap<String, String>, Problem> {
    let file = label(root, path);
    let text = std::fs::read_to_string(path).map_err(|error| Problem {
        file: file.clone(),
        key: "<file>".to_string(),
        what: format!("cannot be read: {error}"),
    })?;
    let table: toml::Table = toml::from_str(&text).map_err(|error| Problem {
        file: file.clone(),
        key: "<toml>".to_string(),
        what: format!("does not parse: {error}"),
    })?;
    let mut words = BTreeMap::new();
    if let Err(key) = flatten("", toml::Value::Table(table), &mut words) {
        return Err(Problem {
            file,
            key,
            what: "is not a string; a dictionary word is always a string".to_string(),
        });
    }
    Ok(words)
}

/// Walk one root and return every problem, never stopping at the first.
fn check_tree(root: &Path) -> Vec<Problem> {
    let mut en_files = Vec::new();
    find_en_files(root, &mut en_files);
    en_files.sort();

    let mut problems = Vec::new();
    for en in &en_files {
        let dir = en.parent().expect("an i18n file has a folder");
        let mut files: Vec<PathBuf> = match std::fs::read_dir(dir) {
            Ok(entries) => entries
                .filter_map(|entry| {
                    let path = entry.ok()?.path();
                    (path.extension().and_then(|ext| ext.to_str()) == Some("toml")).then_some(path)
                })
                .collect(),
            Err(error) => {
                problems.push(Problem {
                    file: label(root, dir),
                    key: "<folder>".to_string(),
                    what: format!("cannot be read: {error}"),
                });
                continue;
            }
        };
        files.sort();

        let mut parsed: Vec<(PathBuf, BTreeMap<String, String>)> = Vec::new();
        for file in files {
            match read_dictionary(root, &file) {
                Ok(words) => parsed.push((file, words)),
                Err(problem) => problems.push(problem),
            }
        }

        for (file, words) in &parsed {
            for (key, value) in words {
                let (_, odd) = placeholders(value);
                for snippet in odd {
                    problems.push(Problem {
                        file: label(root, file),
                        key: key.clone(),
                        what: format!(
                            "brace group {snippet} is not a plain placeholder; look at it"
                        ),
                    });
                }
            }
        }

        let Some((_, english)) = parsed.iter().find(|(file, _)| file == en) else {
            continue;
        };
        for (file, words) in &parsed {
            if file == en {
                continue;
            }
            for key in english.keys() {
                if !words.contains_key(key) {
                    problems.push(Problem {
                        file: label(root, file),
                        key: key.clone(),
                        what: "missing: en.toml has it".to_string(),
                    });
                }
            }
            for key in words.keys() {
                if !english.contains_key(key) {
                    problems.push(Problem {
                        file: label(root, file),
                        key: key.clone(),
                        what: "only this file has it: en.toml does not".to_string(),
                    });
                }
            }
            for (key, value) in words {
                let Some(english_value) = english.get(key) else {
                    continue;
                };
                let (english_names, _) = placeholders(english_value);
                let (names, _) = placeholders(value);
                if names != english_names {
                    problems.push(Problem {
                        file: label(root, file),
                        key: key.clone(),
                        what: format!(
                            "placeholders differ: en has {english_names:?}, this file has {names:?}"
                        ),
                    });
                }
            }
        }
    }
    problems
}

fn is_allowed(file: &str, key: &str) -> bool {
    ALLOWED
        .iter()
        .any(|(allowed_file, allowed_key, _)| *allowed_file == file && *allowed_key == key)
}

#[test]
fn every_dictionary_has_the_same_keys_and_placeholders() {
    let root = std::fs::canonicalize(Path::new(env!("CARGO_MANIFEST_DIR")).join(".."))
        .expect("the source tree is there");
    let problems = check_tree(&root);
    let unallowed: Vec<&Problem> = problems
        .iter()
        .filter(|problem| !is_allowed(&problem.file, &problem.key))
        .collect();
    assert!(
        unallowed.is_empty(),
        "{} dictionary problems:\n{}",
        unallowed.len(),
        unallowed
            .iter()
            .map(|problem| problem.line())
            .collect::<Vec<String>>()
            .join("\n")
    );
}

fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).expect("a scratch folder");
    for entry in std::fs::read_dir(from).expect("the fixture is readable") {
        let path = entry.expect("an entry").path();
        let target = to.join(path.file_name().expect("a name"));
        if path.is_dir() {
            copy_dir(&path, &target);
        } else {
            std::fs::copy(&path, &target).expect("a copied file");
        }
    }
}

fn reset(fixture: &Path, scratch: &Path) {
    if scratch.exists() {
        std::fs::remove_dir_all(scratch).expect("the old scratch goes");
    }
    copy_dir(fixture, scratch);
}

fn scratch_path(name: &str) -> PathBuf {
    Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("dictionaries-{name}-{}", std::process::id()))
}

#[test]
fn the_checker_sees_a_missing_key_a_changed_placeholder_and_a_broken_file() {
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/dictionaries");
    let scratch = scratch_path("proves");
    reset(&fixture, &scratch);
    let problems = check_tree(&scratch);
    assert!(problems.is_empty(), "the fixture is clean: {problems:?}");

    let tr = scratch.join("i18n/tr.toml");
    let text = std::fs::read_to_string(&tr).expect("the Turkish fixture");
    let without = text
        .lines()
        .filter(|line| !line.contains("hello.name"))
        .collect::<Vec<&str>>()
        .join("\n");
    std::fs::write(&tr, without).expect("the broken Turkish fixture");
    let problems = check_tree(&scratch);
    assert!(
        problems
            .iter()
            .any(|problem| problem.key == "hello.name" && problem.what.contains("missing")),
        "a missing key is red: {problems:?}"
    );

    reset(&fixture, &scratch);
    let de = scratch.join("i18n/de.toml");
    let text = std::fs::read_to_string(&de).expect("the German fixture");
    std::fs::write(&de, text.replace("{name}", "{other}")).expect("the changed placeholder");
    let problems = check_tree(&scratch);
    assert!(
        problems.iter().any(|problem| {
            problem.key == "hello.name" && problem.what.contains("placeholders differ")
        }),
        "a changed placeholder is red: {problems:?}"
    );

    reset(&fixture, &scratch);
    let en = scratch.join("i18n/en.toml");
    std::fs::write(&en, "broken = [").expect("the broken TOML");
    let problems = check_tree(&scratch);
    assert!(
        problems
            .iter()
            .any(|problem| problem.key == "<toml>" && problem.what.contains("does not parse")),
        "a broken TOML file is red: {problems:?}"
    );

    reset(&fixture, &scratch);
    let problems = check_tree(&scratch);
    assert!(
        problems.is_empty(),
        "the fixture is clean again: {problems:?}"
    );
    std::fs::remove_dir_all(&scratch).ok();
}

/// German labels on fixed-width controls that are already over the limit.
/// The words stay until a translator shortens them; the test refuses every
/// new one, and a TODO names the decision.
const KNOWN_LONG: &[(&str, &str)] = &[(
    "shell.show_all",
    "German `Alle anzeigen` is 1.62x English on the menu button; TODO: shorten it with a translator.",
)];

/// Every English message, pseudo-localized: the placeholders the existing check
/// reads are the same, and no message comes out as its English bytes.
#[test]
fn every_english_message_pseudo_localizes_and_keeps_its_placeholders() {
    let root = std::fs::canonicalize(Path::new(env!("CARGO_MANIFEST_DIR")).join(".."))
        .expect("the source tree is there");
    let mut en_files = Vec::new();
    find_en_files(&root, &mut en_files);
    en_files.sort();
    assert!(!en_files.is_empty(), "there is at least one en dictionary");

    let mut problems = Vec::new();
    let mut messages = 0usize;
    for en in &en_files {
        let words = match read_dictionary(&root, en) {
            Ok(words) => words,
            Err(problem) => {
                problems.push(problem.line());
                continue;
            }
        };
        for (key, value) in &words {
            messages += 1;
            let (before, _) = placeholders(value);
            let pseudo = en_xa(value);
            let (after, _) = placeholders(&pseudo);
            if before != after {
                problems.push(format!(
                    "{}: {key}: placeholders change: en has {before:?}, en-XA has {after:?}",
                    label(&root, en)
                ));
            }
            if pseudo == *value {
                problems.push(format!("{}: {key}: en-XA is unchanged", label(&root, en)));
            }
        }
    }
    assert!(messages > 0, "the dictionaries are not empty");
    assert!(
        problems.is_empty(),
        "{} en-XA problem(s):\n{}",
        problems.len(),
        problems.join("\n")
    );
}

/// The fixed-width list: one key per line and a `# where` comment naming the
/// file and line that shows it.
fn fixed_width_keys(path: &Path) -> Vec<(String, String)> {
    let text = std::fs::read_to_string(path).unwrap_or_else(|error| {
        panic!(
            "the fixed-width key list is readable at {}: {error}",
            path.display()
        )
    });
    let mut keys = Vec::new();
    for (at, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let (key, where_) = match line.split_once('#') {
            Some((key, where_)) => (key.trim(), where_.trim()),
            None => (line, ""),
        };
        assert!(
            !key.is_empty(),
            "{}:{} names no key",
            path.display(),
            at + 1
        );
        assert!(
            !where_.is_empty(),
            "{}:{} names no place; write `# file:line`",
            path.display(),
            at + 1
        );
        keys.push((key.to_string(), where_.to_string()));
    }
    keys
}

fn is_known_long(key: &str) -> bool {
    KNOWN_LONG.iter().any(|(known, _)| *known == key)
}

/// A German label on a fixed-width control is at most 1.5 times its English
/// label, counted in characters. Every offender is listed at once.
#[test]
fn german_labels_on_fixed_width_controls_stay_within_one_and_a_half() {
    let root = std::fs::canonicalize(Path::new(env!("CARGO_MANIFEST_DIR")).join(".."))
        .expect("the source tree is there");
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
    let list = fixed_width_keys(&manifest.join("i18n/fixed-width-keys.txt"));
    assert!(!list.is_empty(), "the fixed-width list is not empty");
    let english = read_dictionary(&root, &manifest.join("i18n/en.toml"))
        .unwrap_or_else(|problem| panic!("en.toml: {}", problem.line()));
    let german = read_dictionary(&root, &manifest.join("i18n/de.toml"))
        .unwrap_or_else(|problem| panic!("de.toml: {}", problem.line()));

    let mut problems = Vec::new();
    for (key, where_) in &list {
        let Some(en) = english.get(key) else {
            problems.push(format!("{key} ({where_}): not in en.toml"));
            continue;
        };
        let Some(de) = german.get(key) else {
            problems.push(format!("{key} ({where_}): not in de.toml"));
            continue;
        };
        let en_length = en.chars().count();
        let de_length = de.chars().count();
        if en_length > 0 && de_length * 2 > en_length * 3 && !is_known_long(key) {
            problems.push(format!(
                "{key} ({where_}): German is {de_length} chars, English {en_length}, over 1.5x"
            ));
        }
    }
    assert!(
        problems.is_empty(),
        "{} fixed-width German label(s) over 1.5x English:\n{}",
        problems.len(),
        problems.join("\n")
    );
}
