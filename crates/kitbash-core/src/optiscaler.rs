// kitbash is Copyright (C) 2026 by Eugene Flanagin. Licensed under the MIT License.
//! OptiScaler as a first-class pack: import a build from GOverlay's copies,
//! edit a game's OptiScaler.ini (the file documents itself in comments, so
//! the editor is generated from it), and read OptiScaler.log to see whether
//! and as what the DLL loaded.

use crate::{install, log, paths, store, Game, Pack};
use anyhow::{bail, ensure, Context, Result};
use serde::Serialize;
use std::path::{Path, PathBuf};

pub const PACK_ID: &str = "optiscaler";
pub const LOADER: &str = "OptiScaler.dll";

/// GOverlay's own files in its OptiScaler folders; not part of OptiScaler.
const NOT_OPTISCALER: &[&str] =
    &["goverlay.vars", "bgmod", "bgmod.conf", "bgmod-uninstaller", "fgmod", "setup_linux.sh", "setup_windows.bat", "remove_optiscaler.sh"];

#[derive(Debug, Clone, Serialize)]
pub struct Build {
    pub channel: String,
    pub dir: PathBuf,
    pub version: String,
    /// Already in kitbash's store.
    pub imported: bool,
}

fn goverlay_dir() -> PathBuf {
    paths::home().join(".local/share/goverlay")
}

fn store_version(v: &str) -> String {
    v.chars().map(|c| if c.is_ascii_alphanumeric() || "-_.".contains(c) { c } else { '-' }).collect()
}

/// OptiScaler builds GOverlay has downloaded (edge, stable).
pub fn goverlay_builds() -> Vec<Build> {
    let have: Vec<String> = store::list().into_iter().filter(|p| p.id == PACK_ID).map(|p| p.version).collect();
    ["edge", "stable"]
        .iter()
        .filter_map(|ch| {
            let dir = goverlay_dir().join(format!("optiscaler-{ch}"));
            if !dir.join(LOADER).is_file() {
                return None;
            }
            let vars = std::fs::read_to_string(dir.join("goverlay.vars")).unwrap_or_default();
            let v = vars
                .lines()
                .find_map(|l| l.strip_prefix("OptiScalerVersion="))
                .map(|v| store_version(v.trim()))
                .unwrap_or_else(|| format!("{ch}-unknown"));
            Some(Build { channel: ch.to_string(), imported: have.contains(&v), dir, version: v })
        })
        .collect()
}

/// Import a GOverlay OptiScaler build as pack `optiscaler` (or re-activate it
/// if that version is already in the store).
/// Copy (hard-link where possible) an OptiScaler build into `stage`, leaving out
/// GOverlay's own files and every NVIDIA runtime (`nvngx*.dll`, `nvapi64.dll`,
/// Streamline `sl.*`): kitbash never stores those from a download. Returns the
/// NVIDIA files it left out.
fn stage_build(src: &Path, stage: &Path) -> Result<Vec<String>> {
    let mut skipped = Vec::new();
    for e in walkdir::WalkDir::new(src).min_depth(1) {
        let e = e?;
        let rel = e.path().strip_prefix(src)?;
        if rel.components().count() == 1 && NOT_OPTISCALER.contains(&rel.to_string_lossy().as_ref()) {
            continue;
        }
        let to = stage.join(rel);
        if e.file_type().is_dir() {
            std::fs::create_dir_all(&to)?;
        } else if e.file_type().is_file() {
            // NVIDIA runtimes, and (OptiScaler v10) the Windows script that downloads NVIDIA's Streamline DLLs
            let name = e.file_name().to_string_lossy();
            if crate::nrpack::is_nvidia_file(&name) {
                skipped.push(rel.display().to_string());
                continue;
            }
            std::fs::create_dir_all(to.parent().unwrap())?;
            if std::fs::hard_link(e.path(), &to).is_err() {
                std::fs::copy(e.path(), &to)?;
            }
        }
    }
    Ok(skipped)
}

pub fn import_goverlay(channel: &str) -> Result<Pack> {
    import_goverlay_report(channel).map(|(p, _)| p)
}

/// [`import_goverlay`], also returning what was left out of GOverlay's build (NVIDIA files and downloaders, one
/// line each with the reason). Empty when the build was already in the store.
pub fn import_goverlay_report(channel: &str) -> Result<(Pack, Vec<String>)> {
    let b = goverlay_builds().into_iter().find(|b| b.channel == channel).with_context(|| format!("GOverlay has no OptiScaler {channel} build"))?;
    if b.imported {
        store::activate(PACK_ID, &b.version)?;
        return Ok((store::load(PACK_ID, &b.version)?, Vec::new()));
    }
    // stage a filtered tree; hard links where possible, so nothing big is copied twice
    let stage = paths::data_dir().join(format!(".optiscaler-stage-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&stage);
    let r = (|| -> Result<(Pack, Vec<String>)> {
        let skipped: Vec<String> = stage_build(&b.dir, &stage)?.into_iter().map(|f| format!("{f} (an NVIDIA file or downloader)")).collect();
        if !skipped.is_empty() {
            log::line(format!("optiscaler: GOverlay {channel} build: left out {}", skipped.join(", ")));
        }
        let notes = if skipped.is_empty() {
            format!("from GOverlay's {channel} build")
        } else {
            format!("from GOverlay's {channel} build; left out: {}", skipped.join(", "))
        };
        let p = store::import(
            &stage,
            store::ImportOpts {
                id: PACK_ID.into(),
                name: Some("OptiScaler".into()),
                version: b.version.clone(),
                abi: 1,
                dll_overrides: vec![],
                renames: Default::default(),
                notes,
                proxy: Some(LOADER.into()),
            },
        )?;
        Ok((p, skipped))
    })();
    let _ = std::fs::remove_dir_all(&stage);
    r
}

// ---------- OptiScaler.ini ----------

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Key {
    pub section: String,
    pub name: String,
    pub value: String,
    /// The comment lines right above the key.
    pub help: Vec<String>,
    /// Values the comments mention (for suggestions; any value is allowed).
    pub choices: Vec<String>,
    /// The same values with what each one means, when the comments say.
    #[serde(default)]
    pub options: Vec<Choice>,
    /// What "auto" means, from "Default (auto) is …".
    #[serde(default)]
    pub default: Option<String>,
    /// The help lines that explain the setting (option lists and the bare
    /// "true or false - Default …" line left out).
    #[serde(default)]
    pub about: Vec<String>,
    /// Where the help came from when this file had none for the key.
    #[serde(default)]
    pub help_from: Option<String>,
    /// kitbash's plain-English explanation, when it has one.
    #[serde(default)]
    pub note: Option<String>,
    /// What the key's section is for.
    #[serde(default)]
    pub section_note: Option<String>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Choice {
    pub value: String,
    /// Meaning from the comments; empty when only the value is listed.
    pub label: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct IniDoc {
    pub path: PathBuf,
    pub keys: Vec<Key>,
}

/// The OptiScaler.ini this game uses: beside the exe, or in the OptiScaler dir.
pub fn ini_path(game: &Game) -> Option<PathBuf> {
    [Some(game.target_dir()), game.optiscaler.clone()]
        .into_iter()
        .flatten()
        .map(|d| d.join("OptiScaler.ini"))
        .find(|p| p.is_file())
}

/// Split on commas outside parentheses.
fn split_top(s: &str) -> Vec<&str> {
    let (mut out, mut depth, mut start) = (Vec::new(), 0i32, 0);
    for (i, c) in s.char_indices() {
        match c {
            '(' => depth += 1,
            ')' => depth -= 1,
            ',' if depth == 0 => {
                out.push(&s[start..i]);
                start = i + 1;
            }
            _ => {}
        }
    }
    out.push(&s[start..]);
    out
}

/// Help, parsed: (options with meanings, what auto means, explanatory lines).
fn describe(help: &[String]) -> (Vec<Choice>, Option<String>, Vec<String>) {
    let mut opts: Vec<Choice> = Vec::new();
    let mut about = Vec::new();
    let mut default = None;
    fn ok_value(v: &str) -> bool {
        !v.is_empty() && v.len() <= 24 && !v.contains(char::is_whitespace)
    }
    fn add(opts: &mut Vec<Choice>, v: &str, label: &str) {
        let v = v.trim().trim_matches(|c: char| c == '.' || c == ':' || c == ',').trim();
        let label = label.trim().trim_start_matches(['=', ':', '-', '>']).trim();
        if !ok_value(v) || v.eq_ignore_ascii_case("default") && label.is_empty() {
            return;
        }
        match opts.iter_mut().find(|o| o.value.eq_ignore_ascii_case(v)) {
            Some(o) if o.label.is_empty() => o.label = label.to_string(),
            Some(_) => {}
            None => opts.push(Choice { value: v.to_string(), label: label.to_string() }),
        }
    }
    // "V = Label", "V: Label", "V - Label", "V -> Label", "V Label"
    fn pair(seg: &str) -> Option<(String, String)> {
        let seg = seg.trim();
        for sep in [" -> ", " = ", ": ", " - "] {
            if let Some((v, l)) = seg.split_once(sep) {
                if ok_value(v.trim()) && !l.trim().is_empty() {
                    return Some((v.trim().into(), l.trim().into()));
                }
            }
        }
        None
    }
    const TYPES: [&str; 7] = ["float", "uint", "int", "integer", "string", "bool", "true"];
    for h in help {
        let h = h.trim();
        let low = h.to_lowercase();
        if let Some(i) = low.find("default (auto)") {
            let rest = h[i + "default (auto)".len()..].trim();
            let rest = rest.strip_prefix("is").unwrap_or(rest).trim().trim_end_matches('.').trim();
            if !rest.is_empty() && default.is_none() {
                default = Some(rest.to_string());
            }
        }
        let head = h.split(" - Default").next().unwrap_or(h);
        // a bare "Default (auto) is …" line is shown as the default instead
        let mut consumed = low.starts_with("default (auto)");
        if consumed {
        } else if low.starts_with("true or false") {
            add(&mut opts, "true", "");
            add(&mut opts, "false", "");
            consumed = true;
        } else if head.contains('|') || (head.contains(" / ") && head.contains(" = ")) {
            // "0 = Trace / 1 = Debug", "0x10de = Nvidia | 0x8086 = Intel", "3 Bottom Right"
            let sep = if head.contains('|') { "|" } else { " / " };
            for seg in head.split(sep) {
                if let Some((v, l)) = pair(seg) {
                    add(&mut opts, &v, &l);
                } else if let Some((v, l)) = seg.trim().split_once(' ') {
                    add(&mut opts, v, l);
                }
            }
            consumed = true;
        } else if head.contains(", ") && head.split(", ").all(|p| pair(p).is_some()) && head.split(", ").count() >= 2 {
            // "0 = For FSR Native AA, 1 = Ultra Quality/Quality", "2 - AntiLag 2, 3 - Reflex"
            for seg in head.split(", ") {
                if let Some((v, l)) = pair(seg) {
                    add(&mut opts, &v, &l);
                }
            }
            consumed = true;
        } else if split_top(head).len() >= 3
            && !head.contains('=')
            && split_top(head).iter().all(|p| ok_value(p.split('(').next().unwrap_or(p).trim()))
        {
            // "xess, fsr21, ffx (FSR 2.3; 3.1; 4.x), dlss", "xess (native DX11, Arc only)"
            for part in split_top(head) {
                let part = part.trim();
                let (v, l) = match part.split_once('(') {
                    Some((v, l)) => (v.trim(), l.trim_end_matches(')')),
                    None => (part, ""),
                };
                add(&mut opts, v, l);
            }
            consumed = true;
        } else if let Some((v, l)) = pair(h) {
            // one option per line: "dlssg    - Can be used with…", "-1 -> No shortcut key"
            let first = v.to_lowercase();
            let numeric_range = v.parse::<f64>().is_ok() && l.split_whitespace().next().is_some_and(|w| w.parse::<f64>().is_ok());
            if !TYPES.contains(&first.as_str()) && !l.to_lowercase().starts_with("default") && !numeric_range && !h.contains("http") {
                add(&mut opts, &v, &l);
                consumed = true;
            }
        }
        if !consumed {
            about.push(h.to_string());
        }
    }
    if !opts.is_empty() && !opts.iter().any(|o| o.value.eq_ignore_ascii_case("auto")) {
        opts.insert(0, Choice { value: "auto".into(), label: String::new() });
    } else if let Some(i) = opts.iter().position(|o| o.value.eq_ignore_ascii_case("auto")) {
        let a = opts.remove(i);
        opts.insert(0, a);
    }
    (opts, default, about)
}

pub fn parse_ini(text: &str) -> Vec<Key> {
    let mut keys = Vec::new();
    let mut section = String::new();
    let mut help: Vec<String> = Vec::new();
    // keys right under one comment block share it (BGColorR/G/B)
    let mut prev_key_help: Option<(String, Vec<String>)> = None;
    for line in text.lines() {
        let t = line.trim();
        let was_key = prev_key_help.take();
        if let Some(s) = t.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
            section = s.to_string();
            help.clear();
        } else if let Some(c) = t.strip_prefix(';').or_else(|| t.strip_prefix('#')) {
            let c = c.trim();
            if c.chars().all(|ch| ch == '-') {
                help.clear();
            } else {
                help.push(c.to_string());
            }
        } else if let Some((k, v)) = t.split_once('=') {
            let mut help_now = std::mem::take(&mut help);
            let name = k.trim();
            if help_now.is_empty() {
                if let Some((prev, h)) = was_key.filter(|(prev, _)| same_family(prev, name)) {
                    let _ = prev;
                    help_now = h;
                }
            }
            prev_key_help = Some((name.to_string(), help_now.clone()));
            keys.push(make_key(&section, k.trim(), v.trim(), help_now));
        } else if t.is_empty() {
            help.clear();
        }
    }
    keys
}

/// BGColorR/BGColorG, QualityRatioQuality/QualityRatioBalanced,
/// DepthResourceBarrier/OutputResourceBarrier: one comment covers the group.
fn same_family(a: &str, b: &str) -> bool {
    let pre = a.chars().zip(b.chars()).take_while(|(x, y)| x == y).count();
    let suf = a.chars().rev().zip(b.chars().rev()).take_while(|(x, y)| x == y).count();
    pre >= 4 || suf >= 7
}

fn make_key(section: &str, name: &str, value: &str, help: Vec<String>) -> Key {
    let (mut options, default, about) = describe(&help);
    if options.is_empty() {
        if let Some(extra) = crate::optinotes::options(section, name) {
            options.push(Choice { value: "auto".into(), label: String::new() });
            options.extend(extra.iter().map(|(v, l)| Choice { value: (*v).into(), label: (*l).into() }));
        }
    }
    let choices = options.iter().map(|o| o.value.clone()).collect();
    let note = crate::optinotes::key(section, name).map(str::to_string);
    let section_note = crate::optinotes::section(section).map(str::to_string);
    Key { section: section.into(), name: name.into(), value: value.into(), choices, options, default, about, help, help_from: None, note, section_note }
}

/// Newer OptiScaler.ini copies on this machine (kitbash store, GOverlay), newest first.
fn reference_inis() -> Vec<PathBuf> {
    let mut found: Vec<(std::time::SystemTime, PathBuf)> = Vec::new();
    let home = paths::home();
    let roots = [paths::store_dir().join("optiscaler"), home.join(".local/share/goverlay")];
    for root in roots {
        let Ok(rd) = std::fs::read_dir(&root) else { continue };
        for e in rd.flatten() {
            let p = e.path().join("OptiScaler.ini");
            if let Ok(m) = std::fs::metadata(&p).and_then(|m| m.modified()) {
                found.push((m, p));
            }
        }
    }
    found.sort_by_key(|f| std::cmp::Reverse(f.0));
    found.into_iter().map(|(_, p)| p).collect()
}

/// Give keys this file doesn't describe the help a newer OptiScaler.ini has.
pub fn fill_help(keys: &mut [Key], own: &Path) {
    if keys.iter().all(|k| !k.help.is_empty()) {
        return;
    }
    for r in reference_inis() {
        if r == own {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(&r) else { continue };
        let refs = parse_ini(&text);
        let label = r.parent().and_then(|d| d.file_name()).map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        for k in keys.iter_mut().filter(|k| k.help.is_empty()) {
            if let Some(src) = refs.iter().find(|x| x.section.eq_ignore_ascii_case(&k.section) && x.name.eq_ignore_ascii_case(&k.name) && !x.help.is_empty()) {
                let mut nk = make_key(&k.section, &k.name, &k.value, src.help.clone());
                nk.help_from = Some(format!("OptiScaler {label}"));
                *k = nk;
            }
        }
    }
}

pub fn read_ini(game: &Game) -> Result<IniDoc> {
    let path = ini_path(game).with_context(|| format!("{} has no OptiScaler.ini", game.title))?;
    let mut keys = parse_ini(&std::fs::read_to_string(&path)?);
    fill_help(&mut keys, &path);
    Ok(IniDoc { keys, path })
}

/// `text` with the given (section, key, value) changes; every other byte kept.
pub fn set_in(text: &str, changes: &[(String, String, String)]) -> Result<String> {
    let mut section = String::new();
    let mut done = vec![false; changes.len()];
    let crlf = text.contains("\r\n");
    let mut out: Vec<String> = Vec::new();
    for line in text.split('\n') {
        let raw = line.strip_suffix('\r').unwrap_or(line);
        let t = raw.trim();
        if let Some(s) = t.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
            section = s.to_string();
        } else if !t.starts_with(';') && !t.starts_with('#') {
            if let Some((k, _)) = t.split_once('=') {
                if let Some(i) = changes.iter().position(|(s, key, _)| s.eq_ignore_ascii_case(&section) && key.eq_ignore_ascii_case(k.trim())) {
                    ensure!(!changes[i].2.contains(['\n', '\r']), "value for {} has a line break", changes[i].1);
                    let lead = &raw[..raw.len() - raw.trim_start().len()];
                    out.push(format!("{lead}{}={}{}", k.trim(), changes[i].2, if crlf { "\r" } else { "" }));
                    done[i] = true;
                    continue;
                }
            }
        }
        out.push(line.to_string());
    }
    if let Some(i) = done.iter().position(|d| !d) {
        bail!("OptiScaler.ini has no [{}] {}", changes[i].0, changes[i].1);
    }
    Ok(out.join("\n"))
}

pub fn write_ini(game: &Game, changes: &[(String, String, String)]) -> Result<IniDoc> {
    let path = ini_path(game).with_context(|| format!("{} has no OptiScaler.ini", game.title))?;
    ensure!(!std::fs::symlink_metadata(&path)?.file_type().is_symlink(), "{} is a link into a store; refusing to edit through it", path.display());
    let text = std::fs::read_to_string(&path)?;
    install::write_atomic(&path, set_in(&text, changes)?.as_bytes())?;
    log::line(format!("optiscaler: {} setting(s) changed in {}", changes.len(), path.display()));
    read_ini(game)
}

// ---------- OptiScaler.log ----------

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct LogFacts {
    pub path: PathBuf,
    pub modified: String,
    /// "dxgi.dll" from "OptiScaler working as dxgi.dll".
    pub working_as: Option<String>,
    /// The last few error lines.
    pub errors: Vec<String>,
}

/// OptiScaler logs the DLL name it was loaded under itself ("CheckWorkingMode OptiScaler working as
/// dxgi.dll"); only a name ending in .dll or .asi counts (the stable build also logs "working as
/// native upscaler").
pub fn log_facts_in(text: &str) -> (Option<String>, Vec<String>) {
    let mut working = None;
    let mut errors = Vec::new();
    for l in text.lines() {
        let low = l.to_lowercase();
        if let Some(i) = low.find("working as ") {
            let name = low[i + 11..].split(|c: char| c.is_whitespace() || c == ',' || c == '!').next().unwrap_or("").to_string();
            if name.ends_with(".dll") || name.ends_with(".asi") {
                working = Some(name);
            }
        }
        if low.contains("[error]") || low.contains("[critical]") {
            errors.push(l.trim().to_string());
        }
    }
    let skip = errors.len().saturating_sub(5);
    (working, errors.split_off(skip))
}

pub fn read_log(game: &Game) -> Option<LogFacts> {
    let dir = ini_path(game).and_then(|p| p.parent().map(Path::to_path_buf)).unwrap_or_else(|| game.target_dir());
    let path = dir.join("OptiScaler.log");
    let meta = std::fs::metadata(&path).ok()?;
    let bytes = std::fs::read(&path).ok()?;
    // the end is what matters; logs can grow large
    let tail = &bytes[bytes.len().saturating_sub(8 << 20)..];
    let (working_as, errors) = log_facts_in(&String::from_utf8_lossy(tail));
    let modified = meta.modified().ok().map(|t| chrono::DateTime::<chrono::Utc>::from(t).to_rfc3339()).unwrap_or_default();
    Some(LogFacts { path, modified, working_as, errors })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn goverlay_build_import_leaves_out_nvidia_and_goverlay_files() {
        let d = tempfile::tempdir().unwrap();
        let src = d.path().join("src");
        std::fs::create_dir_all(src.join("OptiScaler")).unwrap();
        for f in ["OptiScaler.dll", "OptiScaler.ini", "nvngx_dlss.dll", "nvapi64.dll", "goverlay.vars", "libxess.dll", "OptiScaler/nvngx_dlssg.dll"] {
            std::fs::write(src.join(f), b"x").unwrap();
        }
        let stage = d.path().join("stage");
        let mut skipped = stage_build(&src, &stage).unwrap();
        skipped.sort();
        assert_eq!(skipped, ["OptiScaler/nvngx_dlssg.dll", "nvapi64.dll", "nvngx_dlss.dll"]);
        assert!(stage.join("OptiScaler.dll").is_file() && stage.join("libxess.dll").is_file());
        assert!(!stage.join("goverlay.vars").exists() && !stage.join("nvngx_dlss.dll").exists());
    }

    /// A GOverlay build with OptiScaler v10's layout: the DLLs in OptiScaler/, plus the Streamline fetcher script.
    #[test]
    fn goverlay_v10_build_import_leaves_out_the_nvidia_fetcher() {
        let d = tempfile::tempdir().unwrap();
        let src = d.path().join("src");
        std::fs::create_dir_all(src.join("OptiScaler/plugins")).unwrap();
        for f in ["OptiScaler.dll", "OptiScaler.ini", "OptiScaler/libxess.dll", "OptiScaler/Streamlined_fetcher_windows.bat", "OptiScaler/sl.interposer.dll"] {
            std::fs::write(src.join(f), b"x").unwrap();
        }
        let stage = d.path().join("stage");
        let mut skipped = stage_build(&src, &stage).unwrap();
        skipped.sort();
        assert_eq!(skipped, ["OptiScaler/Streamlined_fetcher_windows.bat", "OptiScaler/sl.interposer.dll"]);
        assert!(stage.join("OptiScaler/libxess.dll").is_file() && stage.join("OptiScaler/plugins").is_dir());
    }

    const INI: &str = "; -------\n[Upscalers]\n; -------\n; Select Upscaler for Dx12 games\n; xess, fsr21, fsr22, ffx (FSR 2.3; 3.1; 4.x), dlss\n; Default (auto) is DLSS\nDx12Upscaler=auto\n\n[Log]\n; Should a log file be created\n; true or false - Default (auto) is false\nLogToFile=auto\n; Custom log filename\nLogFileName=auto\n";

    #[test]
    fn parses_help_and_choices() {
        let k = parse_ini(INI);
        assert_eq!(k.len(), 3);
        assert_eq!((k[0].section.as_str(), k[0].name.as_str(), k[0].value.as_str()), ("Upscalers", "Dx12Upscaler", "auto"));
        assert_eq!(k[0].choices, ["auto", "xess", "fsr21", "fsr22", "ffx", "dlss"]);
        assert_eq!(k[0].options[4].label, "FSR 2.3; 3.1; 4.x");
        assert_eq!(k[0].default.as_deref(), Some("DLSS"));
        assert_eq!(k[0].about, ["Select Upscaler for Dx12 games"]);
        assert_eq!(k[1].choices, ["auto", "true", "false"]);
        assert_eq!(k[1].default.as_deref(), Some("false"));
        assert_eq!(k[1].about, ["Should a log file be created"]);
        assert!(k[2].choices.is_empty());
        assert_eq!(k[1].help[0], "Should a log file be created");
    }

    #[test]
    fn grouped_keys_share_help() {
        let k = parse_ini("[Menu]\n; Background color\n; 0.0 to 1.0 - Default (auto) 0.0\nBGColorR=auto\nBGColorG=auto\n\nOther=1\n");
        assert_eq!(k[1].help, k[0].help);
        assert_eq!(k[1].about[0], "Background color");
        assert!(k[2].help.is_empty());
        let k = parse_ini("[A]\n; Agility SDK upgrade\nFsrAgilitySDKUpgrade=auto\nFsr4Model=auto\n");
        assert!(k[1].help.is_empty(), "unrelated neighbour must not inherit");
    }

    #[test]
    fn describes_option_styles() {
        let h = |lines: &[&str]| describe(&lines.iter().map(|s| s.to_string()).collect::<Vec<_>>());
        let (o, d, a) = h(&["Verbosity level of file logs", "0 = Trace / 1 = Debug / 2 = Info / 3 = Warning / 4 = Error", "Default (auto) is 0 = Trace"]);
        assert_eq!(o.iter().map(|c| (c.value.as_str(), c.label.as_str())).collect::<Vec<_>>(),
            [("auto", ""), ("0", "Trace"), ("1", "Debug"), ("2", "Info"), ("3", "Warning"), ("4", "Error")]);
        assert_eq!(d.as_deref(), Some("0 = Trace"));
        assert_eq!(a[0], "Verbosity level of file logs");
        let (o, d, _) = h(&["VendorID to spoof", "0x10de = Nvidia | 0x8086 = Intel | 0x1002 = AMD", "Integer value - Default (auto) is 0x10de"]);
        assert_eq!(o[1], Choice { value: "0x10de".into(), label: "Nvidia".into() });
        assert_eq!(o.len(), 4);
        assert_eq!(d.as_deref(), Some("0x10de"));
        let (o, _, _) = h(&["0x2684 = 4090 | 0xE20B = B580 | 0x7550 9070 XT"]);
        assert_eq!(o[3], Choice { value: "0x7550".into(), label: "9070 XT".into() });
        let (o, d, a) = h(&["Selected FG Input/Source", "dlssg    - Can be used with any FG Output.", "fsrfg    - Supports Hudless.",
            "nofg, dlssg, fsrfg - Default (auto) is nofg"]);
        assert_eq!(o.iter().map(|c| c.value.as_str()).collect::<Vec<_>>(), ["auto", "dlssg", "fsrfg", "nofg"]);
        assert_eq!(o[1].label, "Can be used with any FG Output.");
        assert_eq!(d.as_deref(), Some("nofg"));
        assert_eq!(a, ["Selected FG Input/Source"]);
        let (o, _, a) = h(&["Shortcut key", "Integer value - Default (auto) is 0x2D", "-1 -> No shortcut key"]);
        assert_eq!(o[1], Choice { value: "-1".into(), label: "No shortcut key".into() });
        assert!(a.iter().any(|l| l.starts_with("Integer value")));
        let (o, _, a) = h(&["Sharpness", "0.0 - 1.0 - Default (auto) is 0.3"]);
        assert!(o.is_empty());
        assert_eq!(a.len(), 2);
        let (o, _, a) = h(&["Draw UI over FG, requires Hudless and a UI texture, mostly for FSR FG", "true or false - Default (auto) is false"]);
        assert_eq!(o.len(), 3);
        assert_eq!(a, ["Draw UI over FG, requires Hudless and a UI texture, mostly for FSR FG"]);
        let (o, d, _) = h(&["fsr22 (native DX11), xess (native DX11, Arc only), xess_12 (dx11on12), dlss - Default (auto) is fsr22"]);
        assert_eq!(o.iter().map(|c| c.value.as_str()).collect::<Vec<_>>(), ["auto", "fsr22", "xess", "xess_12", "dlss"]);
        assert_eq!(o[2].label, "native DX11, Arc only");
        assert_eq!(d.as_deref(), Some("fsr22"));
        let (o, _, _) = h(&["2 - AntiLag 2, 3 - Reflex, 4 - XeLL"]);
        assert_eq!(o[2], Choice { value: "3".into(), label: "Reflex".into() });
    }

    #[test]
    fn set_changes_only_named_values() {
        let out = set_in(INI, &[("log".into(), "logtofile".into(), "true".into())]).unwrap();
        assert_eq!(out, INI.replace("LogToFile=auto", "LogToFile=true"));
        assert!(set_in(INI, &[("Log".into(), "Nope".into(), "1".into())]).is_err());
        let crlf = INI.replace('\n', "\r\n");
        let out = set_in(&crlf, &[("Upscalers".into(), "Dx12Upscaler".into(), "ffx".into())]).unwrap();
        assert_eq!(out, crlf.replace("Dx12Upscaler=auto", "Dx12Upscaler=ffx"));
    }

    #[test]
    fn reads_working_as_and_errors() {
        let (w, e) = log_facts_in("[info] x\n[2026] [info] OptiScaler working as winmm.dll\n[error] boom\n");
        assert_eq!(w.as_deref(), Some("winmm.dll"));
        assert_eq!(e, ["[error] boom"]);
    }
}
