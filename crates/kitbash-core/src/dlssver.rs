// kitbash is Copyright (C) 2026 by Eugene Flanagin. Licensed under the MIT License.
//! DLSS versions per game: see which nvngx_dlss / dlssd / dlssg files a game
//! has, keep a one-time "Baseline" snapshot of them, and swap in any version
//! from the store (or back to Baseline) for A/B runs. Profiles name a set of
//! choices. kitbash never changes these files while the game is running.

use crate::{authenticode, goverlay, install, launchlog, log, paths, pe, store, Game};
use anyhow::{bail, ensure, Context, Result};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// (kind, file name, store pack id)
pub const KINDS: &[(&str, &str, &str)] = &[
    ("sr", "nvngx_dlss.dll", "nvngx-dlss"),
    ("rr", "nvngx_dlssd.dll", "nvngx-dlssd"),
    ("fg", "nvngx_dlssg.dll", "nvngx-dlssg"),
];
pub const BASELINE: &str = "baseline";

fn kind_of(name: &str) -> Option<&'static str> {
    KINDS.iter().find(|(_, f, _)| name.eq_ignore_ascii_case(f)).map(|(k, _, _)| *k)
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Loc {
    /// Path relative to the game root.
    pub rel: String,
    pub kind: String,
    pub version: Option<String>,
    pub sha256: String,
    /// intact / MODIFIED / unsigned …
    pub signature: String,
    /// Sits in the game's OptiScaler folder (OptiScaler's own copy).
    pub optiscaler: bool,
    /// What this file currently is: "baseline", "nvngx-dlss@310.9.16", or None.
    pub matches: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Baseline {
    pub taken_at: String,
    pub files: Vec<Loc>,
    /// Reasons the snapshot may not be the game's original files.
    pub doubts: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Version {
    pub kind: String,
    /// "baseline" or a store version.
    pub id: String,
    pub label: String,
    pub file_version: Option<String>,
    pub signature: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct View {
    pub game_key: String,
    pub files: Vec<Loc>,
    pub baseline: Option<Baseline>,
    pub versions: Vec<Version>,
    /// file (rel) -> version picked through kitbash; absent = Baseline
    pub selected: BTreeMap<String, String>,
    pub warnings: Vec<String>,
    pub running: bool,
}

fn safe_key(game: &Game) -> String {
    game.key.replace([':', '/', '\\'], "-")
}
fn baseline_dir(game: &Game) -> PathBuf {
    paths::data_dir().join("dlss-baseline").join(safe_key(game))
}
fn state_path(game: &Game) -> PathBuf {
    paths::data_dir().join("dlss-state").join(format!("{}.json", safe_key(game)))
}
fn profiles_path() -> PathBuf {
    paths::data_dir().join("dlss-profiles.json")
}

fn file_info(path: &Path) -> Result<(Option<String>, String, String)> {
    let d = std::fs::read(path).with_context(|| format!("read {}", path.display()))?;
    let version = pe::version_string(&d, "FileVersion").map(|v| v.replace(", ", ".").replace(',', "."));
    let sha = {
        use sha2::{Digest, Sha256};
        hex::encode(Sha256::digest(&d))
    };
    let sig = match authenticode::check_bytes(&d) {
        Ok(authenticode::SigStatus::Intact { .. }) => "intact".into(),
        Ok(authenticode::SigStatus::Modified { .. }) => "MODIFIED after signing".into(),
        Ok(authenticode::SigStatus::Unsigned) => "unsigned".into(),
        Ok(authenticode::SigStatus::Unchecked { reason, .. }) => format!("not checked ({reason})"),
        Err(e) => format!("error: {e}"),
    };
    Ok((version, sha, sig))
}

/// Every DLSS file under the game root (depth-limited), real files only.
pub fn scan(game: &Game) -> Result<Vec<Loc>> {
    let root = &game.root;
    let mut out = Vec::new();
    // kitbash's own backups (`.kitbash/backup`, `.kitbash/modified`) are never the game's files
    for e in walkdir::WalkDir::new(root).max_depth(6).into_iter().filter_entry(|e| e.file_name() != ".kitbash").filter_map(|e| e.ok()) {
        if !e.file_type().is_file() {
            continue;
        }
        let Some(kind) = kind_of(&e.file_name().to_string_lossy()) else { continue };
        let (version, sha256, signature) = file_info(e.path())?;
        out.push(Loc {
            rel: e.path().strip_prefix(root)?.to_string_lossy().into_owned(),
            kind: kind.into(),
            version,
            sha256,
            signature,
            optiscaler: game.optiscaler.as_deref().is_some_and(|o| e.path().parent() == Some(o))
                && e.path().parent().is_some_and(|d| d.join("OptiScaler.ini").is_file()),
            matches: None,
        });
    }
    out.sort_by(|a, b| a.rel.cmp(&b.rel));
    Ok(out)
}

pub fn baseline(game: &Game) -> Option<Baseline> {
    serde_json::from_str(&std::fs::read_to_string(baseline_dir(game).join("baseline.json")).ok()?).ok()
}

fn store_hashes() -> BTreeMap<String, String> {
    let mut m = BTreeMap::new();
    for (_, file, pack) in KINDS {
        for p in store::list().into_iter().filter(|p| p.id == *pack) {
            if let Some(f) = p.files.iter().find(|f| f.dest.eq_ignore_ascii_case(file)) {
                m.insert(f.sha256.clone(), format!("{}@{}", p.id, p.version));
            }
        }
    }
    m
}

/// Take the Baseline snapshot (once; `force` retakes it).
/// Hashes of the nvngx_* DLLs GOverlay ships with its OptiScaler builds
/// (bgmod copies these into every game it launches).
fn goverlay_hashes() -> BTreeMap<String, String> {
    let mut m = BTreeMap::new();
    let base = paths::home().join(".local/share/goverlay");
    for e in std::fs::read_dir(&base).into_iter().flatten().flatten() {
        let n = e.file_name().to_string_lossy().into_owned();
        if !n.starts_with("optiscaler-") {
            continue;
        }
        for (_, file, _) in KINDS {
            if let Ok((_, sha, _)) = file_info(&e.path().join(file)) {
                m.insert(sha, format!("GOverlay's {n}/{file}"));
            }
        }
    }
    m
}

/// Take the Baseline snapshot (once; `force` retakes it). Retaking is refused
/// while kitbash has a version swapped in: the old Baseline is the only copy
/// of the game's own files, so put Baseline back first. A new snapshot is
/// staged and only replaces the old one once it is complete.
pub fn snapshot(game: &Game, force: bool) -> Result<Baseline> {
    if let Some(b) = baseline(game) {
        if !force {
            return Ok(b);
        }
        ensure!(
            load_state(game).is_empty(),
            "kitbash has a DLSS version swapped into {}; put Baseline back first (the current Baseline is the only copy of the game's own files)",
            game.title
        );
    }
    ensure!(!game.steam_appid.is_some_and(launchlog::is_running), "{} is running; close it first", game.title);
    let files = scan(game)?;
    ensure!(!files.is_empty(), "{} has no DLSS files", game.title);
    let mut known = store_hashes();
    known.extend(goverlay_hashes());
    let mut doubts = Vec::new();
    for f in &files {
        if let Some(k) = known.get(&f.sha256) {
            doubts.push(format!("{} is identical to {k}: it was probably put there by Proton's DLSS upgrade, GOverlay or OptiScaler, not shipped by the game.", f.rel));
        }
        if f.signature.starts_with("MODIFIED") {
            doubts.push(format!("{} was modified after NVIDIA signed it.", f.rel));
        }
    }
    if !doubts.is_empty() {
        doubts.push("For the game's true originals: Steam → Properties → Installed Files → Verify integrity, then Retake baseline.".into());
    }
    let dir = baseline_dir(game);
    // explicit suffixes: with_extension would replace e.g. ".exe" in manual-game keys
    let sibling = |sfx: &str| dir.with_file_name(format!("{}.{sfx}", dir.file_name().unwrap().to_string_lossy()));
    let stage = sibling("new");
    let _ = std::fs::remove_dir_all(&stage);
    std::fs::create_dir_all(&stage)?;
    let b = Baseline { taken_at: chrono::Local::now().format("%Y-%m-%d %H:%M").to_string(), files, doubts };
    let r = (|| -> Result<()> {
        for f in &b.files {
            let to = stage.join("files").join(&f.rel);
            std::fs::create_dir_all(to.parent().unwrap())?;
            std::fs::copy(game.root.join(&f.rel), &to)?;
        }
        std::fs::write(stage.join("baseline.json"), serde_json::to_string_pretty(&b)?)?;
        Ok(())
    })();
    if let Err(e) = r {
        let _ = std::fs::remove_dir_all(&stage);
        return Err(e.context("baseline snapshot failed; the previous one is unchanged"));
    }
    let old = sibling("old");
    let _ = std::fs::remove_dir_all(&old);
    if dir.exists() {
        std::fs::rename(&dir, &old)?;
    }
    std::fs::rename(&stage, &dir)?;
    let _ = std::fs::remove_dir_all(&old);
    let _ = std::fs::remove_file(state_path(game));
    log::line(format!("dlss: baseline of {} taken ({} files)", game.title, b.files.len()));
    Ok(b)
}

/// Versions available for each kind: Baseline (if taken) + every store version.
pub fn versions(game: &Game) -> Vec<Version> {
    let mut out = Vec::new();
    let base = baseline(game);
    for (kind, file, pack) in KINDS {
        if let Some(b) = &base {
            if let Some(f) = b.files.iter().find(|f| f.kind == *kind && !f.optiscaler).or_else(|| b.files.iter().find(|f| f.kind == *kind)) {
                out.push(Version {
                    kind: kind.to_string(),
                    id: BASELINE.into(),
                    label: format!("Baseline ({})", f.version.as_deref().unwrap_or("?")),
                    file_version: f.version.clone(),
                    signature: f.signature.clone(),
                });
            }
        }
        let mut ps: Vec<_> = store::list().into_iter().filter(|p| p.id == *pack).collect();
        ps.sort_by(|a, b| b.version.cmp(&a.version));
        for p in ps {
            let path = p.dir().join(p.files.iter().find(|f| f.dest.eq_ignore_ascii_case(file)).map(|f| f.src.as_str()).unwrap_or(file));
            let (fv, _, sig) = file_info(&path).unwrap_or((None, String::new(), "missing".into()));
            out.push(Version { kind: kind.to_string(), id: p.version.clone(), label: format!("{} — {}", p.version, p.name), file_version: fv, signature: sig });
        }
    }
    out
}

fn load_state(game: &Game) -> BTreeMap<String, String> {
    std::fs::read_to_string(state_path(game)).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}

pub fn warnings(game: &Game) -> Vec<String> {
    let mut w = Vec::new();
    let gs = goverlay::status();
    if gs.installed && gs.env.iter().any(|e| e.key == "PROTON_DLSS_UPGRADE" && e.value.as_deref().is_some_and(|v| v != "0")) {
        w.push("GOverlay sets PROTON_DLSS_UPGRADE=1: Proton replaces the game's DLSS files with the newest version at every launch, so the version you pick here gets overwritten. Turn it off (button below or GOverlay tab → Environment) for exact versions.".into());
    }
    if gs.installed && gs.config.iter().any(|k| k.key == "GOVERLAY_OPTISCALER" && (k.value == "1" || k.value == "true"))  {
        w.push("GOverlay's OptiScaler is on: at every launch through GOverlay it copies OptiScaler's own nvngx_dlss*.dll into the game, replacing the version you pick here. Turn GOverlay's OptiScaler off for this test (GOverlay tab → Launch config), or launch without GOverlay.".into());
    }
    if let Ok(doc) = crate::optiscaler::read_ini(game) {
        if let Some(k) = doc.keys.iter().find(|k| k.section == "Libraries" && k.name == "NvngxDlssPath" && k.value != "auto" && !k.value.is_empty()) {
            w.push(format!("This game's OptiScaler.ini loads DLSS SR from {} ([Libraries] NvngxDlssPath), not from the game folder.", k.value));
        }
    }
    w
}

pub fn view(game: &Game) -> Result<View> {
    let mut files = scan(game)?;
    let base = baseline(game);
    let known = store_hashes();
    for f in &mut files {
        f.matches = if base.as_ref().is_some_and(|b| b.files.iter().any(|x| x.rel == f.rel && x.sha256 == f.sha256)) {
            Some(BASELINE.into())
        } else {
            known.get(&f.sha256).cloned()
        };
    }
    Ok(View {
        game_key: game.key.clone(),
        versions: versions(game),
        selected: load_state(game),
        warnings: warnings(game),
        running: game.steam_appid.is_some_and(launchlog::is_running),
        baseline: base,
        files,
    })
}

fn major(v: Option<&str>) -> Option<u32> {
    v?.split('.').next()?.parse().ok()
}

/// DLSS 1.x has a different interface from 2.x/3xx: never swapped as part of
/// "all files of this kind", only when picked on its own.
fn is_dlss1(f: &Loc) -> bool {
    f.kind == "sr" && major(f.version.as_deref()).is_some_and(|m| m < 2)
}

/// Put `choice` ("baseline" or a store version) into the files of `kind`:
/// just `rel` when given, else all of them except DLSS 1.x copies. The
/// Baseline is taken first if it doesn't exist yet.
pub fn apply(game: &Game, kind: &str, choice: &str, rel: Option<&str>) -> Result<View> {
    let (_, file, pack) = KINDS.iter().find(|(k, _, _)| *k == kind).with_context(|| format!("unknown DLSS kind {kind}"))?;
    ensure!(!game.steam_appid.is_some_and(launchlog::is_running), "{} is running; close it first", game.title);
    let _lock = install::lock()?;
    let base = snapshot(game, false)?;
    let targets: Vec<&Loc> = base
        .files
        .iter()
        .filter(|f| f.kind == kind)
        .filter(|f| match rel {
            Some(r) => f.rel == r,
            None => !is_dlss1(f) || choice == BASELINE,
        })
        .collect();
    ensure!(!targets.is_empty(), "{} has no {file}{}", game.title, rel.map(|r| format!(" at {r}")).unwrap_or_default());
    // check every source and destination before touching the game
    let mut plan = Vec::new();
    for t in &targets {
        let dest = game.root.join(&t.rel);
        let src = if choice == BASELINE {
            baseline_dir(game).join("files").join(&t.rel)
        } else {
            let p = store::load(pack, choice)?;
            let f = p.files.iter().find(|f| f.dest.eq_ignore_ascii_case(file)).with_context(|| format!("{pack}@{choice} has no {file}"))?;
            p.dir().join(&f.src)
        };
        ensure!(src.is_file(), "{} is missing; nothing was changed", src.display());
        ensure!(!std::fs::symlink_metadata(&dest).map(|m| m.file_type().is_symlink()).unwrap_or(false), "{} is a link; refusing to write through it", dest.display());
        plan.push((t.rel.clone(), src, dest));
    }
    // swap file by file, recording each one, so state always matches the files
    std::fs::create_dir_all(state_path(game).parent().unwrap())?;
    let mut st = load_state(game);
    for (rel, src, dest) in &plan {
        let tmp = dest.with_extension("dll.kitbash-tmp");
        if let Err(e) = std::fs::copy(src, &tmp).and_then(|_| std::fs::rename(&tmp, dest)) {
            let _ = std::fs::remove_file(&tmp);
            return Err(anyhow::anyhow!(e).context(format!("swapping {rel} failed; files before it were changed and are recorded")));
        }
        if choice == BASELINE {
            st.remove(rel);
        } else {
            st.insert(rel.clone(), choice.into());
        }
        install::write_atomic(&state_path(game), serde_json::to_string_pretty(&st)?.as_bytes())?;
    }
    let skipped = base.files.iter().filter(|f| f.kind == kind && rel.is_none() && is_dlss1(f) && choice != BASELINE).count();
    log::line(format!(
        "dlss: {} {kind} -> {choice} ({} file(s){})",
        game.title,
        targets.len(),
        if skipped > 0 { format!(", {skipped} DLSS 1.x copy kept") } else { String::new() }
    ));
    view(game)
}

// ---------- profiles ----------

/// name -> (kind -> choice)
pub type Profiles = BTreeMap<String, BTreeMap<String, String>>;

#[derive(Debug, Clone, Serialize)]
pub struct DllImport {
    pub kind: String,
    pub pack: String,
    pub version: String,
    /// Set when the file was changed after it was signed, or isn't signed.
    pub warning: Option<String>,
}

/// Put a DLSS DLL you already have (`nvngx_dlss.dll`, `nvngx_dlssd.dll` or
/// `nvngx_dlssg.dll`, for example from a game you own) into the store, under
/// its FileVersion, and make it the active version of its slot. kitbash never
/// downloads these files.
pub fn import_dll(path: &Path) -> Result<DllImport> {
    let name = path.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
    let (kind, file, pack) = KINDS
        .iter()
        .find(|(_, f, _)| *f == name)
        .with_context(|| format!("{name} is not one of {}", KINDS.iter().map(|k| k.1).collect::<Vec<_>>().join(", ")))?;
    let d = std::fs::read(path).with_context(|| format!("reading {}", path.display()))?;
    let fv = pe::version_string(&d, "FileVersion").context("the DLL has no FileVersion")?.replace(',', ".").replace(' ', "");
    let warning = match authenticode::check_bytes(&d) {
        Ok(authenticode::SigStatus::Intact { .. }) => None,
        Ok(authenticode::SigStatus::Modified { .. }) => Some("this file was changed after it was signed".to_string()),
        Ok(authenticode::SigStatus::Unsigned) => Some("this file isn't signed".to_string()),
        Ok(authenticode::SigStatus::Unchecked { reason, .. }) => Some(format!("signature not checked ({reason})")),
        Err(e) => Some(format!("signature not checked ({e:#})")),
    };
    if store::list().iter().any(|p| p.id == *pack && p.version == fv) {
        store::activate(pack, &fv)?;
    } else {
        store::import(
            path,
            store::ImportOpts {
                id: pack.to_string(),
                name: Some(format!("DLSS {file} (your copy)")),
                version: fv.clone(),
                abi: 1,
                dll_overrides: vec![],
                renames: Default::default(),
                notes: format!("imported from {}", path.display()),
                proxy: None,
            },
        )?;
    }
    log::line(format!("dlss: imported {file} {fv} as {pack}"));
    Ok(DllImport { kind: kind.to_string(), pack: pack.to_string(), version: fv, warning })
}

pub fn profiles() -> Profiles {
    let mut p: Profiles = std::fs::read_to_string(profiles_path()).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
    p.entry("Baseline".into()).or_insert_with(|| KINDS.iter().map(|(k, _, _)| (k.to_string(), BASELINE.to_string())).collect());
    p
}

pub fn save_profile(name: &str, choices: &BTreeMap<String, String>) -> Result<Profiles> {
    ensure!(!name.trim().is_empty() && name.len() <= 60, "profile name must be 1-60 characters");
    ensure!(name != "Baseline", "Baseline is built in");
    for k in choices.keys() {
        ensure!(KINDS.iter().any(|(x, _, _)| x == k), "unknown DLSS kind {k}");
    }
    let mut p = profiles();
    p.insert(name.trim().into(), choices.clone());
    p.remove("Baseline");
    install::write_atomic(&profiles_path(), serde_json::to_string_pretty(&p)?.as_bytes())?;
    Ok(profiles())
}

pub fn delete_profile(name: &str) -> Result<Profiles> {
    ensure!(name != "Baseline", "Baseline is built in");
    let mut p = profiles();
    p.remove(name);
    p.remove("Baseline");
    install::write_atomic(&profiles_path(), serde_json::to_string_pretty(&p)?.as_bytes())?;
    Ok(profiles())
}

/// Apply a profile; kinds the game doesn't have or the profile leaves out are skipped.
pub fn apply_profile(game: &Game, name: &str) -> Result<View> {
    let p = profiles();
    let choices = p.get(name).with_context(|| format!("no profile {name}"))?;
    let base = snapshot(game, false)?;
    let mut done = 0;
    for (kind, choice) in choices {
        if base.files.iter().any(|f| &f.kind == kind) {
            apply(game, kind, choice, None)?;
            done += 1;
        }
    }
    if done == 0 {
        bail!("{} has none of the DLSS files in profile {name}", game.title);
    }
    view(game)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dlss1_is_protected() {
        let mk = |v: &str| Loc { rel: "x".into(), kind: "sr".into(), version: Some(v.into()), sha256: String::new(), signature: String::new(), optiscaler: false, matches: None };
        assert!(is_dlss1(&mk("1.0.9.0")));
        assert!(!is_dlss1(&mk("2.4.0.0")));
        assert!(!is_dlss1(&mk("310.1.0.0")));
    }

    #[test]
    fn kinds_by_name() {
        assert_eq!(kind_of("NVNGX_DLSS.dll"), Some("sr"));
        assert_eq!(kind_of("nvngx_dlssd.dll"), Some("rr"));
        assert_eq!(kind_of("nvngx_dlssg.dll"), Some("fg"));
        assert_eq!(kind_of("nvngx.dll"), None);
    }
}
