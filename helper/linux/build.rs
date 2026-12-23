//! Compiles the kernel program on Linux. Only clang is needed (`CLANG` picks
//! another one).

use std::{env, path::PathBuf, process::Command};

fn main() {
    println!("cargo:rerun-if-changed=bpf/meter.bpf.c");
    println!("cargo:rerun-if-env-changed=CLANG");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("linux") {
        return;
    }
    let out = PathBuf::from(env::var_os("OUT_DIR").expect("OUT_DIR")).join("meter.bpf.o");
    let target = match env::var("CARGO_CFG_TARGET_ENDIAN").as_deref() {
        Ok("big") => "bpfeb",
        _ => "bpfel",
    };
    let clang = env::var_os("CLANG").unwrap_or_else(|| "clang".into());
    let status = Command::new(&clang)
        .args([
            "-target", target, "-mcpu=v2", "-O2", "-g", "-Wall", "-Werror",
        ])
        .args(["-c", "bpf/meter.bpf.c", "-o"])
        .arg(&out)
        .status()
        .unwrap_or_else(|e| panic!("clang is needed to build the Linux helper: {e}"));
    assert!(status.success(), "clang failed on bpf/meter.bpf.c");
}
