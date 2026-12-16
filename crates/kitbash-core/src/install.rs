// kitbash is Copyright (C) 2026 by Eugene Flanagin. Licensed under the MIT License.
//! Per-game install. Places a pack's files beside the game exe (symlink to the
//! store by default, or copy), backs up anything it replaces, and records a
//! state file in `<target>/.kitbash/state.json`. Uninstall restores exactly.

use crate::store::{self, sha256_file, Pack};
use crate::{log, paths, Game};
use anyhow::{bail, ensure, Context, Result};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Component, Path, PathBuf};

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
pub enum InstallMode {
    /// Symlink into the store: one copy on disk, updated by `sync`.
    /// Config files are still copied so a game rewriting them can't alter the store.
    #[default]
    Link,
    /// Real copies, for games/anti-tamper that dislike symlinks.
    Copy,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Placed {
    pub dest: String,
    pub sha256: String,
    /// Original file moved to `.kitbash/backup/<dest>`.
    pub backed_up: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct InstallState {
    pub game_key: String,
    pub pack: String,
    pub version: String,
    pub abi: u32,
    pub mode: InstallMode,
    pub files: Vec<Placed>,
    /// Directories (relative to the target) that this install created.
    #[serde(default)]
    pub created_dirs: Vec<String>,
    pub launch_options: String,
    pub installed_at: String,
}

const META: &str = ".kitbash";

/// Copied even in link mode: games and mods rewrite these at runtime.
const CONFIG_EXT: &[&str] = &["ini", "cfg", "json", "toml", "yaml", "yml", "txt", "xml", "conf", "log"];

fn meta(target: &Path) -> PathBuf {
    target.join(META)
}

// ---------- locking ----------

/// Exclusive lock over the store, index and game installs, so the CLI and GUI
/// can't interleave read-modify-write cycles. Held until the guard drops.
pub(crate) fn lock() -> Result<std::fs::File> {
    std::fs::create_dir_all(paths::data_dir())?;
    let f = std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(paths::data_dir().join("kitbash.lock"))?;
    f.lock().context("lock kitbash data dir")?;
    Ok(f)
}

pub(crate) fn write_atomic(path: &Path, data: &[u8]) -> Result<()> {
    if let Some(d) = path.parent() {
        std::fs::create_dir_all(d)?;
    }
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, data)?;
    std::fs::rename(&tmp, path)?;
    Ok(())
}

pub fn read_state(target: &Path) -> Option<InstallState> {
    serde_json::from_str(&std::fs::read_to_string(meta(target).join("state.json")).ok()?).ok()
}

fn write_state(target: &Path, s: &InstallState) -> Result<()> {
    write_atomic(&meta(target).join("state.json"), serde_json::to_string_pretty(s)?.as_bytes())
}

/// Reject dests that escape the game dir or land in kitbash's own metadata.
pub(crate) fn safe_rel(dest: &str) -> Result<PathBuf> {
    let p = PathBuf::from(dest);
    ensure!(
        !dest.is_empty() && p.components().all(|c| matches!(c, Component::Normal(_))),
        "unsafe destination path in pack: {dest}"
    );
    let first = p.components().next().unwrap().as_os_str().to_string_lossy().to_lowercase();
    ensure!(first != META, "pack may not write into {META}/: {dest}");
    Ok(p)
}

/// Refuse to write through a symlinked directory inside the game tree.
fn no_symlinked_parents(target: &Path, rel: &Path) -> Result<()> {
    let mut cur = target.to_path_buf();
    if let Some(parent) = rel.parent() {
        for c in parent.components() {
            cur.push(c);
            if let Ok(m) = cur.symlink_metadata() {
                ensure!(!m.file_type().is_symlink(), "{} is a symlink; refusing to write through it", cur.display());
            }
        }
    }
    Ok(())
}

// ---------- index of managed game dirs ----------

fn load_index() -> BTreeMap<String, PathBuf> {
    std::fs::read_to_string(paths::installs_index())
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default()
}

fn save_index(i: &BTreeMap<String, PathBuf>) -> Result<()> {
    write_atomic(&paths::installs_index(), serde_json::to_string_pretty(i)?.as_bytes())
}

/// Every managed game dir with its state (stale entries skipped).
pub fn installs() -> Vec<(PathBuf, InstallState)> {
    load_index()
        .into_values()
        .filter_map(|d| read_state(&d).map(|s| (d, s)))
        .collect()
}

// ---------- install / uninstall ----------

fn is_config(dest: &str) -> bool {
    Path::new(dest)
        .extension()
        .is_some_and(|e| CONFIG_EXT.contains(&e.to_string_lossy().to_lowercase().as_str()))
}

fn place(pack: &Pack, f: &crate::PackFile, to: &Path, mode: InstallMode) -> Result<()> {
    let from = pack.dir().join(&f.src);
    if mode == InstallMode::Link && !is_config(&f.dest) {
        std::os::unix::fs::symlink(&from, to)?;
    } else {
        std::fs::copy(&from, to)?;
    }
    Ok(())
}

/// True if `p` is a file kitbash placed (links into the store, or hash matches).
fn is_ours(p: &Path, expect_sha: &str) -> bool {
    match std::fs::read_link(p) {
        Ok(t) => t.starts_with(paths::store_dir()),
        Err(_) => sha256_file(p).ok().as_deref() == Some(expect_sha),
    }
}

/// Remove empty directories under `dir` (bottom-up), then `dir` if empty.
fn remove_empty_tree(dir: &Path) {
    if let Ok(rd) = std::fs::read_dir(dir) {
        for e in rd.flatten() {
            if e.file_type().is_ok_and(|t| t.is_dir()) {
                remove_empty_tree(&e.path());
            }
        }
    }
    let _ = std::fs::remove_dir(dir);
}

/// Drop state.json and empty backup dirs; keep `.kitbash/` if anything else
/// (e.g. `modified/` files the user edited) is still in it.
fn cleanup_meta(target: &Path) {
    let _ = std::fs::remove_file(meta(target).join("state.json"));
    remove_empty_tree(&meta(target).join("backup"));
    let _ = std::fs::remove_dir(meta(target));
}

/// `dir/rel` as it exists on disk, matching file names case-insensitively the
/// way Wine does (`DXGI.dll` is `dxgi.dll`). None when nothing matches.
pub(crate) fn find_ci(dir: &Path, rel: &str) -> Option<PathBuf> {
    let exact = dir.join(rel);
    if exact.symlink_metadata().is_ok() {
        return Some(exact);
    }
    let mut cur = dir.to_path_buf();
    for part in Path::new(rel).components() {
        let want = part.as_os_str().to_string_lossy().to_lowercase();
        let hit = std::fs::read_dir(&cur).ok()?.flatten().find(|e| e.file_name().to_string_lossy().to_lowercase() == want)?;
        cur = hit.path();
    }
    Some(cur)
}

/// `rel` spelled the way it already exists under `dir`: each part that exists (in any case, as Wine sees it) takes
/// its on-disk spelling; the parts that don't exist keep theirs. A pack's `vulkan-1.dll` in a game folder that has
/// `Vulkan-1.dll` becomes `Vulkan-1.dll`, so that file is backed up and replaced instead of sitting beside a second
/// copy that Wine may or may not load.
pub(crate) fn resolve_ci(dir: &Path, rel: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    let mut cur = dir.to_path_buf();
    let mut on_disk = true;
    for part in rel.components() {
        let name = part.as_os_str();
        if on_disk {
            let hit = if cur.join(name).symlink_metadata().is_ok() {
                Some(name.to_os_string())
            } else {
                let want = name.to_string_lossy().to_lowercase();
                std::fs::read_dir(&cur)
                    .ok()
                    .and_then(|rd| rd.flatten().map(|e| e.file_name()).find(|n| n.to_string_lossy().to_lowercase() == want))
            };
            match hit {
                Some(n) => {
                    cur.push(&n);
                    out.push(&n);
                    continue;
                }
                None => on_disk = false,
            }
        }
        out.push(name);
    }
    out
}

/// Pack files whose folder can't be created because a regular file of that
/// name is already in the way (e.g. the pack has `plugins/x.asi` and the game
/// folder has a file called `plugins`).
pub fn dest_parent_blockers(target: &Path, pack: &Pack) -> Vec<String> {
    let mut bad = BTreeSet::new();
    for f in &pack.files {
        let mut p = PathBuf::new();
        let comps: Vec<_> = Path::new(&f.dest).components().collect();
        for c in comps.iter().take(comps.len().saturating_sub(1)) {
            p.push(c);
            if let Some(found) = find_ci(target, &p.to_string_lossy()) {
                if !found.is_dir() {
                    bad.insert(format!("{} can't be placed: {} is a file, not a folder", f.dest, p.display()));
                    break;
                }
            }
        }
        // the other way round: a pack file must not take the place of a whole game folder
        if find_ci(target, &f.dest).is_some_and(|found| found.is_dir()) {
            bad.insert(format!("{} can't be placed: the game has a folder with that name", f.dest));
        }
        // two game files that differ only in case: Wine sees one of them, and which one is not up to kitbash
        let rel = Path::new(&f.dest);
        if let (Some(name), Some(parent)) = (rel.file_name(), rel.parent()) {
            let dir = if parent.as_os_str().is_empty() { Some(target.to_path_buf()) } else { find_ci(target, &parent.to_string_lossy()) };
            let want = name.to_string_lossy().to_lowercase();
            let same: Vec<String> = dir
                .and_then(|d| std::fs::read_dir(d).ok())
                .into_iter()
                .flatten()
                .flatten()
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .filter(|n| n.to_lowercase() == want)
                .collect();
            if same.len() > 1 {
                bad.insert(format!("{} can't be placed: the game folder has {} (same name, different case); remove one", f.dest, same.join(" and ")));
            }
        }
    }
    bad.into_iter().collect()
}

pub fn pack_dest_problems(pack: &Pack) -> Vec<String> {
    let mut seen = BTreeSet::new();
    let mut bad = Vec::new();
    for f in &pack.files {
        if let Err(e) = safe_rel(&f.dest) {
            bad.push(format!("{e}"));
        }
        // Wine is case-insensitive: Foo.dll and foo.dll are the same file.
        if !seen.insert(f.dest.to_lowercase()) {
            bad.push(format!("two pack files install to {}", f.dest));
        }
    }
    bad
}

fn install_inner(target: &Path, game_key: &str, pack: &Pack, mode: InstallMode) -> Result<InstallState> {
    ensure!(target.is_dir(), "{} is not a directory", target.display());
    if let Some(s) = read_state(target) {
        bail!("{} already has {}@{} installed; uninstall or sync first", target.display(), s.pack, s.version);
    }
    let backup = meta(target).join("backup");
    ensure!(
        std::fs::read_dir(&backup).map(|mut d| d.next().is_none()).unwrap_or(true),
        "{} holds backups from an interrupted install; restore or remove them first",
        backup.display()
    );
    let problems = pack_dest_problems(pack);
    ensure!(problems.is_empty(), "{}@{}: {}", pack.id, pack.version, problems.join("; "));
    let bad = store::verify(pack)?;
    ensure!(bad.is_empty(), "store copy of {}@{} is damaged: {}", pack.id, pack.version, bad.join(", "));

    let mut state = InstallState {
        game_key: game_key.into(),
        pack: pack.id.clone(),
        version: pack.version.clone(),
        abi: pack.abi,
        mode,
        files: Vec::new(),
        created_dirs: Vec::new(),
        launch_options: pack.launch_options(),
        installed_at: chrono::Utc::now().to_rfc3339(),
    };
    // State is written before each file is touched, so an interrupted install
    // can always be rolled back by `uninstall`.
    let r = (|| -> Result<()> {
        for f in &pack.files {
            // the name as the game folder already spells it (Wine ignores case)
            let rel = resolve_ci(target, &safe_rel(&f.dest)?);
            let dest = rel.to_string_lossy().to_string();
            no_symlinked_parents(target, &rel)?;
            let to = target.join(&rel);
            // never, not even with --force: a pack file does not take the place of a whole game folder
            ensure!(!to.symlink_metadata().is_ok_and(|m| m.is_dir()), "{dest} can't be placed: the game has a folder with that name");
            let mut new_dirs = Vec::new();
            let mut d = rel.parent();
            while let Some(p) = d.filter(|p| !p.as_os_str().is_empty()) {
                if !target.join(p).exists() {
                    new_dirs.push(p.to_string_lossy().to_string());
                }
                d = p.parent();
            }
            let backed_up = to.symlink_metadata().is_ok();
            state.created_dirs.extend(new_dirs.into_iter().rev());
            state.files.push(Placed { dest, sha256: f.sha256.clone(), backed_up });
            write_state(target, &state)?;
            if let Some(parent) = to.parent() {
                std::fs::create_dir_all(parent)?;
            }
            if backed_up {
                let b = backup.join(&rel);
                ensure!(b.symlink_metadata().is_err(), "backup {} already exists; refusing to overwrite it", b.display());
                std::fs::create_dir_all(b.parent().unwrap())?;
                std::fs::rename(&to, &b).with_context(|| format!("back up {}", to.display()))?;
            }
            place(pack, f, &to, mode)?;
        }
        Ok(())
    })();
    if let Err(e) = r {
        return match remove_files(target, &state) {
            Ok(_) => {
                cleanup_meta(target);
                Err(e.context("install failed and was rolled back"))
            }
            // Leave state + backups in place so nothing is lost.
            Err(e2) => Err(e.context(format!("install failed AND rollback failed ({e2:#}); originals are in {}", backup.display()))),
        };
    }
    let mut idx = load_index();
    idx.insert(game_key.into(), target.into());
    save_index(&idx)?;
    log::line(format!(
        "install: {}@{} -> {} ({:?}, {} files, {} backed up)",
        pack.id, pack.version, target.display(), mode, state.files.len(),
        state.files.iter().filter(|f| f.backed_up).count()
    ));
    Ok(state)
}

pub fn install_dir(target: &Path, game_key: &str, pack: &Pack, mode: InstallMode) -> Result<InstallState> {
    let _l = lock()?;
    install_inner(target, game_key, pack, mode)
}

pub const PROXY_NAMES: &[&str] = &[
    "dxgi.dll", "version.dll", "winmm.dll", "d3d12.dll", "dinput8.dll", "wininet.dll",
    "winhttp.dll", "dbghelp.dll", "d3d11.dll",
];

/// Problems that block installing `pack` into `game` (empty = OK).
pub fn preflight(game: &Game, pack: &Pack) -> Vec<String> {
    let mut why = Vec::new();
    if !game.anticheat.is_empty() {
        why.push(format!("anti-cheat present ({}); injected DLLs can get you banned", game.anticheat.join(", ")));
    }
    why.extend(pack_dest_problems(pack));
    why.extend(dest_parent_blockers(&game.target_dir(), pack));
    why.extend(proxy_conflicts(&game.target_dir(), game.optiscaler.as_deref(), pack));
    why
}

/// Pack files that would replace an existing proxy DLL. Those are almost
/// always another mod's loader (OptiScaler's dxgi.dll, ReShade, …); replacing
/// one, even with a backup, silently switches that mod off. Matching by hash
/// is not enough: GOverlay updates dxgi.dll separately from OptiScaler.dll.
pub fn proxy_conflicts(target: &Path, optiscaler_dir: Option<&Path>, pack: &Pack) -> Vec<String> {
    let opti_here = optiscaler_dir == Some(target) || target.join("OptiScaler.ini").is_file();
    pack.files
        .iter()
        .filter(|f| {
            let d = f.dest.to_lowercase();
            (PROXY_NAMES.contains(&d.as_str()) || d == "optiscaler.dll" || d == "optiscaler.ini" || d == "nvngx.dll")
                && find_ci(target, &f.dest).is_some()
        })
        .map(|f| {
            if opti_here {
                format!("{} is OptiScaler's loader here; re-import the pack with --rename to a free proxy name (e.g. version.dll, winmm.dll)", f.dest)
            } else {
                format!("{} already exists (another mod's loader?); rename the pack file to a free proxy name", f.dest)
            }
        })
        .collect()
}

pub fn install(game: &Game, pack_id: &str, mode: InstallMode, force: bool) -> Result<InstallState> {
    let pack = store::active(pack_id)?;
    let why = preflight(game, &pack);
    if !why.is_empty() && !force {
        bail!("refusing to install into {}:\n  - {}\n(--force overrides these checks, except a pack file replacing a game folder, which is never allowed)", game.title, why.join("\n  - "));
    }
    install_dir(&game.target_dir(), &game.key, &pack, mode)
}

/// Remove placed files and restore backups. Files the user changed since
/// install are kept (moved aside to `.kitbash/modified/`) rather than deleted.
fn remove_files(target: &Path, s: &InstallState) -> Result<Vec<String>> {
    let mut kept = Vec::new();
    for f in s.files.iter().rev() {
        let rel = safe_rel(&f.dest)?;
        let p = target.join(&rel);
        let b = meta(target).join("backup").join(&rel);
        // State is written before the backup rename. If the rename never
        // happened (failure or crash in between), the file here is the
        // untouched original: leave it alone.
        if f.backed_up && b.symlink_metadata().is_err() && p.symlink_metadata().is_ok() && !is_ours(&p, &f.sha256) {
            continue;
        }
        if p.symlink_metadata().is_ok() {
            if is_ours(&p, &f.sha256) {
                std::fs::remove_file(&p)?;
            } else {
                let mut aside = meta(target).join("modified").join(&rel);
                if aside.symlink_metadata().is_ok() {
                    // never overwrite an earlier kept copy
                    let stamp = chrono::Utc::now().format("%Y%m%dT%H%M%S");
                    aside = aside.with_file_name(format!("{}.{stamp}", aside.file_name().unwrap().to_string_lossy()));
                }
                std::fs::create_dir_all(aside.parent().unwrap())?;
                std::fs::rename(&p, &aside)?;
                kept.push(f.dest.clone());
            }
        }
        if f.backed_up && b.symlink_metadata().is_ok() {
            std::fs::rename(&b, &p)?;
        }
    }
    // Only prune directories this install created, deepest first.
    let mut dirs = s.created_dirs.clone();
    dirs.sort_by_key(|d| std::cmp::Reverse(d.matches('/').count()));
    for d in dirs {
        let _ = std::fs::remove_dir(target.join(d));
    }
    Ok(kept)
}

fn uninstall_inner(target: &Path) -> Result<Vec<String>> {
    let s = read_state(target).with_context(|| format!("nothing installed in {}", target.display()))?;
    let kept = remove_files(target, &s)?;
    cleanup_meta(target);
    let mut idx = load_index();
    idx.retain(|_, d| d != target);
    save_index(&idx)?;
    log::line(format!(
        "uninstall: {}@{} removed from {}{}",
        s.pack, s.version, target.display(),
        if kept.is_empty() { String::new() } else { format!(" (kept modified: {})", kept.join(", ")) }
    ));
    Ok(kept)
}

pub fn uninstall_dir(target: &Path) -> Result<Vec<String>> {
    let _l = lock()?;
    uninstall_inner(target)
}

pub fn uninstall(game: &Game) -> Result<Vec<String>> {
    uninstall_dir(&game.target_dir())
}

#[derive(Debug, Serialize)]
pub struct SyncResult {
    pub dir: PathBuf,
    pub from: String,
    pub to: String,
    pub status: String,
}

/// What a successful sync reports: "updated", plus the edited files kept in `.kitbash/modified/` (the new
/// version's own copies are in place now) and the old version's folders that stayed because something else wrote
/// into them (a plugin's cache in `openrr-amd/`, for example).
fn sync_status(dir: &Path, old: &InstallState, new: &InstallState, kept: &[String]) -> String {
    let mut st = String::from("updated");
    if !kept.is_empty() {
        st.push_str(&format!("; kept your edited {} in .kitbash/modified/ (the new version's copies are in place)", kept.join(", ")));
    }
    let used: Vec<String> = new.files.iter().map(|f| f.dest.to_lowercase()).collect();
    let mut left: Vec<&String> = old
        .created_dirs
        .iter()
        .filter(|d| dir.join(d).is_dir())
        .filter(|d| {
            // named once: in the sync where the old version still had files in it, not in every later one
            let pre = format!("{}/", d.to_lowercase());
            !used.iter().any(|u| u.starts_with(&pre)) && old.files.iter().any(|f| f.dest.to_lowercase().starts_with(&pre))
        })
        .collect();
    left.sort();
    let top: Vec<String> = left
        .iter()
        .filter(|d| !left.iter().any(|p| p != *d && d.starts_with(&format!("{p}/"))))
        .map(|d| format!("{d}/"))
        .collect();
    if !top.is_empty() {
        st.push_str(&format!("; left {} (holds files kitbash didn't place; remove it if you don't need them)", top.join(", ")));
    }
    st
}

/// Move every managed game to its pack's active version. Everything that can
/// be checked is checked before the old version is removed; if the new one
/// still fails to install, the old one is put back. A changed ABI is never
/// applied automatically.
pub fn sync() -> Result<Vec<SyncResult>> {
    let _l = lock()?;
    let mut out = Vec::new();
    let pins = crate::updates::pins();
    for (dir, s) in installs() {
        let Ok(active) = store::active(&s.pack) else { continue };
        if pins.get(&s.game_key) == Some(&s.version) && active.version != s.version {
            out.push(SyncResult { dir, from: s.version.clone(), to: active.version.clone(), status: format!("kept on {} (pinned)", s.version) });
            continue;
        }
        // a loader pack keeps the proxy name this game was installed under
        let active = match crate::proxy::rename_for(&s.game_key, &active) {
            Ok(a) => a,
            Err(e) => {
                out.push(SyncResult { dir, from: s.version.clone(), to: active.version.clone(), status: format!("skipped: {e:#}") });
                continue;
            }
        };
        let mut r = SyncResult { dir: dir.clone(), from: s.version.clone(), to: active.version.clone(), status: String::new() };
        let ours: BTreeSet<String> = s.files.iter().map(|f| f.dest.to_lowercase()).collect();
        let mut blockers = pack_dest_problems(&active);
        blockers.extend(store::verify(&active)?.into_iter().map(|f| format!("store copy damaged: {f}")));
        // files the current version placed itself are not conflicts
        let mut probe = active.clone();
        probe.files.retain(|f| !ours.contains(&f.dest.to_lowercase()));
        blockers.extend(proxy_conflicts(&dir, None, &probe));
        blockers.extend(dest_parent_blockers(&dir, &active));
        if active.version == s.version {
            r.status = "up to date".into();
        } else if active.abi != s.abi {
            r.status = format!("skipped: ABI {} -> {} needs a manual reinstall", s.abi, active.abi);
        } else if !blockers.is_empty() {
            r.status = format!("skipped: {}", blockers.join("; "));
        } else {
            r.status = match uninstall_inner(&dir).and_then(|kept| install_inner(&dir, &s.game_key, &active, s.mode).map(|n| (kept, n))) {
                Ok((kept, mut new)) => {
                    // the old version's folders that stayed (something else wrote into them) are still kitbash's:
                    // remember them, so a later uninstall removes them once they are empty
                    let mut carried = false;
                    for d in &s.created_dirs {
                        if dir.join(d).is_dir() && !new.created_dirs.iter().any(|n| n.eq_ignore_ascii_case(d)) {
                            new.created_dirs.push(d.clone());
                            carried = true;
                        }
                    }
                    if carried {
                        let _ = write_state(&dir, &new);
                    }
                    sync_status(&dir, &s, &new, &kept)
                }
                // put the old version back, under the proxy name it had
                Err(e) => match store::load(&s.pack, &s.version)
                    .and_then(|old| crate::proxy::rename_for(&s.game_key, &old))
                    .and_then(|old| install_inner(&dir, &s.game_key, &old, s.mode))
                {
                    Ok(_) => format!("failed ({e:#}); kept {}", s.version),
                    Err(e2) => format!("FAILED ({e:#}) and could not restore {} ({e2:#})", s.version),
                },
            };
        }
        log::line(format!("sync: {} {} -> {}: {}", dir.display(), r.from, r.to, r.status));
        out.push(r);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pack_of(dests: &[&str]) -> Pack {
        Pack {
            id: "t".into(),
            name: "t".into(),
            version: "1".into(),
            abi: 1,
            files: dests.iter().map(|d| crate::store::PackFile { src: d.to_string(), dest: d.to_string(), sha256: String::new() }).collect(),
            dll_overrides: vec![],
            notes: String::new(),
            proxy: None,
        }
    }

    /// A pack file never displaces a game folder (any case), and a pack folder never goes where the game has a file.
    #[test]
    fn pack_files_and_game_folders_never_swap_places() {
        let d = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(d.path().join("Plugins")).unwrap();
        std::fs::write(d.path().join("data"), b"x").unwrap();
        let b = dest_parent_blockers(d.path(), &pack_of(&["plugins", "data/x.dll", "ok.dll", "Plugins/a.asi"]));
        assert_eq!(b.len(), 2, "{b:?}");
        assert!(b.iter().any(|m| m.starts_with("plugins can't be placed: the game has a folder")), "{b:?}");
        assert!(b.iter().any(|m| m.contains("data is a file, not a folder")), "{b:?}");
    }

    /// A game folder with the same file name in two cases is reported instead of guessing which one Wine loads.
    #[test]
    fn two_case_variants_in_the_game_folder_block_the_install() {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join("VULKAN-1.DLL"), b"a").unwrap();
        if std::fs::write(d.path().join("Vulkan-1.dll"), b"b").is_err() || std::fs::read_dir(d.path()).unwrap().count() < 2 {
            return; // a case-insensitive file system can't have both
        }
        let b = dest_parent_blockers(d.path(), &pack_of(&["vulkan-1.dll", "other.dll"]));
        assert_eq!(b.len(), 1, "{b:?}");
        assert!(b[0].contains("same name, different case"), "{b:?}");
    }
}
