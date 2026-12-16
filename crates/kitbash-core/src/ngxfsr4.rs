// kitbash is Copyright (C) 2026 by Eugene Flanagin. Licensed under the MIT License.
//! Front end for the separate `ngx-fsr4` tool (github.com/eugenesflanagin-spec/ngx-fsr4):
//! a stand-in for NVIDIA's NGX runtime that answers DLSS Super Resolution
//! with FSR 4. kitbash drives the tool's CLI (it owns the per-game backups)
//! and reads its state and logs directly.

use anyhow::{bail, Context, Result};
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use crate::paths;

#[derive(Debug, Clone, Serialize)]
pub struct Change {
    /// added / replaced / moved
    pub kind: String,
    pub path: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct Enabled {
    pub appid: u32,
    pub backup: String,
    /// OptiScaler kept for NVIDIA spoofing (its ini was edited) rather than moved aside
    pub spoof: bool,
    pub changes: Vec<Change>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Runtime {
    pub label: String,
    pub path: String,
    pub version: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Status {
    /// `ngx-fsr4` on PATH
    pub tool: Option<String>,
    /// installed package version, when pacman knows it
    pub package: Option<String>,
    /// the stand-in DLL the tool installs from
    pub dll: Option<String>,
    /// locally built packages the user can install
    pub packages: Vec<String>,
    pub enabled: Vec<Enabled>,
    pub runtimes: Vec<Runtime>,
}

fn data() -> PathBuf {
    dirs::data_dir().unwrap_or_else(|| paths::home().join(".local/share")).join("ngx-fsr4")
}

fn lib_dir() -> PathBuf {
    std::env::var_os("NGX_FSR4_LIB").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("/usr/lib/ngx-fsr4"))
}

fn which(cmd: &str) -> Option<PathBuf> {
    std::env::var_os("PATH").and_then(|p| std::env::split_paths(&p).map(|d| d.join(cmd)).find(|f| f.is_file()))
}

fn tool() -> Result<PathBuf> {
    which("ngx-fsr4").context("the ngx-fsr4 tool is not installed (see the install box at the top of this tab)")
}

fn read_manifest(path: &Path) -> Vec<(String, String)> {
    std::fs::read_to_string(path)
        .unwrap_or_default()
        .lines()
        .filter(|l| !l.starts_with('#'))
        .filter_map(|l| {
            let mut f = l.split('\t');
            Some((f.next()?.to_string(), f.next()?.to_string()))
        })
        .collect()
}

pub fn enabled() -> Vec<Enabled> {
    let mut out = Vec::new();
    let Ok(rd) = std::fs::read_dir(data().join("enabled")) else { return out };
    for e in rd.flatten() {
        let Some(appid) = e.file_name().to_str().and_then(|s| s.parse::<u32>().ok()) else { continue };
        let backup = std::fs::read_to_string(e.path()).unwrap_or_default().trim().to_string();
        let changes: Vec<Change> = read_manifest(&Path::new(&backup).join("manifest"))
            .into_iter()
            .map(|(kind, path)| Change { kind, path })
            .collect();
        let spoof = changes.iter().any(|c| c.kind == "replaced" && c.path.ends_with("/OptiScaler.ini"));
        out.push(Enabled { appid, backup, spoof, changes });
    }
    out.sort_by_key(|e| e.appid);
    out
}

fn file_version(path: &Path) -> Option<String> {
    let d = std::fs::read(path).ok()?;
    crate::pe::version_string(&d, "FileVersion")
}

/// FSR runtimes (amd_fidelityfx_upscaler_dx12.dll) found in the usual places, newest first.
pub fn runtimes() -> Vec<Runtime> {
    let home = paths::home();
    let mut found = Vec::new();
    let mut add = |label: String, p: PathBuf| {
        if p.is_file() && !found.iter().any(|r: &Runtime| r.path == p.to_string_lossy()) {
            found.push(Runtime { label, version: file_version(&p), path: p.to_string_lossy().into_owned() });
        }
    };
    let gov = home.join(".local/share/goverlay/FSR4");
    if let Ok(rd) = std::fs::read_dir(&gov) {
        for e in rd.flatten() {
            add(format!("GOverlay FSR4 {}", e.file_name().to_string_lossy()), e.path().join("amd_fidelityfx_upscaler_dx12.dll"));
        }
    }
    // store packs: OptiScaler 0.9 keeps the runtime beside OptiScaler.dll, v10 (and NR packs) in its OptiScaler/ folder
    for (id, name) in [(crate::optiscaler::PACK_ID, "OptiScaler"), (crate::nrpack::PACK_ID, "OptiScaler NR pack")] {
        if let Ok(rd) = std::fs::read_dir(paths::store_dir().join(id)) {
            for e in rd.flatten().filter(|e| !e.file_name().to_string_lossy().starts_with('.')) {
                for sub in ["", "OptiScaler"] {
                    add(format!("{name} {}", e.file_name().to_string_lossy()), e.path().join(sub).join("amd_fidelityfx_upscaler_dx12.dll"));
                }
            }
        }
    }
    sort_runtimes(&mut found);
    found
}

/// Newest FSR runtime first, by FileVersion part by part (4.1.2.4555 after 4.1.10.x would be wrong as text).
fn sort_runtimes(found: &mut [Runtime]) {
    found.sort_by(|a, b| {
        let v = match (&a.version, &b.version) {
            (Some(x), Some(y)) => crate::updates::version_cmp(y, x),
            (Some(_), None) => std::cmp::Ordering::Less,
            (None, Some(_)) => std::cmp::Ordering::Greater,
            (None, None) => std::cmp::Ordering::Equal,
        };
        v.then(a.label.cmp(&b.label))
    });
}

pub fn status() -> Status {
    let tool = which("ngx-fsr4");
    // the Arch package's version, when this is an Arch-family system with pacman
    let package = which("pacman")
        .and_then(|_| Command::new("pacman")
        .args(["-Q", "ngx-fsr4-git"])
        .stderr(Stdio::null())
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string()));
    let dll = Some(lib_dir().join("nvngx.dll")).filter(|p| p.is_file()).map(|p| p.to_string_lossy().into_owned());
    let mut packages: Vec<String> = std::fs::read_dir(data().join("packages"))
        .map(|rd| {
            rd.flatten()
                .map(|e| e.path())
                .filter(|p| p.to_string_lossy().ends_with(".pkg.tar.zst"))
                .map(|p| p.to_string_lossy().into_owned())
                .collect()
        })
        .unwrap_or_default();
    packages.sort();
    Status { tool: tool.map(|p| p.to_string_lossy().into_owned()), package, dll, packages, enabled: enabled(), runtimes: runtimes() }
}

fn run_tool(args: &[&str]) -> Result<String> {
    let out = Command::new(tool()?).args(args).stdin(Stdio::null()).output().context("running ngx-fsr4")?;
    let text = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    if !out.status.success() {
        bail!("{}", text.trim());
    }
    Ok(text)
}

pub fn enable(appid: u32, spoof: bool, ffx: Option<&str>) -> Result<String> {
    let id = appid.to_string();
    let mut args = vec!["enable", id.as_str()];
    if spoof {
        args.push("--optiscaler-spoof");
    }
    if let Some(f) = ffx.filter(|f| !f.is_empty()) {
        args.extend(["--ffx", f]);
    }
    run_tool(&args)
}

pub fn disable(appid: u32) -> Result<String> {
    run_tool(&["disable", &appid.to_string()])
}

/// Where `ngx-fsr4 run` output goes.
pub fn run_log(appid: u32) -> PathBuf {
    data().join(format!("run-{appid}.log"))
}

/// Start the game through `ngx-fsr4 run` (detached; it outlives kitbash).
pub fn launch(appid: u32) -> Result<String> {
    let t = tool()?;
    if !enabled().iter().any(|e| e.appid == appid) {
        bail!("not enabled for this game yet; press Enable first");
    }
    let log = run_log(appid);
    if let Some(d) = log.parent() {
        std::fs::create_dir_all(d)?;
    }
    let f = std::fs::File::create(&log)?;
    Command::new("setsid")
        .arg(t)
        .args(["run", &appid.to_string()])
        .stdin(Stdio::null())
        .stdout(f.try_clone()?)
        .stderr(f)
        .spawn()
        .context("starting ngx-fsr4 run")?;
    Ok(format!("launching app {appid} through ngx-fsr4"))
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct Summary {
    pub loaded: bool,
    pub init: bool,
    pub fsr_version: Option<String>,
    pub fsr_dll: Option<String>,
    pub creates: u32,
    pub releases: u32,
    pub frames: u64,
    pub errors: u32,
}

#[derive(Debug, Clone, Serialize)]
pub struct LogFile {
    pub path: String,
    pub modified: String,
    pub summary: Summary,
    /// key lines of the latest session (parameter traffic left out)
    pub lines: Vec<String>,
}

fn is_noise(l: &str) -> bool {
    // per-parameter Set/Get chatter and the per-input resource listing
    let t = l.split(']').nth(1).unwrap_or(l).trim_start();
    (t.starts_with('P') && (t.contains(" Set ") || t.contains(" Get "))) || l.contains("]     ")
}

fn summarize(lines: &[&str]) -> Summary {
    let mut s = Summary::default();
    for l in lines {
        if l.contains("=== ngx-fsr4 loaded") {
            s.loaded = true;
        } else if l.contains("_Init") {
            s.init = true;
        } else if let Some(v) = l.split("FSR: using ").nth(1) {
            s.fsr_version = Some(v.trim().to_string());
        } else if let Some(v) = l.split("FSR: loaded ").nth(1) {
            s.fsr_dll = Some(v.trim().to_string());
        } else if l.contains("CreateFeature feature") {
            s.creates += 1;
        } else if l.contains("ReleaseFeature") {
            s.releases += 1;
            if let Some(n) = l.split("evals=").nth(1).and_then(|v| v.trim().parse::<u64>().ok()) {
                s.frames = s.frames.max(n);
            }
        } else if let Some(n) = l.split(" #").nth(1).and_then(|v| v.split(' ').next()).and_then(|v| v.parse::<u64>().ok()) {
            if l.contains("EvaluateFeature") {
                s.frames = s.frames.max(n);
            }
        }
        if l.contains("ffxDispatch rc") || l.contains("FSR unavailable") || l.contains("could not load") {
            s.errors += 1;
        }
    }
    s
}

fn read_log(path: &Path) -> Option<LogFile> {
    let text = std::fs::read_to_string(path).ok()?;
    let all: Vec<&str> = text.lines().collect();
    // latest session only
    let start = all.iter().rposition(|l| l.contains("=== ngx-fsr4 loaded")).unwrap_or(0);
    let session = &all[start..];
    let keep: Vec<String> = session.iter().filter(|l| !is_noise(l)).map(|l| l.to_string()).collect();
    let tail = keep.len().saturating_sub(300);
    let modified = std::fs::metadata(path)
        .and_then(|m| m.modified())
        .map(|t| chrono::DateTime::<chrono::Local>::from(t).format("%Y-%m-%d %H:%M:%S").to_string())
        .unwrap_or_default();
    Some(LogFile { path: path.to_string_lossy().into_owned(), modified, summary: summarize(session), lines: keep[tail..].to_vec() })
}

/// The stand-in's logs for a game: one beside each copy of the DLL.
pub fn logs(appid: u32, game_dirs: &[PathBuf], prefix: Option<&Path>) -> Vec<LogFile> {
    let mut dirs: Vec<PathBuf> = game_dirs.to_vec();
    if let Some(p) = prefix {
        dirs.push(p.join("drive_c/windows/system32"));
    }
    for e in enabled().into_iter().filter(|e| e.appid == appid) {
        for c in e.changes {
            if c.path.ends_with("/nvngx.dll") || c.path.ends_with("/_nvngx.dll") {
                if let Some(d) = Path::new(&c.path).parent() {
                    dirs.push(d.to_path_buf());
                }
            }
        }
    }
    dirs.sort();
    dirs.dedup();
    let mut out: Vec<LogFile> = dirs.iter().filter_map(|d| read_log(&d.join("ngx-fsr4.log"))).collect();
    out.sort_by(|a, b| b.modified.cmp(&a.modified));
    out
}

pub fn run_output(appid: u32) -> String {
    std::fs::read_to_string(run_log(appid)).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn runtimes_sort_newest_first_by_number() {
        let r = |l: &str, v: Option<&str>| Runtime { label: l.into(), path: l.into(), version: v.map(String::from) };
        let mut v = vec![r("a", Some("4.1.2.4555")), r("b", None), r("c", Some("4.1.10.1")), r("d", Some("4.0.3.0"))];
        sort_runtimes(&mut v);
        let order: Vec<&str> = v.iter().map(|x| x.label.as_str()).collect();
        assert_eq!(order, vec!["c", "a", "d", "b"]);
    }

    #[test]
    fn summary_reads_a_session() {
        let log = "    0.0000 [  364] === ngx-fsr4 loaded into X\n\
                   0.0002 [  364] NVSDK_NGX_D3D12_Init_Ext app=1\n\
                   0.0003 [  364]   P2 Set Width                                    uint   1707\n\
                   10.1 [  736] NVSDK_NGX_D3D12_CreateFeature feature=1 P3\n\
                   10.1 [  736] FSR: using 4.1.1b\n\
                   15.2 [  736] NVSDK_NGX_D3D12_EvaluateFeature handle=1 #600 cmdlist=0\n\
                   15.2 [  736]     Color                  0000 1707x961 fmt=10\n\
                   177.3 [  884] NVSDK_NGX_D3D12_ReleaseFeature handle=1 evals=15870\n";
        let lines: Vec<&str> = log.lines().collect();
        let s = summarize(&lines);
        assert!(s.loaded && s.init);
        assert_eq!(s.fsr_version.as_deref(), Some("4.1.1b"));
        assert_eq!((s.creates, s.releases, s.frames, s.errors), (1, 1, 15870, 0));
        assert!(is_noise(lines[2]));
        assert!(is_noise(lines[6]));
        assert!(!is_noise(lines[3]));
    }
}
