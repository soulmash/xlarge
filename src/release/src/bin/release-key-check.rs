//! just release-key-check: a revision must carry a
//! Minisign public key, and the get scripts must expect the same key beside
//! them, before v0.1.0 can be published.
//!
//! Run from the repository root. Reads a commit (--rev, HEAD by default), not
//! the working tree. It never reads, creates or asks for a secret key.
//!
//! Exit 0: the key is there, well formed, and the .pub file matches it.
//! Exit 2: the revision could not be read, or the key is refused.

use std::process::ExitCode;

use xlarge_release::release_key::check_revision;

fn main() -> ExitCode {
    match run() {
        Ok(line) => {
            println!("{line}");
            ExitCode::SUCCESS
        }
        Err(message) => {
            eprintln!("release-key-check: {message}");
            ExitCode::from(2)
        }
    }
}

fn run() -> Result<String, String> {
    let mut args = std::env::args().skip(1);
    let mut revision: Option<String> = None;
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--rev" => revision = Some(args.next().ok_or("--rev wants a commit or tag")?),
            other => return Err(format!("unknown argument {other:?}")),
        }
    }
    let revision = revision.unwrap_or_else(|| "HEAD".to_string());
    check_revision(&revision).map(|checked| checked.describe())
}
