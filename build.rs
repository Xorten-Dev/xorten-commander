// Значок, описание и манифест программы. Нужен windres из MinGW.
use std::process::Command;
fn main() {
    println!("cargo:rerun-if-changed=assets"); println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rustc-check-cfg=cfg(cross)"); if std::env::var("CARGO_CFG_TARGET_OS").unwrap() != "windows" { return; } if !cfg!(windows) { println!("cargo:rustc-cfg=cross"); }
    let out = format!("{}/app.o", std::env::var("OUT_DIR").unwrap());
    let ok = ["x86_64-w64-mingw32-windres", "windres"].iter().any(|w| Command::new(w).args(["app.rc", "-O", "coff", "-o", &out]).current_dir("assets").status().is_ok_and(|s| s.success()));
    assert!(ok, "не найден windres (пакет MinGW-w64)"); println!("cargo:rustc-link-arg={out}");
}
