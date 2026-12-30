//! Baut das Befehlszeilenprogramm mit. Es liegt neben der App und läuft in Prism vor jedem Spielstart, dort ohne Fenster.
use std::{env, fs, path::PathBuf, process::Command};

fn main() {
    let (triple, windows) = (env::var("TARGET").unwrap(), env::var("CARGO_CFG_WINDOWS").is_ok());
    let ext = if windows { ".exe" } else { "" };
    let out = PathBuf::from(env::var("OUT_DIR").unwrap()).join("cli");
    let ok = Command::new(env::var("CARGO").unwrap())
        .args(["build", "--release", "--locked", "--bin", "psychose", "--manifest-path", "../core/Cargo.toml", "--target", &triple, "--target-dir"])
        .arg(&out)
        // Einstellungen des äußeren Laufs gelten hier nicht
        .env_remove("CARGO_ENCODED_RUSTFLAGS")
        .env_remove("RUSTC_WORKSPACE_WRAPPER")
        .status()
        .expect("cargo starten")
        .success();
    assert!(ok, "Befehlszeilenprogramm ließ sich nicht bauen");
    fs::create_dir_all("binaries").unwrap();
    let to = format!("binaries/psychose-cli-{triple}{ext}");
    let from = out.join(&triple).join("release").join(format!("psychose{ext}"));
    // Einmal für das Installationspaket, einmal neben die App für den Start ohne Paket
    let profile = out.ancestors().find(|p| p.ends_with(env::var("PROFILE").unwrap())).expect("Zielordner").to_path_buf();
    for to in [PathBuf::from(to), profile.join(format!("psychose-cli{ext}"))] {
        if fs::read(&from).unwrap() != fs::read(&to).unwrap_or_default() {
            fs::copy(&from, to).unwrap();
        }
    }
    for p in ["../core/src", "../core/Cargo.toml", "../core/Cargo.lock"] {
        println!("cargo:rerun-if-changed={p}");
    }
    for v in ["PSYCHOSE_DEFAULT_FROM", "PSYCHOSE_DEFAULT_KEYS"] {
        println!("cargo:rerun-if-env-changed={v}");
    }
    tauri_build::build()
}
