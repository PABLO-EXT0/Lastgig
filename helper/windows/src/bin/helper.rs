//! `lastgig-helper.exe`: the Windows service, and how to install it.

#[cfg(target_os = "windows")]
#[path = "helper/install.rs"]
mod install;

#[cfg(target_os = "windows")]
fn main() -> std::process::ExitCode {
    install::main()
}

#[cfg(not(target_os = "windows"))]
fn main() {
    eprintln!("lastgig-helper-win runs on Windows only");
    std::process::exit(2);
}
