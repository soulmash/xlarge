//! Harbor's own signed binary, and the weekly check that is off until asked
//! (spec 182, task 11).
//!
//! `self-update` verifies both signatures, Ed25519 and ML-DSA-87 (spec 234),
//! and only then renames the new binary into place. A bad or missing signature
//! on either side leaves the old file untouched.
//! The weekly schedule is not installed by `install`, and it is not turned
//! on without a yes. The get.yerly.tech scripts live in `deploy/get` and are
//! read here as text: a test never runs them and never calls a server.

use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::Error;
use crate::signature::{self, ReleaseKeys, Signatures};
use crate::system::System;

/// Replace `destination` with `candidate` after the signature verifies.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SelfUpdate {
    /// The binary that is running, or the file a test stands in for it.
    pub destination: PathBuf,
    /// The new bytes. Not written over `destination` until the signature holds.
    pub candidate: PathBuf,
    /// The two detached signatures, `.sig` and `.mldsa`, as their file text.
    pub signatures: Signatures,
    /// The public keys. A side with no key refuses the update.
    pub keys: ReleaseKeys,
}

/// What a self-update replaced.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Replaced {
    /// The binary that was replaced.
    pub path: PathBuf,
    /// How many bytes the new binary is.
    pub bytes: u64,
}

/// Verify, then rename. Both signatures are checked before the destination is
/// opened for writing.
pub fn self_update(request: &SelfUpdate) -> Result<Replaced, Error> {
    if request.keys.is_empty() {
        return Err(Error::Signature(
            "this build carries no release key, so it cannot replace its own binary".into(),
        ));
    }
    let bytes = std::fs::read(&request.candidate).map_err(|source| Error::Io {
        path: request.candidate.clone(),
        source,
    })?;
    signature::verify_release(&bytes, &request.signatures, &request.keys)?;
    let mut staging_name = request
        .destination
        .file_name()
        .map(|name| name.to_os_string())
        .unwrap_or_else(|| "xlarge".into());
    staging_name.push(".next");
    let staging = request.destination.with_file_name(staging_name);
    std::fs::write(&staging, &bytes).map_err(|source| Error::Io {
        path: staging.clone(),
        source,
    })?;
    if let Err(source) = std::fs::rename(&staging, &request.destination) {
        let _ = std::fs::remove_file(&staging);
        return Err(Error::Io {
            path: request.destination.clone(),
            source,
        });
    }
    Ok(Replaced {
        path: request.destination.clone(),
        bytes: bytes.len() as u64,
    })
}

/// Where a weekly update check is written. It is off until the person asks,
/// and the timer is started only with a yes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ScheduleHost {
    /// A systemd timer.
    Systemd,
    /// A launchd calendar interval.
    Launchd,
    /// Windows Task Scheduler, asked through `schtasks`.
    Windows,
    /// A cron line, printed and never turned on.
    Cron,
}

impl ScheduleHost {
    /// The word a report uses.
    pub fn code(self) -> &'static str {
        match self {
            ScheduleHost::Systemd => "systemd",
            ScheduleHost::Launchd => "launchd",
            ScheduleHost::Windows => "windows",
            ScheduleHost::Cron => "cron",
        }
    }
}

/// The weekly check, before it is written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpdateSchedule {
    /// The `xlarge` the timer runs.
    pub program: String,
    /// The manifest `update --check` reads. A path, not an address fetched here.
    pub manifest: String,
    /// The day and the time, as the person wrote them (`Sun 03:00`).
    pub window: String,
    /// Where the unit is written.
    pub unit_dir: PathBuf,
    /// Which host this machine is.
    pub host: ScheduleHost,
}

/// What the schedule left behind.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ScheduledUpdate {
    /// Which host it was written for.
    pub host: ScheduleHost,
    /// The files written. Empty for a printed cron line.
    pub files: Vec<PathBuf>,
    /// The unit's text, or the cron line.
    pub text: String,
    /// Whether the timer was turned on. Never true without a yes, and never
    /// for a cron line.
    pub enabled: bool,
}

/// The host this machine writes a schedule for. systemd wins where it runs
/// the services, including a Linux that also reports another name.
pub fn host_of(system: &dyn System) -> ScheduleHost {
    if system.has_systemd() {
        return ScheduleHost::Systemd;
    }
    match system.os().id.as_str() {
        "macos" | "darwin" => ScheduleHost::Launchd,
        "windows" => ScheduleHost::Windows,
        _ => ScheduleHost::Cron,
    }
}

/// Plan a weekly check. `weekly` is the only cadence. The window is a day and
/// `HH:MM`, such as `Sun 03:00`.
pub fn plan_update_schedule(
    program: &str,
    manifest: &str,
    cadence: &str,
    window: &str,
    unit_dir: &Path,
    system: &dyn System,
) -> Result<UpdateSchedule, Error> {
    if cadence != "weekly" {
        return Err(Error::Usage(
            "the update schedule is weekly, or it stays off".into(),
        ));
    }
    parse_window(window)?;
    if manifest.is_empty()
        || manifest.chars().any(|letter| {
            letter.is_control() || matches!(letter, '"' | '\'' | '`' | '$' | ';' | '|')
        })
    {
        return Err(Error::Usage(
            "the manifest is a file name the schedule can quote".into(),
        ));
    }
    Ok(UpdateSchedule {
        program: program.to_string(),
        manifest: manifest.to_string(),
        window: window.to_string(),
        unit_dir: unit_dir.to_path_buf(),
        host: host_of(system),
    })
}

/// Write the schedule. The files are written either way. The timer is turned
/// on only with `yes`.
pub fn write_update_schedule(
    plan: &UpdateSchedule,
    system: &dyn System,
    yes: bool,
) -> Result<ScheduledUpdate, Error> {
    let window = parse_window(&plan.window)?;
    let command = format!(
        "{} update --check --manifest \"{}\"",
        plan.program, plan.manifest
    );
    match plan.host {
        ScheduleHost::Cron => Ok(ScheduledUpdate {
            host: ScheduleHost::Cron,
            files: Vec::new(),
            text: format!("{} {command}", cron_time(&window)),
            enabled: false,
        }),
        ScheduleHost::Systemd => {
            let service = plan.unit_dir.join("xlarge-update.service");
            let timer = plan.unit_dir.join("xlarge-update.timer");
            let service_text = format!(
                "[Unit]\nDescription=Yerly XL update check (Harbor)\n\n[Service]\nType=oneshot\nExecStart={command}\n"
            );
            let timer_text = format!(
                "[Unit]\nDescription=Yerly XL weekly update check (Harbor)\n\n[Timer]\nOnCalendar={} *-*-* {:02}:{:02}:00\nPersistent=true\n\n[Install]\nWantedBy=timers.target\n",
                window.day, window.hour, window.minute
            );
            write_unit(&service, &service_text)?;
            write_unit(&timer, &timer_text)?;
            let mut enabled = false;
            if yes {
                system
                    .run("systemctl", &["daemon-reload"])
                    .map_err(Error::System)?;
                system
                    .run("systemctl", &["enable", "--now", "xlarge-update.timer"])
                    .map_err(Error::System)?;
                enabled = true;
            }
            Ok(ScheduledUpdate {
                host: ScheduleHost::Systemd,
                files: vec![service, timer],
                text: format!("{service_text}{timer_text}"),
                enabled,
            })
        }
        ScheduleHost::Launchd => {
            let path = plan.unit_dir.join("tech.yerly.xlarge.update.plist");
            let text = launchd_plist(&command, &window);
            write_unit(&path, &text)?;
            let mut enabled = false;
            if yes {
                system
                    .run(
                        "launchctl",
                        &["bootstrap", "system", &path.display().to_string()],
                    )
                    .map_err(Error::System)?;
                enabled = true;
            }
            Ok(ScheduledUpdate {
                host: ScheduleHost::Launchd,
                files: vec![path],
                text,
                enabled,
            })
        }
        ScheduleHost::Windows => {
            let path = plan.unit_dir.join("xlarge-update.xml");
            let text = format!(
                "schtasks /Create /TN \"Yerly XL update\" /SC WEEKLY /D {} /ST {:02}:{:02} /TR \"{command}\" /F\n",
                windows_day(window.day),
                window.hour,
                window.minute
            );
            write_unit(&path, &text)?;
            let mut enabled = false;
            if yes {
                system
                    .run(
                        "schtasks",
                        &[
                            "/Create",
                            "/TN",
                            "Yerly XL update",
                            "/SC",
                            "WEEKLY",
                            "/D",
                            windows_day(window.day),
                            "/ST",
                            &format!("{:02}:{:02}", window.hour, window.minute),
                            "/TR",
                            &command,
                            "/F",
                        ],
                    )
                    .map_err(Error::System)?;
                enabled = true;
            }
            Ok(ScheduledUpdate {
                host: ScheduleHost::Windows,
                files: vec![path],
                text,
                enabled,
            })
        }
    }
}

struct Window {
    day: &'static str,
    hour: u32,
    minute: u32,
}

fn parse_window(text: &str) -> Result<Window, Error> {
    let mut parts = text.split_whitespace();
    let day = parts
        .next()
        .ok_or_else(|| Error::Usage("the window is a day and a time, such as Sun 03:00".into()))?;
    let time = parts
        .next()
        .ok_or_else(|| Error::Usage("the window is a day and a time, such as Sun 03:00".into()))?;
    if parts.next().is_some() {
        return Err(Error::Usage(
            "the window is a day and a time, such as Sun 03:00".into(),
        ));
    }
    let day = match day.to_ascii_lowercase().as_str() {
        "sun" | "sunday" => "Sun",
        "mon" | "monday" => "Mon",
        "tue" | "tuesday" => "Tue",
        "wed" | "wednesday" => "Wed",
        "thu" | "thursday" => "Thu",
        "fri" | "friday" => "Fri",
        "sat" | "saturday" => "Sat",
        _ => {
            return Err(Error::Usage(
                "the window is a day and a time, such as Sun 03:00".into(),
            ));
        }
    };
    let Some((hour, minute)) = time.split_once(':') else {
        return Err(Error::Usage(
            "the window is a day and a time, such as Sun 03:00".into(),
        ));
    };
    let hour: u32 = hour
        .parse()
        .map_err(|_| Error::Usage("the window is a day and a time, such as Sun 03:00".into()))?;
    let minute: u32 = minute
        .parse()
        .map_err(|_| Error::Usage("the window is a day and a time, such as Sun 03:00".into()))?;
    if hour > 23 || minute > 59 {
        return Err(Error::Usage(
            "the window is a day and a time, such as Sun 03:00".into(),
        ));
    }
    Ok(Window { day, hour, minute })
}

fn cron_time(window: &Window) -> String {
    let day = match window.day {
        "Sun" => "0",
        "Mon" => "1",
        "Tue" => "2",
        "Wed" => "3",
        "Thu" => "4",
        "Fri" => "5",
        "Sat" => "6",
        _ => "0",
    };
    format!("{} {} * * {day}", window.minute, window.hour)
}

fn windows_day(day: &str) -> &'static str {
    match day {
        "Mon" => "MON",
        "Tue" => "TUE",
        "Wed" => "WED",
        "Thu" => "THU",
        "Fri" => "FRI",
        "Sat" => "SAT",
        _ => "SUN",
    }
}

fn launchd_plist(command: &str, window: &Window) -> String {
    let weekday = match window.day {
        "Sun" => 0,
        "Mon" => 1,
        "Tue" => 2,
        "Wed" => 3,
        "Thu" => 4,
        "Fri" => 5,
        "Sat" => 6,
        _ => 0,
    };
    let mut args = String::new();
    for word in command.split_whitespace() {
        let word = word.trim_matches('"');
        args.push_str("        <string>");
        args.push_str(&xml_escape(word));
        args.push_str("</string>\n");
    }
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n\
         <plist version=\"1.0\">\n<dict>\n\
         <key>Label</key><string>tech.yerly.xlarge.update</string>\n\
         <key>ProgramArguments</key>\n<array>\n{args}</array>\n\
         <key>StartCalendarInterval</key>\n<dict>\n\
         <key>Weekday</key><integer>{weekday}</integer>\n\
         <key>Hour</key><integer>{}</integer>\n\
         <key>Minute</key><integer>{}</integer>\n\
         </dict>\n</dict>\n</plist>\n",
        window.hour, window.minute
    )
}

fn xml_escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

fn write_unit(path: &Path, text: &str) -> Result<(), Error> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|source| Error::Io {
            path: parent.to_path_buf(),
            source,
        })?;
    }
    std::fs::write(path, text).map_err(|source| Error::Io {
        path: path.to_path_buf(),
        source,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fake::{FakeSystem, MLDSA_TEST_SEED, mldsa_test_sign, release_keys};
    use crate::update::sign;

    /// Both signatures of `content` by the test keys, as a self-update reads
    /// them.
    fn signed(content: &[u8]) -> Signatures {
        Signatures {
            ed25519: Some(sign(content).1),
            mldsa: Some(mldsa_test_sign(&MLDSA_TEST_SEED, content)),
        }
    }

    fn temp_folder(name: &str) -> PathBuf {
        let folder = std::env::temp_dir().join(format!(
            "harbor-release-{name}-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).expect("temp folder");
        folder
    }

    #[test]
    fn a_bad_signature_does_not_replace_the_binary() {
        let folder = temp_folder("self");
        let destination = folder.join("xlarge");
        let candidate = folder.join("xlarge-new");
        std::fs::write(&destination, b"old-binary").expect("old");
        let new = b"new-binary";
        std::fs::write(&candidate, new).expect("new");
        let other = signed(b"someone-elses-bytes");
        let good = signed(new);
        // Either side wrong, or missing, refuses: both must hold.
        for signatures in [
            other.clone(),
            Signatures {
                ed25519: good.ed25519.clone(),
                mldsa: other.mldsa.clone(),
            },
            Signatures {
                ed25519: other.ed25519.clone(),
                mldsa: good.mldsa.clone(),
            },
            Signatures {
                ed25519: good.ed25519.clone(),
                mldsa: None,
            },
        ] {
            let refused = self_update(&SelfUpdate {
                destination: destination.clone(),
                candidate: candidate.clone(),
                signatures,
                keys: release_keys(),
            });
            assert!(refused.is_err(), "a bad signature is refused");
            assert_eq!(
                std::fs::read(&destination).expect("old stays"),
                b"old-binary"
            );
            assert!(!folder.join("xlarge.next").exists());
        }

        let empty = self_update(&SelfUpdate {
            destination: destination.clone(),
            candidate: candidate.clone(),
            signatures: good.clone(),
            keys: ReleaseKeys::default(),
        });
        assert!(empty.is_err(), "an empty key refuses before the write");
        assert_eq!(
            std::fs::read(&destination).expect("still old"),
            b"old-binary"
        );

        let replaced = self_update(&SelfUpdate {
            destination: destination.clone(),
            candidate,
            signatures: good,
            keys: release_keys(),
        })
        .expect("replaced");
        assert_eq!(replaced.bytes, new.len() as u64);
        assert_eq!(std::fs::read(&destination).expect("new"), new);
        assert!(!folder.join("xlarge.next").exists());
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn the_weekly_check_is_off_until_yes_and_a_bad_window_is_refused() {
        let folder = temp_folder("schedule");
        let system = FakeSystem::default();
        assert!(
            plan_update_schedule(
                "xlarge",
                "release.json",
                "daily",
                "Sun 03:00",
                &folder,
                &system
            )
            .is_err()
        );
        assert!(
            plan_update_schedule(
                "xlarge",
                "release.json",
                "weekly",
                "03:00",
                &folder,
                &system
            )
            .is_err()
        );
        let plan = plan_update_schedule(
            "xlarge",
            "release.json",
            "weekly",
            "Sun 03:00",
            &folder,
            &system,
        )
        .expect("weekly");
        let written = write_update_schedule(&plan, &system, false).expect("written");
        assert!(!written.enabled);
        assert!(written.text.contains("OnCalendar=Sun *-*-* 03:00:00"));
        assert!(system.runs.borrow().is_empty(), "off means no systemctl");
        let turned = write_update_schedule(&plan, &system, true).expect("on");
        assert!(turned.enabled);
        assert!(
            system
                .runs
                .borrow()
                .iter()
                .any(|(program, _)| program == "systemctl")
        );

        let mut mac = FakeSystem {
            systemd: false,
            ..FakeSystem::default()
        };
        mac.os.id = "macos".into();
        let plan = plan_update_schedule(
            "xlarge",
            "release.json",
            "weekly",
            "Sun 03:00",
            &folder,
            &mac,
        )
        .expect("launchd");
        let written = write_update_schedule(&plan, &mac, false).expect("plist");
        assert_eq!(written.host, ScheduleHost::Launchd);
        assert!(!written.enabled);
        assert!(written.text.contains("StartCalendarInterval"));
        assert!(mac.runs.borrow().is_empty());

        let mut windows = FakeSystem {
            systemd: false,
            ..FakeSystem::default()
        };
        windows.os.id = "windows".into();
        let plan = plan_update_schedule(
            "xlarge",
            "release.json",
            "weekly",
            "Sun 03:00",
            &folder,
            &windows,
        )
        .expect("windows");
        let written = write_update_schedule(&plan, &windows, false).expect("task");
        assert!(!written.enabled);
        assert!(written.text.contains("schtasks"));
        assert!(windows.runs.borrow().is_empty());
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn the_install_scripts_verify_minisign_before_they_place_the_binary() {
        let shell = include_str!("../../../deploy/get/xlarge");
        let powershell = include_str!("../../../deploy/get/xlarge.ps1");
        let shell_verify = shell
            .find("minisign")
            .expect("the shell script names minisign");
        let shell_place = shell
            .find("install -m")
            .expect("the shell script places the binary with install");
        assert!(shell_verify < shell_place);
        let ps_verify = powershell
            .find("minisign")
            .expect("the powershell script names minisign");
        let ps_place = powershell
            .find("Copy-Item")
            .expect("the powershell script places the binary");
        assert!(ps_verify < ps_place);
        assert!(!shell.contains("RWQ"), "no invented public key");
        assert!(!powershell.contains("RWQ"), "no invented public key");
    }

    /// Spec 234: the get scripts name both signatures, and say plainly that
    /// the first install checks TLS and the Ed25519 one only, in the file and
    /// in the line the person sees after the binary is placed.
    #[test]
    fn the_install_scripts_name_both_signatures_and_what_the_first_install_checks() {
        let shell = include_str!("../../../deploy/get/xlarge");
        let powershell = include_str!("../../../deploy/get/xlarge.ps1");
        for (name, script, mldsa) in [
            ("shell", shell, "xlarge.mldsa"),
            ("powershell", powershell, "xlarge.exe.mldsa"),
        ] {
            assert!(script.contains("Ed25519"), "{name} names Ed25519");
            assert!(script.contains("ML-DSA-87"), "{name} names ML-DSA-87");
            assert!(script.contains(mldsa), "{name} names {mldsa}");
            assert!(
                script.contains("This first install checks less"),
                "{name} says what the first install checks"
            );
            assert!(
                script.contains("Every xlarge update checks both."),
                "{name} tells the person after the copy"
            );
            assert!(
                script.contains("docs/installer.md"),
                "{name} names the hand check"
            );
        }
    }
}
