//! Compiles the kernel programs on Linux. Only clang is needed (`CLANG` picks
//! another one).

use std::{env, path::PathBuf, process::Command};

fn git(args: &[&str]) -> Option<String> {
    let out = Command::new("git").args(args).output().ok()?;
    let text = String::from_utf8(out.stdout).ok()?;
    let text = text.trim();
    (out.status.success() && !text.is_empty()).then(|| text.to_owned())
}

/// The commit being built, which the measuring test writes into its result.
fn commit() {
    println!("cargo:rerun-if-env-changed=GITHUB_SHA");
    // This log grows with every commit and checkout.
    if let Some(log) = git(&["rev-parse", "--git-path", "logs/HEAD"]) {
        if PathBuf::from(&log).exists() {
            println!("cargo:rerun-if-changed={log}");
        }
    }
    let commit = git(&["rev-parse", "HEAD"])
        .or_else(|| env::var("GITHUB_SHA").ok())
        .map_or_else(
            || "unknown".into(),
            |c| c.chars().take(12).collect::<String>(),
        );
    println!("cargo:rustc-env=LASTGIG_COMMIT={commit}");
}

fn main() {
    commit();
    println!("cargo:rerun-if-env-changed=CLANG");
    for name in ["meter", "pause"] {
        println!("cargo:rerun-if-changed=bpf/{name}.bpf.c");
    }
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("linux") {
        return;
    }
    let target = match env::var("CARGO_CFG_TARGET_ENDIAN").as_deref() {
        Ok("big") => "bpfeb",
        _ => "bpfel",
    };
    let clang = env::var_os("CLANG").unwrap_or_else(|| "clang".into());
    for name in ["meter", "pause"] {
        let source = format!("bpf/{name}.bpf.c");
        let out =
            PathBuf::from(env::var_os("OUT_DIR").expect("OUT_DIR")).join(format!("{name}.bpf.o"));
        let status = Command::new(&clang)
            .args([
                "-target", target, "-mcpu=v2", "-O2", "-g", "-Wall", "-Werror",
            ])
            .args(["-c", &source, "-o"])
            .arg(&out)
            .status()
            .unwrap_or_else(|e| panic!("clang is needed to build the Linux helper: {e}"));
        assert!(status.success(), "clang failed on {source}");
    }
}
