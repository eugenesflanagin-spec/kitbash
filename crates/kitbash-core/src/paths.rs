// kitbash is Copyright (C) 2026 by Eugene Flanagin. Licensed under the MIT License.
//! XDG locations. `KITBASH_HOME` overrides everything (used by tests).

use std::path::PathBuf;

fn base(kind: &str, fallback: Option<PathBuf>) -> PathBuf {
    if let Ok(h) = std::env::var("KITBASH_HOME") {
        return PathBuf::from(h).join(kind);
    }
    fallback.unwrap_or_else(|| PathBuf::from("/tmp")).join("kitbash")
}

/// Central store: `<data>/store/<pack>/<version>/` plus `registry.json`.
pub fn data_dir() -> PathBuf {
    base("data", dirs::data_dir())
}
pub fn store_dir() -> PathBuf {
    data_dir().join("store")
}
pub fn cache_dir() -> PathBuf {
    base("cache", dirs::cache_dir())
}
pub fn config_dir() -> PathBuf {
    base("config", dirs::config_dir())
}
pub fn state_dir() -> PathBuf {
    base("state", dirs::state_dir())
}
pub fn log_file() -> PathBuf {
    state_dir().join("manager.log")
}
pub fn library_cache() -> PathBuf {
    cache_dir().join("library.json")
}
/// Index of every game dir kitbash has installed into (so `sync` can find them).
pub fn installs_index() -> PathBuf {
    data_dir().join("installs.json")
}
pub fn manual_games() -> PathBuf {
    config_dir().join("manual.json")
}

pub fn home() -> PathBuf {
    dirs::home_dir().unwrap_or_else(|| PathBuf::from("/"))
}
