//! What this repository would export, held to the export's own rules on every
//! test run and not only on the day of a release: no exported file points into
//! a private path, and the public scan's allow list as exported names none.
//!
//! The tree on disk (its tracked files) is copied into a throwaway repository,
//! tagged there, and scripts/fresh-history.sh exports it with
//! XLARGE_FRESH_HISTORY_EXPORT_ONLY=1, so nothing is built and the link check
//! is the script's own. The private paths are read from that script, never
//! listed here. In the exported clone the private paths are already gone; the
//! same tests hold there.
//!
//! Every git here runs with each GIT_* variable cleared, as in
//! fresh_history.rs and for the same reason: the suite runs inside a git hook.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const TAG: &str = "v0.0.1-test";

/// A private folder, for the tests of the checks themselves. In two halves, so
/// that this file, which is exported, spells no private path.
const PRIVATE: &str = concat!("docs/", "specs");

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .expect("the repository's root")
}

/// A command with every GIT_* variable of this process removed, and no config
/// but the repository's own.
fn clean(program: &str) -> Command {
    let mut command = Command::new(program);
    for (name, _) in std::env::vars_os() {
        if name.to_string_lossy().starts_with("GIT_") {
            command.env_remove(&name);
        }
    }
    command.env("GIT_CONFIG_NOSYSTEM", "1");
    command.env("GIT_CONFIG_GLOBAL", "/dev/null");
    command
}

fn git(dir: &Path, args: &[&str]) -> String {
    let out = clean("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .output()
        .expect("git runs");
    assert!(out.status.success(), "git {args:?}: {}", said(&out));
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn said(out: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    )
}

/// A new folder under the system's temporary folder, outside every repository.
fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "xlarge-exported-tree-{}-{name}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("scratch folder");
    dir.canonicalize().expect("scratch folder resolves")
}

/// The pathspecs scripts/fresh-history.sh leaves out, from its one line.
fn private_paths() -> Vec<String> {
    let script = root().join("scripts/fresh-history.sh");
    let text = std::fs::read_to_string(script).expect("the script reads");
    let paths: Vec<String> = text
        .lines()
        .find_map(|line| line.strip_prefix("PRIVATE_PATHS=(")?.strip_suffix(')'))
        .expect("the script's PRIVATE_PATHS line")
        .split_whitespace()
        .map(|path| path.trim_matches('\'').to_owned())
        .collect();
    assert!(!paths.is_empty(), "the script names no private path");
    paths
}

/// Every tracked file of this repository as it is on disk, with `extra` files
/// beside them, exported by the script.
fn export(name: &str, extra: &[(&str, &str)]) -> Output {
    let scratch = scratch(name);
    let repo = scratch.join("source");
    let from = root();
    for path in git(&from, &["ls-files", "-z"]).split('\0') {
        let source = from.join(path);
        // A submodule, or a file deleted but not yet committed so.
        if path.is_empty() || !source.is_file() {
            continue;
        }
        let to = repo.join(path);
        std::fs::create_dir_all(to.parent().expect("a folder")).expect("folder");
        std::fs::copy(&source, &to).unwrap_or_else(|e| panic!("{path}: {e}"));
    }
    for (path, text) in extra {
        std::fs::write(repo.join(path), text).expect("write");
    }
    git(&repo, &["init", "-q"]);
    git(&repo, &["add", "--all", "--force", "."]);
    git(
        &repo,
        &[
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@t.invalid",
            "commit",
            "-q",
            "--no-verify",
            "-m",
            "the tree on disk",
        ],
    );
    git(&repo, &["tag", TAG]);
    let ran = clean("bash")
        .arg(from.join("scripts/fresh-history.sh"))
        .arg(TAG)
        .arg(scratch.join("out"))
        .env("XLARGE_FRESH_HISTORY_EXPORT_ONLY", "1")
        .current_dir(&repo)
        .output()
        .expect("the script runs");
    let _ = std::fs::remove_dir_all(&scratch);
    ran
}

#[test]
fn no_exported_file_points_into_a_private_path() {
    let ran = export("as-it-is", &[]);
    assert!(
        ran.status.success(),
        "the export of this tree is refused; reword the lines named here:\n{}",
        said(&ran)
    );
}

#[test]
fn an_exported_file_that_points_into_a_private_path_is_refused() {
    let pointer = format!("why = \"{PRIVATE}/001-a-note.md\"\n");
    let ran = export("pointing", &[("docs/pointer.toml", &pointer)]);
    assert!(!ran.status.success(), "{}", said(&ran));
    assert!(
        said(&ran).contains("docs/pointer.toml:1:"),
        "{}",
        said(&ran)
    );
}

/// The paths `text` writes, in an entry or in a comment, that one of the
/// script's private pathspecs matches. Git does the matching, as in the export.
fn private_names(text: &str, scratch: &Path) -> Vec<String> {
    let private = private_paths();
    let path_char = |c: char| c.is_alphanumeric() || "._-/".contains(c);
    let mut named: Vec<&str> = text
        .split(|c| !path_char(c))
        .map(|word| word.trim_end_matches('.'))
        .filter(|word| word.contains('/') && !word.starts_with('/') && !word.contains(".."))
        .collect();
    named.sort_unstable();
    named.dedup();
    named
        .into_iter()
        .filter(|word| {
            // The path as a file, or a folder with a file in it.
            let tree = scratch.join("tree");
            let _ = std::fs::remove_dir_all(&tree);
            let file = match word.strip_suffix('/') {
                Some(folder) => tree.join(folder).join("a-file"),
                None => tree.join(word),
            };
            std::fs::create_dir_all(file.parent().expect("a folder")).expect("folder");
            std::fs::write(&file, "").unwrap_or_else(|e| panic!("{word}: {e}"));
            git(&tree, &["init", "-q"]);
            let mut args = vec!["ls-files", "--others", "--"];
            args.extend(private.iter().map(String::as_str));
            !git(&tree, &args).is_empty()
        })
        .map(str::to_owned)
        .collect()
}

#[test]
fn the_allow_list_as_exported_names_no_private_path() {
    let scratch = scratch("allow-list");
    let list = root().join("docs/public-scan-allow.toml");
    let text = std::fs::read_to_string(list).expect("the allow list reads");
    let named = private_names(&text, &scratch);
    assert!(
        named.is_empty(),
        "the exported allow list names {named:?}; an entry for a private folder belongs in \
         a public-scan-allow.toml inside that folder"
    );

    // The check itself: an entry for the folder, for a file in it and a
    // comment are each found.
    for line in [
        format!("path = \"{PRIVATE}/\""),
        format!("path = \"{PRIVATE}/001-a-note.md\""),
        format!("# The export leaves {PRIVATE} out."),
    ] {
        assert_eq!(private_names(&line, &scratch).len(), 1, "{line}");
    }
    let _ = std::fs::remove_dir_all(&scratch);
}
