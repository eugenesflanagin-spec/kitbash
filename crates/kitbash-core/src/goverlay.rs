// kitbash is Copyright (C) 2026 by Eugene Flanagin. Licensed under the MIT License.
//! GOverlay integration (optional). When GOverlay is installed, kitbash reads
//! and edits its global launch config (`bgmod.conf`), its MangoHud.conf and
//! the global OptiScaler.ini it copies into games. Nothing in kitbash needs
//! GOverlay: without it this module just reports `installed: false`.

use crate::{install, log, optiscaler, paths};
use anyhow::{bail, ensure, Context, Result};
use serde::Serialize;
use std::path::{Path, PathBuf};

pub fn global_dir() -> PathBuf {
    paths::home().join(".local/share/goverlay/gameconfig/global")
}

pub fn installed() -> bool {
    global_dir().join("bgmod.conf").is_file()
}

/// What a known bgmod.conf key does, in plain words.
fn config_help(key: &str) -> &'static str {
    match key {
        "GOVERLAY_MANGOHUD" => "Show the MangoHud overlay in games (1 = on).",
        "GOVERLAY_OPTISCALER" => "Copy OptiScaler into each game at launch and load it (1 = on).",
        "DLL" => "The proxy DLL name OptiScaler is installed as (dxgi.dll, winmm.dll, version.dll …).",
        "PRESERVE_INI" => "Keep each game's OptiScaler.ini when GOverlay updates OptiScaler.",
        "OPT_CHANNEL" => "OptiScaler build GOverlay uses: 0 = stable, 1 = edge (nightly).",
        "UPSCALER_TYPE" => "Upscaler OptiScaler is told to use by default (GOverlay's numbering).",
        "OPT_UNMANAGED_INI" => "1 = GOverlay leaves OptiScaler.ini alone entirely.",
        "GOVERLAY_TWEAKS" => "Apply the environment tweaks listed under [Env] (1 = on).",
        "gamemode" => "Run games through Feral GameMode (gamemoderun).",
        "winedetectionenable" => "Let games detect they run under Wine (some anti-tamper checks).",
        "INTERPOLATION_METHOD" => "Frame-interpolation method for OptiScaler's frame generation (none = off).",
        "GOVERLAY_LOSSLESS" => "Use Lossless Scaling's frame generation layer (1 = on).",
        "LS_GPU" => "GPU index Lossless Scaling runs on.",
        _ => "",
    }
}

/// What a known [Env] variable does.
fn env_help(key: &str) -> &'static str {
    match key {
        "MANGOHUD_CONFIGFILE" => "MangoHud config file to use.",
        "PROTON_ENABLE_WAYLAND" => "Run the game on Proton's native Wayland driver instead of XWayland.",
        "PROTON_USE_SDL" => "Use SDL for controller input.",
        "PROTON_FSR4_UPGRADE" => "Swap the game's FSR 3.1 DLL for FSR 4 where possible.",
        "PROTON_DLSS_UPGRADE" => "Swap the game's DLSS DLLs for newer ones.",
        "PROTON_XESS_UPGRADE" => "Swap the game's XeSS DLL for a newer one.",
        "PROTON_USE_WOW64" => "Run 32-bit code through Wine's WoW64 mode.",
        "PROTON_FORCE_LARGE_ADDRESS_AWARE" => "Let 32-bit games use up to 4 GB of memory.",
        "STAGING_SHARED_MEMORY" => "wine-staging shared-memory optimisation.",
        "PROTON_HEAP_DELAY_FREE" => "Delay freeing heap memory (works around some use-after-free crashes).",
        "ENABLE_LAYER_MESA_ANTI_LAG" => "Mesa's Anti-Lag Vulkan layer.",
        "PROTON_VKD3D_LOWLATENCY" | "PROTON_DXVK_LOWLATENCY" => "Low-latency frame pacing in vkd3d-proton / DXVK.",
        "PROTON_LOCAL_SHADER_CACHE" => "Keep the shader cache per game.",
        "VKD3D_CONFIG" => "vkd3d-proton options (comma-separated).",
        "NGX_DLSS_RR_OVERRIDE" => "Force the DLSS Ray Reconstruction override.",
        "VKD3D_RTAS_SIZE_MULT" => "vkd3d-proton ray-tracing acceleration-structure size multiplier.",
        "PROTON_LOG" => "Write a Proton log to ~/steam-<appid>.log.",
        _ => "",
    }
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct ConfigKey {
    pub key: String,
    pub value: String,
    pub help: String,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct EnvEntry {
    pub key: String,
    /// None = a bare word, which bgmod runs as a launch wrapper.
    pub value: Option<String>,
    pub help: String,
    /// For wrappers: is the command on PATH?
    pub found: Option<bool>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Status {
    pub installed: bool,
    pub dir: PathBuf,
    pub config: Vec<ConfigKey>,
    pub env: Vec<EnvEntry>,
    pub warnings: Vec<String>,
    pub mangohud: Option<PathBuf>,
    pub optiscaler_ini: Option<PathBuf>,
}

fn on_path(cmd: &str) -> bool {
    if cmd.contains('/') {
        return Path::new(cmd).is_file();
    }
    std::env::var_os("PATH")
        .map(|p| std::env::split_paths(&p).any(|d| d.join(cmd).is_file()))
        .unwrap_or(false)
}

/// Parse bgmod.conf into its [Config] keys and [Env] entries, in file order.
pub fn parse_bgmod(text: &str) -> (Vec<ConfigKey>, Vec<EnvEntry>) {
    let (mut config, mut env) = (Vec::new(), Vec::new());
    let mut sec = String::new();
    for l in text.lines() {
        let t = l.trim();
        if t.is_empty() || t.starts_with(';') || t.starts_with('#') {
            continue;
        }
        if let Some(s) = t.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
            sec = s.to_string();
            continue;
        }
        match sec.as_str() {
            "Config" => {
                if let Some((k, v)) = t.split_once('=') {
                    config.push(ConfigKey { key: k.trim().into(), value: v.trim().into(), help: config_help(k.trim()).into() });
                }
            }
            "Env" => match t.split_once('=') {
                Some((k, v)) if !k.trim().is_empty() => {
                    env.push(EnvEntry { key: k.trim().into(), value: Some(v.trim().into()), help: env_help(k.trim()).into(), found: None })
                }
                // "=game-performance" (older GOverlay) or a bare word: a wrapper command
                other => {
                    let w = other.map(|(_, v)| v.trim()).unwrap_or(t).to_string();
                    env.push(EnvEntry {
                        found: Some(on_path(&w)),
                        help: "Launch wrapper: bgmod runs the game through this command.".into(),
                        key: w,
                        value: None,
                    })
                }
            },
            _ => {}
        }
    }
    (config, env)
}

pub fn status() -> Status {
    let dir = global_dir();
    let text = std::fs::read_to_string(dir.join("bgmod.conf")).unwrap_or_default();
    let (config, env) = parse_bgmod(&text);
    let mut warnings = Vec::new();
    for e in env.iter().filter(|e| e.value.is_none()) {
        warnings.push(if e.found == Some(false) {
            format!("Wrapper '{}' isn't installed: every game launched through GOverlay would exit at once (code 127).", e.key)
        } else {
            format!(
                "Wrapper '{}' is active. If games exit at once with code 127, remove it here first, as some wrappers break launches.",
                e.key
            )
        });
    }
    let opt = |name: &str| Some(dir.join(name)).filter(|p| p.is_file());
    Status { installed: installed(), mangohud: opt("MangoHud.conf"), optiscaler_ini: opt("OptiScaler.ini"), dir, config, env, warnings }
}

fn backup_once_per_day(path: &Path) -> Result<()> {
    let b = path.with_file_name(format!(
        "{}.bak-kitbash-{}",
        path.file_name().unwrap().to_string_lossy(),
        chrono::Local::now().format("%Y%m%d")
    ));
    if !b.exists() {
        std::fs::copy(path, &b)?;
    }
    Ok(())
}

fn conf_path() -> Result<PathBuf> {
    ensure!(installed(), "GOverlay isn't installed (no {})", global_dir().join("bgmod.conf").display());
    Ok(global_dir().join("bgmod.conf"))
}

/// Set [Config] keys (existing keys only); every other line kept as is.
pub fn set_config(changes: &[(String, String)]) -> Result<Status> {
    let path = conf_path()?;
    let text = std::fs::read_to_string(&path)?;
    let triples: Vec<(String, String, String)> = changes.iter().map(|(k, v)| ("Config".into(), k.clone(), v.clone())).collect();
    let new = optiscaler::set_in(&text, &triples).map_err(|e| anyhow::anyhow!(e.to_string().replace("OptiScaler.ini", "bgmod.conf")))?;
    backup_once_per_day(&path)?;
    install::write_atomic(&path, new.as_bytes())?;
    log::line(format!("goverlay: {} [Config] key(s) changed", changes.len()));
    Ok(status())
}

/// Replace the whole [Env] section with `entries` (value None = wrapper word).
pub fn set_env(entries: &[(String, Option<String>)]) -> Result<Status> {
    let path = conf_path()?;
    for (k, v) in entries {
        ensure!(!k.trim().is_empty(), "empty variable name");
        ensure!(
            !k.contains(['=', '\n', '\r', '[', ']']) && !k.trim_start().starts_with(['#', ';']) && !v.as_deref().unwrap_or("").contains(['\n', '\r']),
            "bad entry {k}"
        );
    }
    let text = std::fs::read_to_string(&path)?;
    let nl = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let mut out = Vec::new();
    let mut in_env = false;
    let mut wrote = false;
    let mut seen_env = false;
    let body: Vec<String> =
        entries.iter().map(|(k, v)| match v { Some(v) => format!("{}={}", k.trim(), v), None => k.trim().to_string() }).collect();
    for l in text.lines() {
        let t = l.trim();
        if t.starts_with('[') && t.ends_with(']') {
            if in_env && !wrote {
                out.extend(body.iter().cloned());
                out.push(String::new());
                wrote = true;
            }
            in_env = t == "[Env]";
            // a second [Env] section is merged into the first
            if in_env && seen_env {
                continue;
            }
            seen_env |= in_env;
            out.push(l.trim_end_matches('\r').to_string());
            continue;
        }
        if in_env && !t.is_empty() && !t.starts_with(';') && !t.starts_with('#') {
            continue; // replaced below
        }
        if !(in_env && t.is_empty()) {
            out.push(l.trim_end_matches('\r').to_string());
        }
    }
    if !wrote {
        if !in_env {
            out.push(String::new());
            out.push("[Env]".into());
        }
        out.extend(body);
    }
    backup_once_per_day(&path)?;
    install::write_atomic(&path, (out.join(nl) + nl).as_bytes())?;
    log::line(format!("goverlay: [Env] set to {} entr(ies)", entries.len()));
    Ok(status())
}

// ---------- MangoHud.conf ----------

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct MangoEntry {
    pub key: String,
    pub value: Option<String>,
    pub enabled: bool,
}

/// MangoHud options, one per key (the live occurrence when a key appears twice).
pub fn mango_options(text: &str) -> Vec<MangoEntry> {
    let mut out: Vec<MangoEntry> = Vec::new();
    for e in parse_mango(text) {
        match out.iter_mut().find(|x| x.key == e.key) {
            Some(x) if !x.enabled && e.enabled => *x = e,
            Some(_) => {}
            None => out.push(e),
        }
    }
    out
}

pub fn parse_mango(text: &str) -> Vec<MangoEntry> {
    text.lines()
        .filter_map(|l| {
            let t = l.trim();
            let (enabled, body) = match t.strip_prefix('#') {
                Some(b) => (false, b.trim()),
                None => (true, t),
            };
            // skip prose comments: an option is one token, optionally =value
            let (k, v) = match body.split_once('=') {
                Some((k, v)) => (k.trim(), Some(v.trim().to_string())),
                None => (body, None),
            };
            (!k.is_empty() && k.chars().all(|c| c.is_ascii_alphanumeric() || c == '_'))
                .then(|| MangoEntry { key: k.into(), value: v, enabled })
        })
        .collect()
}

pub fn mango() -> Result<Vec<MangoEntry>> {
    let p = global_dir().join("MangoHud.conf");
    ensure!(p.is_file(), "GOverlay has no MangoHud.conf");
    Ok(mango_options(&std::fs::read_to_string(p)?))
}

/// Toggle / change existing options (key, enabled, value); other lines kept.
pub fn set_mango(changes: &[(String, bool, Option<String>)]) -> Result<Vec<MangoEntry>> {
    let p = global_dir().join("MangoHud.conf");
    ensure!(p.is_file(), "GOverlay has no MangoHud.conf");
    let text = std::fs::read_to_string(&p)?;
    // a key can appear twice (e.g. "#fps" and "fps"): change the live one
    let target_line: Vec<Option<usize>> = changes
        .iter()
        .map(|(k, _, _)| {
            let occ: Vec<usize> = text.lines().enumerate().filter(|(_, l)| parse_mango(l).first().is_some_and(|e| e.key == *k)).map(|(i, _)| i).collect();
            occ.iter().copied().find(|&i| parse_mango(text.lines().nth(i).unwrap_or(""))[0].enabled).or(occ.first().copied())
        })
        .collect();
    let mut done = vec![false; changes.len()];
    let lines: Vec<String> = text
        .lines()
        .enumerate()
        .map(|(ln, l)| {
            let one = parse_mango(l);
            let Some(e) = one.first() else { return l.to_string() };
            match changes.iter().position(|(k, _, _)| *k == e.key) {
                Some(i) if !done[i] && target_line[i] == Some(ln) => {
                    done[i] = true;
                    let (k, en, v) = &changes[i];
                    let body = match v.as_ref().or(e.value.as_ref()) {
                        Some(v) => format!("{k}={v}"),
                        None => k.clone(),
                    };
                    if *en { body } else { format!("#{body}") }
                }
                _ => l.to_string(),
            }
        })
        .collect();
    if let Some(i) = done.iter().position(|d| !d) {
        bail!("MangoHud.conf has no option {}", changes[i].0);
    }
    backup_once_per_day(&p)?;
    install::write_atomic(&p, (lines.join("\n") + "\n").as_bytes())?;
    log::line(format!("goverlay: {} MangoHud option(s) changed", changes.len()));
    mango()
}

// ---------- global OptiScaler.ini ----------

pub fn optiscaler_ini() -> Result<optiscaler::IniDoc> {
    let path = global_dir().join("OptiScaler.ini");
    ensure!(path.is_file(), "GOverlay has no global OptiScaler.ini");
    let mut keys = optiscaler::parse_ini(&std::fs::read_to_string(&path)?);
    optiscaler::fill_help(&mut keys, &path);
    Ok(optiscaler::IniDoc { keys, path })
}

pub fn set_optiscaler_ini(changes: &[(String, String, String)]) -> Result<optiscaler::IniDoc> {
    let path = global_dir().join("OptiScaler.ini");
    ensure!(path.is_file(), "GOverlay has no global OptiScaler.ini");
    let text = std::fs::read_to_string(&path).with_context(|| format!("read {}", path.display()))?;
    let new = optiscaler::set_in(&text, changes)?;
    backup_once_per_day(&path)?;
    install::write_atomic(&path, new.as_bytes())?;
    log::line(format!("goverlay: {} global OptiScaler setting(s) changed", changes.len()));
    optiscaler_ini()
}

#[cfg(test)]
mod tests {
    use super::*;

    const CONF: &str = "[Config]\nGOVERLAY_MANGOHUD=1\nDLL=dxgi.dll\n\n[Env]\nPROTON_LOG=1\ngame-performance\n=old-wrapper\nVKD3D_CONFIG=a,b\n";

    #[test]
    fn parses_config_env_and_wrappers() {
        let (c, e) = parse_bgmod(CONF);
        assert_eq!(c.len(), 2);
        assert_eq!(c[1].key, "DLL");
        assert_eq!(e.iter().filter(|x| x.value.is_none()).map(|x| x.key.as_str()).collect::<Vec<_>>(), ["game-performance", "old-wrapper"]);
        assert_eq!(e[3].value.as_deref(), Some("a,b"));
    }

    #[test]
    fn mango_prefers_live_duplicate() {
        let o = mango_options("#fps\nfps\n");
        assert_eq!(o.len(), 1);
        assert!(o[0].enabled);
    }

    #[test]
    fn mango_toggles_keep_other_lines() {
        let m = parse_mango("# MangoHud config\nfps\n#gpu_temp\nfps_limit=60\n### a comment line here\n");
        assert_eq!(m.len(), 3);
        assert!(!m[1].enabled);
        assert_eq!(m[2].value.as_deref(), Some("60"));
    }
}
