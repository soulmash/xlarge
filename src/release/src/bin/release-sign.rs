//! The ML-DSA-87 step of just release-sign (spec 234, design 6): sign each
//! artefact's exact bytes and write <artefact>.mldsa beside it, then check
//! both signatures of each artefact against the keys this tree carries, as an
//! update will. The recipe runs minisign for the .sig first.
//!
//! Usage: release-sign --key <sealed key> <artefact>...
//! The sealed key's password is read from standard input, one line.
//!
//! Exit 0: every artefact carries two signatures that hold. Exit 2: not.

use std::io::BufRead;
use std::path::PathBuf;
use std::process::ExitCode;

use xlarge_harbor::signature::ReleaseKeys;
use xlarge_release::release_sign::sign;

fn main() -> ExitCode {
    match run() {
        Ok(written) => {
            for path in written {
                println!("signed: {}", path.display());
            }
            ExitCode::SUCCESS
        }
        Err(message) => {
            eprintln!("release-sign: {message}");
            ExitCode::from(2)
        }
    }
}

fn run() -> Result<Vec<PathBuf>, String> {
    let mut args = std::env::args().skip(1);
    let mut key: Option<PathBuf> = None;
    let mut artefacts = Vec::new();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--key" => key = Some(PathBuf::from(args.next().ok_or("--key wants a file")?)),
            other if other.starts_with("--") => {
                return Err(format!("unknown argument {other:?}"));
            }
            artefact => artefacts.push(PathBuf::from(artefact)),
        }
    }
    let key = key.ok_or("--key <sealed ML-DSA-87 key> is needed")?;
    let password = std::io::stdin()
        .lock()
        .lines()
        .next()
        .ok_or("the password was not given on standard input")?
        .map_err(|error| error.to_string())?;
    sign(&key, &password, &artefacts, &ReleaseKeys::built_in())
}
