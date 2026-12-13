//! The compatibility manifest's format check (spec 207 step 3.0), as every
//! repository of the build copies it: the cloud and each vertical keep their
//! own `fixtures/compat-manifest/` and this test beside it.
//!
//! Every example in the repository's `fixtures/compat-manifest/` is read and
//! accepted, and each is refused the moment one of its parts names a branch
//! where a tag belongs, or loses its resolved commit. A manifest the release
//! gate writes is only as good as the check that reads it back.

use std::path::{Path, PathBuf};

use xlarge_release::{Refusal, Warning, parse};

fn examples() -> Vec<(String, String)> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/compat-manifest");
    let mut paths: Vec<PathBuf> = std::fs::read_dir(&dir)
        .unwrap_or_else(|e| panic!("{}: {e}", dir.display()))
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "toml"))
        .collect();
    paths.sort();
    let found: Vec<(String, String)> = paths
        .into_iter()
        .map(|path| {
            let name = path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or_default()
                .to_string();
            let text = std::fs::read_to_string(&path).expect("a readable manifest");
            (name, text)
        })
        .collect();
    let names: Vec<&str> = found.iter().map(|(name, _)| name.as_str()).collect();
    assert!(
        names.contains(&"core-only.toml") && names.contains(&"core-cloud-lims.toml"),
        "both examples are there: {names:?}"
    );
    found
}

/// The lines of `text` that hold `key = "…"`, in order.
fn lines_with<'a>(text: &'a str, key: &str) -> Vec<&'a str> {
    let start = format!("{key} = \"");
    text.lines()
        .filter(|line| line.trim_start().starts_with(&start))
        .collect()
}

#[test]
fn every_example_is_a_whole_build() {
    for (name, text) in examples() {
        let manifest = parse(&text).unwrap_or_else(|why| panic!("{name}: {why}"));
        assert_eq!(manifest.core.repository, "yerly-tech/xlarge", "{name}");
        assert!(
            manifest.image.is_some(),
            "{name}: an example names its image"
        );
    }
}

#[test]
fn the_core_only_example_has_no_cloud_and_no_vertical() {
    let (_, text) = examples()
        .into_iter()
        .find(|(name, _)| name == "core-only.toml")
        .expect("core-only.toml");
    let manifest = parse(&text).expect("accepted");
    assert!(manifest.cloud.is_none());
    assert!(manifest.verticals.is_empty());
}

#[test]
fn the_cloud_example_names_the_hosted_part() {
    let (_, text) = examples()
        .into_iter()
        .find(|(name, _)| name == "core-cloud-lims.toml")
        .expect("core-cloud-lims.toml");
    let manifest = parse(&text).expect("accepted");
    assert!(manifest.cloud.is_some());
    assert!(manifest.warnings.is_empty());
}

#[test]
fn the_tier_part_is_read_with_a_warning() {
    let (_, text) = examples()
        .into_iter()
        .find(|(name, _)| name == "core-cloud-lims.toml")
        .expect("core-cloud-lims.toml");
    let changed = text.replacen("[cloud]", "[tier]", 1);
    let manifest = parse(&changed).expect("the old name is still read");
    assert!(manifest.cloud.is_some());
    assert_eq!(manifest.warnings, vec![Warning::TierRenamed]);
}

#[test]
fn a_pre_release_tag_is_accepted() {
    let (_, text) = examples()
        .into_iter()
        .find(|(name, _)| name == "core-cloud-lims.toml")
        .expect("core-cloud-lims.toml");
    let changed = text.replacen(r#"tag = "v26.11.0""#, r#"tag = "v0.1.0-core.2""#, 1);
    let manifest = parse(&changed).expect("spec 207's local tag is accepted");
    assert_eq!(manifest.core.tag.as_str(), "v0.1.0-core.2");
}

#[test]
fn a_branch_in_any_part_is_refused() {
    for (name, text) in examples() {
        let tags = lines_with(&text, "tag");
        assert!(!tags.is_empty(), "{name} pins by tag");
        for line in tags {
            for branch in [
                "main",
                "HEAD",
                "latest",
                "release/26.11",
                "spec207-round3",
                "v0.1.0-core",
            ] {
                let changed = text.replacen(line, &format!("tag = \"{branch}\""), 1);
                let refused = parse(&changed);
                assert!(
                    matches!(
                        refused,
                        Err(Refusal::Floating { .. } | Refusal::NotATag { .. })
                    ),
                    "{name}: `{line}` → `{branch}` was {refused:?}"
                );
            }
            // A `branch` field beside or instead of the tag is not this format.
            let changed = text.replacen(line, "branch = \"main\"", 1);
            assert!(
                matches!(parse(&changed), Err(Refusal::Unreadable(_))),
                "{name}: a branch field"
            );
        }
    }
}

#[test]
fn a_missing_commit_in_any_part_is_refused() {
    for (name, text) in examples() {
        let commits = lines_with(&text, "commit");
        assert!(!commits.is_empty(), "{name} pins by commit");
        for line in commits {
            let changed = text.replacen(&format!("{line}\n"), "", 1);
            let refused = parse(&changed);
            assert!(
                matches!(refused, Err(Refusal::MissingCommit { .. })),
                "{name}: without `{line}` was {refused:?}"
            );
            let short = text.replacen(line, "commit = \"1111111\"", 1);
            assert!(
                matches!(parse(&short), Err(Refusal::NotACommit { .. })),
                "{name}: a short commit"
            );
        }
    }
}
