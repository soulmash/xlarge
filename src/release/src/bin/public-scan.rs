//! `just public-scan` (spec 209): every line of a commit that names a private
//! place, and a non-zero exit while one is outside the allow list.
//!
//! Run from the repository's root. Reads a commit (`--rev`, `HEAD` by default,
//! or `--worktree` for the files on disk), the allow list
//! (`docs/public-scan-allow.toml`, or the path after `--allow`) and the private
//! terms named by `XLARGE_PUBLIC_SCAN_TERMS` (`<kind> <term>` per line). A
//! binary is read by its content too: its type and size are printed and its
//! printable strings are searched like lines. A folder of the tree that holds a
//! `public-scan-allow.toml` of its own is judged by that list alone.
//!
//! The terms are required and must hold at least one: the release scan never
//! says clean with nothing of the operator's own to look for. The release run
//! names the tag (`just public-scan v0.1.0`), so the tree that is exported is
//! the tree that was scanned.
//!
//! `--print-sums` prints the reviewed digest of each allow entry that covers
//! a hit, for a person to paste after looking at the lines. It never writes
//! the allow list itself.
//!
//! Exit 0: no open hit and no entry needing review. Exit 1: one of those.
//! Exit 2: the scan could not run.

use std::fs;
use std::process::{Command, ExitCode};

use xlarge_release::public_scan::{
    Hit, Report, judge, own_list_folder, parse_lists, parse_terms, read_revision, reviewed_digest,
    scan_bytes,
};

const ALLOW: &str = "docs/public-scan-allow.toml";

fn main() -> ExitCode {
    match run() {
        Ok(report) => {
            if report.is_clean() {
                ExitCode::SUCCESS
            } else {
                ExitCode::from(1)
            }
        }
        Err(message) => {
            eprintln!("public-scan: {message}");
            ExitCode::from(2)
        }
    }
}

fn run() -> Result<Report, String> {
    let mut args = std::env::args().skip(1);
    let mut allow_path: Option<String> = None;
    let mut revision: Option<String> = None;
    let mut worktree = false;
    let mut print_sums = false;
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--allow" => allow_path = Some(args.next().ok_or("--allow wants a path")?),
            "--rev" => revision = Some(args.next().ok_or("--rev wants a commit or tag")?),
            "--worktree" => worktree = true,
            "--print-sums" => print_sums = true,
            other => return Err(format!("unknown argument {other:?}")),
        }
    }
    if worktree && revision.is_some() {
        return Err("--worktree and --rev name two different trees; give one".into());
    }

    let terms_path = std::env::var_os("XLARGE_PUBLIC_SCAN_TERMS").ok_or(
        "XLARGE_PUBLIC_SCAN_TERMS is not set. The release scan needs the private terms file and will not say clean without it.",
    )?;
    let terms_text = fs::read_to_string(&terms_path).map_err(|e| {
        format!(
            "XLARGE_PUBLIC_SCAN_TERMS {}: {e}",
            terms_path.to_string_lossy()
        )
    })?;
    let terms = parse_terms(&terms_text).map_err(|e| {
        format!(
            "XLARGE_PUBLIC_SCAN_TERMS {}: {e}",
            terms_path.to_string_lossy()
        )
    })?;
    if terms.is_empty() {
        return Err(format!(
            "XLARGE_PUBLIC_SCAN_TERMS {} holds no terms; an empty list would let the scan say clean about nothing",
            terms_path.to_string_lossy()
        ));
    }

    let (files, revision) = if worktree {
        (read_worktree()?, None)
    } else {
        let rev = revision.unwrap_or_else(|| "HEAD".to_string());
        (read_revision(&rev)?, Some(rev))
    };

    let (allow_text, allow_from) = match &allow_path {
        Some(path) => (
            fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))?,
            path.clone(),
        ),
        None => match &revision {
            Some(rev) => {
                let bytes = files
                    .iter()
                    .find(|(path, _)| path == ALLOW)
                    .map(|(_, bytes)| bytes)
                    .ok_or_else(|| {
                        format!("{ALLOW} is not in {rev}; the commit cannot be judged")
                    })?;
                (
                    String::from_utf8_lossy(bytes).into_owned(),
                    format!("{ALLOW} at {rev}"),
                )
            }
            None => (
                fs::read_to_string(ALLOW).map_err(|e| format!("{ALLOW}: {e}"))?,
                ALLOW.to_string(),
            ),
        },
    };
    let own: Vec<(String, String)> = files
        .iter()
        .filter_map(|(path, bytes)| {
            let folder = own_list_folder(path, ALLOW)?;
            Some((
                folder.to_string(),
                String::from_utf8_lossy(bytes).into_owned(),
            ))
        })
        .collect();
    let allow = parse_lists(&allow_text, &own).map_err(|e| format!("{allow_from}: {e}"))?;

    let mut hits: Vec<Hit> = Vec::new();
    let mut files_seen = 0usize;
    let mut binaries: Vec<(String, &'static str, usize)> = Vec::new();
    for (path, bytes) in &files {
        files_seen += 1;
        let (found, binary) = scan_bytes(path, bytes, &terms);
        if let Some(kind) = binary {
            binaries.push((path.clone(), kind, bytes.len()));
        }
        hits.extend(found);
    }

    if let Some(rev) = &revision {
        println!("revision  {rev}");
    }
    for (folder, _) in &own {
        println!("own list  {folder}: judged by its own allow list alone");
    }
    for (path, kind, size) in &binaries {
        println!("binary    {path}: {kind}, {size} bytes, embedded text read");
    }

    if print_sums {
        for (index, entry) in allow.iter().enumerate() {
            let covered: Vec<&Hit> = hits.iter().filter(|hit| entry.covers(hit)).collect();
            if covered.is_empty() {
                continue;
            }
            println!("# entry {} ({}, {})", index + 1, entry.kind, entry.path);
            println!("sha256 = \"{}\"", reviewed_digest(covered));
        }
        return Ok(Report::default());
    }

    let report = judge(hits, &allow);
    for hit in &report.open {
        let mut text: String = hit.text.chars().take(140).collect();
        if text.len() < hit.text.len() {
            text.push('…');
        }
        println!(
            "{:<10} {}:{}: {}",
            hit.kind.name(),
            hit.path,
            hit.line,
            text
        );
    }
    for review in &report.needs_review {
        let entry = &allow[review.index];
        let what = match &review.expected {
            None => "has no sha256",
            Some(_) => "changed since it was reviewed",
        };
        println!(
            "needs-review entry {}: {} in {} {what}; look at the lines again and set sha256 = \"{}\"",
            review.index + 1,
            entry.kind,
            entry.path,
            review.actual
        );
    }
    println!();
    println!(
        "{files_seen} tracked files ({} binary), {} terms of your own",
        binaries.len(),
        terms.len()
    );
    println!("{:<10} {:>5} {:>8}", "kind", "open", "allowed");
    let counts = report.by_kind();
    for kind in xlarge_release::public_scan::Kind::ALL {
        let (open, allowed) = counts.get(&kind).copied().unwrap_or_default();
        println!("{:<10} {open:>5} {allowed:>8}", kind.name());
    }
    for index in &report.unused {
        let entry = &allow[*index];
        println!(
            "unused allow entry {}: {} in {} (nothing matches it now; remove it)",
            index + 1,
            entry.kind,
            entry.path
        );
    }
    if report.is_clean() {
        println!("public-scan: clean");
    } else {
        if !report.needs_review.is_empty() {
            println!(
                "public-scan: {} allow entr{} need a new look; the scan is not clean",
                report.needs_review.len(),
                if report.needs_review.len() == 1 {
                    "y"
                } else {
                    "ies"
                }
            );
        }
        if !report.open.is_empty() {
            println!(
                "public-scan: {} open hits; clear them, or allow one in {allow_path} with its reason",
                report.open.len(),
                allow_path = allow_from
            );
        }
    }
    Ok(report)
}

/// Every tracked file on disk, as `git ls-files` lists it.
fn read_worktree() -> Result<Vec<(String, Vec<u8>)>, String> {
    let listed = Command::new("git")
        .args(["ls-files", "-z"])
        .output()
        .map_err(|e| format!("git ls-files: {e}"))?;
    if !listed.status.success() {
        return Err("git ls-files failed: run this from the repository".into());
    }
    let mut files = Vec::new();
    for raw in listed
        .stdout
        .split(|byte| *byte == 0)
        .filter(|p| !p.is_empty())
    {
        let path = String::from_utf8_lossy(raw).into_owned();
        // A deleted but still listed file, a submodule: nothing to read.
        if let Ok(bytes) = fs::read(&path) {
            files.push((path, bytes));
        }
    }
    Ok(files)
}
