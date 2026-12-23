//! The installer sets the Windows service up. This only puts it back if it has
//! gone, with the helper the installer left beside the app, under Program Files,
//! which only administrators can change.

use std::{path::PathBuf, process::Command};

use super::{Outcome, State};

const SERVICE: &str = "LastgigHelper";

fn system(program: &str) -> Option<Command> {
    let root = PathBuf::from(std::env::var_os("SystemRoot")?);
    #[allow(unused_mut)]
    let mut command = Command::new(root.join("System32").join(program));
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // CREATE_NO_WINDOW: no console flashes up.
        command.creation_flags(0x0800_0000);
    }
    Some(command)
}

/// The app and the helper the installer put beside it.
fn files() -> Option<(PathBuf, PathBuf)> {
    let app = std::env::current_exe().ok()?;
    let helper = app.parent()?.join("lastgig-helper-win.exe");
    let programs = std::env::var_os("ProgramFiles")?;
    (app.starts_with(programs) && helper.is_file()).then_some((app, helper))
}

pub fn state() -> State {
    if files().is_none() {
        return State::Unavailable;
    }
    let query = system("sc.exe").and_then(|mut c| c.args(["query", SERVICE]).output().ok());
    match query {
        Some(out) if out.status.success() => State::Ok,
        // 1060: there is no such service.
        Some(out) if out.status.code() == Some(1060) => State::Missing,
        _ => State::Unavailable,
    }
}

/// The signed-in user, who the service is to let in, whoever's password the
/// Windows prompt is given.
fn sid() -> Option<String> {
    let out = system("whoami.exe")?
        .args(["/user", "/fo", "csv", "/nh"])
        .output()
        .ok()?;
    let text = String::from_utf8_lossy(&out.stdout);
    let sid = text.trim().rsplit(',').next()?.trim_matches('"');
    (sid.starts_with("S-1-") && sid.chars().all(|c| c.is_ascii_alphanumeric() || c == '-'))
        .then(|| sid.to_owned())
}

/// A PowerShell single-quoted string.
fn literal(text: &str) -> String {
    let mut out = String::from("'");
    for c in text.chars() {
        // PowerShell takes the curly quotes for the plain one.
        if matches!(c, '\'' | '\u{2018}' | '\u{2019}' | '\u{201a}' | '\u{201b}') {
            out.push(c);
        }
        out.push(c);
    }
    out.push('\'');
    out
}

fn elevate(helper: &str, app: &str, sid: &str) -> String {
    let arguments = format!("install --app \"{app}\" --sid {sid}");
    format!(
        "$ErrorActionPreference='Stop'; $p = Start-Process -FilePath {} -ArgumentList {} -Verb RunAs -WindowStyle Hidden -Wait -PassThru; exit $p.ExitCode",
        literal(helper),
        literal(&arguments)
    )
}

pub fn repair() -> Outcome {
    let failed = || {
        Outcome::failed(
            "The helper wasn\u{2019}t installed. Running the Lastgig installer again also puts it back."
                .to_owned(),
            None,
        )
    };
    let (Some((app, helper)), Some(sid)) = (files(), sid()) else {
        return failed();
    };
    let script = elevate(&helper.to_string_lossy(), &app.to_string_lossy(), &sid);
    let ran = system(r"WindowsPowerShell\v1.0\powershell.exe").and_then(|mut c| {
        c.args(["-NoProfile", "-NonInteractive", "-Command", &script])
            .status()
            .ok()
    });
    match ran {
        Some(status) if status.success() => Outcome::new("done", "", None),
        _ => failed(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_stay_inside_their_quotes() {
        assert_eq!(literal("a'b\u{2019}c"), "'a''b\u{2019}\u{2019}c'");
        let script = elevate(r"C:\P F\h.exe", r"C:\P F\a.exe", "S-1-5-21");
        assert!(script.contains(r"-FilePath 'C:\P F\h.exe'"));
        assert!(script.contains("'install --app \"C:\\P F\\a.exe\" --sid S-1-5-21'"));
    }
}
