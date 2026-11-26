//! Copies the sideloaded ConPTY (vendor/conpty/x64, fetched by `npm run conpty`) next to the built binaries.
//! portable-pty prefers a conpty.dll found beside the executable over the one built into Windows.
//! Also embeds the sealed Firebase push credential when `HYDRO_FCM_SEALED_DIR` (made with `scripts/seal-fcm.mjs`)
//! names a directory holding `fcm.sealed` and `fcm.key`; without it the build carries no credential.

use std::path::{Path, PathBuf};

const FILES: [&str; 2] = ["conpty.dll", "OpenConsole.exe"];

/// The sealed credential's file names, and the sizes the daemon can use.
const SEALED_DIR: &str = "HYDRO_FCM_SEALED_DIR";
const SEALED_KEY: &str = "fcm.key";
const SEALED_FILE: &str = "fcm.sealed";
const KEY_LEN: u64 = 32;
/// A 12-byte nonce, a 16-byte GCM tag and at least one byte of ciphertext (as `scripts/seal-fcm.mjs` writes).
const SEALED_MIN: u64 = 12 + 16 + 1;

fn main() {
    println!("cargo::rustc-check-cfg=cfg(hydro_fcm_sealed)");
    println!("cargo:rerun-if-env-changed={SEALED_DIR}");
    embed_credential();

    let manifest = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let vendor = manifest.join("../../vendor/conpty/x64");
    // Watching a missing file would rerun this script on every build; `npm run conpty` touches build.rs instead.
    println!("cargo:rerun-if-changed=build.rs");
    let present = FILES.iter().all(|f| vendor.join(f).is_file());
    if present {
        for name in FILES {
            println!("cargo:rerun-if-changed={}", vendor.join(name).display());
        }
    }
    let windows_x64 = std::env::var("CARGO_CFG_WINDOWS").is_ok()
        && std::env::var("CARGO_CFG_TARGET_ARCH").is_ok_and(|a| a == "x86_64");
    if !present || !windows_x64 {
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

/// Copies the sealed credential named by `HYDRO_FCM_SEALED_DIR` into OUT_DIR and tells `push.rs` to embed it. A build
/// without that variable carries no credential at all; a build with it but a missing or wrong-sized file fails here,
/// so a release never ships a credential hydrod cannot open.
fn embed_credential() {
    let Ok(dir) = std::env::var(SEALED_DIR) else { return };
    if dir.trim().is_empty() {
        return;
    }
    let dir = PathBuf::from(dir);
    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap());
    for (name, exact) in [(SEALED_KEY, Some(KEY_LEN)), (SEALED_FILE, None)] {
        let path = dir.join(name);
        if !path.is_file() {
            panic!("{SEALED_DIR} is set but {} is missing (run `node scripts/seal-fcm.mjs <service-account.json> <dir>`)", path.display());
        }
        let len = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
        match exact {
            Some(want) if len != want => panic!("{} must be exactly {want} bytes, not {len}", path.display()),
            None if len < SEALED_MIN => panic!("{} must be at least {SEALED_MIN} bytes, not {len}", path.display()),
            _ => {}
        }
        // A change to either file must rebuild, exactly as a change to the variable does.
        println!("cargo:rerun-if-changed={}", path.display());
        let copied = out.join(name);
        if let Err(e) = std::fs::copy(&path, &copied) {
            panic!("cannot copy {} to {}: {e}", path.display(), copied.display());
        }
    }
    println!("cargo:rustc-cfg=hydro_fcm_sealed");
}
