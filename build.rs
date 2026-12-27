use std::{env, path::PathBuf, process::Command};
fn main() {
    println!("cargo:rerun-if-changed=assets/SportsHub.ico");
    println!("cargo:rerun-if-changed=assets/icon.rc");
    if env::var("CARGO_CFG_TARGET_OS").unwrap() != "windows" {
        return;
    }
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let gnu = env::var("CARGO_CFG_TARGET_ENV").unwrap() == "gnu";
    let obj = out.join(if gnu { "icon.o" } else { "icon.res" });
    let mut cmd = Command::new(if gnu { "windres" } else { "rc" });
    cmd.current_dir("assets");
    if gnu {
        // The resource script is plain ASCII and has no preprocessor directives.
        cmd.args([
            "-J",
            "rc",
            "-O",
            "coff",
            "--preprocessor=more.com",
            "-i",
            "icon.rc",
            "-o",
        ])
        .arg(&obj);
    } else {
        cmd.args(["/nologo", "/fo"]).arg(&obj).arg("icon.rc");
    }
    assert!(cmd.status().expect("Windows resource compiler").success());
    println!("cargo:rustc-link-arg-bin=SportsHub-Rust={}", obj.display());
}
