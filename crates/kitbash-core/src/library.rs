// kitbash is Copyright (C) 2026 by Eugene Flanagin. Licensed under the MIT License.
//! Game library scanner: Steam, Heroic (Epic/GOG/Amazon/sideload), Lutris,
//! plus manually added games. Result is cached to `library.json`.

use crate::{log, paths, vdf};
use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Launch {
    /// "uri" (steam://, heroic://, lutris:) or "exe".
    pub kind: String,
    pub target: String,
    pub via: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Game {
    /// Stable id, `<source>:<id>`.
    pub key: String,
    pub source: String,
    pub title: String,
    pub root: PathBuf,
    /// Main Windows executable; mods are placed next to it.
    pub exe: Option<PathBuf>,
    pub alt_exes: Vec<PathBuf>,
    /// Wine/Proton prefix, when known.
    pub prefix: Option<PathBuf>,
    pub launch: Launch,
    pub steam_appid: Option<u32>,
    /// Upscaler SDK DLLs the game itself ships (nvngx_dlss*.dll, ffx/xess…),
    /// excluding copies that came with an OptiScaler install.
    pub upscalers: Vec<String>,
    /// Dir holding an OptiScaler install (OptiScaler.ini), if any.
    #[serde(default)]
    pub optiscaler: Option<PathBuf>,
    /// Anti-cheat found in the game tree; kitbash refuses to install there.
    #[serde(default)]
    pub anticheat: Vec<String>,
    /// `<pack>@<version>` when kitbash manages this game.
    pub managed: Option<String>,
}

impl Game {
    /// Directory mod files go into: beside the exe, else the root.
    pub fn target_dir(&self) -> PathBuf {
        self.exe
            .as_ref()
            .and_then(|e| e.parent().map(Path::to_path_buf))
            .unwrap_or_else(|| self.root.clone())
    }
}

// ---------- exe discovery ----------

const EXE_DENY: &[&str] = &[
    "unins", "setup", "redist", "vcredist", "vc_redist", "dxsetup", "crash", "dotnet", "directx",
    "easyanticheat", "beservice", "battleye", "ue4prereq", "ueprereq", "uploader", "reporter",
    "cefprocess", "helper", "installer", "touchup", "dxwebsetup", "physx", "oalinst",
];

fn exe_score(p: &Path, root: &Path) -> i64 {
    let name = p.file_name().unwrap_or_default().to_string_lossy().to_lowercase();
    let rel = p.strip_prefix(root).unwrap_or(p).to_string_lossy().to_lowercase();
    let size = std::fs::metadata(p).map(|m| m.len()).unwrap_or(0) as i64;
    let mut s = size / 1024;
    if name.contains("-win64-shipping") {
        s += 10_000_000;
    }
    if rel.contains("binaries/win64") || rel.contains("bin/x64") || rel.contains("bin64") {
        s += 1_000_000;
    }
    if name.contains("launcher") {
        s /= 4;
    }
    s - (rel.matches('/').count() as i64) * 10_000
}

/// Find candidate game executables under `root` (depth-limited), best first.
pub fn find_exes(root: &Path) -> Vec<PathBuf> {
    let mut found: Vec<PathBuf> = walkdir::WalkDir::new(root)
        .max_depth(5)
        .follow_links(false)
        .into_iter()
        .filter_map(|e| e.ok())
        .filter(|e| e.file_type().is_file())
        .map(|e| e.into_path())
        .filter(|p| {
            let n = p.file_name().unwrap_or_default().to_string_lossy().to_lowercase();
            n.ends_with(".exe") && !EXE_DENY.iter().any(|d| n.contains(d))
        })
        .filter(|p| !p.to_string_lossy().to_lowercase().contains("/_commonredist/"))
        .collect();
    found.sort_by_cached_key(|p| std::cmp::Reverse(exe_score(p, root)));
    found
}

const UPSCALER_DLLS: &[&str] = &[
    "nvngx_dlss.dll", "nvngx_dlssd.dll", "nvngx_dlssg.dll", "nvngx_dlssnr.dll",
    "amd_fidelityfx_dx12.dll", "amd_fidelityfx_upscaler_dx12.dll", "amd_fidelityfx_vk.dll",
    "ffx_fsr2_api_x64.dll", "ffx_fsr2_api_dx12_x64.dll", "libxess.dll", "libxess_dx11.dll",
];

/// (filename prefix, label). Only matched on .exe/.dll/.sys/.des files and on
/// directories named exactly like the product, to avoid hits like "Vanguard.cht".
const ANTICHEAT: &[(&str, &str)] = &[
    ("easyanticheat", "EasyAntiCheat"),
    ("start_protected_game", "EasyAntiCheat"),
    ("battleye", "BattlEye"),
    ("beservice", "BattlEye"),
    ("beclient", "BattlEye"),
    ("vgk", "Vanguard"),
    ("vgc", "Vanguard"),
    ("gameguard", "nProtect"),
    ("npggnt", "nProtect"),
    ("xigncode", "XIGNCODE"),
    ("x3.xem", "XIGNCODE"),
    ("ace-base", "ACE"),
    ("sguard", "ACE"),
];

fn anticheat_label(e: &walkdir::DirEntry) -> Option<&'static str> {
    let n = e.file_name().to_string_lossy().to_lowercase();
    if e.file_type().is_dir() {
        // an empty leftover folder is not an anti-cheat install
        let has_files = std::fs::read_dir(e.path()).map(|mut d| d.next().is_some()).unwrap_or(false);
        if !has_files {
            return None;
        }
        return match n.as_str() {
            "easyanticheat" | "easyanticheat_eos" => Some("EasyAntiCheat"),
            "battleye" => Some("BattlEye"),
            "gameguard" => Some("nProtect"),
            _ => None,
        };
    }
    let bin = [".exe", ".dll", ".sys", ".des", ".xem"].iter().any(|x| n.ends_with(x));
    ANTICHEAT.iter().find(|(p, _)| bin && n.starts_with(p)).map(|(_, l)| *l)
}

#[derive(Default)]
pub struct TreeInfo {
    pub upscalers: Vec<String>,
    pub optiscaler: Option<PathBuf>,
    pub anticheat: Vec<String>,
}

/// One depth-limited walk: native upscaler DLLs, the OptiScaler dir, and
/// anti-cheat markers. OptiScaler bundles its own nvngx/xess/ffx copies, so in
/// its dir a DLL only counts as the game's own if it has the exec bit: Steam
/// installs game files 0755, while files OptiScaler/GOverlay add are 0644
/// (files they upgrade in place keep the original 0755).
pub fn inspect_tree(root: &Path) -> TreeInfo {
    let mut ups = BTreeSet::new();
    let mut ac = BTreeSet::new();
    let mut opti = None;
    let mut hits: Vec<(PathBuf, String, bool)> = Vec::new();
    // kitbash's own backups (`.kitbash/backup`, `.kitbash/modified`) are not part of the game
    for e in walkdir::WalkDir::new(root).max_depth(6).into_iter().filter_entry(|e| e.file_name() != ".kitbash").filter_map(|e| e.ok()) {
        let n = e.file_name().to_string_lossy().to_lowercase();
        if n == "optiscaler.ini" {
            opti = e.path().parent().map(Path::to_path_buf);
        }
        if let Some(l) = anticheat_label(&e) {
            ac.insert(l.to_string());
        }
        if UPSCALER_DLLS.contains(&n.as_str()) {
            use std::os::unix::fs::PermissionsExt;
            let exec = e.metadata().map(|m| m.permissions().mode() & 0o111 != 0).unwrap_or(false);
            hits.push((e.path().parent().unwrap_or(root).to_path_buf(), n, exec));
        }
    }
    // OptiScaler's own copies sit beside OptiScaler.ini (0.9 and older) or in its `OptiScaler/` folder (v10)
    let from_optiscaler = |dir: &Path| opti.as_deref().is_some_and(|o| dir == o || dir == o.join("OptiScaler"));
    for (dir, n, exec) in hits {
        if exec || !from_optiscaler(&dir) {
            ups.insert(n);
        }
    }
    TreeInfo { upscalers: ups.into_iter().collect(), optiscaler: opti, anticheat: ac.into_iter().collect() }
}

impl Game {
    pub fn has_dlss(&self) -> bool {
        self.upscalers.iter().any(|u| u.starts_with("nvngx_dlss"))
    }
}

fn finish(mut g: Game) -> Game {
    if g.exe.is_none() && g.root.is_dir() {
        let mut exes = find_exes(&g.root);
        if !exes.is_empty() {
            g.exe = Some(exes.remove(0));
            g.alt_exes = exes.into_iter().take(8).collect();
        }
    }
    if g.root.is_dir() {
        let t = inspect_tree(&g.root);
        g.upscalers = t.upscalers;
        g.optiscaler = t.optiscaler;
        g.anticheat = t.anticheat;
    }
    g.managed = crate::install::read_state(&g.target_dir()).map(|s| format!("{}@{}", s.pack, s.version));
    g
}

// ---------- Steam ----------

fn steam_roots() -> Vec<PathBuf> {
    let h = paths::home();
    let mut seen = BTreeSet::new();
    [
        h.join(".local/share/Steam"),
        h.join(".steam/steam"),
        h.join(".var/app/com.valvesoftware.Steam/.local/share/Steam"),
    ]
    .into_iter()
    .filter(|p| p.join("steamapps").is_dir())
    .filter(|p| seen.insert(std::fs::canonicalize(p).unwrap_or(p.clone())))
    .collect()
}

fn is_steam_tool(appid: u32, name: &str) -> bool {
    const TOOLS: &[u32] = &[228980, 1070560, 1391110, 1628350, 1493710, 2180100, 961940];
    let n = name.to_lowercase();
    TOOLS.contains(&appid)
        || n.starts_with("proton")
        || n.starts_with("steam linux runtime")
        || n.contains("steamworks common")
        || n.starts_with("steamvr")
}

pub fn scan_steam() -> Vec<Game> {
    let roots = steam_roots();
    if roots.is_empty() {
        log::line("library: Steam: not installed (no ~/.local/share/Steam or ~/.steam/steam).");
        return vec![];
    }
    let mut libs = BTreeSet::new();
    for r in &roots {
        libs.insert(std::fs::canonicalize(r).unwrap_or(r.clone()));
        let Ok(txt) = std::fs::read_to_string(r.join("steamapps/libraryfolders.vdf")) else { continue };
        let v = vdf::parse(&txt);
        if let Some(lf) = v.get("libraryfolders") {
            for (_, lib) in lf.entries() {
                if let Some(p) = lib.str("path") {
                    let p = PathBuf::from(p);
                    libs.insert(std::fs::canonicalize(&p).unwrap_or(p));
                }
            }
        }
    }
    let mut games = Vec::new();
    for lib in &libs {
        let apps = lib.join("steamapps");
        let Ok(rd) = std::fs::read_dir(&apps) else {
            log::line(format!("library: Steam: library {} unreachable, skipped.", lib.display()));
            continue;
        };
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            if !(name.starts_with("appmanifest_") && name.ends_with(".acf")) {
                continue;
            }
            let Ok(txt) = std::fs::read_to_string(e.path()) else { continue };
            let v = vdf::parse(&txt);
            let Some(st) = v.get("AppState") else { continue };
            let appid: u32 = st.str("appid").and_then(|s| s.parse().ok()).unwrap_or(0);
            let title = st.str("name").unwrap_or("").to_string();
            let installdir = st.str("installdir").unwrap_or("");
            if appid == 0 || installdir.is_empty() || is_steam_tool(appid, &title) {
                continue;
            }
            let root = apps.join("common").join(installdir);
            if !root.is_dir() {
                continue;
            }
            let pfx = apps.join("compatdata").join(appid.to_string()).join("pfx");
            games.push(finish(Game {
                key: format!("steam:{appid}"),
                source: "steam".into(),
                title,
                root,
                exe: None,
                alt_exes: vec![],
                prefix: pfx.is_dir().then_some(pfx),
                launch: Launch {
                    kind: "uri".into(),
                    target: format!("steam://rungameid/{appid}"),
                    via: "Steam".into(),
                },
                steam_appid: Some(appid),
                upscalers: vec![],
                optiscaler: None,
                anticheat: vec![],
                managed: None,
            }));
        }
    }
    log::line(format!("library: Steam: {} game(s) in {} library folder(s).", games.len(), libs.len()));
    games
}

// ---------- Heroic ----------

fn heroic_dir() -> Option<PathBuf> {
    let h = paths::home();
    [h.join(".config/heroic"), h.join(".var/app/com.heroicgameslauncher.hgl/config/heroic")]
        .into_iter()
        .find(|p| p.is_dir())
}

fn heroic_game(runner: &str, app: &str, title: &str, root: PathBuf, exe: Option<&str>) -> Game {
    let exe = exe.filter(|e| !e.is_empty()).map(|e| root.join(e)).filter(|p| p.is_file());
    finish(Game {
        key: format!("heroic-{runner}:{app}"),
        source: format!("heroic-{runner}"),
        title: title.to_string(),
        root,
        exe,
        alt_exes: vec![],
        prefix: None,
        launch: Launch {
            kind: "uri".into(),
            target: format!("heroic://launch/{runner}/{app}"),
            via: "Heroic".into(),
        },
        steam_appid: None,
        upscalers: vec![],
        optiscaler: None,
        anticheat: vec![],
        managed: None,
    })
}

pub fn scan_heroic() -> Vec<Game> {
    let Some(h) = heroic_dir() else {
        log::line("library: Heroic: not installed.");
        return vec![];
    };
    let read = |p: PathBuf| -> Option<serde_json::Value> {
        serde_json::from_str(&std::fs::read_to_string(p).ok()?).ok()
    };
    let mut games = Vec::new();
    // Epic via legendary: { appName: { title, install_path, executable } }
    if let Some(serde_json::Value::Object(m)) = read(h.join("legendaryConfig/legendary/installed.json")) {
        for (app, g) in m {
            let root = PathBuf::from(g["install_path"].as_str().unwrap_or(""));
            games.push(heroic_game("legendary", &app, g["title"].as_str().unwrap_or(&app), root, g["executable"].as_str()));
        }
    }
    // GOG / Amazon: { installed: [ { appName, install_path } ] }
    for (runner, file) in [("gog", "gog_store/installed.json"), ("nile", "nile_config/nile/installed.json")] {
        let Some(v) = read(h.join(file)) else { continue };
        let list = v["installed"].as_array().cloned().or_else(|| v.as_array().cloned()).unwrap_or_default();
        for g in list {
            let app = g["appName"].as_str().or(g["id"].as_str()).unwrap_or("").to_string();
            let path = g["install_path"].as_str().or(g["path"].as_str()).unwrap_or("");
            if app.is_empty() || path.is_empty() {
                continue;
            }
            let root = PathBuf::from(path);
            let title = root.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or(app.clone());
            games.push(heroic_game(runner, &app, &title, root, None));
        }
    }
    // Sideloaded: { games: [ { app_name, title, install: { executable } } ] }
    if let Some(v) = read(h.join("sideload_apps/library.json")) {
        for g in v["games"].as_array().cloned().unwrap_or_default() {
            let exe = g["install"]["executable"].as_str().unwrap_or("");
            let Some(parent) = Path::new(exe).parent() else { continue };
            let app = g["app_name"].as_str().unwrap_or("");
            let mut game = heroic_game("sideload", app, g["title"].as_str().unwrap_or(app), parent.to_path_buf(), None);
            game.exe = Some(PathBuf::from(exe)).filter(|p| p.is_file());
            games.push(game);
        }
    }
    games.retain(|g| g.root.is_dir());
    log::line(format!("library: Heroic: {} game(s).", games.len()));
    games
}

// ---------- Lutris ----------

pub fn scan_lutris() -> Vec<Game> {
    let h = paths::home();
    let db = h.join(".local/share/lutris/pga.db");
    if !db.is_file() {
        log::line("library: Lutris: not installed.");
        return vec![];
    }
    let cfg_dirs = [h.join(".config/lutris/games"), h.join(".local/share/lutris/games")];
    let rows: Vec<(String, String, String, String)> = (|| -> Result<_> {
        let c = rusqlite::Connection::open_with_flags(&db, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        let mut st = c.prepare(
            "select slug, coalesce(name,slug), coalesce(configpath,''), coalesce(directory,'') \
             from games where installed=1 and runner='wine'",
        )?;
        let r = st
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?
            .filter_map(|r| r.ok())
            .collect();
        Ok(r)
    })()
    .unwrap_or_default();
    let mut games = Vec::new();
    for (slug, name, cfg, dir) in rows {
        let yml = cfg_dirs.iter().map(|d| d.join(format!("{cfg}.yml"))).find(|p| p.is_file());
        let y: serde_yaml_ng::Value = yml
            .and_then(|p| std::fs::read_to_string(p).ok())
            .and_then(|t| serde_yaml_ng::from_str(&t).ok())
            .unwrap_or(serde_yaml_ng::Value::Null);
        let exe = y["game"]["exe"].as_str().map(PathBuf::from).filter(|p| p.is_file());
        let prefix = y["game"]["prefix"].as_str().map(PathBuf::from).filter(|p| p.is_dir());
        let root = exe
            .as_ref()
            .and_then(|e| e.parent().map(Path::to_path_buf))
            .unwrap_or_else(|| PathBuf::from(&dir));
        if !root.is_dir() {
            continue;
        }
        games.push(finish(Game {
            key: format!("lutris:{slug}"),
            source: "lutris".into(),
            title: name,
            root,
            exe,
            alt_exes: vec![],
            prefix,
            launch: Launch { kind: "uri".into(), target: format!("lutris:rungame/{slug}"), via: "Lutris".into() },
            steam_appid: None,
            upscalers: vec![],
            optiscaler: None,
            anticheat: vec![],
            managed: None,
        }));
    }
    log::line(format!("library: Lutris: {} wine game(s).", games.len()));
    games
}

// ---------- manual ----------

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ManualGame {
    pub title: String,
    pub exe: PathBuf,
}

pub fn load_manual() -> Vec<ManualGame> {
    std::fs::read_to_string(paths::manual_games())
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default()
}

pub fn add_manual(title: &str, exe: &Path) -> Result<()> {
    anyhow::ensure!(exe.is_file(), "{} is not a file", exe.display());
    let mut list = load_manual();
    list.retain(|m| m.exe != exe);
    list.push(ManualGame { title: title.into(), exe: exe.into() });
    std::fs::create_dir_all(paths::config_dir())?;
    std::fs::write(paths::manual_games(), serde_json::to_string_pretty(&list)?)?;
    log::line(format!("library: manual: added {title} ({})", exe.display()));
    Ok(())
}

fn scan_manual() -> Vec<Game> {
    load_manual()
        .into_iter()
        .filter(|m| m.exe.is_file())
        .map(|m| {
            let root = m.exe.parent().unwrap().to_path_buf();
            finish(Game {
                key: format!("manual:{}", m.exe.display()),
                source: "manual".into(),
                title: m.title,
                root,
                exe: Some(m.exe.clone()),
                alt_exes: vec![],
                prefix: None,
                launch: Launch { kind: "exe".into(), target: m.exe.display().to_string(), via: "wine".into() },
                steam_appid: None,
                upscalers: vec![],
                optiscaler: None,
                anticheat: vec![],
                managed: None,
            })
        })
        .collect()
}

// ---------- entry points ----------

/// Scan every source, write the cache, return sorted games.
pub fn scan() -> Result<Vec<Game>> {
    let mut all = scan_steam();
    all.extend(scan_heroic());
    all.extend(scan_lutris());
    all.extend(scan_manual());
    all.sort_by_cached_key(|g| g.title.to_lowercase());
    std::fs::create_dir_all(paths::cache_dir())?;
    std::fs::write(paths::library_cache(), serde_json::to_string_pretty(&all)?)?;
    log::line(format!("library: {} game(s) total, cached to {}", all.len(), paths::library_cache().display()));
    Ok(all)
}

/// Cached library, scanning if there is no cache yet.
pub fn cached() -> Result<Vec<Game>> {
    match std::fs::read_to_string(paths::library_cache()) {
        Ok(t) => Ok(serde_json::from_str(&t)?),
        Err(_) => scan(),
    }
}

/// The game named by `arg`: its key (exact), else its title (ignoring case).
/// A title that several games share is refused with their keys.
pub fn find(arg: &str) -> Result<Game> {
    find_in(arg, cached()?)
}

pub fn find_in(arg: &str, games: Vec<Game>) -> Result<Game> {
    if let Some(g) = games.iter().find(|g| g.key == arg) {
        return Ok(g.clone());
    }
    let lower = arg.trim().to_lowercase();
    let mut hits: Vec<Game> = games.into_iter().filter(|g| g.title.to_lowercase() == lower).collect();
    match hits.len() {
        1 => Ok(hits.remove(0)),
        0 => anyhow::bail!("no game with key or title {arg} (run a scan?)"),
        _ => anyhow::bail!(
            "{} games are called {arg}; use one of their keys: {}",
            hits.len(),
            hits.iter().map(|g| g.key.as_str()).collect::<Vec<_>>().join(", ")
        ),
    }
}

/// Re-inspect one cached game (after install/uninstall) without a full scan.
pub fn refresh(key: &str) -> Result<Game> {
    let mut all = cached()?;
    let i = all.iter().position(|g| g.key == key).ok_or_else(|| anyhow::anyhow!("no game with key {key}"))?;
    let g = all[i].clone();
    let mut g2 = Game { exe: g.exe.clone(), ..g };
    g2 = finish(g2);
    all[i] = g2.clone();
    std::fs::write(paths::library_cache(), serde_json::to_string_pretty(&all)?)?;
    Ok(g2)
}

#[cfg(test)]
mod tests {
    fn game(key: &str, title: &str) -> super::Game {
        super::Game {
            key: key.into(),
            source: "manual".into(),
            title: title.into(),
            root: "/nonexistent".into(),
            exe: None,
            alt_exes: vec![],
            prefix: None,
            launch: super::Launch { kind: "exe".into(), target: String::new(), via: "manual".into() },
            steam_appid: None,
            upscalers: vec![],
            optiscaler: None,
            anticheat: vec![],
            managed: None,
        }
    }

    #[test]
    fn games_are_found_by_key_or_title() {
        let all = || vec![game("steam:1", "Demo Game"), game("steam:2", "Twin"), game("lutris:twin", "twin"), game("steam:3", "steam:1")];
        assert_eq!(super::find_in("steam:1", all()).unwrap().key, "steam:1", "an exact key wins over a title");
        assert_eq!(super::find_in("demo game", all()).unwrap().key, "steam:1");
        let e = super::find_in("TWIN", all()).unwrap_err().to_string();
        assert!(e.contains("steam:2") && e.contains("lutris:twin"), "{e}");
        assert!(super::find_in("nope", all()).unwrap_err().to_string().contains("no game"));
    }
    #[test]
    fn kitbash_backups_do_not_count_as_the_games_files() {
        let d = tempfile::tempdir().unwrap();
        let kept = d.path().join(".kitbash/modified");
        std::fs::create_dir_all(&kept).unwrap();
        std::fs::write(kept.join("OptiScaler.ini"), "[Log]\n").unwrap();
        std::fs::write(d.path().join(".kitbash/nvngx_dlss.dll"), b"MZ").unwrap();
        let t = super::inspect_tree(d.path());
        assert!(t.optiscaler.is_none(), "a kept OptiScaler.ini is not an OptiScaler install");
        assert!(t.upscalers.is_empty());
        std::fs::write(d.path().join("OptiScaler.ini"), "[Log]\n").unwrap();
        assert_eq!(super::inspect_tree(d.path()).optiscaler.as_deref(), Some(d.path()));
    }

    #[test]
    fn optiscaler_v10_folder_copies_are_not_the_games() {
        use std::os::unix::fs::PermissionsExt;
        let d = tempfile::tempdir().unwrap();
        let w = |p: &str, mode: u32| {
            let f = d.path().join(p);
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            std::fs::write(&f, b"MZ").unwrap();
            std::fs::set_permissions(&f, std::fs::Permissions::from_mode(mode)).unwrap();
        };
        // OptiScaler v10: its DLLs in OptiScaler/, written 0644
        w("OptiScaler.ini", 0o644);
        w("OptiScaler/libxess.dll", 0o644);
        w("OptiScaler/amd_fidelityfx_upscaler_dx12.dll", 0o644);
        // the game's own, installed 0755
        w("nvngx_dlss.dll", 0o755);
        // a deeper folder that is not OptiScaler's
        w("OptiScaler/sub/libxess_dx11.dll", 0o644);
        let t = super::inspect_tree(d.path());
        assert_eq!(t.upscalers, vec!["libxess_dx11.dll".to_string(), "nvngx_dlss.dll".to_string()]);
    }
}
