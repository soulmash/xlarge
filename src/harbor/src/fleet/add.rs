//! Adding a server: the names and hosts it accepts, and the signed copy of
//! Harbor to a server that has none.

use super::*;

/// A name that can be a fleet key: the same safe set an SSH argument uses.
pub fn check_name(name: &str) -> Result<(), Error> {
    transport::check_argument(name).map_err(|_| {
        Error::Usage(format!(
            "the server's name is empty or has a character that is not usable: {name}"
        ))
    })
}

/// An SSH destination: not an option, and no colon, because `scp` reads
/// `host:path` and a port belongs in `~/.ssh/config`.
pub fn check_host(host: &str) -> Result<(), Error> {
    if host.is_empty() || host.starts_with('-') || host.len() > 128 {
        return Err(Error::Usage(
            "the host is missing, too long, or it looks like an option".into(),
        ));
    }
    if !host.chars().all(|character| {
        matches!(
            character,
            'A'..='Z' | 'a'..='z' | '0'..='9' | '.' | '_' | '-' | '@'
        )
    }) {
        return Err(Error::Usage(format!(
            "the host is not an SSH destination: {host}"
        )));
    }
    Ok(())
}

/// The bytes `scp` would send, and the two signatures spec 234 checks.
pub struct SignedBinary {
    /// The release binary.
    pub bytes: Vec<u8>,
    /// The detached signatures, `.sig` and `.mldsa`, as their file text.
    pub signatures: Signatures,
    /// The public keys the signatures are checked against.
    pub keys: ReleaseKeys,
}

/// What `fleet add` did. The file is changed only for [`AddResult::Added`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AddResult {
    /// The server is in the file, at this Harbor version.
    Added {
        /// The remote `harbor` field.
        version: String,
    },
    /// Harbor is not on the server. Nothing was copied.
    Offer,
}

/// Place bytes on a server. The real one is [`ScpCopy`]; a test records them.
pub trait RemoteCopy {
    /// Send `bytes` to `remote_path` on `host`.
    fn send(&self, host: &str, remote_path: &str, bytes: &[u8]) -> Result<(), Error>;
}

/// Copy a signed Harbor. Both signatures are checked by
/// [`signature::verify_release`] before anything is sent, so a binary that does
/// not verify never leaves the laptop. The `.sig` and the `.mldsa` are copied
/// beside the binary so the server holds the same check.
pub fn place_signed(host: &str, binary: &SignedBinary, copy: &dyn RemoteCopy) -> Result<(), Error> {
    signature::verify_release(&binary.bytes, &binary.signatures, &binary.keys)?;
    for side in signature::REQUIRED_SIDES {
        let text = binary.signatures.of(side).unwrap_or_default();
        copy.send(
            host,
            &format!("{REMOTE_HARBOR}{}", side.suffix()),
            text.as_bytes(),
        )?;
    }
    copy.send(host, REMOTE_HARBOR, &binary.bytes)?;
    Ok(())
}

/// The `scp` argument vector. Words, never one shell string, with the same
/// three guards as [`crate::ssh_argv`].
pub fn scp_argv(host: &str, local: &Path, remote: &str) -> Result<Vec<String>, Error> {
    check_host(host)?;
    if remote.is_empty() || remote.starts_with('-') || remote.contains(' ') || remote.contains(';')
    {
        return Err(Error::Usage("the remote path is not usable".into()));
    }
    let local_text = local.to_str().ok_or_else(|| {
        Error::Usage("the local path of the binary is not unicode, so scp cannot take it".into())
    })?;
    Ok(vec![
        "scp".to_string(),
        "-o".to_string(),
        "BatchMode=yes".to_string(),
        "-o".to_string(),
        "StrictHostKeyChecking=yes".to_string(),
        "-o".to_string(),
        "ConnectTimeout=10".to_string(),
        "--".to_string(),
        local_text.to_string(),
        format!("{host}:{remote}"),
    ])
}

/// `scp` from an argument vector, through [`Program`].
pub struct ScpCopy<P = transport::SystemProgram> {
    program: P,
}

impl ScpCopy<transport::SystemProgram> {
    /// The `scp` binary on `PATH`.
    pub fn new() -> Self {
        Self {
            program: transport::SystemProgram,
        }
    }
}

impl<P> ScpCopy<P> {
    /// The same copy, started by `program` instead of the system binary.
    pub fn with_program(program: P) -> Self {
        Self { program }
    }
}

impl Default for ScpCopy<transport::SystemProgram> {
    fn default() -> Self {
        Self::new()
    }
}

impl<P: Program> RemoteCopy for ScpCopy<P> {
    fn send(&self, host: &str, remote_path: &str, bytes: &[u8]) -> Result<(), Error> {
        let dir = std::env::temp_dir().join(format!("xlarge-fleet-{}", std::process::id()));
        std::fs::create_dir_all(&dir).map_err(|source| Error::Io {
            path: dir.clone(),
            source,
        })?;
        let file_name = remote_path.rsplit('/').next().unwrap_or("xlarge");
        let local = dir.join(format!(
            "{}-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|duration| duration.as_nanos())
                .unwrap_or(0),
            file_name
        ));
        std::fs::write(&local, bytes).map_err(|source| Error::Io {
            path: local.clone(),
            source,
        })?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = if remote_path.ends_with(".sig") || remote_path.ends_with(".mldsa") {
                0o644
            } else {
                0o755
            };
            std::fs::set_permissions(&local, std::fs::Permissions::from_mode(mode)).map_err(
                |source| Error::Io {
                    path: local.clone(),
                    source,
                },
            )?;
        }
        let argv = scp_argv(host, &local, remote_path)?;
        let output = self
            .program
            .output(&argv)
            .map_err(|error| Error::Ssh(format!("could not run scp to {host}: {error}")))?;
        // The temp file is ours. A failed delete does not change whether the
        // bytes reached the server.
        drop(std::fs::remove_file(&local));
        if output.status.success() {
            Ok(())
        } else {
            let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
            let detail = if stderr.is_empty() {
                format!("{host}: scp ended with {}", output.status)
            } else {
                format!("{host}: scp: {stderr}")
            };
            Err(Error::Ssh(detail))
        }
    }
}

/// Remember `name` at `host` after the connection and the remote version have
/// been read. `binary` is called only when Harbor is missing and `yes` is set.
pub fn add_server(
    file: &mut FleetFile,
    name: &str,
    host: &str,
    yes: bool,
    transport: &dyn Transport,
    binary: &mut dyn FnMut() -> Result<SignedBinary, Error>,
    copy: &dyn RemoteCopy,
) -> Result<AddResult, Error> {
    check_name(name)?;
    check_host(host)?;
    if file.servers.iter().any(|server| server.name == name) {
        return Err(Error::Usage(format!("{name} is already in the fleet")));
    }
    match probe(transport)? {
        Probe::Present { version } => {
            file.servers.push(Server::new(name, host));
            Ok(AddResult::Added { version })
        }
        Probe::Missing if !yes => Ok(AddResult::Offer),
        Probe::Missing => {
            let signed = binary()?;
            place_signed(host, &signed, copy)?;
            match probe(transport)? {
                Probe::Present { version } => {
                    file.servers.push(Server::new(name, host));
                    Ok(AddResult::Added { version })
                }
                Probe::Missing => Err(Error::Ssh(format!(
                    "{host}: Harbor is still not there after the copy"
                ))),
            }
        }
    }
}

/// The sentence `fleet add` prints when Harbor is missing and nobody said yes.
pub fn offer_line(host: &str) -> String {
    format!("Harbor is not on {host}. Copy the signed release binary there? Run again with --yes")
}

/// The sentence `fleet add` prints when the server is now in the file.
pub fn added_line(name: &str, host: &str, version: &str) -> String {
    format!("added {name} ({host}), Harbor {version}")
}

/// The running Harbor and the `.sig` and `.mldsa` beside it.
///
/// A side with no key is refused before the file is read. This build cannot
/// check a signature, so it must not place a binary (the same rule as an
/// update).
pub fn signed_beside(exe: &Path, keys: &ReleaseKeys) -> Result<SignedBinary, Error> {
    if keys.is_empty() {
        return Err(Error::Signature(
            "this build carries no release key, so it cannot copy Harbor".into(),
        ));
    }
    let bytes = std::fs::read(exe).map_err(|source| Error::Io {
        path: exe.to_path_buf(),
        source,
    })?;
    Ok(SignedBinary {
        bytes,
        signatures: Signatures::beside(exe),
        keys: keys.clone(),
    })
}

enum Probe {
    Present { version: String },
    Missing,
}

fn probe(transport: &dyn Transport) -> Result<Probe, Error> {
    match transport.run("status", &[]) {
        Ok(value) => {
            let version = value
                .get("harbor")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            if version.is_empty() {
                return Err(Error::Usage(
                    "the remote status has no harbor version".into(),
                ));
            }
            Ok(Probe::Present { version })
        }
        Err(error) if harbor_missing(&error) => Ok(Probe::Missing),
        Err(error) => Err(error),
    }
}

/// `xlarge` is not on the server. A connection that never opened is not this.
fn harbor_missing(error: &Error) -> bool {
    let Error::Ssh(detail) = error else {
        return false;
    };
    let lower = detail.to_ascii_lowercase();
    lower.contains("xlarge")
        && (lower.contains("command not found") || lower.contains(": not found"))
}
