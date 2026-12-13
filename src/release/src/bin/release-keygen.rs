//! just release-keygen (spec 234, design 6): make one ML-DSA-87 release key
//! pair on this machine, offline. The secret is the PKCS#8 seed sealed with a
//! password (AES-256-GCM, PBKDF2); the public half is written beside it.
//!
//! Usage: release-keygen --out <folder outside any repository>
//! The password is read from standard input, twice, one line each; the recipe
//! asks for it without echo. Run it twice: once for the current key and once for the standby,
//! each to its own medium.
//!
//! Exit 0: the key pair is written. Exit 2: nothing usable was written.

use std::io::BufRead;
use std::path::PathBuf;
use std::process::ExitCode;

use xlarge_release::release_sign::keygen;

fn main() -> ExitCode {
    match run() {
        Ok(lines) => {
            for line in lines {
                println!("{line}");
            }
            ExitCode::SUCCESS
        }
        Err(message) => {
            eprintln!("release-keygen: {message}");
            ExitCode::from(2)
        }
    }
}

fn run() -> Result<Vec<String>, String> {
    let mut args = std::env::args().skip(1);
    let mut out: Option<PathBuf> = None;
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--out" => out = Some(PathBuf::from(args.next().ok_or("--out wants a folder")?)),
            other => return Err(format!("unknown argument {other:?}")),
        }
    }
    let out = out.ok_or("--out <folder> is needed: an offline medium, outside any repository")?;
    let stdin = std::io::stdin();
    let mut lines = stdin.lock().lines();
    let mut next = || -> Result<String, String> {
        lines
            .next()
            .ok_or("the password was not given on standard input")?
            .map_err(|error| error.to_string())
    };
    let password = next()?;
    if next()? != password {
        return Err("the two passwords differ; nothing was written".into());
    }
    let made = keygen(&out, &password)?;
    Ok(vec![
        format!("sealed secret: {}", made.sealed.display()),
        format!("public key:    {}", made.public.display()),
        format!("key id:        {}", made.key_id),
        "Write the public key's line into RELEASE_MLDSA_PUBLIC_KEY (the current key) or RELEASE_MLDSA_STANDBY_PUBLIC_KEY (the standby) in src/harbor/src/update.rs; the current one also into deploy/get/xlarge.mldsa.pub. Copy the sealed secret to a second offline medium; never to the one the Ed25519 secret is on.".to_string(),
    ])
}
