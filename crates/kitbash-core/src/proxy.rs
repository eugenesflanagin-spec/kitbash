// kitbash is Copyright (C) 2026 by Eugene Flanagin. Licensed under the MIT License.
//! Loader-style mods (OptiScaler and friends) are installed under one of the
//! DLL names the game loads at start-up. kitbash installs the pack's loader
//! file under the name you choose (OptiScaler's default, `dxgi.dll`, when you
//! don't choose), registers the matching Wine DLL override in the game's
//! prefix (these names are Wine builtins, so the copy in the game folder is
//! ignored without it), and takes both out again on uninstall.

use crate::winereg::{self, RegFile};
use crate::{install, log, paths, store, Game, InstallMode, InstallState, Pack};
use anyhow::{bail, ensure, Context, Result};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// The file names OptiScaler documents for itself (its `setup_linux.sh`), in that order.
/// The first one is the default.
pub const NAMES: &[&str] = &["dxgi.dll", "winmm.dll", "version.dll", "dbghelp.dll", "d3d12.dll", "wininet.dll", "winhttp.dll"];

/// The names a loader pack can be installed under.
pub fn names_for(_pack: &Pack) -> &'static [&'static str] {
    NAMES
}

const OVERRIDES_KEY: &str = "Software\\Wine\\DllOverrides";

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Candidate {
    pub name: String,
    /// free | kitbash (this install's own file) | taken (a file kitbash didn't put there)
    pub slot: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct Plan {
    pub candidates: Vec<Candidate>,
    /// The name an install without a chosen name would use: the default name when it is
    /// free (None = it is taken; choose one of the free names).
    pub pick: Option<String>,
    pub current: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct Record {
    pub pack: String,
    pub current: String,
    pub prefix: Option<PathBuf>,
    /// The prefix's DllOverrides value for `current` before kitbash set it.
    pub prev_override: Option<String>,
}

fn record_path_key(key: &str) -> PathBuf {
    paths::data_dir().join("proxy").join(format!("{}.json", key.replace([':', '/'], "-")))
}

fn record_path(game: &Game) -> PathBuf {
    record_path_key(&game.key)
}

fn record_key(key: &str) -> Option<Record> {
    serde_json::from_str(&std::fs::read_to_string(record_path_key(key)).ok()?).ok()
}

pub fn record(game: &Game) -> Option<Record> {
    record_key(&game.key)
}

/// `pack` as it must be placed in this game: a loader pack under the proxy
/// name the game was installed with. Other packs are returned unchanged.
pub fn rename_for(game_key: &str, pack: &Pack) -> Result<Pack> {
    match record_key(game_key) {
        Some(r) if r.pack == pack.id && pack.proxy.is_some() => renamed(pack, &r.current),
        _ => Ok(pack.clone()),
    }
}

fn save_record(game: &Game, r: Option<&Record>) -> Result<()> {
    let p = record_path(game);
    match r {
        Some(r) => install::write_atomic(&p, serde_json::to_string_pretty(r)?.as_bytes()),
        None => match std::fs::remove_file(&p) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.into()),
            _ => Ok(()),
        },
    }
}

fn loader_of(pack: &Pack) -> Result<(usize, Vec<String>)> {
    let want = pack.proxy.as_deref().context(format!("{} has no loader file marked; re-import it with --proxy <file>", pack.id))?;
    let i = pack
        .files
        .iter()
        .position(|f| f.dest.eq_ignore_ascii_case(want) || f.src.eq_ignore_ascii_case(want))
        .with_context(|| format!("{}: marked loader {want} is not in the pack", pack.id))?;
    let others = pack.files.iter().enumerate().filter(|(j, _)| *j != i).map(|(_, f)| f.dest.to_lowercase()).collect();
    Ok((i, others))
}

/// Which of the names are free in the game folder, and the one an install would use.
pub fn plan(game: &Game, pack: &Pack) -> Result<Plan> {
    let (_, pack_names) = loader_of(pack)?;
    let dir = game.target_dir();
    let rec = record(game).filter(|r| r.pack == pack.id);
    let installed: Vec<String> = install::read_state(&dir).map(|s| s.files.into_iter().map(|f| f.dest.to_lowercase()).collect()).unwrap_or_default();
    let candidates: Vec<Candidate> = names_for(pack)
        .iter()
        .filter(|n| !pack_names.contains(&n.to_string()))
        .map(|n| {
            let slot = if installed.contains(&n.to_string()) {
                "kitbash"
            } else if install::find_ci(&dir, n).is_some() {
                "taken"
            } else {
                "free"
            };
            Candidate { name: n.to_string(), slot: slot.into() }
        })
        .collect();
    let pick = match &rec {
        Some(r) => Some(r.current.clone()),
        None => candidates.first().filter(|c| c.slot != "taken").map(|c| c.name.clone()),
    };
    Ok(Plan { candidates, pick, current: rec.map(|r| r.current) })
}

fn stem(name: &str) -> String {
    name.to_lowercase().trim_end_matches(".dll").to_string()
}

/// Set `<stem>=native,builtin` in the prefix; returns the value it had.
fn set_override(prefix: &Path, name: &str) -> Result<Option<String>> {
    let reg = prefix.join("user.reg");
    ensure!(reg.is_file(), "{} has no user.reg (start the game once with Proton first)", prefix.display());
    ensure!(!winereg::prefix_in_use(prefix), "the game is running in {}; close it first", prefix.display());
    let mut r = RegFile::load(&reg)?;
    let prev = r.get(OVERRIDES_KEY, &stem(name));
    r.set(OVERRIDES_KEY, &stem(name), &winereg::string("native,builtin"));
    r.save()?;
    Ok(prev)
}

fn restore_override(prefix: &Path, name: &str, prev: Option<&str>) -> Result<()> {
    let reg = prefix.join("user.reg");
    if !reg.is_file() {
        return Ok(());
    }
    ensure!(!winereg::prefix_in_use(prefix), "the game is running in {}; close it first", prefix.display());
    let mut r = RegFile::load(&reg)?;
    match prev {
        Some(v) => r.set(OVERRIDES_KEY, &stem(name), v),
        None => r.delete(OVERRIDES_KEY, &stem(name)),
    }
    r.save()
}

/// The pack with its loader renamed to `name` and its DLL override list to match.
fn renamed(pack: &Pack, name: &str) -> Result<Pack> {
    let (i, _) = loader_of(pack)?;
    let mut p = pack.clone();
    let old = stem(&p.files[i].dest);
    p.files[i].dest = name.to_string();
    p.dll_overrides.retain(|d| stem(d) != old);
    if !p.dll_overrides.iter().any(|d| stem(d) == stem(name)) {
        p.dll_overrides.push(stem(name));
    }
    Ok(p)
}

/// What would block installing `pack` with its loader under `name`.
pub fn preflight(game: &Game, pack: &Pack, name: &str) -> Result<Vec<String>> {
    let p = renamed(pack, name)?;
    let dir = game.target_dir();
    let installed: Vec<String> = install::read_state(&dir).map(|s| s.files.into_iter().map(|f| f.dest).collect()).unwrap_or_default();
    // an OptiScaler-type pack clashes with an OptiScaler that's already there (OptiScaler.ini
    // beside the exe, not put there by kitbash)
    let is_opti = pack.proxy.as_deref().is_some_and(|l| l.eq_ignore_ascii_case(crate::optiscaler::LOADER));
    let foreign_opti = is_opti && !installed.iter().any(|f| f.eq_ignore_ascii_case("OptiScaler.ini")) && game.optiscaler.is_some();
    if !foreign_opti {
        return Ok(install::preflight(game, &p));
    }
    // one clear message instead of per-file "rename the pack" advice that doesn't apply here
    let mut why = Vec::new();
    if !game.anticheat.is_empty() {
        why.push(format!("anti-cheat present ({}); injected DLLs can get you banned", game.anticheat.join(", ")));
    }
    why.extend(install::pack_dest_problems(&p));
    why.push(
        "This game already has OptiScaler (probably from GOverlay). Installing this copy too would load two OptiScalers. \
         Remove the other copy for this game first, then install here."
            .to_string(),
    );
    Ok(why)
}

/// Install `pack_id` with its loader under `name` (None = the default name, if it is free).
pub fn install(game: &Game, pack_id: &str, mode: InstallMode, force: bool, name: Option<&str>) -> Result<InstallState> {
    let pack = store::active(pack_id)?;
    let plan = plan(game, &pack)?;
    let name = match name {
        Some(n) => {
            let n = n.to_lowercase();
            let n = if n.ends_with(".dll") { n } else { format!("{n}.dll") };
            ensure!(names_for(&pack).contains(&n.as_str()), "{n} is not one of the proxy names for {} ({})", pack.id, names_for(&pack).join(", "));
            n
        }
        None => plan.pick.clone().with_context(|| {
            let free: Vec<&str> = plan.candidates.iter().filter(|c| c.slot == "free").map(|c| c.name.as_str()).collect();
            format!(
                "{} is taken in {}; choose another name ({})",
                NAMES[0],
                game.target_dir().display(),
                if free.is_empty() { "none is free".to_string() } else { format!("free: {}", free.join(", ")) }
            )
        })?,
    };
    let p = renamed(&pack, &name)?;
    let why = preflight(game, &pack, &name)?;
    if !why.is_empty() && !force {
        bail!("refusing to install into {}:\n  - {}\n(--force overrides these checks, except a pack file replacing a game folder, which is never allowed)", game.title, why.join("\n  - "));
    }
    let prev_override = match &game.prefix {
        Some(pfx) => set_override(pfx, &name)?,
        None => None,
    };
    let s = match install::install_dir(&game.target_dir(), &game.key, &p, mode) {
        Ok(s) => s,
        Err(e) => {
            if let Some(pfx) = &game.prefix {
                let _ = restore_override(pfx, &name, prev_override.as_deref());
            }
            return Err(e);
        }
    };
    save_record(game, Some(&Record { pack: pack.id.clone(), current: name.clone(), prefix: game.prefix.clone(), prev_override }))?;
    log::line(format!("proxy: {}@{} as {name} in {}", pack.id, pack.version, game.key));
    Ok(s)
}

/// Undo what `install` did to the prefix and forget the record. Call after
/// `install::uninstall`.
pub fn forget(game: &Game) -> Result<()> {
    forget_key(&game.key)
}

/// [`forget`] by game key, for games no longer in the library.
pub fn forget_key(key: &str) -> Result<()> {
    if let Some(r) = record_key(key) {
        if let Some(pfx) = &r.prefix {
            restore_override(pfx, &r.current, r.prev_override.as_deref())?;
        }
        match std::fs::remove_file(record_path_key(key)) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e.into()),
            _ => {}
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::Launch;

    fn game(root: &Path, exe: &str) -> Game {
        Game {
            key: "manual:test".into(),
            source: "manual".into(),
            title: "Test".into(),
            root: root.into(),
            exe: Some(root.join(exe)),
            alt_exes: vec![],
            prefix: None,
            launch: Launch { kind: "exe".into(), target: String::new(), via: "manual".into() },
            steam_appid: None,
            upscalers: vec![],
            optiscaler: None,
            anticheat: vec![],
            managed: None,
        }
    }

    fn pack() -> Pack {
        Pack {
            id: "opti".into(),
            name: "OptiScaler".into(),
            version: "1".into(),
            abi: 1,
            files: vec![
                crate::PackFile { src: "OptiScaler.dll".into(), dest: "OptiScaler.dll".into(), sha256: String::new() },
                crate::PackFile { src: "version.dll".into(), dest: "version.dll".into(), sha256: String::new() },
            ],
            dll_overrides: vec![],
            notes: String::new(),
            proxy: Some("OptiScaler.dll".into()),
        }
    }

    #[test]
    fn default_name_when_free_and_skips_the_packs_own_names() {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join("game.exe"), b"MZ").unwrap();
        let p = plan(&game(d.path(), "game.exe"), &pack()).unwrap();
        let names: Vec<&str> = p.candidates.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(names[0], "dxgi.dll");
        assert!(!names.contains(&"version.dll"), "the pack ships its own version.dll");
        assert_eq!(p.pick.as_deref(), Some("dxgi.dll"));
    }

    #[test]
    fn taken_default_means_no_pick() {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join("game.exe"), b"MZ").unwrap();
        // someone else's dxgi.dll
        std::fs::write(d.path().join("dxgi.dll"), b"MZ other").unwrap();
        let p = plan(&game(d.path(), "game.exe"), &pack()).unwrap();
        assert_eq!(p.candidates[0].slot, "taken");
        assert_eq!(p.pick, None);
        assert!(p.candidates.iter().any(|c| c.name == "winmm.dll" && c.slot == "free"));
    }

    #[test]
    fn names_are_matched_like_wine_does_ignoring_case() {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join("game.exe"), b"MZ").unwrap();
        std::fs::write(d.path().join("DXGI.DLL"), b"MZ other").unwrap();
        let p = plan(&game(d.path(), "game.exe"), &pack()).unwrap();
        assert_eq!(p.candidates[0].slot, "taken", "DXGI.DLL is dxgi.dll to Wine");
        assert_eq!(p.pick, None);
    }

    #[test]
    fn existing_optiscaler_gets_one_clear_warning() {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join("game.exe"), b"MZ").unwrap();
        std::fs::write(d.path().join("dxgi.dll"), b"MZ").unwrap();
        std::fs::write(d.path().join("OptiScaler.ini"), b"[Log]\n").unwrap();
        let mut g = game(d.path(), "game.exe");
        g.optiscaler = Some(d.path().to_path_buf());
        let why = preflight(&g, &pack(), "winmm.dll").unwrap();
        assert_eq!(why.len(), 1, "{why:?}");
        assert!(why[0].contains("already has OptiScaler"));
    }

    #[test]
    fn renamed_moves_override_with_the_name() {
        let mut p = pack();
        p.dll_overrides = vec!["optiscaler".into(), "version".into()];
        let r = renamed(&p, "winmm.dll").unwrap();
        assert_eq!(r.files[0].dest, "winmm.dll");
        assert_eq!(r.dll_overrides, ["version", "winmm"]);
    }
}
