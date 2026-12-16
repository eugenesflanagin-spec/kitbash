// kitbash is Copyright (C) 2026 by Eugene Flanagin. Licensed under the MIT License.
//! Setup checklist: every outside piece kitbash can use, whether it's there,
//! and what to do when it isn't. Downloads happen only when the user asks
//! (`fetch`), from official sources, with size/hash checks.

use crate::{goverlay, library, log, paths, store, updates};
use anyhow::{bail, Context, Result};
use serde::Serialize;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize)]
pub struct Action {
    /// download (kitbash fetches it) | command (copy & run) | url (open) | import (pick a file)
    pub kind: String,
    pub label: String,
    /// download: component id; command: the command; url: the address; import: what to import
    pub arg: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct Requirement {
    pub id: String,
    pub name: String,
    pub needed_for: String,
    /// ok | missing | warn
    pub status: String,
    pub detail: String,
    pub actions: Vec<Action>,
    /// kitbash works without it
    pub optional: bool,
}

fn on_path(cmd: &str) -> bool {
    std::env::var_os("PATH").is_some_and(|p| std::env::split_paths(&p).any(|d| d.join(cmd).is_file()))
}

/// The Linux family this PC belongs to, from `/etc/os-release` (`ID` and
/// `ID_LIKE`): "arch", "debian", "fedora", "suse" or "other".
pub fn distro_family() -> &'static str {
    let t = std::fs::read_to_string("/etc/os-release").unwrap_or_default();
    let ids: Vec<String> = t
        .lines()
        .filter_map(|l| l.strip_prefix("ID=").or_else(|| l.strip_prefix("ID_LIKE=")))
        .flat_map(|v| v.trim_matches('"').split_whitespace().map(str::to_lowercase).collect::<Vec<_>>())
        .collect();
    let has = |x: &str| ids.iter().any(|i| i == x);
    if has("arch") {
        "arch"
    } else if has("debian") || has("ubuntu") {
        "debian"
    } else if has("fedora") || has("rhel") {
        "fedora"
    } else if has("suse") || has("opensuse") {
        "suse"
    } else {
        "other"
    }
}

/// The command that installs a well-known package on this PC's distribution.
/// `name` is one of: steam, gamemode, goverlay, 7zip, bsdtar, vulkan-tools.
pub fn install_command(name: &str) -> String {
    install_command_for(distro_family(), name)
}

pub fn install_command_for(family: &str, name: &str) -> String {
    let pkgs = match (family, name) {
        ("arch", "gamemode") => "gamemode lib32-gamemode",
        ("arch", "bsdtar") => "libarchive",
        ("debian", "steam") => "steam-installer",
        ("debian", "bsdtar") => "libarchive-tools",
        ("debian", "7zip") => "7zip",
        ("fedora", "7zip") => "7zip",
        (_, n) => n,
    };
    match family {
        "arch" => format!("sudo pacman -S {pkgs}"),
        "debian" => format!("sudo apt install {pkgs}"),
        "fedora" => format!("sudo dnf install {pkgs}"),
        "suse" => format!("sudo zypper install {pkgs}"),
        _ => format!("install {pkgs} with your distribution's package manager"),
    }
}

fn act(kind: &str, label: &str, arg: &str) -> Action {
    Action { kind: kind.into(), label: label.into(), arg: arg.into() }
}

fn steam_root() -> Option<PathBuf> {
    let h = paths::home();
    [h.join(".local/share/Steam"), h.join(".steam/steam"), h.join(".var/app/com.valvesoftware.Steam/.local/share/Steam")]
        .into_iter()
        .find(|p| p.join("steamapps").is_dir())
}

fn compat_tools(steam: &Path) -> Vec<String> {
    let mut v: Vec<String> = std::fs::read_dir(steam.join("compatibilitytools.d"))
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().join("proton").is_file())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    v.sort();
    v
}

/// Do any Steam launch options call gamemoderun?
fn launch_options_use(word: &str) -> bool {
    let Some(s) = steam_root() else { return false };
    std::fs::read_dir(s.join("userdata"))
        .into_iter()
        .flatten()
        .flatten()
        .any(|u| std::fs::read_to_string(u.path().join("config/localconfig.vdf")).is_ok_and(|t| t.lines().any(|l| l.contains("\"LaunchOptions\"") && l.contains(word))))
}

pub fn check() -> Vec<Requirement> {
    let mut out = Vec::new();
    let pkg = install_command;

    // Steam + Proton
    match steam_root() {
        Some(s) => {
            let tools = compat_tools(&s);
            out.push(Requirement {
                id: "steam".into(),
                name: "Steam".into(),
                needed_for: "the game library, launching, Proton prefixes".into(),
                status: "ok".into(),
                detail: format!("{} · {} custom Proton build(s){}", s.display(), tools.len(), if tools.is_empty() { "" } else { " in compatibilitytools.d" }),
                actions: vec![],
                optional: false,
            });
        }
        None => out.push(Requirement {
            id: "steam".into(),
            name: "Steam".into(),
            needed_for: "the game library, launching, Proton prefixes".into(),
            status: "missing".into(),
            detail: "No Steam library found. Heroic, Lutris and games added by hand still work.".into(),
            actions: vec![act("command", "Install Steam", &pkg("steam")), act("url", "Steam for Linux", "https://store.steampowered.com/about/")],
            optional: true,
        }),
    }

    // gamemoderun used but missing = every such launch exits 127
    if launch_options_use("gamemoderun") {
        let ok = on_path("gamemoderun");
        out.push(Requirement {
            id: "gamemode".into(),
            name: "GameMode (gamemoderun)".into(),
            needed_for: "games whose Steam launch options call gamemoderun".into(),
            status: if ok { "ok" } else { "missing" }.into(),
            detail: if ok {
                "Installed. If games still exit at once with code 127, see the Launch log tab.".into()
            } else {
                "Your launch options call gamemoderun but it isn't installed: those games exit at once (code 127).".into()
            },
            actions: if ok { vec![] } else { vec![act("command", "Install GameMode", &pkg("gamemode"))] },
            optional: false,
        });
    }

    // GOverlay (optional)
    let gov = goverlay::installed();
    out.push(Requirement {
        id: "goverlay".into(),
        name: "GOverlay".into(),
        needed_for: "optional: its launcher (bgmod) for MangoHud/OptiScaler; kitbash can do OptiScaler on its own".into(),
        status: if gov { "ok" } else { "missing" }.into(),
        detail: if gov { format!("{}", goverlay::global_dir().display()) } else { "Not installed. Not needed: kitbash installs OptiScaler itself and writes the DLL override into each game's prefix.".into() },
        actions: if gov { vec![] } else { vec![act("command", "Install GOverlay", &pkg("goverlay")), act("url", "GOverlay project", "https://github.com/benjamimgois/goverlay")] },
        optional: true,
    });

    // OptiScaler pack
    let opti = store::active("optiscaler").ok();
    out.push(Requirement {
        id: "optiscaler".into(),
        name: "OptiScaler".into(),
        needed_for: "installing OptiScaler into games from kitbash".into(),
        status: if opti.is_some() { "ok" } else { "missing" }.into(),
        detail: opti.map(|p| format!("{} in the store", p.version)).unwrap_or_else(|| "Not in kitbash's store yet.".into()),
        actions: vec![act("download", "Get OptiScaler (GOverlay's build if you have one, else the official GitHub release)", "optiscaler")],
        optional: true,
    });

    // DLSS DLLs: the user's own copies, never downloaded by kitbash
    for (slot, pack, file, name) in [
        ("sr", "nvngx-dlss", "nvngx_dlss.dll", "DLSS Super Resolution"),
        ("rr", "nvngx-dlssd", "nvngx_dlssd.dll", "DLSS Ray Reconstruction"),
        ("fg", "nvngx-dlssg", "nvngx_dlssg.dll", "DLSS Frame Generation"),
    ] {
        let p = store::active(pack).ok();
        out.push(Requirement {
            id: format!("dlss-{slot}"),
            name: format!("{name} ({file}, your own copy)"),
            needed_for: "DLSS versions tab (swapping versions); OpenRR may need nvngx_dlssd.dll".into(),
            status: if p.is_some() { "ok" } else { "missing" }.into(),
            detail: p
                .map(|p| format!("{} in the store", p.version))
                .unwrap_or_else(|| "Not in the store. kitbash ships and downloads no NVIDIA files: import a copy you already have (for example from a game you own).".into()),
            actions: vec![act("import", &format!("Import {file}…"), "dlss")],
            optional: true,
        });
    }

    // games found at all
    let n = library::cached().map(|g| g.len()).unwrap_or(0);
    out.push(Requirement {
        id: "library".into(),
        name: "Game library".into(),
        needed_for: "everything per game".into(),
        status: if n > 0 { "ok" } else { "warn" }.into(),
        detail: format!("{n} game(s) found"),
        actions: if n > 0 { vec![] } else { vec![act("download", "Scan for games now", "scan")] },
        optional: false,
    });
    out
}

/// Official page to download from by hand when kitbash's download fails.
pub fn manual_page(id: &str) -> Option<&'static str> {
    Some(match id {
        "optiscaler" => "https://github.com/optiscaler/OptiScaler/releases",
        _ => return None,
    })
}

/// A download error in plain words, with what to do about it.
pub fn explain_failure(id: &str, err: &str) -> String {
    let e = err.to_lowercase();
    let why = if e.contains("http 403") || e.contains("rate limit") {
        "GitHub refused the request: it allows about 60 anonymous requests an hour. Try again in an hour."
    } else if e.contains("http 404") {
        "The file isn't where it used to be (the release may have been renamed or removed)."
    } else if e.contains("sha-256") || e.contains("doesn't match") || e.contains("expected") && e.contains("bytes") {
        "The download didn't match its published checksum, so it was thrown away. Try again; if it keeps failing, the file on the server may be broken."
    } else if e.contains("dns") || e.contains("resolve") || e.contains("connection refused") || e.contains("network is unreachable") || e.contains("connect") {
        "Couldn't reach the server. Check your internet connection and try again."
    } else if e.contains("timed out") || e.contains("download stopped") {
        "The download stopped before it finished. Press the button again to start it over."
    } else if e.contains("7z") || e.contains("7-zip") {
        "Unpacking failed. Download the release yourself and import the file."
    } else {
        "Something went wrong (details below)."
    };
    let manual = manual_page(id).map(|u| format!(" You can also download it yourself from {u} and import the file.")).unwrap_or_default();
    format!("{why}{manual}\n\nDetails: {err}")
}

/// Run a "download" action. Returns a one-line result.
pub fn fetch(id: &str) -> Result<String> {
    fetch_inner(id).map_err(|e| {
        let msg = format!("{e:#}");
        log::line(format!("setup: {id} failed: {msg}"));
        anyhow::anyhow!(explain_failure(id, &msg))
    })
}

fn fetch_inner(id: &str) -> Result<String> {
    match id {
        "optiscaler" => {
            let (avail, errors) = updates::check();
            // GOverlay's local edge build first (no download), then GOverlay's
            // other builds, then the official GitHub release
            let rank = |a: &&updates::Available| {
                if a.source.starts_with("GOverlay") && a.source.contains("edge") {
                    0
                } else if a.source.starts_with("GOverlay") {
                    1
                } else {
                    2
                }
            };
            let pick = avail
                .iter()
                .filter(|a| a.pack == "optiscaler")
                .min_by(|a, b| rank(a).cmp(&rank(b)).then(b.published.cmp(&a.published)))
                .with_context(|| format!("no OptiScaler release found{}", if errors.is_empty() { String::new() } else { format!(" ({})", errors.join("; ")) }))?;
            let p = updates::fetch(pick)?;
            Ok(format!("OptiScaler {} is in the store and active", p.version))
        }
        "scan" => Ok(format!("{} game(s) found", library::scan()?.len())),
        other => bail!("nothing to download for {other}"),
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn install_commands_follow_the_distribution() {
        assert_eq!(super::install_command_for("arch", "gamemode"), "sudo pacman -S gamemode lib32-gamemode");
        assert_eq!(super::install_command_for("debian", "steam"), "sudo apt install steam-installer");
        assert_eq!(super::install_command_for("fedora", "goverlay"), "sudo dnf install goverlay");
        assert!(super::install_command_for("other", "goverlay").contains("your distribution"));
    }

    #[test]
    fn failures_in_plain_words() {
        assert!(super::explain_failure("optiscaler", "https://api.github.com/x: HTTP 403 Forbidden").contains("60 anonymous requests"));
        assert!(super::explain_failure("optiscaler", "x: Dns Failed: resolve dns name").contains("internet connection"));
        assert!(super::explain_failure("scan", "download's SHA-256 is a, expected b").contains("checksum"));
        assert!(super::explain_failure("optiscaler", "HTTP 404").contains("github.com/optiscaler"));
    }
}
