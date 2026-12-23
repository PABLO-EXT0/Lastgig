//! `lastgig-helper`: the Linux service, and how to install it.

#[cfg(target_os = "linux")]
mod install;

#[cfg(target_os = "linux")]
fn main() -> std::process::ExitCode {
    install::main()
}

#[cfg(not(target_os = "linux"))]
fn main() {
    eprintln!("lastgig-helper runs on Linux only");
    std::process::exit(2);
}
