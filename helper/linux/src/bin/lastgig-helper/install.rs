use std::{
    env, fs, io,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::{Command, ExitCode},
};

use lastgig_helper_linux::service::{check_app, run, Config};

const HELP: &str = "\
lastgig-helper (needs root)
  install --app /usr/bin/lastgig [--uid N]   install and start the service
  install --any-app [--uid N]                for an app that is not a root-owned
                                             file, such as an AppImage
  uninstall                                  stop and remove it
  run (--app PATH | --any-app) --uid N       what the service runs
Without --uid, install uses the user who ran sudo or pkexec.";

const DIR: &str = "/usr/local/lib/lastgig";
const BINARY: &str = "/usr/local/lib/lastgig/lastgig-helper";
const UNIT: &str = "/etc/systemd/system/lastgig-helper.service";
const SERVICE: &str = "lastgig-helper.service";
const TEMPLATE: &str = include_str!("../../../packaging/lastgig-helper.service");

#[derive(Debug, PartialEq)]
struct Options {
    uid: Option<u32>,
    app: Option<PathBuf>,
}

fn options(args: &[String]) -> Option<Options> {
    let mut uid = None;
    let mut app = None;
    let mut any = false;
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--uid" => uid = Some(args.next()?.parse().ok()?),
            "--app" => app = Some(PathBuf::from(args.next()?)),
            "--any-app" => any = true,
            _ => return None,
        }
    }
    // Exactly one of the two, so that skipping the check is always a choice.
    (app.is_some() != any).then_some(Options { uid, app })
}

/// The service file for these settings.
fn unit(uid: u32, app: Option<&Path>) -> io::Result<String> {
    let app = match app {
        None => "--any-app".to_owned(),
        Some(path) => {
            let path = path.to_str().ok_or(io::ErrorKind::InvalidInput)?;
            // Characters systemd would read as something else.
            if path
                .chars()
                .any(|c| c.is_control() || "\"'\\%$".contains(c))
            {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "the app's path has characters a service file cannot hold",
                ));
            }
            format!("--app \"{path}\"")
        }
    };
    Ok(TEMPLATE
        .replace("@EXEC@", BINARY)
        .replace("@ARGS@", &format!("--uid {uid} {app}")))
}

fn systemctl(args: &[&str]) -> io::Result<()> {
    let status = Command::new("systemctl").args(args).status()?;
    if status.success() {
        Ok(())
    } else {
        Err(io::Error::other(format!("systemctl {args:?} failed")))
    }
}

fn install(o: &Options) -> io::Result<()> {
    let uid = o
        .uid
        .or_else(|| {
            ["SUDO_UID", "PKEXEC_UID"]
                .iter()
                .find_map(|v| env::var(v).ok()?.parse().ok())
        })
        .ok_or_else(|| io::Error::other("say which user with --uid"))?;
    if let Some(app) = &o.app {
        check_app(app)?;
    }
    let unit = unit(uid, o.app.as_deref())?;

    fs::create_dir_all(DIR)?;
    fs::set_permissions(DIR, fs::Permissions::from_mode(0o755))?;
    // Written beside and renamed, so a running helper is not overwritten.
    let new = format!("{BINARY}.new");
    fs::copy("/proc/self/exe", &new)?;
    fs::set_permissions(&new, fs::Permissions::from_mode(0o755))?;
    fs::rename(&new, BINARY)?;
    fs::write(UNIT, unit)?;
    fs::set_permissions(UNIT, fs::Permissions::from_mode(0o644))?;
    systemctl(&["daemon-reload"])?;
    systemctl(&["enable", SERVICE])?;
    systemctl(&["restart", SERVICE])
}

fn gone(result: io::Result<()>) -> io::Result<()> {
    match result {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        other => other,
    }
}

fn uninstall() -> io::Result<()> {
    // Stopping lifts every pause. A missing service is no reason to keep files.
    if let Err(e) = systemctl(&["disable", "--now", SERVICE]) {
        eprintln!("{e}");
    }
    gone(fs::remove_file(UNIT))?;
    gone(fs::remove_file(BINARY))?;
    // Left if something else is in it.
    let _ = fs::remove_dir(DIR);
    systemctl(&["daemon-reload"])
}

pub fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    let result = match args.split_first() {
        Some((command, rest)) if command == "install" => match options(rest) {
            Some(o) => install(&o),
            None => return usage(),
        },
        Some((command, rest)) if command == "uninstall" && rest.is_empty() => uninstall(),
        Some((command, rest)) if command == "run" => match options(rest) {
            Some(Options {
                uid: Some(uid),
                app,
            }) => run(Config { uid, app }),
            _ => return usage(),
        },
        _ => return usage(),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("lastgig-helper: {e}");
            ExitCode::FAILURE
        }
    }
}

fn usage() -> ExitCode {
    eprintln!("{HELP}");
    ExitCode::from(2)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(line: &str) -> Option<Options> {
        options(&line.split(' ').map(str::to_owned).collect::<Vec<_>>())
    }

    #[test]
    fn arguments() {
        assert_eq!(
            parse("--app /usr/bin/lastgig --uid 1000"),
            Some(Options {
                uid: Some(1000),
                app: Some("/usr/bin/lastgig".into())
            })
        );
        assert!(parse("--any-app").is_some());
        assert_eq!(parse("--uid 1000"), None);
        assert_eq!(parse("--any-app --app /a"), None);
        assert_eq!(parse("--any-app --uid x"), None);
    }

    #[test]
    fn service_file() {
        let text = unit(1000, Some(Path::new("/opt/Last gig/lastgig"))).unwrap();
        assert!(text.contains(
            "ExecStart=/usr/local/lib/lastgig/lastgig-helper run --uid 1000 \
             --app \"/opt/Last gig/lastgig\"\n"
        ));
        assert!(!text.contains('@'));
        assert!(unit(1000, None).unwrap().contains("--uid 1000 --any-app\n"));
        assert!(unit(1, Some(Path::new("/a\nUser=x"))).is_err());
        assert!(unit(1, Some(Path::new("/a%h"))).is_err());
    }
}
