//! scripts/fresh-history.sh (spec 209 task 7), on throwaway repositories it
//! makes for itself: the tree at a revision (a tag, a branch or a commit id)
//! becomes one commit with no parent, a neutral author and a message that names
//! nothing of the source but a version tag, the same tree as the revision
//! without the private specs (docs/specs), the roadmap, the going-public page
//! and the comparison pages; a file that still points into the specs, at the
//! roadmap or at the going-public page, a file outside the import code that names
//! the ERP whose export that code reads, or a Markdown link to a file that is
//! not exported, fails the export; a non-empty out-dir, an unknown revision and
//! one that starts with a dash are refused; the script holds no push and no remote; and the GIT_* variables a
//! git hook sets reach no repository but the new one.
//!
//! **Every git this file runs clears every GIT_* variable first.** The suite
//! runs inside the pre-commit hook, where git sets GIT_INDEX_FILE (and in a
//! worktree GIT_DIR) for the repository being committed to. On 2026-11-26 a
//! test of this script inherited them, and its git init set core.bare=true in
//! the real repository's .git/config.
//!
//! The script's gitleaks, just contributor-check and just public-scan steps are
//! skipped here with XLARGE_FRESH_HISTORY_EXPORT_ONLY=1: they need the whole
//! product and the network-free tools of a real run, which is a maintainer's
//! dry run. The tests at the end run them against stand-ins on PATH instead.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicUsize, Ordering};

const NEUTRAL: &str = "xlarge <release@xlarge.invalid>";
const TAG: &str = "v0.0.1-test";

/// The message of an export whose revision is no version tag.
const FIRST_PUBLISHED: &str = "xlarge: the source, as first published";

/// The private specs folder. Kept apart from the file names below so that this
/// file, which is exported, holds no path into it.
const SPECS: &str = "docs/specs";

/// The private roadmap, built from its stem for the same reason.
const ROADMAP: &str = concat!("docs/roadmap", ".md");

/// The private going-public page, the same way.
const GOING_PUBLIC: &str = concat!("docs/going-public", ".md");

/// The ERP whose export the import module reads. Built from two halves so
/// that this file, which is exported, does not name it.
const OTHER_ERP: &str = concat!("O", "doo");

/// A comparison page, which the export leaves out.
fn comparison() -> String {
    format!("docs/{}-comparison.md", OTHER_ERP.to_lowercase())
}

/// A file of the import code, which may name the system it reads.
fn import_code() -> String {
    format!("src/modules/{}/README.md", OTHER_ERP.to_lowercase())
}

fn script() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scripts/fresh-history.sh")
}

/// A command with every GIT_* variable of this process removed, and no config
/// but the repository's own.
fn clean(program: impl AsRef<std::ffi::OsStr>) -> Command {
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
    assert!(
        out.status.success(),
        "git {args:?} in {}: {}",
        dir.display(),
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).trim().to_owned()
}

/// A folder of its own under the system's temporary folder, outside every
/// repository, so a git that looked upwards would find nothing.
fn scratch(name: &str) -> PathBuf {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "xlarge-fresh-history-{}-{n}-{name}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("scratch folder");
    dir.canonicalize().expect("scratch folder resolves")
}

/// A repository with a tagged commit, a commit after the tag, a tracked file
/// its own .gitignore matches, an executable, a guide whose links resolve
/// without the specs, a private spec, the private roadmap, the private
/// going-public page, a comparison page, the import code naming the system it reads, and an untracked file.
fn source(root: &Path) -> PathBuf {
    source_with(root, "the core, and [the guide](docs/guide.md)\n")
}

/// The same repository, with the README given.
fn source_with(root: &Path, readme: &str) -> PathBuf {
    let repo = root.join("source");
    std::fs::create_dir_all(repo.join("bin")).expect("source folder");
    std::fs::create_dir_all(repo.join(SPECS)).expect("specs folder");
    git(&repo, &["init", "-q"]);
    git(&repo, &["config", "user.name", "Somebody On This Machine"]);
    git(&repo, &["config", "user.email", "somebody@machine.example"]);
    std::fs::write(repo.join("README.md"), readme).expect("write");
    std::fs::write(
        repo.join("docs/guide.md"),
        "Back to [the README](../README.md#top); [a site](https://example.com).\n\n\
         ```\n[not a link](nowhere/inside-a-code-block.md)\n```\n",
    )
    .expect("write");
    std::fs::write(
        repo.join(SPECS).join("001-a-private-spec.md"),
        "A design note of the company; see [the guide](../guide.md).\n",
    )
    .expect("write");
    std::fs::write(repo.join(ROADMAP), "The company's plan and work log.\n").expect("write");
    std::fs::write(repo.join(GOING_PUBLIC), "The steps of the day.\n").expect("write");
    std::fs::write(
        repo.join(comparison()),
        format!("xlarge beside {OTHER_ERP}, row by row.\n"),
    )
    .expect("write");
    std::fs::create_dir_all(repo.join(import_code()).parent().expect("a folder"))
        .expect("import folder");
    std::fs::write(
        repo.join(import_code()),
        format!("Reads an {OTHER_ERP} export.\n"),
    )
    .expect("write");
    std::fs::write(repo.join(".gitignore"), "kept.log\n").expect("write");
    std::fs::write(repo.join("kept.log"), "tracked although ignored\n").expect("write");
    std::fs::write(repo.join("bin/run.sh"), "#!/bin/sh\necho run\n").expect("write");
    let chmod = Command::new("chmod")
        .arg("+x")
        .arg(repo.join("bin/run.sh"))
        .status()
        .expect("chmod runs");
    assert!(chmod.success());
    git(
        &repo,
        &[
            "add",
            "README.md",
            ".gitignore",
            "bin/run.sh",
            "docs",
            "src",
        ],
    );
    git(&repo, &["add", "--force", "kept.log"]);
    git(
        &repo,
        &["commit", "-q", "--no-verify", "-m", "the tagged one"],
    );
    git(&repo, &["tag", TAG]);
    std::fs::write(repo.join("after.txt"), "after the tag\n").expect("write");
    // A private file changed after the tag: the tag's copy then differs from
    // both HEAD and the working tree, which a plain git rm --cached refuses.
    std::fs::write(repo.join(ROADMAP), "The plan, changed after the tag.\n").expect("write");
    git(&repo, &["add", "after.txt", ROADMAP]);
    git(
        &repo,
        &["commit", "-q", "--no-verify", "-m", "after the tag"],
    );
    std::fs::write(repo.join("untracked.txt"), "never tracked\n").expect("write");
    repo
}

/// The script, run in repo, with every GIT_* variable of this process removed
/// and then the ones given set on purpose.
fn run(repo: &Path, args: &[&Path], set: &[(&str, &Path)]) -> Output {
    let mut command = clean("bash");
    command
        .env_remove("GIT_CONFIG_NOSYSTEM")
        .env_remove("GIT_CONFIG_GLOBAL");
    command
        .arg(script())
        .args(args)
        .current_dir(repo)
        .env("XLARGE_FRESH_HISTORY_EXPORT_ONLY", "1");
    for (name, value) in set {
        command.env(name, value);
    }
    command.output().expect("the script runs")
}

fn said(out: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    )
}

#[test]
fn the_tag_becomes_one_commit_with_no_parent_a_neutral_author_and_the_tags_tree_without_the_specs()
{
    let root = scratch("export");
    let repo = source(&root);
    let out = root.join("out");
    let ran = run(&repo, &[Path::new(TAG), &out], &[]);
    assert!(ran.status.success(), "{}", said(&ran));
    let new = out.join("repo");

    // The branch CI runs on, not git's own default.
    assert_eq!(git(&new, &["branch", "--show-current"]), "main");
    assert_eq!(git(&new, &["rev-list", "--count", "HEAD"]), "1");
    let parents = git(&new, &["rev-list", "--parents", "-n", "1", "HEAD"]);
    assert_eq!(parents.split_whitespace().count(), 1, "a parent: {parents}");
    assert_eq!(git(&new, &["log", "-1", "--format=%an <%ae>"]), NEUTRAL);
    assert_eq!(git(&new, &["log", "-1", "--format=%cn <%ce>"]), NEUTRAL);
    assert_eq!(
        git(&new, &["log", "-1", "--format=%B"]),
        format!("xlarge {TAG}")
    );
    // Every file of the tag, with its mode and content, but the specs.
    let tag_files: Vec<String> = git(&repo, &["ls-tree", "-r", TAG])
        .lines()
        .filter(|line| {
            !line.contains(&format!("\t{SPECS}/"))
                && !line.ends_with(&format!("\t{ROADMAP}"))
                && !line.ends_with(&format!("\t{GOING_PUBLIC}"))
                && !line.ends_with(&format!("\t{}", comparison()))
        })
        .map(str::to_owned)
        .collect();
    let new_files: Vec<String> = git(&new, &["ls-tree", "-r", "HEAD"])
        .lines()
        .map(str::to_owned)
        .collect();
    assert_eq!(new_files, tag_files);
    // Say it plainly: tracked files only, the ignored one that was tracked
    // included, no spec, no roadmap, no going-public page, no comparison,
    // nothing from after the tag.
    let files = git(&new, &["ls-files"]);
    assert_eq!(
        files.lines().collect::<Vec<_>>(),
        [
            ".gitignore",
            "README.md",
            "bin/run.sh",
            "docs/guide.md",
            "kept.log",
            import_code().as_str(),
        ]
    );
    assert!(!new.join("docs/specs").exists());
    assert!(!new.join(ROADMAP).exists());
    assert!(!new.join(GOING_PUBLIC).exists());
    assert!(!new.join(comparison()).exists());
    assert!(
        said(&ran).contains("link check: no private spec, roadmap or going-public page"),
        "{}",
        said(&ran)
    );
    assert!(!new.join("untracked.txt").exists());
    assert!(!new.join("after.txt").exists());
    assert_eq!(
        git(&new, &["remote"]),
        "",
        "the new repository has a remote"
    );
    assert_eq!(
        git(&out.join("clone"), &["rev-parse", "HEAD"]),
        git(&new, &["rev-parse", "HEAD"])
    );

    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_file_that_points_into_the_specs_fails_the_export() {
    let root = scratch("points-into-specs");
    let repo = source_with(
        &root,
        &format!("the core; why: [the spec]({SPECS}/001-a-private-spec.md)\n"),
    );
    let out = root.join("out");
    let ran = run(&repo, &[Path::new(TAG), &out], &[]);
    assert!(!ran.status.success(), "{}", said(&ran));
    assert!(
        said(&ran).contains("README.md:1:") && said(&ran).contains("points into the private specs"),
        "{}",
        said(&ran)
    );
    assert!(
        said(&ran).contains("the link check of the export failed"),
        "{}",
        said(&ran)
    );
    // The export stops before the clone.
    assert!(!out.join("clone").exists());
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_file_that_names_the_roadmap_fails_the_export() {
    let root = scratch("names-the-roadmap");
    let repo = source_with(&root, &format!("the core; the plan is in {ROADMAP}\n"));
    let out = root.join("out");
    let ran = run(&repo, &[Path::new(TAG), &out], &[]);
    assert!(!ran.status.success(), "{}", said(&ran));
    assert!(
        said(&ran).contains("README.md:1:") && said(&ran).contains("points at the private roadmap"),
        "{}",
        said(&ran)
    );
    assert!(!out.join("clone").exists());
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_file_that_points_at_the_going_public_page_fails_the_export() {
    // By its path from the root, and by a link from beside it.
    for (n, pointer) in [GOING_PUBLIC, concat!("going-public", ".md")]
        .into_iter()
        .enumerate()
    {
        let root = scratch(&format!("names-the-going-public-page-{n}"));
        let repo = source_with(&root, &format!("the core; the day is in `{pointer}`\n"));
        let out = root.join("out");
        let ran = run(&repo, &[Path::new(TAG), &out], &[]);
        assert!(!ran.status.success(), "{}", said(&ran));
        assert!(
            said(&ran).contains("README.md:1:")
                && said(&ran).contains("points at the private going-public page"),
            "{}",
            said(&ran)
        );
        assert!(!out.join("clone").exists());
        let _ = std::fs::remove_dir_all(&root);
    }
}

#[test]
fn the_link_check_refuses_a_tree_that_holds_the_going_public_page() {
    let root = scratch("going-public-in-the-tree");
    let repo = source(&root);
    let ran = clean("bash")
        .arg(script().with_file_name("check-export-links.sh"))
        .arg(&repo)
        .output()
        .expect("the link check runs");
    assert!(!ran.status.success(), "{}", said(&ran));
    assert!(
        said(&ran).contains(&format!(
            "{GOING_PUBLIC}: the private going-public page is in the tree"
        )),
        "{}",
        said(&ran)
    );
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_file_that_links_the_decision_on_going_public_passes() {
    // ADR 0029 is exported, and its file name ends like the private page's.
    const ADR: &str = "docs/adr/0029-the-licence-and-going-public.md";
    let root = scratch("links-the-adr");
    let repo = source_with(&root, &format!("the core; why: [the decision]({ADR})\n"));
    std::fs::create_dir_all(repo.join("docs/adr")).expect("adr folder");
    std::fs::write(repo.join(ADR), "The licence, and going public.\n").expect("write");
    git(&repo, &["add", ADR]);
    git(
        &repo,
        &["commit", "-q", "--no-verify", "-m", "the decision"],
    );
    let out = root.join("out");
    let ran = run(&repo, &[Path::new("HEAD"), &out], &[]);
    assert!(ran.status.success(), "{}", said(&ran));
    assert!(out.join("repo").join(ADR).exists());
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_file_that_names_another_erp_fails_the_export() {
    let root = scratch("names-another-erp");
    let repo = source_with(
        &root,
        &format!(
            "the core, which does what {} does\n",
            OTHER_ERP.to_uppercase()
        ),
    );
    let out = root.join("out");
    let ran = run(&repo, &[Path::new(TAG), &out], &[]);
    assert!(!ran.status.success(), "{}", said(&ran));
    assert!(
        said(&ran).contains("README.md:1:") && said(&ran).contains("names another ERP"),
        "{}",
        said(&ran)
    );
    // The import code that names it, and the comparison page left out, are
    // not findings.
    assert!(!said(&ran).contains(&import_code()), "{}", said(&ran));
    assert!(!said(&ran).contains(&comparison()), "{}", said(&ran));
    assert!(!out.join("clone").exists());
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn the_import_code_may_name_the_system_it_reads_and_the_comparison_stays_out() {
    let root = scratch("import-code");
    let repo = source(&root);
    let out = root.join("out");
    let ran = run(&repo, &[Path::new(TAG), &out], &[]);
    assert!(ran.status.success(), "{}", said(&ran));
    let new = out.join("repo");
    let kept = std::fs::read_to_string(new.join(import_code())).expect("the import code");
    assert!(kept.contains(OTHER_ERP), "{kept}");
    assert!(!new.join(comparison()).exists());
    assert!(said(&ran).contains("no competitor named"), "{}", said(&ran));
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_markdown_link_to_a_file_that_is_not_exported_fails_the_export() {
    let root = scratch("broken-link");
    let repo = source_with(&root, "the core\n\n[the manual]: docs/manual.md\n");
    let out = root.join("out");
    let ran = run(&repo, &[Path::new(TAG), &out], &[]);
    assert!(!ran.status.success(), "{}", said(&ran));
    assert!(
        said(&ran).contains("README.md:3: a link to docs/manual.md, which is not in the tree"),
        "{}",
        said(&ran)
    );
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_non_empty_out_dir_is_refused_and_left_as_it_was() {
    let root = scratch("non-empty");
    let repo = source(&root);
    let out = root.join("out");
    std::fs::create_dir_all(&out).expect("out");
    std::fs::write(out.join("somebody.txt"), "keep me\n").expect("write");
    let ran = run(&repo, &[Path::new(TAG), &out], &[]);
    assert!(!ran.status.success());
    assert!(said(&ran).contains("is not empty"), "{}", said(&ran));
    let left: Vec<_> = std::fs::read_dir(&out)
        .expect("out")
        .map(|e| e.expect("entry").file_name())
        .collect();
    assert_eq!(left, ["somebody.txt"]);
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn an_unknown_revision_is_refused_before_anything_is_written() {
    let root = scratch("unknown-revision");
    let repo = source(&root);
    let out = root.join("out");
    // git reads ^name as everything but that commit: it names none here.
    for revision in ["v9.9.9-nowhere".to_owned(), format!("^{TAG}")] {
        let ran = run(&repo, &[Path::new(&revision), &out], &[]);
        assert!(!ran.status.success(), "{revision}: {}", said(&ran));
        assert!(
            said(&ran).contains(&format!("{revision} names no commit")),
            "{revision}: {}",
            said(&ran)
        );
        assert!(!out.exists(), "{revision}");
    }
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_revision_that_starts_with_a_dash_is_refused_before_anything_is_written() {
    let root = scratch("dash");
    let repo = source(&root);
    let out = root.join("out");
    for revision in ["-x", "--all", "-"] {
        let ran = run(&repo, &[Path::new(revision), &out], &[]);
        assert!(!ran.status.success(), "{revision}: {}", said(&ran));
        assert!(
            said(&ran).contains("starts with a dash"),
            "{revision}: {}",
            said(&ran)
        );
        assert!(!out.exists(), "{revision}");
    }
    let _ = std::fs::remove_dir_all(&root);
}

// ── any revision, and what the new commit's message may say ──────────────

/// The whole message of the one commit in `out`'s repository.
fn message(out: &Path) -> String {
    git(&out.join("repo"), &["log", "-1", "--format=%B"])
}

#[test]
fn a_commit_id_and_a_branch_export_their_tree_with_the_fixed_message() {
    let root = scratch("any-revision");
    let repo = source(&root);
    // No tag at all, and not the last commit: its tree is the one exported.
    git(&repo, &["tag", "-d", TAG]);
    let full = git(&repo, &["rev-parse", "HEAD~1"]);
    let short = git(&repo, &["rev-parse", "--short", "HEAD~1"]);
    assert!(short.len() < full.len());
    git(&repo, &["branch", "work-in-progress", "HEAD~1"]);

    let mut commits = Vec::new();
    for (name, revision) in [
        ("full", full.as_str()),
        ("short", short.as_str()),
        ("branch", "work-in-progress"),
    ] {
        let out = root.join(name);
        let ran = run(&repo, &[Path::new(revision), &out], &[]);
        assert!(ran.status.success(), "{name}: {}", said(&ran));
        let new = out.join("repo");
        assert_eq!(message(&out), FIRST_PUBLISHED, "{name}");
        assert_eq!(
            git(&new, &["rev-parse", "HEAD:README.md"]),
            git(&repo, &["rev-parse", "HEAD~1:README.md"]),
            "{name}"
        );
        assert!(new.join("kept.log").exists(), "{name}");
        assert!(!new.join("after.txt").exists(), "{name}: a later file");
        assert_eq!(git(&new, &["tag"]), "", "{name}");
        commits.push(git(&new, &["rev-parse", "HEAD"]));
    }
    // Three names of one commit give one and the same new commit.
    commits.dedup();
    assert_eq!(commits.len(), 1, "{commits:?}");
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_throwaway_tags_name_and_the_source_commits_id_stay_out_of_the_message() {
    let root = scratch("throwaway-tag");
    let repo = source(&root);
    // Neither is a version: a name, and one that only begins like a version.
    for tag in ["rehearsal-1", "v1-rehearsal"] {
        git(&repo, &["tag", tag, TAG]);
        let out = root.join(tag);
        let ran = run(&repo, &[Path::new(tag), &out], &[]);
        assert!(ran.status.success(), "{tag}: {}", said(&ran));
        let message = message(&out);
        assert_eq!(message, FIRST_PUBLISHED, "{tag}");
        assert!(!message.contains(tag), "{message}");
        let full = git(&repo, &["rev-parse", tag]);
        let short = git(&repo, &["rev-parse", "--short", tag]);
        assert!(!message.contains(&full), "{message}");
        assert!(!message.contains(&short), "{message}");
    }
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_branch_named_like_a_version_gets_the_fixed_message() {
    let root = scratch("version-branch");
    let repo = source(&root);
    git(&repo, &["branch", "v0.2.0", TAG]);
    let out = root.join("out");
    let ran = run(&repo, &[Path::new("v0.2.0"), &out], &[]);
    assert!(ran.status.success(), "{}", said(&ran));
    assert_eq!(message(&out), FIRST_PUBLISHED);
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_given_message_is_used_as_it_is_and_a_blank_one_is_none() {
    let root = scratch("given-message");
    let repo = source(&root);
    for (name, given, want) in [
        ("given", "The core, opened: \"$HOME\" & all", None),
        ("empty", "", Some(format!("xlarge {TAG}"))),
        ("blank", " \t ", Some(format!("xlarge {TAG}"))),
    ] {
        let out = root.join(name);
        let ran = run(&repo, &[Path::new(TAG), &out, Path::new(given)], &[]);
        assert!(ran.status.success(), "{name}: {}", said(&ran));
        assert_eq!(message(&out), want.unwrap_or(given.to_owned()), "{name}");
    }
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn an_out_dir_inside_the_repository_is_refused() {
    let root = scratch("inside");
    let repo = source(&root);
    let out = repo.join("out");
    let ran = run(&repo, &[Path::new(TAG), &out], &[]);
    assert!(!ran.status.success());
    assert!(
        said(&ran).contains("inside the repository"),
        "{}",
        said(&ran)
    );
    assert!(!out.exists());
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn the_script_never_pushes_and_never_adds_a_remote() {
    let text = std::fs::read_to_string(script()).expect("the script reads");
    for (n, line) in text.lines().enumerate() {
        let code = line.trim_start();
        if code.starts_with('#') {
            continue;
        }
        assert!(!code.contains("push"), "line {}: {line}", n + 1);
        assert!(!code.contains("remote"), "line {}: {line}", n + 1);
    }
}

#[test]
fn git_variables_from_a_hook_reach_no_other_repository() {
    // The real repository's config, read now and again at the end: nothing in
    // this test may change it.
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
    let common = PathBuf::from(git(
        manifest,
        &["rev-parse", "--path-format=absolute", "--git-common-dir"],
    ));
    let real_config = std::fs::read(common.join("config")).expect("the real config reads");

    // What the hook would point at, made here so a broken script would harm
    // only this: a repository with a commit, standing in for the one being
    // committed to.
    let root = scratch("hook");
    let repo = source(&root);
    let decoy = root.join("decoy");
    std::fs::create_dir_all(&decoy).expect("decoy");
    git(&decoy, &["init", "-q"]);
    std::fs::write(decoy.join("mine.txt"), "the decoy's\n").expect("write");
    git(&decoy, &["add", "mine.txt"]);
    git(
        &decoy,
        &[
            "-c",
            "user.name=d",
            "-c",
            "user.email=d@d",
            "commit",
            "-q",
            "--no-verify",
            "-m",
            "decoy",
        ],
    );
    let decoy_config = std::fs::read(decoy.join(".git/config")).expect("decoy config");
    let decoy_head = git(&decoy, &["rev-parse", "HEAD"]);
    let decoy_index = std::fs::read(decoy.join(".git/index")).expect("decoy index");

    let out = root.join("out");
    let leak = root.join("leak");
    std::fs::create_dir_all(&leak).expect("leak");
    std::fs::write(
        leak.join("config"),
        "[user]\n\tname = Leaky Name\n\temail = leaky@machine.example\n",
    )
    .expect("write");
    let ran = run(
        &repo,
        &[Path::new(TAG), &out],
        &[
            ("GIT_DIR", &decoy.join(".git")),
            ("GIT_INDEX_FILE", &decoy.join(".git/index")),
            ("GIT_WORK_TREE", &decoy),
            ("GIT_CONFIG_GLOBAL", &leak.join("config")),
            ("GIT_AUTHOR_NAME", Path::new("Leaky Name")),
            ("GIT_COMMITTER_EMAIL", Path::new("leaky@machine.example")),
        ],
    );
    assert!(ran.status.success(), "{}", said(&ran));

    assert_eq!(
        std::fs::read(decoy.join(".git/config")).expect("decoy config"),
        decoy_config
    );
    assert_eq!(git(&decoy, &["rev-parse", "HEAD"]), decoy_head);
    assert_eq!(
        std::fs::read(decoy.join(".git/index")).expect("decoy index"),
        decoy_index
    );
    assert_eq!(git(&decoy, &["config", "--bool", "core.bare"]), "false");

    let new = out.join("repo");
    assert!(
        new.join(".git").is_dir(),
        "the new repository has no .git of its own"
    );
    assert_eq!(git(&new, &["rev-list", "--count", "HEAD"]), "1");
    assert_eq!(
        git(&new, &["log", "-1", "--format=%an <%ae>|%cn <%ce>"]),
        format!("{NEUTRAL}|{NEUTRAL}")
    );

    assert_eq!(
        std::fs::read(common.join("config")).expect("the real config reads"),
        real_config
    );
    let _ = std::fs::remove_dir_all(&root);
}

// ── the gitleaks gate cannot pass with nothing scanned (S-08) ─────────────

/// A folder of fake tools, so the gate is tested without the real gitleaks.
fn fake_tools(root: &Path, commits: &str) -> PathBuf {
    fake_tools_saying(root, &format!("{commits} commits scanned."))
}

/// The fake tools, with a `just` whose public-scan stand-in exits with
/// `scan_exit` and says which revision, folder and terms file it was given;
/// every other recipe passes.
fn fake_tools_scanning(root: &Path, scan_exit: u8) -> PathBuf {
    let bin = fake_tools(root, "1");
    std::fs::write(
        bin.join("just"),
        format!(
            "#!/bin/sh
             if [ \"$1\" = public-scan ]; then
             echo \"public-scan stand-in: rev $2 in $(pwd -P) with $XLARGE_PUBLIC_SCAN_TERMS\"
             exit {scan_exit}
             fi
             exit 0
"
        ),
    )
    .expect("just");
    bin
}

/// The same, with the gitleaks that prints `line` (printf's %b escapes, so
/// \033 is an escape character) as its count of commits.
fn fake_tools_saying(root: &Path, line: &str) -> PathBuf {
    let bin = root.join("bin");
    std::fs::create_dir_all(&bin).expect("bin");
    let gitleaks = bin.join("gitleaks");
    std::fs::write(
        &gitleaks,
        format!("#!/bin/sh\nprintf '%b\\n' '{line}'\necho \"no leaks found\"\nexit 0\n"),
    )
    .expect("gitleaks");
    let just = bin.join("just");
    std::fs::write(&just, "#!/bin/sh\nexit 0\n").expect("just");
    let chmod = Command::new("chmod")
        .arg("+x")
        .arg(&gitleaks)
        .arg(&just)
        .status()
        .expect("chmod runs");
    assert!(chmod.success());
    bin
}

fn run_with_tools(repo: &Path, bin: &Path, out: &Path) -> Output {
    let terms = bin.join("terms.txt");
    std::fs::write(&terms, "person not-a-real-term\n").expect("terms");
    let mut command = clean("bash");
    command
        .env_remove("GIT_CONFIG_NOSYSTEM")
        .env_remove("GIT_CONFIG_GLOBAL")
        .env_remove("XLARGE_FRESH_HISTORY_EXPORT_ONLY")
        .env("XLARGE_PUBLIC_SCAN_TERMS", &terms)
        .env(
            "PATH",
            format!(
                "{}:{}",
                bin.display(),
                std::env::var("PATH").unwrap_or_default()
            ),
        )
        .arg(script())
        .arg(TAG)
        .arg(out)
        .current_dir(repo);
    command.output().expect("the script runs")
}

#[test]
fn a_gitleaks_scan_of_zero_commits_fails_the_gate() {
    let root = scratch("zero-commits");
    let repo = source(&root);
    let bin = fake_tools(&root, "0");
    let out = root.join("out");
    let ran = run_with_tools(&repo, &bin, &out);
    assert!(
        !ran.status.success(),
        "a zero-commit scan passed:\n{}",
        said(&ran)
    );
    assert!(
        said(&ran).contains("gitleaks read 0 commits"),
        "{}",
        said(&ran)
    );
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_gitleaks_scan_of_the_expected_commit_passes() {
    let root = scratch("one-commit");
    let repo = source(&root);
    let bin = fake_tools(&root, "1");
    let out = root.join("out");
    let ran = run_with_tools(&repo, &bin, &out);
    assert!(ran.status.success(), "{}", said(&ran));
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_gitleaks_count_in_colour_is_read_through_its_colour_codes() {
    // The real gitleaks colours its log even into a pipe: "ESC[1m1 commits
    // scanned.ESC[0m" is one commit, not a scan that said nothing.
    let root = scratch("in-colour");
    let repo = source(&root);
    let bin = fake_tools_saying(&root, "\\033[1m1 commits scanned.\\033[0m");
    let out = root.join("out");
    let ran = run_with_tools(&repo, &bin, &out);
    assert!(ran.status.success(), "{}", said(&ran));
    let _ = std::fs::remove_dir_all(&root);
}

// ── the public scan judges the exported commit, in the clone ─────────────

#[test]
fn a_red_public_scan_of_the_clone_stops_the_script() {
    let root = scratch("scan-red");
    let repo = source(&root);
    let bin = fake_tools_scanning(&root, 1);
    let out = root.join("out");
    let ran = run_with_tools(&repo, &bin, &out);
    assert!(
        !ran.status.success(),
        "a red public scan passed:\n{}",
        said(&ran)
    );
    assert!(
        said(&ran).contains("just public-scan in the clone failed."),
        "{}",
        said(&ran)
    );
    assert!(!said(&ran).contains("done:"), "{}", said(&ran));
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_green_public_scan_of_the_clone_reaches_done() {
    let root = scratch("scan-green");
    let repo = source(&root);
    let bin = fake_tools_scanning(&root, 0);
    let out = root.join("out");
    let ran = run_with_tools(&repo, &bin, &out);
    assert!(ran.status.success(), "{}", said(&ran));
    // It ran in the clone, on its HEAD, with the terms file it was given.
    let clone = out.join("clone").canonicalize().expect("the clone");
    let terms = bin.join("terms.txt");
    assert!(
        said(&ran).contains(&format!(
            "public-scan stand-in: rev HEAD in {} with {}",
            clone.display(),
            terms.display()
        )),
        "{}",
        said(&ran)
    );
    assert!(
        said(&ran).contains("4/4 just public-scan"),
        "{}",
        said(&ran)
    );
    assert!(said(&ran).contains("done:"), "{}", said(&ran));
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn the_real_run_asks_for_the_terms_file_before_anything_is_written() {
    let root = scratch("no-terms");
    let repo = source(&root);
    let bin = fake_tools_scanning(&root, 0);
    let out = root.join("out");
    let mut command = clean("bash");
    command
        .env_remove("GIT_CONFIG_NOSYSTEM")
        .env_remove("GIT_CONFIG_GLOBAL")
        .env_remove("XLARGE_FRESH_HISTORY_EXPORT_ONLY")
        .env_remove("XLARGE_PUBLIC_SCAN_TERMS")
        .env(
            "PATH",
            format!(
                "{}:{}",
                bin.display(),
                std::env::var("PATH").unwrap_or_default()
            ),
        )
        .arg(script())
        .arg(TAG)
        .arg(&out)
        .current_dir(&repo);
    let ran = command.output().expect("the script runs");
    assert!(!ran.status.success(), "{}", said(&ran));
    assert!(
        said(&ran).contains("XLARGE_PUBLIC_SCAN_TERMS is not set"),
        "{}",
        said(&ran)
    );
    assert!(!out.exists());
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn export_only_skips_the_public_scan_and_says_so() {
    let root = scratch("scan-skipped");
    let repo = source(&root);
    let out = root.join("out");
    let ran = run(&repo, &[Path::new(TAG), &out], &[]);
    assert!(ran.status.success(), "{}", said(&ran));
    assert!(
        said(&ran).contains("4/4 just public-scan skipped (XLARGE_FRESH_HISTORY_EXPORT_ONLY=1)"),
        "{}",
        said(&ran)
    );
    let _ = std::fs::remove_dir_all(&root);
}
