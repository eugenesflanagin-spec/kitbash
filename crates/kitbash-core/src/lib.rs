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
