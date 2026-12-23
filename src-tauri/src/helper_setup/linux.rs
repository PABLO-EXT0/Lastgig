//! The AppImage and the .deb carry the helper beside the app. This puts it in
//! place through the system's password prompt (pkexec).
//!
//! Nothing a user can write is ever run as root: see `setup.sh`.

use std::{
    fs, io,
    io::Write,
    os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt},
    path::{Path, PathBuf},
    process::{Command, Output, Stdio},
    thread,
};

use sha2::{Digest, Sha256};

use super::{Outcome, State};

const PKEXEC: &str = "/usr/bin/pkexec";
const INSTALLED: &str = "/usr/local/lib/lastgig/lastgig-helper";
const UNIT: &str = "/etc/systemd/system/lastgig-helper.service";
const PACKAGED_APP: &str = "/usr/bin/lastgig";
const SCRIPT: &str = include_str!("setup.sh");

/// Where this copy of the app and the helper are.
pub struct Setup {
    pkexec: PathBuf,
    installed: PathBuf,
    unit: PathBuf,
    /// The helper that came with the app.
    bundled: PathBuf,
    /// True for an AppImage, false for the .deb.
    image: bool,
    uid: u32,
}

/// `Some(true)` for an AppImage, `Some(false)` for the .deb, `None` for a copy
/// built by hand, which is not offered a helper.
fn kind(exe: &Path, appimage: bool, appdir: Option<&Path>) -> Option<bool> {
    if appimage && appdir.is_some_and(|d| exe.starts_with(d)) {
        Some(true)
    } else {
        (exe == Path::new(PACKAGED_APP)).then_some(false)
    }
}

impl Setup {
    pub fn here() -> Option<Self> {
        // Only systemd can run the service.
        if !Path::new("/run/systemd/system").is_dir() {
            return None;
        }
        let exe = std::env::current_exe().ok()?;
        let appdir = std::env::var_os("APPDIR").map(PathBuf::from);
        let image = kind(
            &exe,
            std::env::var_os("APPIMAGE").is_some(),
            appdir.as_deref(),
        )?;
        let bundled = exe.parent()?.parent()?.join(if image {
            // The AppImage bundler rewrites programs it finds under lib.
            "share/lastgig-helper/lastgig-helper"
        } else {
            "lib/lastgig-helper/lastgig-helper"
        });
        Some(Self {
            pkexec: PKEXEC.into(),
            installed: INSTALLED.into(),
            unit: UNIT.into(),
            bundled,
            image,
            uid: fs::metadata("/proc/self").ok()?.uid(),
        })
    }

    /// Whether the installed service is this copy's helper, set up for this
    /// user and this copy.
    pub fn state(&self) -> State {
        let Ok(bundled) = fs::read(&self.bundled) else {
            return State::Unavailable;
        };
        let installed = fs::read(&self.installed);
        let unit = fs::read_to_string(&self.unit);
        match (installed, unit) {
            (Ok(installed), Ok(unit)) => {
                if installed == bundled && self.serves(&unit) {
                    State::Ok
                } else {
                    State::Outdated
                }
            }
            _ => State::Missing,
        }
    }

    fn serves(&self, unit: &str) -> bool {
        let user = format!(" run --uid {} ", self.uid);
        let app = format!(" --app \"{PACKAGED_APP}\"");
        unit.lines()
            .filter(|l| l.starts_with("ExecStart="))
            .any(|l| {
                l.contains(&user) && (l.ends_with(" --any-app") || !self.image && l.ends_with(&app))
            })
    }

    /// `folder` is one of the app's own, for the copy that the command to type
    /// by hand reads.
    pub fn install(&self, folder: &Path) -> Outcome {
        let bytes = match fs::read(&self.bundled) {
            Ok(b) => b,
            Err(e) => return Outcome::failed(format!("The helper is not in this copy: {e}"), None),
        };
        if !self.image {
            // Root owns the package's files, so they are run as they are.
            let bundled = self.bundled.to_string_lossy();
            let by_hand = format!("sudo {bundled} install --app {PACKAGED_APP}");
            let ran = self.ask(&[&bundled, "install", "--app", PACKAGED_APP], Vec::new());
            return outcome(ran, Some(by_hand));
        }
        let script = one_line(SCRIPT);
        let hash = sha256(&bytes);
        let by_hand = copy_for_hand(folder, &bytes)
            .ok()
            .map(|copy| format!("sudo sh -c '{script}' sh {hash} < {}", quoted(&copy)));
        let ran = self.ask(&["/bin/sh", "-c", &script, "sh", &hash], bytes);
        outcome(ran, by_hand)
    }

    pub fn removable(&self) -> bool {
        self.installed.exists()
    }

    pub fn remove(&self) -> Outcome {
        let installed = self.installed.to_string_lossy();
        let ran = self.ask(&[&installed, "uninstall"], Vec::new());
        outcome(ran, Some(format!("sudo {installed} uninstall")))
    }

    /// Runs `command` as root once the user has given their password.
    fn ask(&self, command: &[&str], input: Vec<u8>) -> io::Result<Output> {
        let mut child = Command::new(&self.pkexec)
            // Without this, pkexec waits for a password on a terminal that a
            // window does not have, when no desktop prompt is running.
            .arg("--disable-internal-agent")
            .args(command)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()?;
        let mut stdin = child.stdin.take().expect("piped");
        // A refusal closes the pipe early; the exit code says why.
        let writer = thread::spawn(move || {
            let _ = stdin.write_all(&input);
        });
        let out = child.wait_with_output();
        let _ = writer.join();
        out
    }
}

/// What pkexec's end means.
fn outcome(ran: io::Result<Output>, by_hand: Option<String>) -> Outcome {
    let no_prompt = |by_hand| {
        Outcome::new(
            "no-prompt",
            "Your desktop didn\u{2019}t ask for the password, or didn\u{2019}t accept it. Paste this into a terminal instead, then reopen Lastgig.",
            by_hand,
        )
    };
    match ran {
        Err(e) if e.kind() == io::ErrorKind::NotFound => no_prompt(by_hand),
        Err(e) => Outcome::failed(e.to_string(), by_hand),
        Ok(out) => match out.status.code() {
            Some(0) => Outcome::new("done", "", None),
            // The user closed the prompt.
            Some(126) => Outcome::new("cancelled", "Nothing was changed.", None),
            Some(127) => no_prompt(by_hand),
            _ => {
                let said = String::from_utf8_lossy(&out.stderr);
                let last = said.lines().rev().find(|l| !l.trim().is_empty());
                Outcome::failed(last.unwrap_or("It did not finish.").to_owned(), by_hand)
            }
        },
    }
}

fn one_line(script: &str) -> String {
    script
        .lines()
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .collect::<Vec<_>>()
        .join("; ")
}

fn sha256(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// A copy the user's shell can read. It is never run: the command checks what it
/// reads against the hash written in the command itself.
fn copy_for_hand(folder: &Path, bytes: &[u8]) -> io::Result<PathBuf> {
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(folder)?;
    let path = folder.join("lastgig-helper");
    fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(&path)?
        .write_all(bytes)?;
    Ok(path)
}

/// Quoted for sh, bash, zsh and fish.
fn quoted(path: &Path) -> String {
    format!("'{}'", path.to_string_lossy().replace('\'', r"'\''"))
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::PermissionsExt;

    use super::*;

    struct Fixture {
        root: PathBuf,
        setup: Setup,
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.root);
        }
    }

    fn script(path: &Path, text: &str) {
        fs::write(path, text).unwrap();
        fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
    }

    fn fixture(name: &str) -> Fixture {
        let root =
            std::env::temp_dir().join(format!("lastgig-setup-{name}-{}", std::process::id()));
        fs::create_dir_all(&root).unwrap();
        let setup = Setup {
            pkexec: root.join("pkexec"),
            installed: root.join("installed"),
            unit: root.join("unit"),
            bundled: root.join("bundled"),
            image: true,
            uid: 1000,
        };
        Fixture { root, setup }
    }

    #[test]
    fn which_copy() {
        let mount = Path::new("/tmp/.mount_x");
        let inside = mount.join("usr/bin/lastgig");
        assert_eq!(kind(&inside, true, Some(mount)), Some(true));
        assert_eq!(kind(Path::new(PACKAGED_APP), false, None), Some(false));
        // Another AppImage's settings, inherited by a copy built by hand.
        let built = Path::new("/home/a/lastgig");
        assert_eq!(kind(built, true, Some(mount)), None);
    }

    #[test]
    fn missing_outdated_and_current() {
        let f = fixture("state");
        let s = &f.setup;
        assert_eq!(s.state(), State::Unavailable);
        fs::write(&s.bundled, "new").unwrap();
        assert_eq!(s.state(), State::Missing);
        let unit = "ExecStart=/x run --uid 1000 --any-app\n";
        fs::write(&s.installed, "old").unwrap();
        fs::write(&s.unit, unit).unwrap();
        assert_eq!(s.state(), State::Outdated);
        fs::write(&s.installed, "new").unwrap();
        assert_eq!(s.state(), State::Ok);
        // For another user, or only for the .deb's app.
        for other in [
            "ExecStart=/x run --uid 1001 --any-app\n",
            "ExecStart=/x run --uid 1000 --app \"/usr/bin/lastgig\"\n",
        ] {
            fs::write(&s.unit, other).unwrap();
            assert_eq!(s.state(), State::Outdated, "{other}");
        }
    }

    /// The real script, run by a stand-in for pkexec that only drops its flag,
    /// with a folder of the test's in place of /usr/local/lib/lastgig.
    #[test]
    fn the_script_installs_only_the_bytes_it_was_given() {
        let f = fixture("script");
        let dir = f.root.join("lib");
        let log = f.root.join("log");
        let payload = format!("#!/bin/sh\necho \"$0 $*\" >{}\n", log.display());
        let run = |hash: &str| {
            let text = one_line(SCRIPT).replace("/usr/local/lib/lastgig", dir.to_str().unwrap());
            Command::new("/bin/sh")
                .args(["-c", &text, "sh", hash])
                .stdin(Stdio::piped())
                .stderr(Stdio::null())
                .spawn()
                .and_then(|mut c| {
                    c.stdin.take().unwrap().write_all(payload.as_bytes())?;
                    c.wait()
                })
                .unwrap()
        };
        assert!(!run(&sha256(b"something else")).success());
        assert!(!log.exists(), "bytes that do not match were run");
        assert!(run(&sha256(payload.as_bytes())).success());
        let ran = fs::read_to_string(&log).unwrap();
        assert!(
            ran.ends_with("/lastgig-helper install --any-app\n"),
            "{ran}"
        );
        assert!(ran.starts_with(dir.to_str().unwrap()), "{ran}");
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 0, "left behind");
    }

    #[test]
    fn pkexec_is_asked_and_its_answers_are_told_apart() {
        let f = fixture("pkexec");
        let s = &f.setup;
        fs::write(&s.bundled, "helper bytes").unwrap();
        let (args, input) = (f.root.join("args"), f.root.join("input"));
        let folder = f.root.join("it's here");
        let answer = |code: u32| {
            script(
                &s.pkexec,
                &format!(
                    "#!/bin/sh\nprintf '%s\\n' \"$@\" >{}\ncat >{}\necho oh no >&2\nexit {code}\n",
                    args.display(),
                    input.display()
                ),
            );
            s.install(&folder)
        };

        assert_eq!(answer(0).result, "done");
        let args = fs::read_to_string(&args).unwrap();
        assert!(args.starts_with("--disable-internal-agent\n/bin/sh\n-c\n"));
        assert!(args.ends_with(&format!("\nsh\n{}\n", sha256(b"helper bytes"))));
        assert_eq!(fs::read(&input).unwrap(), b"helper bytes");

        assert_eq!(answer(126).result, "cancelled");
        let failed = answer(1);
        assert_eq!(
            (failed.result, failed.message.as_str()),
            ("failed", "oh no")
        );
        let no_prompt = answer(127);
        assert_eq!(no_prompt.result, "no-prompt");
        let command = no_prompt.command.unwrap();
        assert!(command.starts_with("sudo sh -c 'set -u; "));
        assert!(
            command.ends_with(r"/it'\''s here/lastgig-helper'"),
            "{command}"
        );

        fs::remove_file(&s.pkexec).unwrap();
        assert_eq!(s.install(&folder).result, "no-prompt");
    }

    #[test]
    fn the_script_can_be_quoted() {
        let line = one_line(SCRIPT);
        assert!(!line.contains(['\'', '\\', '\n']), "{line}");
    }
}
