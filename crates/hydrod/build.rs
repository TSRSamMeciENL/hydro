//! Copies the sideloaded ConPTY (vendor/conpty/x64, fetched by `npm run conpty`) next to the built binaries.
//! portable-pty prefers a conpty.dll found beside the executable over the one built into Windows.

use std::path::{Path, PathBuf};

const FILES: [&str; 2] = ["conpty.dll", "OpenConsole.exe"];

fn main() {
    let manifest = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let vendor = manifest.join("../../vendor/conpty/x64");
    for name in FILES {
        println!("cargo:rerun-if-changed={}", vendor.join(name).display());
    }
    if std::env::var("CARGO_CFG_WINDOWS").is_err() || !FILES.iter().all(|f| vendor.join(f).is_file()) {
        return;
    }
    // OUT_DIR sits under <target>/<profile>/build/ (hydrod-<hash>/out, or hydrod/<hash>/out with Cargo's newer
    // build-dir layout); the binary lives in <profile>. Tests find the DLL through PATH instead (tests/common).
    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap());
    let profile = out.ancestors().find(|p| p.file_name().is_some_and(|n| n == "build")).and_then(Path::parent);
    if let Some(profile) = profile {
        copy_all(&vendor, profile);
    }
}

fn copy_all(from: &Path, to: &Path) {
    if std::fs::create_dir_all(to).is_err() {
        return;
    }
    for name in FILES {
        let (src, dst) = (from.join(name), to.join(name));
        let fresh = std::fs::metadata(&dst)
            .and_then(|d| Ok(d.len() == std::fs::metadata(&src)?.len()))
            .unwrap_or(false);
        // A running hydrod keeps these files locked; an identical copy is already in place then.
        if !fresh {
            if let Err(e) = std::fs::copy(&src, &dst) {
                println!("cargo:warning=could not copy {name} to {}: {e}", to.display());
            }
        }
    }
}
