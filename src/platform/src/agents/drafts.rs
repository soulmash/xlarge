//! Ready questions an empty bubble offers on the demo (spec 148, part B).
//!
//! A person who has not asked anything yet is shown a few questions they may
//! tap instead of typing. What is offered follows two things: the page they
//! are on (a question about invoices belongs on an invoice screen) and the
//! kind of business the demo was made as (a café's coffee, a shop's shirts).
//! Each question names the tool the evaluation set expects it to end at, so a
//! later test can prove the answer. The questions live in `drafts.toml`
//! beside this file, in the product's three languages, and every name they
//! use is a record the demo's own seed writes.

use serde::{Deserialize, Serialize};

use crate::db::Handle;
use crate::error::{AppError, Result};
use crate::seed;

/// The four kinds a draft is written for, and the general one the demo falls
/// back to. A workspace of another kind gets the general questions. The
/// laboratory left with its vertical (spec 207 step 2.5).
pub const DEMO_KINDS: [&str; 5] = ["cafe", "retail", "services", "manufacturing", "general"];

/// One record a question names, in the two languages the demo's seed speaks.
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct Named {
    pub tr: String,
    pub en: String,
}

/// One ready question, as the file holds it.
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct Draft {
    pub id: String,
    /// The modules whose screens offer it. `*` means every screen.
    #[serde(default)]
    pub modules: Vec<String>,
    /// The kinds of business it is offered to. Empty means every kind.
    #[serde(default)]
    pub kinds: Vec<String>,
    /// The records its words name, so a test can prove they are in the seed.
    #[serde(default)]
    pub records: Vec<Named>,
    /// The tool the question is expected to end at: `report.run` with its
    /// `source`, a `<module>.similar`, or an action's own name.
    pub tool: String,
    #[serde(default)]
    pub source: Option<String>,
    pub tr: String,
    pub en: String,
    pub de: String,
}

#[derive(Debug, Deserialize)]
struct File {
    draft: Vec<Draft>,
}

/// Every question the build ships, in the file's order.
pub fn all() -> Result<Vec<Draft>> {
    let file: File = toml::from_str(include_str!("drafts.toml")).map_err(|err| {
        AppError::internal("agents.drafts_unreadable").with("because", err.to_string())
    })?;
    Ok(file.draft)
}

/// One question as the bubble shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Shown {
    pub id: String,
    pub text: String,
    /// The tool the question is expected to end at.
    pub tool: String,
    /// The lending the bubble asks under. Named here so the client, which
    /// draws every module, never has to spell one.
    pub rights: String,
}

/// The words a typed quote uses, in the three product languages. ASCII, so
/// the bubble can match them without a dictionary.
pub fn quote_words() -> &'static [&'static str] {
    &["teklif", "quote", "angebot"]
}

/// The lending a draft's tool belongs to. A narrower set wins over reading,
/// so a quote is asked under the set that may draft one. Reading is the
/// fallback, including when no registry has loaded the catalog.
pub fn rights_for(tool: &str) -> String {
    let mut reading = None;
    let mut narrower = None;
    for (name, set) in crate::lending::catalog() {
        if crate::lending::is_agent_writes(&name)
            || !set.actions.iter().any(|action| action == tool)
        {
            continue;
        }
        if name == crate::connector::READING {
            reading = Some(name);
        } else if narrower.is_none() {
            narrower = Some(name);
        }
    }
    narrower
        .or(reading)
        .unwrap_or_else(|| crate::connector::READING.to_string())
}

/// The lending a typed quote uses: the set that contains `create_quote`.
pub fn quote_rights() -> Option<String> {
    crate::lending::catalog()
        .into_iter()
        .filter(|(name, _)| !crate::lending::is_agent_writes(name))
        .find_map(|(name, set)| {
            set.actions
                .iter()
                .any(|action| action.ends_with("create_quote"))
                .then_some(name)
        })
}

impl Draft {
    fn in_language(&self, lang: &str) -> &str {
        match lang {
            "tr" => &self.tr,
            "de" => &self.de,
            _ => &self.en,
        }
    }

    fn on_screen(&self, module: &str) -> bool {
        self.modules
            .iter()
            .any(|known| known == module || known == "*")
    }

    fn for_kind(&self, kind: &str) -> bool {
        self.kinds.is_empty() || self.kinds.iter().any(|known| known == kind)
    }
}

/// The questions an empty bubble offers on one screen of one kind: up to six,
/// the screen's own first, then the ones that belong on every screen. Both
/// lists keep the file's order, and a question is never shown twice.
pub fn for_screen(kind: &str, screen: &str, lang: &str) -> Result<Vec<Shown>> {
    let module = screen.split('.').next().unwrap_or_default();
    let drafts = all()?;
    let mut chosen: Vec<Shown> = Vec::new();
    let mut take = |draft: &Draft| {
        if chosen.len() < 6 && !chosen.iter().any(|shown| shown.id == draft.id) {
            chosen.push(Shown {
                id: draft.id.clone(),
                text: draft.in_language(lang).to_string(),
                tool: draft.tool.clone(),
                rights: rights_for(&draft.tool),
            });
        }
    };
    for draft in drafts.iter().filter(|draft| {
        draft.for_kind(kind)
            && draft.on_screen(module)
            && !draft.modules.iter().any(|known| known == "*")
    }) {
        take(draft);
    }
    for draft in drafts
        .iter()
        .filter(|draft| draft.for_kind(kind) && draft.modules.iter().any(|known| known == "*"))
    {
        take(draft);
    }
    Ok(chosen)
}

/// The kind of business this workspace was made as, read from what its seed
/// recorded: `kind.cafe` for a café, `vertical.<key>` for a kind a vertical
/// brings (spec 207), and none for a workspace made as no kind at all.
pub async fn demo_kind(handle: &Handle) -> Option<String> {
    let mut found = handle
        .conn()
        .query("SELECT VALUE module FROM type::table($table);")
        .bind(("table", seed::SEEDED_TABLE.to_string()))
        .await
        .ok()?;
    let modules: Vec<String> = found.take(0).ok()?;
    if let Some(vertical) = modules
        .iter()
        .find_map(|module| module.strip_prefix("vertical."))
    {
        return Some(vertical.to_string());
    }
    let mut kinds: Vec<String> = modules
        .iter()
        .filter_map(|module| module.strip_prefix("kind.").map(str::to_string))
        .collect();
    kinds.sort();
    kinds.into_iter().next()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_question_reads_in_three_languages_and_names_its_tool() {
        for draft in all().expect("the drafts") {
            assert!(!draft.tr.trim().is_empty(), "{}", draft.id);
            assert!(!draft.en.trim().is_empty(), "{}", draft.id);
            assert!(!draft.de.trim().is_empty(), "{}", draft.id);
            assert!(!draft.tool.trim().is_empty(), "{}", draft.id);
            if draft.tool == crate::report_run::NAME {
                assert!(draft.source.is_some(), "{} has no source", draft.id);
            }
        }
    }

    #[test]
    fn a_screen_offers_its_own_question_first_and_at_most_six() {
        let cafe = for_screen("cafe", "sales.quotes", "tr").expect("the drafts");
        assert!((4..=6).contains(&cafe.len()), "{cafe:?}");
        assert_eq!(cafe[0].id, "quote_cafe");
        let dashboard = for_screen("cafe", "shell.dashboard", "tr").expect("the drafts");
        assert!((4..=6).contains(&dashboard.len()), "{dashboard:?}");
        assert!(!dashboard.iter().any(|draft| draft.id == "quote_cafe"));
    }
}
