//! Spec 097, decision 3. No community crate names an enterprise one.
//!
//! The private checkout may sit at `src/enterprise/`. This build does not
//! compile it. The README was the empty-folder rule; this is the test.

use std::path::{Path, PathBuf};

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn collect(dir: &Path, out: &mut Vec<PathBuf>, depth: u32) {
    if depth > 6 {
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
        if path.is_dir() {
            if matches!(
                name,
                "target"
                    | "node_modules"
                    | ".git"
                    | ".references"
                    | "brain"
                    | "graphify-out"
                    | "enterprise"
                    | "dist"
            ) {
                continue;
            }
            collect(&path, out, depth + 1);
        } else if name == "Cargo.toml" || name.ends_with(".rs") {
            out.push(path);
        }
    }
}

/// A manifest line or a source line that would pull an enterprise crate into
/// this build. Comments count: a path in a comment is still a name.
///
/// `xlarge-module-esign` left this list when esign joined the core as a
/// community crate (spec 207 step 3.B, amendment 1). The rest of the old
/// tier is refused by name in `edition_boundary.rs`, held to the pinned
/// module map.
fn names_an_enterprise_crate(text: &str) -> bool {
    text.contains("xlarge-enterprise")
        || text.contains("xlarge_enterprise")
        || text.contains("xlarge-module-accreditation")
        || text.contains("xlarge_module_accreditation")
        || text.contains("xlarge-module-coa")
        || text.contains("xlarge_module_coa")
        || text.contains("src/enterprise/")
}

#[test]
fn no_community_crate_names_an_enterprise_one() {
    let root = repo_root();
    let workspace =
        std::fs::read_to_string(root.join("Cargo.toml")).expect("the workspace manifest");
    assert!(
        !workspace.lines().any(|line| {
            let line = line.trim();
            line.contains("src/enterprise") && !line.starts_with('#')
        }),
        "the community workspace names src/enterprise"
    );
    let mut files = Vec::new();
    collect(&root.join("src"), &mut files, 0);
    collect(&root.join("docs/examples"), &mut files, 0);
    files.push(root.join("Cargo.toml"));
    let mut named = Vec::new();
    for path in files {
        let Ok(text) = std::fs::read_to_string(&path) else {
            continue;
        };
        // This file and spec 207's edition boundary name the crates in order
        // to refuse them.
        if path.ends_with("enterprise_boundary.rs") || path.ends_with("edition_boundary.rs") {
            continue;
        }
        if names_an_enterprise_crate(&text) {
            named.push(path.display().to_string());
        }
    }
    assert!(
        named.is_empty(),
        "these name an enterprise crate:\n{}",
        named.join("\n")
    );
}
