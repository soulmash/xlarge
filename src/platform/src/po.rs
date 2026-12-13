//! Gettext for the modules' words (spec 195).
//!
//! A PO file is the words of one language. Importing it changes a word that
//! already exists and refuses a key that does not, and it refuses a word
//! whose `{name}` placeholders are not the ones the English word has. Nothing
//! here invents a key.
//!
//! A maintainer writes the files under `i18n/`. An admin action keeps the same
//! rules and stores only the words that changed, under the workspace's own
//! folder, so the shipped dictionaries stay the base.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::db::TenantId;
use crate::error::{AppError, Result};
use crate::files::Store;
use crate::i18n::LANGUAGES;

/// The most a PO file may be. A translation of the whole product fits; a
/// file that does not is refused before it is parsed.
pub const MOST_BYTES: usize = 2 << 20;

/// One module's words in one language.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModuleWords {
    pub module: String,
    pub words: BTreeMap<String, String>,
}

impl ModuleWords {
    /// The string values of a TOML dictionary. A value that is not a string
    /// is ignored: a dictionary is words.
    pub fn parse(module: &str, toml_text: &str) -> Result<Self> {
        let table: toml::Table = toml::from_str(toml_text)
            .map_err(|_| AppError::new("i18n.bad_po").with("module", module))?;
        let mut words = BTreeMap::new();
        for (key, value) in table {
            if let Some(text) = value.as_str() {
                words.insert(key, text.to_string());
            }
        }
        Ok(Self {
            module: module.to_string(),
            words,
        })
    }
}

/// `{name}` holes, in the order they appear, repeats included. The English
/// word and the translation must carry the same list, sorted, so the order
/// in the sentence may change and a missing or extra hole may not.
pub fn placeholders(text: &str) -> Vec<String> {
    let mut found = Vec::new();
    let bytes = text.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] != b'{' {
            i += 1;
            continue;
        }
        let start = i + 1;
        let mut j = start;
        while j < bytes.len() && (bytes[j].is_ascii_alphanumeric() || bytes[j] == b'_') {
            j += 1;
        }
        if j > start && j < bytes.len() && bytes[j] == b'}' {
            found.push(text[start..j].to_string());
            i = j + 1;
        } else {
            i += 1;
        }
    }
    found.sort();
    found
}

/// A PO file's translated entries. The empty header msgid is skipped. An
/// empty msgstr is an untranslated word and is skipped, so an import does
/// not wipe a word the file left blank.
pub fn parse_po(text: &str) -> Result<Vec<(String, String)>> {
    if text.len() > MOST_BYTES {
        return Err(AppError::new("i18n.bad_po").with("most", MOST_BYTES.to_string()));
    }
    let mut entries = Vec::new();
    let mut msgid: Option<String> = None;
    let mut msgstr: Option<String> = None;
    let mut which: Option<bool> = None;
    let flush = |msgid: &mut Option<String>,
                 msgstr: &mut Option<String>,
                 entries: &mut Vec<(String, String)>|
     -> Result<()> {
        if let (Some(id), Some(value)) = (msgid.take(), msgstr.take()) {
            if !id.is_empty() && !value.is_empty() {
                entries.push((id, value));
            }
        } else if msgid.is_some() && msgstr.is_none() {
            return Err(AppError::new("i18n.bad_po"));
        }
        Ok(())
    };
    for raw in text.split('\n') {
        let line = raw.trim_end_matches('\r').trim();
        if line.is_empty() || line.starts_with('#') {
            flush(&mut msgid, &mut msgstr, &mut entries)?;
            which = None;
            continue;
        }
        if let Some(rest) = line.strip_prefix("msgid ") {
            flush(&mut msgid, &mut msgstr, &mut entries)?;
            msgid = Some(unquote(rest)?);
            msgstr = None;
            which = Some(true);
        } else if let Some(rest) = line.strip_prefix("msgstr ") {
            if msgid.is_none() {
                return Err(AppError::new("i18n.bad_po"));
            }
            msgstr = Some(unquote(rest)?);
            which = Some(false);
        } else if line.starts_with('"') {
            let more = unquote(line)?;
            match which {
                Some(true) => msgid
                    .as_mut()
                    .ok_or_else(|| AppError::new("i18n.bad_po"))?
                    .push_str(&more),
                Some(false) => msgstr
                    .as_mut()
                    .ok_or_else(|| AppError::new("i18n.bad_po"))?
                    .push_str(&more),
                None => return Err(AppError::new("i18n.bad_po")),
            }
        } else {
            return Err(AppError::new("i18n.bad_po"));
        }
    }
    flush(&mut msgid, &mut msgstr, &mut entries)?;
    Ok(entries)
}

fn unquote(text: &str) -> Result<String> {
    let text = text.trim();
    if !text.starts_with('"') || !text.ends_with('"') || text.len() < 2 {
        return Err(AppError::new("i18n.bad_po"));
    }
    let inner = &text[1..text.len() - 1];
    let mut out = String::new();
    let mut chars = inner.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('n') => out.push('\n'),
            Some('r') => out.push('\r'),
            Some('t') => out.push('\t'),
            Some('\\') => out.push('\\'),
            Some('"') => out.push('"'),
            _ => return Err(AppError::new("i18n.bad_po")),
        }
    }
    Ok(out)
}

fn quote(text: &str) -> String {
    let mut out = String::from("\"");
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// One module's words as a PO file. `source` is the English, used only as a
/// comment so a translator sees the word they are replacing.
pub fn to_po(module: &str, language: &str, words: &BTreeMap<String, String>) -> String {
    let mut out = String::new();
    out.push_str("# Translation of ");
    out.push_str(module);
    out.push_str(" (");
    out.push_str(language);
    out.push_str(").\n");
    out.push_str("msgid \"\"\n");
    out.push_str("msgstr \"\"\n");
    out.push_str("\"Language: ");
    out.push_str(language);
    out.push_str("\\n\"\n");
    out.push_str("\"Content-Type: text/plain; charset=UTF-8\\n\"\n");
    out.push_str("\"MIME-Version: 1.0\\n\"\n");
    out.push('\n');
    for (key, value) in words {
        out.push_str("#. ");
        out.push_str(module);
        out.push('\n');
        out.push_str("msgid ");
        out.push_str(&quote(key));
        out.push('\n');
        out.push_str("msgstr ");
        out.push_str(&quote(value));
        out.push_str("\n\n");
    }
    out
}

/// Apply a PO file onto the modules' words.
///
/// A key that no module has is refused and nothing is written. A translation
/// whose placeholders are not the English word's is refused the same way.
/// Answers how many words changed.
pub fn apply(
    modules: &mut [ModuleWords],
    english: &[ModuleWords],
    entries: &[(String, String)],
) -> Result<usize> {
    let mut plan: Vec<(usize, String, String)> = Vec::new();
    for (key, value) in entries {
        let Some(at) = modules
            .iter()
            .position(|module| module.words.contains_key(key))
        else {
            return Err(AppError::new("i18n.unknown_key").with("key", key.clone()));
        };
        let Some(source) = english.iter().find_map(|module| module.words.get(key)) else {
            return Err(AppError::new("i18n.unknown_key").with("key", key.clone()));
        };
        if placeholders(source) != placeholders(value) {
            return Err(AppError::new("i18n.placeholders")
                .with("key", key.clone())
                .with("word", source));
        }
        plan.push((at, key.clone(), value.clone()));
    }
    let mut changed = 0;
    for (at, key, value) in plan {
        if modules[at].words.get(&key) != Some(&value) {
            modules[at].words.insert(key, value);
            changed += 1;
        }
    }
    Ok(changed)
}

/// One language file: the path, the module, the language, and its words.
#[derive(Debug, Clone)]
pub struct WordFile {
    pub path: PathBuf,
    pub module: String,
    pub language: String,
    pub words: BTreeMap<String, String>,
}

/// The words a language's files hold under `root`: every `i18n/{en,tr,de}.toml`,
/// the module named by the folder that holds `i18n`.
pub fn read_tree(root: &Path) -> Result<Vec<WordFile>> {
    let mut files = Vec::new();
    walk(root, &mut files);
    let mut out = Vec::new();
    for path in files {
        let language = path
            .file_stem()
            .and_then(|stem| stem.to_str())
            .unwrap_or("")
            .to_string();
        if !LANGUAGES.contains(&language.as_str()) {
            continue;
        }
        let module = path
            .parent()
            .and_then(Path::parent)
            .and_then(Path::file_name)
            .and_then(|name| name.to_str())
            .unwrap_or("module")
            .to_string();
        let text = std::fs::read_to_string(&path)
            .map_err(|_| AppError::new("i18n.bad_po").with("path", path.display().to_string()))?;
        let parsed = ModuleWords::parse(&module, &text)?;
        out.push(WordFile {
            path,
            module,
            language,
            words: parsed.words,
        });
    }
    Ok(out)
}

fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if name.starts_with('.') || name == "target" || name == "node_modules" {
            continue;
        }
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        if kind.is_symlink() || !kind.is_dir() {
            continue;
        }
        let path = entry.path();
        let i18n = path.join("i18n");
        if i18n.is_dir() {
            for language in LANGUAGES {
                let file = i18n.join(format!("{language}.toml"));
                if file.is_file() {
                    out.push(file);
                }
            }
        }
        walk(&path, out);
    }
}

/// Write one PO file per module and language into `out`. Answers how many
/// files were written.
pub fn export_tree(root: &Path, out: &Path) -> Result<usize> {
    std::fs::create_dir_all(out)
        .map_err(|_| AppError::new("i18n.bad_po").with("path", out.display().to_string()))?;
    let mut n = 0;
    for file in read_tree(root)? {
        let po = to_po(&file.module, &file.language, &file.words);
        let dest = out.join(format!("{}.{}.po", file.module, file.language));
        std::fs::write(&dest, po)
            .map_err(|_| AppError::new("i18n.bad_po").with("path", dest.display().to_string()))?;
        n += 1;
    }
    Ok(n)
}

/// Read a PO file and write its words back into the language's TOML files.
/// A key that no file has, or a placeholder that differs from English, refuses
/// the whole import and leaves the files as they were.
pub fn import_tree(root: &Path, language: &str, po_file: &Path) -> Result<usize> {
    if !LANGUAGES.contains(&language) {
        return Err(AppError::new("i18n.bad_language").with("language", language));
    }
    let po = std::fs::read_to_string(po_file)
        .map_err(|_| AppError::new("i18n.bad_po").with("path", po_file.display().to_string()))?;
    import_text(root, language, &po)
}

/// [`import_tree`] from the PO text itself.
pub fn import_text(root: &Path, language: &str, po: &str) -> Result<usize> {
    if !LANGUAGES.contains(&language) {
        return Err(AppError::new("i18n.bad_language").with("language", language));
    }
    let entries = parse_po(po)?;
    let files = read_tree(root)?;
    let english: Vec<ModuleWords> = files
        .iter()
        .filter(|file| file.language == "en")
        .map(|file| ModuleWords {
            module: file.module.clone(),
            words: file.words.clone(),
        })
        .collect();
    let mut target: Vec<(PathBuf, ModuleWords)> = files
        .into_iter()
        .filter(|file| file.language == language)
        .map(|file| {
            (
                file.path,
                ModuleWords {
                    module: file.module,
                    words: file.words,
                },
            )
        })
        .collect();
    let mut modules: Vec<ModuleWords> = target.iter().map(|(_, words)| words.clone()).collect();
    let changed = apply(&mut modules, &english, &entries)?;
    for (slot, module) in target.iter_mut().zip(modules) {
        let path = &slot.0;
        let before = std::fs::read_to_string(path)
            .map_err(|_| AppError::new("i18n.bad_po").with("path", path.display().to_string()))?;
        let mut text = before.clone();
        for (key, value) in &module.words {
            if slot.1.words.get(key) == Some(value) {
                continue;
            }
            text = rewrite_line(&text, key, value)?;
        }
        if text != before {
            std::fs::write(path, text).map_err(|_| {
                AppError::new("i18n.bad_po").with("path", path.display().to_string())
            })?;
        }
        slot.1 = module;
    }
    Ok(changed)
}

/// Replace one `"key" = "..."` line. The key must already be on its own line.
pub fn rewrite_line(text: &str, key: &str, value: &str) -> Result<String> {
    if key.contains('"') || key.contains('\n') {
        return Err(AppError::new("i18n.unknown_key").with("key", key));
    }
    let needle = format!("\"{key}\"");
    let mut found = 0;
    let mut out = String::new();
    for line in text.split_inclusive('\n') {
        let trimmed = line.trim_start();
        let body = trimmed.trim_end_matches(['\n', '\r']);
        if let Some(rest) = body.strip_prefix(&needle) {
            let rest = rest.trim_start();
            if rest.starts_with('=') {
                let indent_len = line.len() - trimmed.len();
                let indent = &line[..indent_len];
                let nl = if line.ends_with('\n') { "\n" } else { "" };
                out.push_str(indent);
                out.push_str(&needle);
                out.push_str(" = ");
                out.push_str(&quote(value));
                out.push_str(nl);
                found += 1;
                continue;
            }
        }
        out.push_str(line);
    }
    if found != 1 {
        return Err(AppError::new("i18n.unknown_key").with("key", key));
    }
    Ok(out)
}

/// Where a workspace's imported words are kept. Not a table: the schema lane
/// owns the tables. The bytes sit in the workspace's own folder.
pub fn override_key(tenant: &TenantId, language: &str) -> String {
    format!("{}/i18n/{language}.json", crate::files::prefix_of(tenant))
}

pub async fn save_overrides(
    store: &Store,
    tenant: &TenantId,
    language: &str,
    words: &BTreeMap<String, String>,
) -> Result<()> {
    if !LANGUAGES.contains(&language) {
        return Err(AppError::new("i18n.bad_language").with("language", language));
    }
    let bytes = serde_json::to_vec(words).map_err(|_| AppError::internal("i18n.bad_po"))?;
    store.put(&override_key(tenant, language), bytes).await
}

pub async fn load_overrides(
    store: &Store,
    tenant: &TenantId,
    language: &str,
) -> Result<BTreeMap<String, String>> {
    if !LANGUAGES.contains(&language) {
        return Ok(BTreeMap::new());
    }
    match store.get(&override_key(tenant, language)).await {
        Ok(bytes) => serde_json::from_slice(&bytes).map_err(|_| AppError::new("i18n.bad_po")),
        Err(err) if err.code == "files.not_found" => Ok(BTreeMap::new()),
        Err(err) => Err(err),
    }
}

/// Put saved words onto a shipped dictionary. A key the dictionary does not
/// have is ignored, so a file cannot invent one. Answers whether any word
/// changed.
pub fn merge_overrides(shipped: &mut Value, saved: &BTreeMap<String, String>) -> bool {
    let Some(object) = shipped.as_object_mut() else {
        return false;
    };
    let mut changed = false;
    for (key, value) in saved {
        if let Some(slot) = object.get_mut(key) {
            let next = Value::String(value.clone());
            if slot != &next {
                *slot = next;
                changed = true;
            }
        }
    }
    changed
}

/// The running product's dictionaries, installed once by the server.
pub type WordSource = fn(&str) -> Vec<ModuleWords>;

static SOURCE: std::sync::Mutex<Option<WordSource>> = std::sync::Mutex::new(None);

pub fn install(source: WordSource) {
    *SOURCE
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(source);
}

pub fn installed(language: &str) -> Vec<ModuleWords> {
    SOURCE
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .map(|source| source(language))
        .unwrap_or_default()
}

fn language_of(value: &Value) -> Result<String> {
    let language = value
        .get("language")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    if !LANGUAGES.contains(&language.as_str()) {
        return Err(AppError::new("i18n.bad_language").with("language", language));
    }
    Ok(language)
}

fn with_saved(modules: &mut [ModuleWords], saved: &BTreeMap<String, String>) {
    for module in modules {
        for (key, value) in saved {
            if module.words.contains_key(key) {
                module.words.insert(key.clone(), value.clone());
            }
        }
    }
}

/// The admin actions: export the product's words, and import a PO file back
/// into the workspace's copy of them.
pub fn definitions() -> Vec<crate::registry::ActionDef> {
    use crate::registry::{ActionDef, ActionKind};
    vec![
        ActionDef {
            name: "words.export",
            permission: "platform.admin",
            kind: ActionKind::Read,
            confirm: false,
            script_safe: false,
            summary: "Every module's words in one language, as gettext PO files",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let language = language_of(&input)?;
                    let mut modules = installed(&language);
                    let saved = load_overrides(ctx.files(), ctx.tenant(), &language).await?;
                    with_saved(&mut modules, &saved);
                    let files: Vec<Value> = modules
                        .iter()
                        .map(|module| {
                            serde_json::json!({
                                "module": module.module,
                                "po": to_po(&module.module, &language, &module.words),
                            })
                        })
                        .collect();
                    Ok(serde_json::json!({ "language": language, "files": files }))
                })
            },
        },
        ActionDef {
            name: "words.import",
            permission: "platform.admin",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "Import a gettext PO file into one language's words",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let language = language_of(&input)?;
                    let po = input
                        .get("po")
                        .and_then(Value::as_str)
                        .ok_or_else(|| AppError::new("i18n.bad_po").on_field("po"))?;
                    let updated = import_modules(ctx.files(), ctx.tenant(), &language, po).await?;
                    Ok(serde_json::json!({ "language": language, "updated": updated }))
                })
            },
        },
        ActionDef {
            name: "words.pull",
            permission: "platform.admin",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "Pull one language from the translation platform and import it",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let language = language_of(&input)?;
                    let port = crate::transifex::wired()
                        .ok_or_else(|| AppError::new("transifex.keys_missing"))?;
                    let po = port.pull(&language).await?;
                    let updated = import_modules(ctx.files(), ctx.tenant(), &language, &po).await?;
                    Ok(serde_json::json!({ "language": language, "updated": updated }))
                })
            },
        },
        ActionDef {
            name: "words.push",
            permission: "platform.admin",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "Push one language's words to the translation platform",
            personal: &[],
            handler: |ctx, input| {
                Box::pin(async move {
                    let language = language_of(&input)?;
                    let port = crate::transifex::wired()
                        .ok_or_else(|| AppError::new("transifex.keys_missing"))?;
                    let mut modules = installed(&language);
                    let saved = load_overrides(ctx.files(), ctx.tenant(), &language).await?;
                    with_saved(&mut modules, &saved);
                    let mut words = BTreeMap::new();
                    for module in &modules {
                        for (key, value) in &module.words {
                            words.insert(key.clone(), value.clone());
                        }
                    }
                    let po = to_po("xlarge", &language, &words);
                    port.push(&language, &po).await?;
                    Ok(serde_json::json!({ "language": language, "words": words.len() }))
                })
            },
        },
    ]
}

async fn import_modules(
    store: &Store,
    tenant: &TenantId,
    language: &str,
    po: &str,
) -> Result<usize> {
    let entries = parse_po(po)?;
    let mut modules = installed(language);
    if modules.is_empty() {
        return Err(AppError::new("i18n.unknown_key").with("key", ""));
    }
    let english = installed("en");
    let updated = apply(&mut modules, &english, &entries)?;
    let mut saved = load_overrides(store, tenant, language).await?;
    let shipped = installed(language);
    for module in &modules {
        let original = shipped.iter().find(|item| item.module == module.module);
        for (key, value) in &module.words {
            let same = original
                .and_then(|item| item.words.get(key))
                .is_some_and(|before| before == value);
            if same {
                saved.remove(key);
            } else {
                saved.insert(key.clone(), value.clone());
            }
        }
    }
    save_overrides(store, tenant, language, &saved).await?;
    Ok(updated)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> (Vec<ModuleWords>, Vec<ModuleWords>) {
        let english = vec![ModuleWords {
            module: "partners".into(),
            words: BTreeMap::from([
                ("partners.hello".into(), "Hello {name}".into()),
                ("partners.plain".into(), "Partners".into()),
            ]),
        }];
        let turkish = vec![ModuleWords {
            module: "partners".into(),
            words: BTreeMap::from([
                ("partners.hello".into(), "Merhaba {name}".into()),
                ("partners.plain".into(), "Cariler".into()),
            ]),
        }];
        (english, turkish)
    }

    #[test]
    fn a_po_round_trips_and_a_new_key_is_refused() {
        let (english, mut turkish) = sample();
        let po = to_po("partners", "tr", &turkish[0].words);
        let entries = parse_po(&po).expect("a po file");
        assert_eq!(entries.len(), 2);
        assert_eq!(
            apply(&mut turkish, &english, &entries).expect("same words"),
            0
        );

        let invented = vec![("partners.invented".into(), "Yok".into())];
        let err = apply(&mut turkish, &english, &invented).expect_err("no such key");
        assert_eq!(err.code, "i18n.unknown_key");
        assert!(!turkish[0].words.contains_key("partners.invented"));
    }

    #[test]
    fn a_placeholder_that_differs_is_refused() {
        let (english, mut turkish) = sample();
        let wrong = vec![("partners.hello".into(), "Merhaba {isim}".into())];
        let err = apply(&mut turkish, &english, &wrong).expect_err("different holes");
        assert_eq!(err.code, "i18n.placeholders");
        assert_eq!(turkish[0].words["partners.hello"], "Merhaba {name}");

        let extra = vec![("partners.plain".into(), "Cariler {name}".into())];
        assert_eq!(
            apply(&mut turkish, &english, &extra)
                .expect_err("an extra hole")
                .code,
            "i18n.placeholders"
        );
    }

    #[test]
    fn a_real_po_body_keeps_escapes_and_skips_a_blank_translation() {
        let po = "msgid \"\"\nmsgstr \"\"\n\"Language: tr\\n\"\n\nmsgid \"a.quote\"\nmsgstr \"Say \\\"hi\\\"\"\n\nmsgid \"a.blank\"\nmsgstr \"\"\n";
        let entries = parse_po(po).expect("parsed");
        assert_eq!(entries, vec![("a.quote".into(), "Say \"hi\"".into())]);
    }

    #[test]
    fn an_entity_is_not_a_gettext_problem_and_a_broken_line_is() {
        let err = parse_po("msgid bare\n").expect_err("not quoted");
        assert_eq!(err.code, "i18n.bad_po");
    }

    #[test]
    fn the_tree_round_trips_without_inventing_a_key() {
        let root = std::env::temp_dir().join(format!("xlarge-po-tree-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let i18n = root.join("partners").join("i18n");
        std::fs::create_dir_all(&i18n).expect("a folder");
        std::fs::write(
            i18n.join("en.toml"),
            "\"partners.hello\" = \"Hello {name}\"\n",
        )
        .unwrap();
        std::fs::write(
            i18n.join("tr.toml"),
            "\"partners.hello\" = \"Merhaba {name}\"\n",
        )
        .unwrap();
        std::fs::write(
            i18n.join("de.toml"),
            "\"partners.hello\" = \"Hallo {name}\"\n",
        )
        .unwrap();
        let out = root.join("po");
        assert_eq!(export_tree(&root, &out).expect("exported"), 3);
        let po = out.join("partners.tr.po");
        let text = std::fs::read_to_string(&po).unwrap();
        assert!(text.contains("msgid \"partners.hello\""));
        let edited = text.replace("Merhaba {name}", "Selam {name}");
        std::fs::write(&po, edited).unwrap();
        assert_eq!(import_tree(&root, "tr", &po).expect("imported"), 1);
        let stored = std::fs::read_to_string(i18n.join("tr.toml")).unwrap();
        assert!(stored.contains("Selam {name}"), "{stored}");
        let invented = "msgid \"no.such\"\nmsgstr \"Yok\"\n";
        let bad = root.join("bad.po");
        std::fs::write(&bad, invented).unwrap();
        let err = import_tree(&root, "tr", &bad).expect_err("invented");
        assert_eq!(err.code, "i18n.unknown_key");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[tokio::test]
    async fn saved_words_replace_a_shipped_key_and_never_add_one() {
        let store = Store::in_memory();
        let tenant = TenantId::parse("acme").expect("a key");
        let mut saved = BTreeMap::new();
        // turkish-on-purpose: a Turkish word saved over a shipped key is the case tested.
        saved.insert("list.empty".into(), "Boş".into());
        saved.insert("invented.key".into(), "no".into());
        save_overrides(&store, &tenant, "tr", &saved)
            .await
            .expect("saved");
        let mut value = serde_json::json!({
            "list.empty": "Nothing here yet",
            "list.name": "The list"
        });
        let loaded = load_overrides(&store, &tenant, "tr").await.expect("loaded");
        assert!(merge_overrides(&mut value, &loaded));
        // turkish-on-purpose: the saved Turkish word is what comes back.
        assert_eq!(value["list.empty"], "Boş");
        assert!(value.get("invented.key").is_none());
        assert_eq!(value["list.name"], "The list");
    }
}
