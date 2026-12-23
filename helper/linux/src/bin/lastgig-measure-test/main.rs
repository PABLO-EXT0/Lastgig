//! `sudo ./lastgig-measure-test`: moves known amounts of data and checks that
//! the measuring saw them, under the right app and address.

#[cfg(target_os = "linux")]
mod probe;
#[cfg(target_os = "linux")]
mod run;
#[cfg(target_os = "linux")]
mod score;

#[cfg(target_os = "linux")]
fn main() -> std::process::ExitCode {
    run::main()
}

#[cfg(not(target_os = "linux"))]
fn main() {
    eprintln!("This test is for Linux only.");
}
