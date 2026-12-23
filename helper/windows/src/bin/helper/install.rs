use std::env;
use std::fs;
use std::io;
use std::path::PathBuf;
use std::process::{Command, ExitCode};
use std::thread;
use std::time::Duration;

use lastgig_helper_windows::filters::{inside, is_sid};
use lastgig_helper_windows::service::{run, Config, SERVICE_NAME};

const HELP: &str = "\
lastgig-helper.exe (run as administrator)
  install --app \"C:\\Program Files\\Lastgig\\lastgig.exe\" [--sid S-1-5-...]
  install --any-app [--sid S-1-5-...]   for an app installed for one user only
  uninstall
Without --sid, the user running this command is the one allowed in.";

struct Options {
    sid: Option<String>,
    app: Option<String>,
}

fn options(args: &[String]) -> Option<Options> {
    let mut sid = None;
    let mut app = None;
    let mut any = false;
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--sid" => sid = Some(args.next().filter(|s| is_sid(s))?.clone()),
            "--app" => app = Some(args.next()?.clone()),
            "--any-app" => any = true,
            _ => return None,
        }
    }
    (app.is_some() != any).then_some(Options { sid, app })
}

fn env_dir(name: &str) -> io::Result<PathBuf> {
    env::var_os(name)
        .map(PathBuf::from)
        .ok_or_else(|| io::Error::other(format!("%{name}% is not set")))
}

/// A program of Windows itself, by full path.
fn system(program: &str) -> io::Result<Command> {
    Ok(Command::new(
        env_dir("SystemRoot")?.join("System32").join(program),
    ))
}

fn sc(args: &[&str]) -> io::Result<bool> {
    Ok(system("sc.exe")?.args(args).status()?.success())
}

fn must(args: &[&str]) -> io::Result<()> {
    if sc(args)? {
        Ok(())
    } else {
        Err(io::Error::other(format!("sc {args:?} failed")))
    }
}

fn exists() -> io::Result<bool> {
    let out = system("sc.exe")?.args(["query", SERVICE_NAME]).output()?;
    Ok(out.status.success())
}

/// Stops the service, which lifts every pause, and waits for it.
fn stop() -> io::Result<()> {
    if !exists()? {
        return Ok(());
    }
    let _ = system("sc.exe")?.args(["stop", SERVICE_NAME]).output()?;
    for _ in 0..50 {
        let out = system("sc.exe")?.args(["query", SERVICE_NAME]).output()?;
        // The state number is not translated: 1 is stopped.
        let text = String::from_utf8_lossy(&out.stdout);
        let stopped = text.lines().any(|l| {
            l.split_once(':')
                .is_some_and(|(_, v)| v.trim().starts_with("1 "))
        });
        if stopped {
            return Ok(());
        }
        thread::sleep(Duration::from_millis(200));
    }
    Err(io::Error::other("the service did not stop"))
}

fn current_sid() -> io::Result<String> {
    let out = system("whoami.exe")?
        .args(["/user", "/fo", "csv", "/nh"])
        .output()?;
    String::from_utf8_lossy(&out.stdout)
        .trim()
        .rsplit(',')
        .next()
        .map(|s| s.trim_matches('"').to_owned())
        .filter(|s| is_sid(s))
        .ok_or_else(|| io::Error::other("say which user with --sid"))
}

fn dir() -> io::Result<PathBuf> {
    Ok(env_dir("ProgramFiles")?.join("Lastgig").join("helper"))
}

fn install(o: Options) -> io::Result<()> {
    let sid = match o.sid {
        Some(sid) => sid,
        None => current_sid()?,
    };
    let app = match &o.app {
        None => "--any-app".to_owned(),
        Some(app) => {
            // Only admins can change files there, so the check means something.
            let programs = env_dir("ProgramFiles")?;
            if app.contains('"')
                || !inside(app, &programs.to_string_lossy())
                || !fs::metadata(app)?.is_file()
            {
                return Err(io::Error::other(
                    "the app must be a file under Program Files; otherwise use --any-app",
                ));
            }
            format!("--app \"{app}\"")
        }
    };
    stop()?;
    let dir = dir()?;
    fs::create_dir_all(&dir)?;
    let exe = dir.join("lastgig-helper.exe");
    let own = env::current_exe()?;
    if own != exe {
        fs::copy(own, &exe)?;
    }
    let command = format!("\"{}\" service --sid {sid} {app}", exe.display());
    let action = if exists()? { "config" } else { "create" };
    must(&[
        action,
        SERVICE_NAME,
        "binPath=",
        &command,
        "start=",
        "auto",
        "DisplayName=",
        "Lastgig helper",
    ])?;
    must(&[
        "description",
        SERVICE_NAME,
        "Measures traffic per app and pauses apps",
    ])?;
    must(&[
        "failure",
        SERVICE_NAME,
        "reset=",
        "86400",
        "actions=",
        "restart/2000/restart/2000/restart/10000",
    ])?;
    must(&["failureflag", SERVICE_NAME, "1"])?;
    must(&["start", SERVICE_NAME])
}

fn uninstall() -> io::Result<()> {
    stop()?;
    if exists()? {
        must(&["delete", SERVICE_NAME])?;
    }
    let exe = dir()?.join("lastgig-helper.exe");
    // The copy running this cannot delete itself.
    if env::current_exe()? != exe && exe.exists() {
        fs::remove_file(&exe)?;
        let _ = fs::remove_dir(dir()?);
    }
    Ok(())
}

pub fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    let result = match args.split_first() {
        Some((command, rest)) if command == "install" => match options(rest) {
            Some(o) => install(o),
            None => return usage(),
        },
        Some((command, rest)) if command == "uninstall" && rest.is_empty() => uninstall(),
        // What the service manager starts.
        Some((command, rest)) if command == "service" => match options(rest) {
            Some(Options {
                sid: Some(sid),
                app,
            }) => run(Config { sid, app }),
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
