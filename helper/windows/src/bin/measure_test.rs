//! `lastgig-measure-test`: does the measuring on this Windows PC get a local
//! copy and an internet download right, within 3%? Run as administrator.

#[cfg(target_os = "windows")]
#[path = "measure_test/windows.rs"]
mod windows;

fn main() -> std::process::ExitCode {
    #[cfg(target_os = "windows")]
    return windows::run();
    #[cfg(not(target_os = "windows"))]
    {
        eprintln!("lastgig-measure-test only runs on Windows.");
        std::process::ExitCode::from(2)
    }
}
