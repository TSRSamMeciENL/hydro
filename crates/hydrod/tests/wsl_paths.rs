//! Paths Hydro hands a distro: a Windows-built path must reach Linux with `/` separators, both in the `sh -c` calls
//! and in the agent entries written into the distro's files (phase 16: `Path::join` gave `/tmp/x\.hydro\hook.sh`,
//! which Linux reads as one file name).

use std::path::{Path, PathBuf};

use hydrod::hooks::install::Via;
use hydrod::hooks::wsl::linux_display;

#[test]
fn a_path_built_on_windows_is_written_for_the_distro_with_slashes() {
    // What `Path::new(home).join(".hydro").join("hook.sh")` gives on Windows.
    let script = PathBuf::from(r"/home/u\.hydro\hook.sh");
    assert_eq!(linux_display(&script), "/home/u/.hydro/hook.sh");
    assert_eq!(linux_display(Path::new("/home/u/.claude/settings.json")), "/home/u/.claude/settings.json");
    // A home whose path already uses `/` (what the tests and a distro's own `$HOME` give) is left as it is.
    #[cfg(windows)]
    assert_eq!(Via::script(Path::new("/home/u")), PathBuf::from(r"/home/u\.hydro\hook.sh"), "Windows' own separators");
    assert_eq!(linux_display(&Via::script(Path::new("/home/u"))), "/home/u/.hydro/hook.sh");
}
