//! The public scan (spec 209 task 1): each kind is found where it is meant,
//! and not in the look-alikes the tree is full of; the allow list refuses an
//! entry that does not say why; and the repository's own allow list reads.

use std::path::Path;

use xlarge_release::public_scan::{
    Kind, judge, kinds_in, own_list_folder, parse_allow, parse_lists, parse_terms, scan_file,
};

fn kinds(line: &str) -> Vec<Kind> {
    kinds_in(line, &[])
}

/// A made-up access key id, put together at run time so the secret scan
/// that guards every commit does not read this file as holding one.
fn fake_key() -> String {
    ["AKIA", "ABCDEFGHIJKLMNOP"].concat()
}

#[test]
fn an_access_key_is_found_whole_and_only_whole() {
    assert_eq!(kinds(&format!("key = {}", fake_key())), vec![Kind::Account]);
    assert!(kinds(&format!("an {}Q that runs on", fake_key())).is_empty());
}

#[test]
fn each_kind_is_found() {
    let cases: [(&str, Kind); 13] = [
        ("see brain/02-research/notes.md", Kind::Vault),
        ("brain/", Kind::Vault),
        ("cloned into .references/upstream", Kind::References),
        ("ssh yerly-box-xlarge ps", Kind::Host),
        ("ssh -f yerly-tunnel-xlarge", Kind::Host),
        ("image: ghcr.io/yerlytech/xlarge-server:abc", Kind::Host),
        ("role = arn:aws:iam::123456789012:role/x", Kind::Account),
        ("a decision from Ahmet Yilmaz", Kind::Person),
        (concat!("/", "Users", "/someone/projects"), Kind::Person),
        ("Ataturk Caddesi No: 5", Kind::Address),
        ("see .ai-backbone/core.just", Kind::Backbone),
        ("the skill in .claude/skills/x", Kind::Backbone),
        ("`.agents` and .junie", Kind::Backbone),
    ];
    for (line, kind) in cases {
        assert_eq!(kinds(line), vec![kind], "{line:?}");
    }
}

#[test]
fn look_alikes_are_not_hits() {
    for line in [
        "let brain = xbrain/2;",
        "the .brain/ folder of another tool",
        "self.references.len()",
        "    .references()",
        "the box is yerly-tech",
        "ghcr.io/someone-else/image",
        "AKIAshort",
        "warn: a thing; barn:door",
        "Ahmet alone is a first name",
        "Ahmet ve the rest",
        "format!(\"/Users/{}\", user) and /Users/Shared",
        "the sokak of a song",
        "\"partners.field.street\" = \"Sokak\"",
        "Sokak alone opens a sentence",
        "Ahmet Bey writes again",
        "Ahmet Yi is too short a surname",
        "self.claude.reply and docs.claude.com",
        "my.agents_list and .agentsx",
        concat!("/", "home", "/xlarge/files"),
    ] {
        assert!(kinds(line).is_empty(), "{line:?} gave {:?}", kinds(line));
    }
}

/// An internal id put together at run time from pieces, so this file names
/// none and the scan of this very repository stays clean.
fn id_line(pieces: &[&str]) -> String {
    pieces.concat()
}

#[test]
fn an_internal_audit_review_or_decision_id_is_found() {
    for line in [
        id_line(&[
            "the account a supplier is paid into (aud",
            "it AC, fin",
            "ding 5).",
        ]),
        id_line(&["a shelf (aud", "it AH, fin", "ding 2)"]),
        id_line(&["see aud", "it AC"]),
        id_line(&["Aud", "it AB, fin", "ding 2: a run's PDF"]),
        id_line(&["2026-12-08, aud", "it Z2 finding 4: the partner"]),
        id_line(&["the guard (aud", "it J, 2026-12-04)"]),
        id_line(&["//! A", "C, fin", "ding 4)."]),
        id_line(&["enterprise runs only hosted (P", "M-19)"]),
        id_line(&["the company's P", "F-3"]),
        id_line(&["the content policy (supply rev", "iew S-03)"]),
    ] {
        assert_eq!(kinds(&line), vec![Kind::AuditId], "{line:?}");
    }
}

#[test]
fn the_audit_chain_and_its_keys_are_not_an_internal_id() {
    for line in [
        "audit.action.partners.get",
        "\"audit.action.stock.transfer\" = \"Transfer\"",
        "every change lands in the audit chain",
        "an audited record and its audit trail",
        "Audit log of the workspace",
        "DEFINE FIELD OVERWRITE audit ON audit_answer TYPE record<internal_audit>;",
        "WHERE audit IS NONE AND audit IN $rows",
        "the audit ABC of a stranger",
        "security review 2026-11-27, finding 3",
        "PM-alone and PF-x and XPM-19 and PMS-2",
        "a review of the code",
        "Audit AB12 is not one letter and a digit",
    ] {
        assert!(kinds(line).is_empty(), "{line:?} gave {:?}", kinds(line));
    }
}

#[test]
fn one_line_can_name_several_kinds_each_once() {
    assert_eq!(
        kinds("brain/x and brain/y and .references/z"),
        vec![Kind::Vault, Kind::References]
    );
}

#[test]
fn a_path_is_a_hit_at_line_zero() {
    let hits = scan_file(".references/README.md", "nothing here\n", &[]);
    assert_eq!(hits.len(), 1);
    assert_eq!((hits[0].kind, hits[0].line), (Kind::References, 0));
    let hits = scan_file("docs/a.md", "one\nsee brain/x\n", &[]);
    assert_eq!((hits[0].kind, hits[0].line), (Kind::Vault, 2));
}

#[test]
fn private_terms_are_whole_words_in_any_case() {
    let terms =
        parse_terms("# my own\nperson Quillfeather\naddress Elmgrove Lane\n").expect("terms");
    assert_eq!(terms.len(), 2);
    assert_eq!(
        kinds_in("signed by QUILLFEATHER", &terms),
        vec![Kind::Person]
    );
    assert_eq!(kinds_in("12 elmgrove lane", &terms), vec![Kind::Address]);
    assert!(kinds_in("Quillfeathers plural", &terms).is_empty());
    assert!(parse_terms("nobody Quillfeather").is_err());
    assert!(parse_terms("person").is_err());
}

#[test]
fn the_allow_list_says_why_or_is_refused() {
    let good = r#"
[[allow]]
kind = "vault"
path = ".gitignore"
reason = "The ignore rule is what keeps the vault out of a commit."
"#;
    assert_eq!(parse_allow(good).expect("good").len(), 1);
    for bad in [
        "[[allow]]\nkind = \"vault\"\npath = \".gitignore\"\nreason = \"\"\n",
        "[[allow]]\nkind = \"vault\"\npath = \".gitignore\"\n",
        "[[allow]]\nkind = \"nobody\"\npath = \"a\"\nreason = \"a long enough reason\"\n",
        "[[allow]]\nkind = \"vault\"\npath = \"\"\nreason = \"a long enough reason\"\n",
        "[[allow]]\nkind = \"vault\"\npath = \"a\"\ncontains = \" \"\nreason = \"a long enough reason\"\n",
        "[[allow]]\nkind = \"vault\"\npath = \"a\"\nreason = \"a long enough reason\"\nwhy = \"typo\"\n",
    ] {
        assert!(parse_allow(bad).is_err(), "{bad:?} was accepted");
    }
}

#[test]
fn judge_splits_by_kind_path_folder_and_text() {
    let allow = parse_allow(
        r#"
[[allow]]
kind = "vault"
path = "docs/sub/a.md"
contains = "keep"
reason = "Test: an exact file, narrowed to one text."

[[allow]]
kind = "host"
path = "deploy/a.yml"
reason = "Test: an exact file, every line of its kind."

[[allow]]
kind = "person"
path = "src/x.rs"
reason = "Test: covers nothing, so it is reported unused."
"#,
    )
    .expect("allow");
    let anywhere = parse_allow(
        "[[allow]]\nkind = \"person\"\npath = \"*\"\ncontains = \"Ali Veli\"\nreason = \"Test: a placeholder name, in any file.\"\n",
    )
    .expect("anywhere");
    let first = judge(
        scan_file("x/y.rs", "Ali Veli\nAli Gercek\n", &[]),
        &anywhere,
    );
    assert_eq!((first.open.len(), first.allowed.len()), (2, 0));
    assert_eq!(first.needs_review.len(), 1);
    let sum = first.needs_review[0].actual.clone();
    let anywhere = parse_allow(&format!(
        "[[allow]]\nkind = \"person\"\npath = \"*\"\ncontains = \"Ali Veli\"\nsha256 = \"{sum}\"\nreason = \"Test: a placeholder name, in any file.\"\n"
    ))
    .expect("anywhere");
    let report = judge(
        scan_file("x/y.rs", "Ali Veli\nAli Gercek\n", &[]),
        &anywhere,
    );
    assert_eq!((report.open.len(), report.allowed.len()), (1, 1));
    assert!(
        parse_allow(
            "[[allow]]\nkind = \"person\"\npath = \"*\"\nreason = \"every file, no text\"\n"
        )
        .is_err(),
        "`*` without `contains` is refused"
    );

    let mut hits = scan_file("docs/sub/a.md", "keep brain/x\ndrop brain/y\n", &[]);
    hits.extend(scan_file(
        "deploy/a.yml",
        "ssh yerly-box-a\nsee brain/z\n",
        &[],
    ));
    let report = judge(hits, &allow);
    let open: Vec<(&str, usize)> = report
        .open
        .iter()
        .map(|h| (h.path.as_str(), h.line))
        .collect();
    assert_eq!(open, vec![("docs/sub/a.md", 2), ("deploy/a.yml", 2)]);
    assert_eq!(report.allowed.len(), 2);
    assert_eq!(report.unused, vec![2]);
    let counts = report.by_kind();
    assert_eq!(counts[&Kind::Vault], (2, 1));
    assert_eq!(counts[&Kind::Host], (0, 1));
    assert_eq!(counts.len(), Kind::ALL.len());
}

#[test]
fn the_repositorys_allow_list_reads() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/public-scan-allow.toml");
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let allow = parse_allow(&text).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    assert!(
        !allow.is_empty(),
        "the scan's own files are at least allowed"
    );
}

// ── the release scan cannot pass blind (security review 2026-11-27) ───────

use std::path::PathBuf;
use std::process::{Command, Output};

const BIN: &str = env!("CARGO_BIN_EXE_public-scan");

/// A command with every GIT_* variable of this process removed, so a hook's
/// repository reaches no throwaway one.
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

fn scratch(name: &str) -> PathBuf {
    static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "xlarge-public-scan-{}-{n}-{name}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("scratch folder");
    dir
}

/// A throwaway repository with an empty allow list and one commit.
fn source(root: &Path) -> PathBuf {
    let repo = root.join("source");
    std::fs::create_dir_all(repo.join("docs")).expect("source folder");
    git(&repo, &["init", "-q"]);
    git(&repo, &["config", "user.name", "Somebody On This Machine"]);
    git(&repo, &["config", "user.email", "somebody@machine.example"]);
    std::fs::write(repo.join("README.md"), "the core\n").expect("write");
    std::fs::write(
        repo.join("docs/public-scan-allow.toml"),
        "# nothing allowed\n",
    )
    .expect("write");
    git(&repo, &["add", "."]);
    git(
        &repo,
        &["commit", "-q", "--no-verify", "-m", "the only one"],
    );
    repo
}

fn terms(root: &Path) -> PathBuf {
    let path = root.join("terms.txt");
    std::fs::write(&path, "person Quillfeather\naddress Elmgrove Lane\n").expect("terms");
    path
}

fn scan(repo: &Path, args: &[&str], set: &[(&str, &Path)]) -> Output {
    let mut command = clean(BIN);
    command
        .current_dir(repo)
        .env_remove("XLARGE_PUBLIC_SCAN_TERMS")
        .args(args);
    for (name, value) in set {
        command.env(name, value);
    }
    command.output().expect("the scan runs")
}

fn said(out: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    )
}

#[test]
fn the_scan_stops_when_the_private_terms_are_missing_or_empty() {
    let root = scratch("no-terms");
    let repo = source(&root);

    let ran = scan(&repo, &["--rev", "HEAD"], &[]);
    assert!(!ran.status.success(), "a scan with no terms passed");
    assert!(
        said(&ran).contains("XLARGE_PUBLIC_SCAN_TERMS"),
        "{}",
        said(&ran)
    );
    assert!(!said(&ran).contains("public-scan: clean"), "{}", said(&ran));

    let empty = root.join("empty-terms.txt");
    std::fs::write(&empty, "# a name goes here when one is known\n").expect("write");
    let ran = scan(
        &repo,
        &["--rev", "HEAD"],
        &[("XLARGE_PUBLIC_SCAN_TERMS", empty.as_path())],
    );
    assert!(
        !ran.status.success(),
        "a scan with an empty terms file passed"
    );
    assert!(said(&ran).contains("holds no terms"), "{}", said(&ran));
    assert!(!said(&ran).contains("public-scan: clean"), "{}", said(&ran));

    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_name_typed_into_a_binary_is_found_by_its_content() {
    let root = scratch("binary");
    let repo = source(&root);
    std::fs::create_dir_all(repo.join("art")).expect("art");
    let mut png = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0\0\x01\0\0\0\x01\x08\x06\0\0\0".to_vec();
    png.extend_from_slice(b"\0\0\0\x0btEXt\0signed by Quillfeather\0");
    png.extend_from_slice(&[0xff, 0xfe, 0x00, 0x01]);
    std::fs::write(repo.join("art/sample.png"), &png).expect("png");
    git(&repo, &["add", "art/sample.png"]);
    git(&repo, &["commit", "-q", "--no-verify", "-m", "a sample"]);
    let terms = terms(&root);

    let ran = scan(
        &repo,
        &["--rev", "HEAD"],
        &[("XLARGE_PUBLIC_SCAN_TERMS", terms.as_path())],
    );
    assert!(!ran.status.success(), "the embedded name was not found");
    let out = said(&ran);
    assert!(out.contains("art/sample.png"), "{out}");
    assert!(
        out.contains("PNG image"),
        "the type was not reported: {out}"
    );
    assert!(out.contains("bytes"), "the size was not reported: {out}");
    assert!(out.contains("Quillfeather"), "{out}");

    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn the_scan_reads_the_tag_not_the_working_tree() {
    let root = scratch("tag");
    let repo = source(&root);
    std::fs::write(repo.join("README.md"), "see brain/notes.md\n").expect("write");
    git(&repo, &["add", "README.md"]);
    git(
        &repo,
        &["commit", "-q", "--no-verify", "-m", "the tagged tree"],
    );
    git(&repo, &["tag", "v0.0.1-test"]);
    std::fs::write(repo.join("README.md"), "see .references/upstream\n").expect("write");
    git(&repo, &["add", "README.md"]);
    git(
        &repo,
        &["commit", "-q", "--no-verify", "-m", "after the tag"],
    );
    let terms = terms(&root);

    let ran = scan(
        &repo,
        &["--rev", "v0.0.1-test"],
        &[("XLARGE_PUBLIC_SCAN_TERMS", terms.as_path())],
    );
    assert!(!ran.status.success(), "the tag's line was not found");
    let out = said(&ran);
    assert!(out.contains("README.md"), "{out}");
    assert!(out.contains("brain/notes.md"), "{out}");
    assert!(
        !out.contains(".references"),
        "the scan read the working tree instead of the tag: {out}"
    );

    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_folder_entry_covers_only_the_lines_it_was_reviewed_against() {
    let text = "[[allow]]\nkind = \"vault\"\npath = \"docs/\"\n\
                reason = \"Test: the scan's own documents name the vault folder.\"\n";
    let unpinned = parse_allow(text).expect("the entry reads");
    let report = judge(scan_file("docs/a.md", "see brain/x\n", &[]), &unpinned);
    assert_eq!(
        report.open.len(),
        1,
        "an unpinned folder entry covered a hit"
    );
    assert_eq!(report.needs_review.len(), 1);
    assert_eq!(report.needs_review[0].expected, None);
    let digest = report.needs_review[0].actual.clone();

    let pinned_text = format!(
        "[[allow]]\nkind = \"vault\"\npath = \"docs/\"\nsha256 = \"{digest}\"\n\
         reason = \"Test: the scan's own documents name the vault folder.\"\n"
    );
    let pinned = parse_allow(&pinned_text).expect("the pinned entry reads");
    let report = judge(scan_file("docs/a.md", "see brain/x\n", &[]), &pinned);
    assert_eq!(report.allowed.len(), 1);
    assert!(report.needs_review.is_empty() && report.open.is_empty());
    // An unrelated line above does not ask for a new review.
    let report = judge(
        scan_file("docs/a.md", "an ordinary line\nsee brain/x\n", &[]),
        &pinned,
    );
    assert!(report.is_clean(), "{report:?}");
    // A line added later changes the digest and is not covered.
    let report = judge(
        scan_file("docs/a.md", "see brain/x\nsee brain/new\n", &[]),
        &pinned,
    );
    assert_eq!(
        report.open.len(),
        2,
        "a changed entry covers none of its lines until it is reviewed"
    );
    assert_eq!(report.needs_review.len(), 1);

    let bad = "[[allow]]\nkind = \"vault\"\npath = \"docs/\"\nsha256 = \"abc\"\n\
               reason = \"Test: the digest is not SHA-256.\"\n";
    assert!(parse_allow(bad).is_err(), "a short digest was accepted");
}

/// One entry for a made-up name, pinned to `sum`.
fn named(path: &str, sum: &str) -> String {
    format!(
        "[[allow]]\nkind = \"person\"\npath = \"{path}\"\ncontains = \"Ali Veli\"\n\
         sha256 = \"{sum}\"\nreason = \"Test: a placeholder name.\"\n"
    )
}

#[test]
fn a_folder_with_its_own_list_is_judged_by_that_list_alone() {
    let public = || scan_file("src/a.rs", "Ali Veli\n", &[]);
    let private = || scan_file("notes/a.md", "Ali Veli again\n", &[]);
    let main = named(
        "*",
        &xlarge_release::public_scan::reviewed_digest(&public()),
    );
    let own = named(
        "notes/",
        &xlarge_release::public_scan::reviewed_digest(&private()),
    );
    let both = || public().into_iter().chain(private()).collect::<Vec<_>>();
    let notes = |text: &str| [("notes/".to_string(), text.to_string())];

    // One digest of the main list fits the tree with the folder and the tree
    // without it, where the folder's list is gone too.
    let with = parse_lists(&main, &notes(&own)).expect("both lists read");
    let report = judge(both(), &with);
    assert!(report.is_clean() && report.unused.is_empty(), "{report:?}");
    let without = parse_lists(&main, &[]).expect("the main list reads");
    assert!(judge(public(), &without).is_clean());

    // A line the folder's list does not cover is open, although the main
    // list allows that name everywhere.
    let empty = parse_lists(&main, &notes("# nothing allowed\n")).expect("lists");
    let report = judge(both(), &empty);
    assert_eq!(report.open.len(), 1, "{report:?}");
    assert_eq!(report.open[0].path, "notes/a.md");

    // Both lists still fail when their reviewed lines change.
    for path in ["src/b.rs", "notes/b.md"] {
        let mut hits = both();
        hits.extend(scan_file(path, "Ali Veli, a new line\n", &[]));
        let report = judge(hits, &with);
        assert_eq!(report.needs_review.len(), 1, "{path}: {report:?}");
        assert!(!report.is_clean(), "{path}");
    }

    // A folder's list allows nothing outside its folder.
    for path in ["*", "src/", "src/a.rs", "notes"] {
        let outside = named(path, &"0".repeat(64));
        assert!(parse_lists(&main, &notes(&outside)).is_err(), "{path}");
    }
}

#[test]
fn an_own_list_is_known_by_its_name_and_the_main_one_is_not_one() {
    let main = "docs/public-scan-allow.toml";
    assert_eq!(own_list_folder(main, main), None);
    assert_eq!(own_list_folder("public-scan-allow.toml", main), None);
    assert_eq!(
        own_list_folder("notes/my-public-scan-allow.toml", main),
        None
    );
    assert_eq!(
        own_list_folder("docs/notes/public-scan-allow.toml", main),
        Some("docs/notes/")
    );
}

#[test]
fn the_scan_finds_a_folders_own_list_in_the_commit() {
    let root = scratch("own-list");
    let repo = source(&root);
    let terms = terms(&root);
    std::fs::create_dir_all(repo.join("docs/notes")).expect("notes");
    std::fs::write(repo.join("docs/notes/a.md"), "see brain/x\n").expect("write");
    let commit = || {
        git(&repo, &["add", "."]);
        git(&repo, &["commit", "-q", "--no-verify", "-m", "notes"]);
        scan(&repo, &[], &[("XLARGE_PUBLIC_SCAN_TERMS", terms.as_path())])
    };
    let ran = commit();
    assert_eq!(ran.status.code(), Some(1), "{}", said(&ran));
    std::fs::write(
        repo.join("docs/notes/public-scan-allow.toml"),
        "[[allow]]\nkind = \"vault\"\npath = \"docs/notes/a.md\"\n\
         reason = \"Test: a note that is not published.\"\n",
    )
    .expect("write");
    let ran = commit();
    assert!(ran.status.success(), "{}", said(&ran));
    assert!(
        said(&ran).contains("docs/notes/: judged by its own allow list alone"),
        "{}",
        said(&ran)
    );
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn the_repositorys_folder_entries_carry_their_reviewed_digest() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/public-scan-allow.toml");
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let allow = parse_allow(&text).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    for (index, entry) in allow.iter().enumerate() {
        if entry.is_wide() {
            assert!(
                entry.sha256.is_some(),
                "entry {} ({} in {}) has no sha256; a folder entry cannot cover future lines",
                index + 1,
                entry.kind,
                entry.path
            );
        }
    }
}
