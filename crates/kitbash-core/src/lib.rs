// kitbash is Copyright (C) 2026 by Eugene Flanagin. Licensed under the MIT License.
//! kitbash core: game library scanner, central versioned pack store, and
//! per-game installer with backup/restore. Shared by the CLI and the GUI.

pub mod authenticode;
pub mod drirc;
pub mod dlssver;
pub mod goverlay;
pub mod install;
pub mod launchlog;
pub mod library;
pub mod optinotes;
pub mod optiscaler;
pub mod log;
pub mod nrpack;
pub mod ngxfsr4;
pub mod paths;
pub mod pe;
pub mod proxy;
pub mod requirements;
pub mod store;
pub mod updates;
mod vdf;
pub mod winereg;

pub use install::{InstallMode, InstallState};
pub use library::Game;
pub use store::{Pack, PackFile};

#[cfg(test)]
pub(crate) mod testutil {
    use std::io::Write;

    /// Point KITBASH_HOME at a temporary folder for the whole test process when no test has set it yet, so a
    /// test that logs or writes config never reaches the real ~/.local/state or ~/.config.
    pub fn sandbox() {
        static HOME: std::sync::OnceLock<tempfile::TempDir> = std::sync::OnceLock::new();
        let d = HOME.get_or_init(|| tempfile::tempdir().unwrap());
        if std::env::var_os("KITBASH_HOME").is_none() {
            std::env::set_var("KITBASH_HOME", d.path());
        }
    }

    /// True when bsdtar (libarchive) is installed. Without it a test that needs it says so on the real stderr,
    /// which the test harness does not capture, so a green run without bsdtar is visible as such.
    pub fn have_bsdtar(test: &str) -> bool {
        let ok = std::process::Command::new("bsdtar").arg("--version").output().is_ok_and(|o| o.status.success());
        if !ok {
            let _ = writeln!(std::io::stderr(), "skipped: bsdtar missing ({test})");
        }
        ok
    }
}
