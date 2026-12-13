//! Backup then restore on a throwaway stack, when Docker is on this machine.
//!
//! The image is one this machine already has. The test tags it locally, builds
//! a stand-in `xlarge` into a new image, and never pulls. CI without that
//! image skips this file's test; the in-process round trip in `backup` still
//! runs. A clean Debian 13 VM with the real server, a certificate and sign-in
//! is the owner's walk (spec 147).

use std::path::PathBuf;
use std::process::Command;
use std::time::Duration;

use xlarge_harbor::backup::{self, BackupPlan, BackupRequest, RestorePlan};
use xlarge_harbor::docker::CliDocker;
use xlarge_harbor::fake::{FakeSystem, at};

/// The server image this test wraps, named by `XLARGE_HARBOR_TEST_IMAGE`
/// (`name:tag` of an image already on this machine). It is not fetched. A
/// machine without it, or with the variable unset, skips the test.
fn server_image() -> Option<String> {
    std::env::var("XLARGE_HARBOR_TEST_IMAGE")
        .ok()
        .filter(|image| !image.trim().is_empty())
}

const STAND_IN: &str = r#"#!/bin/sh
set -eu
store=/tmp/xlarge-workspace-db
mkdir -p /tmp /srv/xlarge/files
gone=/tmp/xlarge-workspace-deleted
action=""
over=""
out=""
file=""
prev=""
for arg in "$@"; do
  case "$prev" in
    --out) out=$arg ;;
    --file) file=$arg ;;
  esac
  case "$arg" in
    export|import|delete|list|restore-check|end-sessions) action=$arg ;;
    --over-deleted) over=yes ;;
  esac
  prev=$arg
done
case "$action" in
  export)
    mkdir -p "$(dirname "$out")"
    if [ -f "$store" ]; then cp "$store" "$out"; else printf '' > "$out"; fi
    ;;
  delete) rm -f "$store"; touch "$gone" ;;
  import)
    if [ ! -f "$gone" ] || [ -z "$over" ]; then echo tenant.exists >&2; exit 1; fi
    rm "$gone"
    cp "$file" "$store"
    ;;
  list) if [ -f "$gone" ]; then echo "acme deleted"; else echo "acme active"; fi ;;
  restore-check) test -s "$file" ;;
  end-sessions) ;;
  *) echo "unknown: $*" >&2; exit 1 ;;
esac
"#;

struct Throwaway {
    dir: PathBuf,
    image: String,
    base: String,
    started: bool,
}

impl Throwaway {
    fn start() -> Result<Self, String> {
        let id = std::process::id();
        let dir = std::env::temp_dir().join(format!("xlarge-throwaway-{id}"));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).map_err(|error| error.to_string())?;
        let mut stack = Self {
            dir,
            image: format!("xlarge-ws-{id}:local"),
            base: format!("xlarge-base-{id}:local"),
            started: false,
        };
        stack.build()?;
        stack.up()?;
        stack.started = true;
        Ok(stack)
    }

    fn build(&self) -> Result<(), String> {
        let script = self.dir.join("xlarge-server");
        std::fs::write(&script, STAND_IN).map_err(|error| error.to_string())?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755))
                .map_err(|error| error.to_string())?;
        }
        std::fs::write(
            self.dir.join("Dockerfile"),
            format!(
                "FROM {}\nUSER 0\nCOPY xlarge-server /usr/local/bin/xlarge-server\nRUN chmod 0755 /usr/local/bin/xlarge-server\nENTRYPOINT [\"sleep\", \"infinity\"]\n",
                self.base
            ),
        )
        .map_err(|error| error.to_string())?;
        let source = server_image().ok_or("XLARGE_HARBOR_TEST_IMAGE is not set")?;
        docker(&["tag", &source, &self.base])?;
        let dir = self.dir.display().to_string();
        docker(&[
            "build",
            "--platform",
            "linux/amd64",
            "-t",
            &self.image,
            &dir,
        ])
    }

    fn up(&self) -> Result<(), String> {
        let compose = format!(
            "name: xlarge-ws-{}\nservices:\n  server:\n    image: {}\n    platform: linux/amd64\n    pull_policy: never\n",
            std::process::id(),
            self.image
        );
        std::fs::write(self.dir.join("compose.yml"), compose).map_err(|error| error.to_string())?;
        let file = self.compose_file();
        docker(&["compose", "-f", &file, "up", "-d", "--pull", "never"])
    }

    fn compose_file(&self) -> String {
        self.dir.join("compose.yml").display().to_string()
    }

    fn sh(&self, script: &str) -> Result<String, String> {
        let file = self.compose_file();
        let output = Command::new("docker")
            .args([
                "compose", "-f", &file, "exec", "-T", "server", "sh", "-c", script,
            ])
            .output()
            .map_err(|error| error.to_string())?;
        if output.status.success() {
            Ok(String::from_utf8_lossy(&output.stdout).into_owned())
        } else {
            Err(format!(
                "exec failed: {}",
                String::from_utf8_lossy(&output.stderr).trim()
            ))
        }
    }
}

impl Drop for Throwaway {
    fn drop(&mut self) {
        if self.started {
            let file = self.compose_file();
            let _ = docker(&["compose", "-f", &file, "down", "--remove-orphans"]);
        }
        let _ = docker(&["image", "remove", &self.image]);
        let _ = docker(&["image", "remove", &self.base]);
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn docker(args: &[&str]) -> Result<(), String> {
    let output = Command::new("docker")
        .args(args)
        .output()
        .map_err(|error| format!("could not run docker: {error}"))?;
    if output.status.success() {
        return Ok(());
    }
    Err(format!(
        "docker {} failed: {}",
        args.join(" "),
        String::from_utf8_lossy(&output.stderr).trim()
    ))
}

fn docker_can_run_the_local_image() -> bool {
    let Some(image) = server_image() else {
        return false;
    };
    let info = Command::new("docker").args(["info"]).output();
    let inspect = Command::new("docker")
        .args(["image", "inspect", &image])
        .output();
    matches!(info, Ok(output) if output.status.success())
        && matches!(inspect, Ok(output) if output.status.success())
}

/// Spec 147: backup then restore brings a workspace back, through the real
/// `docker compose` programs, on a stack that exists only for this test.
#[test]
fn a_throwaway_stack_backup_then_restore_brings_the_workspace_back() {
    if !docker_can_run_the_local_image() {
        eprintln!(
            "skipped: Docker is not running, or XLARGE_HARBOR_TEST_IMAGE does not name an image already on this machine. The in-process test still brings a workspace back. A clean Debian 13 VM stays with the owner."
        );
        return;
    }
    let stack = match Throwaway::start() {
        Ok(stack) => stack,
        Err(error)
            if error.contains(".docker/buildx") && error.contains("operation not permitted") =>
        {
            eprintln!(
                "skipped: docker buildx cannot write ~/.docker/buildx in this sandbox ({error})"
            );
            return;
        }
        Err(error) => panic!("the throwaway stack starts: {error}"),
    };
    stack
        .sh("mkdir -p /srv/xlarge/files; printf 'workspace-alpha\\n' > /tmp/xlarge-workspace-db; printf 'file-alpha\\n' > /srv/xlarge/files/note.txt")
        .expect("seed");

    let request = BackupRequest::new(stack.dir.clone(), stack.dir.join("backups"));
    let system = FakeSystem::default();
    let plan = BackupPlan::new(&request, &system).expect("plan");
    let taken = backup::backup(&plan, &CliDocker).expect("backup");
    let kept = request.backup_dir.join(&taken.id);
    assert_eq!(
        std::fs::read(kept.join("database.xlarge")).expect("export"),
        b"workspace-alpha\n"
    );
    assert_eq!(
        std::fs::read(kept.join("files").join("note.txt")).expect("file"),
        b"file-alpha\n"
    );

    stack
        .sh("printf 'workspace-beta\\n' > /tmp/xlarge-workspace-db; printf 'file-beta\\n' > /srv/xlarge/files/note.txt")
        .expect("change the workspace");

    let later = FakeSystem {
        clock: at(2026)
            .checked_add(Duration::from_secs(86_400))
            .expect("a day"),
        ..FakeSystem::default()
    };
    let restore_plan = RestorePlan::new(&request, &taken.id, &later).expect("plan");
    let restored = backup::restore(&restore_plan, &CliDocker, &later).expect("restore");
    assert_eq!(restored.from, taken.id);
    assert!(restored.healthy());

    let database = stack
        .sh("cat /tmp/xlarge-workspace-db")
        .expect("read export");
    let file = stack
        .sh("cat /srv/xlarge/files/note.txt")
        .expect("read file");
    assert_eq!(database, "workspace-alpha\n");
    assert_eq!(file, "file-alpha\n");
    let safety = request.backup_dir.join(&restored.safety);
    assert_eq!(
        std::fs::read(safety.join("database.xlarge")).expect("safety export"),
        b"workspace-beta\n"
    );
    assert_eq!(
        std::fs::read(safety.join("files").join("note.txt")).expect("safety file"),
        b"file-beta\n"
    );
}
