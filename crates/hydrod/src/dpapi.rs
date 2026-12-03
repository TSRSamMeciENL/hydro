//! Secrets the daemon keeps on disk: DPAPI with the current user's key (Windows) and private file permissions.
//!
//! DPAPI ties the bytes to this Windows user, so another user of the PC (or a copy of the file alone) cannot read
//! them. Off Windows the callers write the plain file the platform offers. Nothing here logs or prints the bytes.

/// Protects `plain` for the current user; Windows only, since only Windows writes a `.dpapi` file.
#[cfg(windows)]
pub fn protect(plain: &[u8]) -> anyhow::Result<Vec<u8>> {
    dpapi(plain, true)
}

/// Unprotects bytes [`protect`] wrote with this user's key; Windows only.
#[cfg(windows)]
pub fn unprotect(sealed: &[u8]) -> anyhow::Result<Vec<u8>> {
    dpapi(sealed, false)
}

/// DPAPI with the current user's key and no prompt (`CRYPTPROTECT_UI_FORBIDDEN`). The error carries Windows' code,
/// never the input.
#[cfg(windows)]
fn dpapi(input: &[u8], encrypt: bool) -> anyhow::Result<Vec<u8>> {
    use anyhow::Context;
    use windows_sys::Win32::Foundation::LocalFree;
    use windows_sys::Win32::Security::Cryptography::{CryptProtectData, CryptUnprotectData, CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN};
    let len = u32::try_from(input.len()).context("el archivo es demasiado grande para protegerlo")?;
    let from = CRYPT_INTEGER_BLOB { cbData: len, pbData: input.as_ptr() as *mut u8 };
    let mut to = CRYPT_INTEGER_BLOB::default();
    // SAFETY: `from` borrows `input` for the length of the call; DPAPI allocates `to.pbData`, freed with LocalFree
    // below. Every optional argument is null, and the current user's key is used without a prompt.
    let ok = unsafe {
        if encrypt {
            CryptProtectData(&from, std::ptr::null(), std::ptr::null(), std::ptr::null(), std::ptr::null(), CRYPTPROTECT_UI_FORBIDDEN, &mut to)
        } else {
            CryptUnprotectData(&from, std::ptr::null_mut(), std::ptr::null(), std::ptr::null(), std::ptr::null(), CRYPTPROTECT_UI_FORBIDDEN, &mut to)
        }
    };
    if ok == 0 {
        return Err(anyhow::Error::new(std::io::Error::last_os_error()));
    }
    // SAFETY: DPAPI just allocated `to.cbData` readable bytes at `to.pbData`.
    let bytes = unsafe { std::slice::from_raw_parts(to.pbData, to.cbData as usize) }.to_vec();
    // SAFETY: the block is DPAPI's, freed exactly once here.
    unsafe { LocalFree(to.pbData as *mut core::ffi::c_void) };
    Ok(bytes)
}

/// Writes a secret only this user may read: mode 0600 off Windows; the state dir is in the user's own profile on
/// Windows, which other users cannot read.
#[cfg(unix)]
pub fn write_private(path: &std::path::Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
    let mut file = std::fs::OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).open(path)?;
    file.set_permissions(std::fs::Permissions::from_mode(0o600))?;
    file.write_all(bytes)
}

/// On Windows the state dir is in the user's own profile, which other users cannot read.
#[cfg(not(unix))]
pub fn write_private(path: &std::path::Path, bytes: &[u8]) -> std::io::Result<()> {
    std::fs::write(path, bytes)
}
