//! Spec 207, amendment 1 (A3): the pinned module map.
//!
//! `fixtures/module-map.toml` gives every module of spec 207's module map
//! (its sixteen enterprise rows and four laboratory rows) and the laboratory
//! glue `lims_bridge` exactly one destination (core, `xlarge-lims`,
//! `xlarge-cloud`), its state and the test that proves it after the move.
//! These tests hold the map to spec 207's own table read through A1, to A1's
//! rule, to this checkout's tree, to the refusal lists of
//! `edition_boundary.rs` and to the table "Round 3 destinations (amendment 1)"
//! in the boundary map (spec 219). Since step 3.C every shared module is
//! `landed`; step 5 took the `arriving` state out.
//!
//! The specs are the company's private design notes: this repository has
//! them and the public export leaves them out (scripts/check-export-links.sh says why). The two
//! tests that read a spec's own table check it where the specs folder is, and
//! say on stderr that they read nothing where the whole folder is gone; the
//! map is held to the tree and to `edition_boundary.rs` everywhere.

use std::collections::{BTreeMap, BTreeSet};

use crate::edition_boundary::{ENTERPRISE_KEYS, SECTOR, root};

const MAP: &str = include_str!("fixtures/module-map.toml");

/// The heading of the boundary map's section that says the same as the map.
const SECTION: &str = "Round 3 destinations (amendment 1)";

/// The heading of spec 207's own module map.
const SPEC_SECTION: &str = "## Module map";

/// A private spec's text, or `None` in a tree without the specs folder (the
/// public export). A folder that is there without the spec still fails.
fn private_spec(name: &str) -> Option<String> {
    let folder = root().join("docs").join("specs");
    if !folder.is_dir() {
        eprintln!("no private specs in this tree (the public export): {name} not read");
        return None;
    }
    let path = folder.join(name);
    Some(std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display())))
}

/// Spec 207's four laboratory rows: the daily work that left the core in
/// step 2.5.
const LABORATORY: [&str; 4] = ["lab_methods", "lab_samples", "lab_results", "lab_reports"];

/// The five shared modules A1 sends to the core, all landed since step 3.C.
const SHARED: [&str; 5] = ["esign", "qms", "recall", "procedures", "stats"];

/// Every module of the old enterprise checkout: its fifteen crates, `filing`
/// (decided, not built) and the laboratory glue steps 3.2 and 3.3 cut out of
/// `esign` and `recall`.
const OLD_CHECKOUT: [&str; 17] = [
    "einvoice",
    "esign",
    "qms",
    "procedures",
    "recall",
    "stats",
    "filing",
    "accreditation",
    "coa",
    "eln",
    "qc",
    "readiness",
    "standards",
    "stability",
    "refstd",
    "impartiality",
    "lims_bridge",
];

/// A1, by the rule of 2026-11-24 ("what two or more verticals can use
/// belongs to the core"): the five shared modules, and `filing` when built.
const A1_CORE: [&str; 6] = ["esign", "qms", "recall", "procedures", "stats", "filing"];

/// A1: the contracted e-invoice adapter stays private.
const A1_CLOUD: [&str; 1] = ["einvoice"];

#[derive(Debug)]
struct Row {
    key: String,
    destination: String,
    state: String,
    proof: String,
}

fn map() -> Vec<Row> {
    let table: toml::Table = MAP.parse().expect("module-map.toml is TOML");
    let rows = table
        .get("module")
        .and_then(|m| m.as_array())
        .expect("module-map.toml has [[module]] rows");
    rows.iter()
        .map(|row| {
            let field = |name: &str| {
                row.get(name)
                    .and_then(|v| v.as_str())
                    .unwrap_or_else(|| panic!("a module row lacks {name}: {row:?}"))
                    .to_string()
            };
            Row {
                key: field("key"),
                destination: field("destination"),
                state: field("state"),
                proof: field("proof"),
            }
        })
        .collect()
}

/// Every key the map must hold: the old checkout's and the laboratory's.
fn every_key() -> BTreeSet<&'static str> {
    OLD_CHECKOUT.into_iter().chain(LABORATORY).collect()
}

#[test]
fn the_map_holds_every_module_of_the_old_checkout_and_the_laboratory_once() {
    let rows = map();
    let keys: Vec<&str> = rows.iter().map(|r| r.key.as_str()).collect();
    let unique: BTreeSet<&str> = keys.iter().copied().collect();
    assert_eq!(unique.len(), keys.len(), "a module is in the map twice");
    assert_eq!(
        unique,
        every_key(),
        "the map's modules are not the old checkout's and the laboratory's"
    );
}

/// Spec 207's module map, read from the spec, through amendment 1: a row for
/// the vertical stays there, a row for the old tier goes where A1 sends it
/// (the contracted adapter to `xlarge-cloud`, the rest to the core). The two
/// names spec 207's table uses are the fixture's `[spec_207]`, so that no
/// Rust file of the core names the old tier (`enterprise_boundary.rs`).
/// Every one of its modules has exactly that one destination in the pinned
/// map.
#[test]
fn every_module_of_spec_207_s_map_has_one_destination_as_amended() {
    let table: toml::Table = MAP.parse().expect("module-map.toml is TOML");
    let name = |field: &str| {
        table
            .get("spec_207")
            .and_then(|s| s.get(field))
            .and_then(|v| v.as_str())
            .unwrap_or_else(|| panic!("module-map.toml has no [spec_207] {field}"))
            .to_string()
    };
    let (vertical, old_tier) = (name("vertical"), name("old_tier"));
    assert_eq!(
        vertical, "xlarge-lims",
        "spec 207's vertical is xlarge-lims"
    );
    let Some(doc) = private_spec("207-editions-and-repositories.md") else {
        return;
    };
    let start = doc
        .lines()
        .position(|l| l.trim() == SPEC_SECTION)
        .unwrap_or_else(|| panic!("spec 207 has no section \"{SPEC_SECTION}\""));
    let mut spec = BTreeMap::new();
    for line in doc.lines().skip(start + 1) {
        if line.starts_with("## ") {
            break;
        }
        let cells: Vec<&str> = line.split('|').map(str::trim).collect();
        // | `key` | `destination` | role |
        if cells.len() < 4 {
            continue;
        }
        let Some(key) = cells[1].strip_prefix('`').and_then(|c| c.split('`').next()) else {
            continue;
        };
        let destination = cells[2].trim_matches('`');
        let amended = if destination == vertical {
            "lims"
        } else if destination == old_tier && A1_CLOUD.contains(&key) {
            "cloud"
        } else if destination == old_tier && A1_CORE.contains(&key) {
            "core"
        } else {
            panic!("{key}: spec 207's map sends it to {destination:?}, which A1 does not place")
        };
        assert!(
            spec.insert(key.to_string(), amended).is_none(),
            "{key} is in spec 207's map twice"
        );
    }
    assert_eq!(spec.len(), 20, "spec 207's map has twenty rows");
    let map: BTreeMap<String, String> = map()
        .into_iter()
        .map(|row| (row.key, row.destination))
        .collect();
    for (key, want) in &spec {
        assert_eq!(
            map.get(key).map(String::as_str),
            Some(*want),
            "{key}: spec 207 as amended sends it to {want}"
        );
    }
    // What the pinned map holds beyond spec 207's table is the glue A1 names.
    let extra: Vec<&String> = map.keys().filter(|k| !spec.contains_key(*k)).collect();
    assert_eq!(
        extra,
        ["lims_bridge"],
        "the map holds a module spec 207 does not"
    );
}

/// The five shared modules are the core's now: landed, none still arriving.
#[test]
fn the_five_shared_modules_are_landed_in_the_core() {
    let rows = map();
    for key in SHARED {
        let row = rows
            .iter()
            .find(|r| r.key == key)
            .unwrap_or_else(|| panic!("{key} is not in the map"));
        assert_eq!(
            (row.destination.as_str(), row.state.as_str()),
            ("core", "landed"),
            "{key} is a shared module the core holds since step 3.C"
        );
    }
}

#[test]
fn every_module_goes_where_amendment_1_sends_it() {
    for row in map() {
        let key = row.key.as_str();
        let want = if A1_CORE.contains(&key) {
            "core"
        } else if A1_CLOUD.contains(&key) {
            "cloud"
        } else {
            "lims"
        };
        assert_eq!(row.destination, want, "{key} goes to {want} (A1)");
        let states: &[&str] = match want {
            "core" => &["landed", "not-built"],
            _ => &["elsewhere"],
        };
        assert!(
            states.contains(&row.state.as_str()),
            "{key}: a {want} module is {}, not one of {states:?}",
            row.state
        );
        match want {
            "core" => assert_eq!(
                row.proof,
                format!("src/modules/{key}/tests/it.rs"),
                "{key}: a core module is proved by its crate's test"
            ),
            "lims" => assert!(
                row.proof.starts_with("xlarge-lims: "),
                "{key}: a lims module is proved in xlarge-lims"
            ),
            _ => assert!(
                row.proof.starts_with("xlarge-cloud: "),
                "{key}: a cloud module is proved in xlarge-cloud"
            ),
        }
    }
}

/// A module is in this checkout exactly when it has landed, and the boundary
/// test refuses exactly the ones that have not: an enterprise key by
/// `ENTERPRISE_KEYS`, a laboratory module by its crate in `SECTOR`.
#[test]
fn the_tree_and_the_refusal_list_follow_the_map() {
    let root = root();
    for row in map() {
        let key = row.key.as_str();
        let folder = root.join("src/modules").join(key);
        let refused =
            ENTERPRISE_KEYS.contains(&key) || SECTOR.iter().any(|(_, _, short)| *short == key);
        if row.state == "landed" {
            assert!(
                folder.is_dir(),
                "{key} is marked landed but src/modules/{key} is missing"
            );
            assert!(
                !refused,
                "{key} landed in the core: take it off edition_boundary.rs's ENTERPRISE_KEYS"
            );
            assert!(
                root.join(&row.proof).is_file(),
                "{key} landed without its proof {}",
                row.proof
            );
            a_landed_module_is_a_community_crate(&root, key);
        } else {
            assert!(
                !folder.exists(),
                "src/modules/{key} is in the core but the map says {} ({}): \
                 mark it landed in the task that lands it",
                row.state,
                row.destination
            );
            // lims_bridge was never a key of the old map; its folder's absence
            // above is its refusal.
            if key != "lims_bridge" {
                assert!(
                    refused,
                    "{key} is not in the core yet, so edition_boundary.rs still refuses it"
                );
            }
        }
    }
}

/// A landed module is the core's: edition community, every path dependency
/// inside this repository, and no laboratory word, crate or lookup.
fn a_landed_module_is_a_community_crate(root: &std::path::Path, key: &str) {
    let folder = root.join("src/modules").join(key);
    let manifest = std::fs::read_to_string(folder.join("module.toml"))
        .unwrap_or_else(|e| panic!("{key}/module.toml: {e}"));
    let manifest: toml::Table = manifest.parse().expect("module.toml is TOML");
    assert_eq!(
        manifest.get("edition").and_then(|e| e.as_str()),
        Some("community"),
        "{key} landed in the core with another edition"
    );
    let cargo = std::fs::read_to_string(folder.join("Cargo.toml"))
        .unwrap_or_else(|e| panic!("{key}/Cargo.toml: {e}"));
    let cargo: toml::Table = cargo.parse().expect("Cargo.toml is TOML");
    let mut paths = Vec::new();
    for section in ["dependencies", "dev-dependencies", "build-dependencies"] {
        if let Some(deps) = cargo.get(section).and_then(|d| d.as_table()) {
            for dep in deps.values() {
                if let Some(path) = dep.get("path").and_then(|p| p.as_str()) {
                    paths.push(path.to_string());
                }
            }
        }
    }
    for path in paths {
        let target = folder
            .join(&path)
            .canonicalize()
            .unwrap_or_else(|e| panic!("{key}: path dependency {path}: {e}"));
        assert!(
            target.starts_with(root),
            "{key}: path dependency {path} leaves this repository"
        );
    }
    let mut files = Vec::new();
    collect(&folder, &mut files);
    for file in files {
        let text = std::fs::read_to_string(&file).unwrap_or_default();
        let lower = text.to_lowercase();
        assert!(
            !lower.contains("laborat") && !has_lab_name(&lower),
            "{} names the laboratory; its glue lives in xlarge-lims",
            file.display()
        );
    }
}

fn collect(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            if path.file_name().is_some_and(|n| n == "target") {
                continue;
            }
            collect(&path, out);
        } else if path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| matches!(e, "rs" | "toml" | "surql" | "md"))
        {
            out.push(path);
        }
    }
}

/// `lab_` at the start of a word: a laboratory module, crate or lookup.
fn has_lab_name(text: &str) -> bool {
    text.match_indices("lab_").any(|(at, _)| {
        !text[..at]
            .chars()
            .next_back()
            .is_some_and(|c| c.is_ascii_alphanumeric())
    })
}

/// The boundary map's table says the same destination for every module.
#[test]
fn the_boundary_map_s_table_is_the_map() {
    let Some(doc) = private_spec("219-boundary-map.md") else {
        return;
    };
    let start = doc
        .lines()
        .position(|l| l.starts_with('#') && l.contains(SECTION))
        .unwrap_or_else(|| panic!("the boundary map has no section \"{SECTION}\""));
    let mut table = BTreeMap::new();
    for line in doc.lines().skip(start + 1) {
        if line.starts_with("## ") || line.starts_with("### ") {
            break;
        }
        let cells: Vec<&str> = line.split('|').map(str::trim).collect();
        // | `key` … | destination | why | proof |
        if cells.len() < 4 {
            continue;
        }
        let Some(key) = cells[1].strip_prefix('`').and_then(|c| c.split('`').next()) else {
            continue;
        };
        if !every_key().contains(key) {
            continue;
        }
        let destination = match cells[2].trim_matches('*') {
            "core" => "core",
            "xlarge-lims" => "lims",
            "xlarge-cloud" => "cloud",
            other => panic!("{key}: the boundary map names an unknown destination {other:?}"),
        };
        assert!(
            table
                .insert(key.to_string(), destination.to_string())
                .is_none(),
            "{key} is in the boundary map's table twice"
        );
    }
    let map: BTreeMap<String, String> = map()
        .into_iter()
        .map(|row| (row.key, row.destination))
        .collect();
    assert_eq!(
        table, map,
        "the boundary map's \"{SECTION}\" table and fixtures/module-map.toml differ"
    );
}

#[test]
fn a_lab_name_is_a_whole_word_start() {
    assert!(has_lab_name("uses = [\"lab_results\"]"));
    assert!(has_lab_name("lab_reports.report"));
    assert!(!has_lab_name("collab_note"));
    assert!(!has_lab_name("label_text"));
}
