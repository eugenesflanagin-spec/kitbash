// kitbash is Copyright (C) 2026 by Eugene Flanagin. Licensed under the MIT License.
//! "OptiScaler + NR/RR" pack.
//!
//! The official OptiScaler (v10 line) loads `.asi` plugins from `OptiScaler/plugins/` when
//! `[Plugins] LoadAsiPlugins=true`. Two community projects ship their AMD runtimes that way:
//!
//! * mochizuki0323's DLSSNR-AMD ("Mochi", gitlab.com/mochizuki0323/DLSSNR-AMD, MIT): neural
//!   rendering as Vulkan compute on the game's own RADV device under Proton (`dlssnr-amd.asi`).
//! * TheAutomatic's OpenRR-ASI (github.com/TheAutomatic/OpenRR-ASI, PolyForm Noncommercial 1.0.0,
//!   built on OpenNeuralRendering/OpenRR, MIT): Ray Reconstruction on RDNA4 (`openrr-amd.asi`).
//!
//! This module lays their release files out in the game-folder shape OptiScaler expects, so the
//! result can be imported as one store pack and installed with kitbash's normal backup/restore.
//! It never runs anything from the archives. kitbash ships no model files: the network weight
//! files (`CC_*.bin`) are files you already have ("bring your own models"); [`assemble`] only
//! copies them from a folder you name.

use crate::{authenticode, optiscaler, pe, store};
use anyhow::{bail, ensure, Context, Result};
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::process::Command;

pub const PACK_ID: &str = "optiscaler-nr";

/// The model files Mochi's plugin reads from `dlssnr-amd/`. kitbash never makes or downloads them:
/// you bring your own and pass their folder to `nr assemble --models`.
pub const MODEL_FILES: &[&str] = &[
    "CC_SMALL_FP8.bin",
    "CC_SILVER_AARDWOLD.bin",
    // 0.0.9
    "CC_SMALL_FP8_EXPERIMENTAL.bin",
    // 0.0.9 and 0.1.x
    "CC_SILVER_AARDWOLD_OPTIMIZED.bin",
    "CC_SILVER_AARDWOLD_OPTIMIZED_INT4.bin",
    // 0.1.x
    "CC_SMALL_FP8_OPTIMIZED.bin",
    "CC_SMALL_FP8_OPTIMIZED_INT4.bin",
    "CC_SMALL_FP8_OPTIMIZED_INT4_SINK.bin",
];

/// The two base networks. GOverlay's DLSS-NR mode keeps these in its own `dlss-nr-models/`
/// folder (see [`export_goverlay`]); the others live beside the plugin.
pub const BASE_MODELS: &[&str] = &["CC_SMALL_FP8.bin", "CC_SILVER_AARDWOLD.bin"];

/// Top-level entries of Mochi's Linux package that kitbash knows (0.0.9 and 0.1.x). Anything else
/// is reported by [`assemble`], so a new layout can't drop files without anyone noticing.
const KNOWN_PACKAGE_ENTRIES: &[&str] = &[
    "optiscaler",
    "dlssnr-amd",
    "ini",
    "int4",
    "model-tools",
    "reshade",
    "vulkan",
    "install.sh",
    "README.txt",
    "LICENSE",
    "lumenite.py",
    "lumenite",
    // 0.0.9's weight deltas
    "experimental",
    "optimized",
    // 0.1.x's weight deltas, one folder per network
    "CC_SMALL_FP8_OPTIMIZED",
    "CC_SILVER_AARDWOLD_OPTIMIZED",
];

// ---------- assembling the pack ----------

/// What goes into the pack. `mochi` is Mochi's Linux release (.tar.gz) or its unpacked folder.
#[derive(Debug, Clone, Default)]
pub struct Parts {
    pub mochi: PathBuf,
    /// OpenRR-ASI release zip (`OptiScaler/plugins/openrr-amd.asi`, `openrr-amd/`, `openrr-amd.ini`).
    pub openrr: Option<PathBuf>,
    /// NVIDIA's public-SDK `nvngx_dlssd.dll` (310.9.1, or 310.9.16 for OpenRR plus5 and newer),
    /// for games that ship another version.
    pub dlssd: Option<PathBuf>,
    /// Folder with your own model files (`CC_*.bin`).
    pub models: Option<PathBuf>,
    /// Use the plain NR processing instead of the RenoDX style (Mochi's default).
    pub wilsjo2_style: bool,
    /// Another OptiScaler build (release .7z/.zip or its unpacked folder) instead of the one in
    /// Mochi's package.
    pub optiscaler: Option<PathBuf>,
    /// Mochi's language pack zip (`lang/…`), unpacked into `dlssnr-amd/lang/`.
    pub lang: Option<PathBuf>,
}

/// OpenRR-ASI's version from its release zip name or the plugin's FileVersion:
/// "OpenRR-v0.1.7.1plus6-OptiScaler.zip" / "0.1.7.1plus6" -> ([0, 1, 7, 1], 6).
/// A plain release ("0.1.7") has plus 0.
pub fn openrr_version(s: &str) -> Option<(Vec<u32>, u32)> {
    let s = s.rsplit('/').next().unwrap_or(s);
    let s = s.strip_prefix("OpenRR-").unwrap_or(s);
    let s = s.split("-OptiScaler").next().unwrap_or(s).trim_start_matches('v');
    let (nums, plus) = match s.split_once("plus") {
        Some((n, p)) => (n, if p.is_empty() { 1 } else { p.parse().ok()? }),
        None => (s, 0),
    };
    let v: Vec<u32> = nums.split('.').map(|x| x.parse().ok()).collect::<Option<_>>()?;
    (!v.is_empty()).then_some((v, plus))
}

/// The `nvngx_dlssd.dll` FileVersions this OpenRR build reads its weights from.
/// plus5 (2026-12-01) added 310.9.16.0 to 310.9.1.0. An OpenRR whose version can't be read gets
/// both, with the caller saying so.
pub fn openrr_dlssd_versions(openrr: Option<&str>) -> Vec<&'static str> {
    let newer = match openrr.and_then(openrr_version) {
        Some((v, plus)) => (v.as_slice(), plus) >= (&[0, 1, 7, 1][..], 5),
        None => openrr.is_some(),
    };
    if newer {
        vec!["310.9.1.0", "310.9.16.0"]
    } else {
        vec!["310.9.1.0"]
    }
}

/// A PE file's FileVersion ("310,9,1,0" -> "310.9.1.0"); None unless it starts with a digit
/// (OptiScaler v10's resource holds empty strings, which the reader would run past).
fn file_version(data: &[u8]) -> Option<String> {
    ["FileVersion", "ProductVersion"]
        .iter()
        .filter_map(|k| pe::version_string(data, k))
        .map(|v| v.replace(',', ".").replace(' ', ""))
        .find(|v| v.starts_with(|c: char| c.is_ascii_digit()) && v.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-'))
}

/// The folder holding an OptiScaler release (OptiScaler.dll + OptiScaler.ini + OptiScaler/).
fn optiscaler_root(dir: &Path) -> Result<PathBuf> {
    for e in walkdir::WalkDir::new(dir).max_depth(3).into_iter().flatten() {
        let p = e.path();
        if e.file_type().is_dir() && p.join("OptiScaler.dll").is_file() && p.join("OptiScaler.ini").is_file() && p.join("OptiScaler").is_dir() {
            return Ok(e.into_path());
        }
    }
    bail!("{} is not an OptiScaler v10 release (no OptiScaler.dll + OptiScaler.ini + OptiScaler/ folder)", dir.display())
}

/// Copy every file of `from` into `to` except the int4 restore tables (`*.fix.bin`, `*.mu.bin`),
/// which only the weight maker reads (as Mochi's installer does).
fn copy_int4_level(from: &Path, to: &Path) -> Result<usize> {
    let mut n = 0;
    for e in walkdir::WalkDir::new(from).min_depth(1).into_iter().flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        if e.file_type().is_file() && !name.ends_with(".fix.bin") && !name.ends_with(".mu.bin") {
            copy_file(e.path(), &to.join(e.path().strip_prefix(from)?))?;
            n += 1;
        }
    }
    Ok(n)
}

/// Unpack `archive` into `into` with bsdtar (refuses absolute paths and `..` by default).
fn bsdtar_x(archive: &Path, into: &Path) -> Result<()> {
    std::fs::create_dir_all(into)?;
    let st = Command::new("bsdtar")
        .arg("-xf")
        .arg(archive)
        .arg("-C")
        .arg(into)
        .status()
        .context("unpacking needs bsdtar (libarchive)")?;
    ensure!(st.success(), "unpacking {} failed", archive.display());
    for e in walkdir::WalkDir::new(into).min_depth(1) {
        let e = e?;
        ensure!(!e.path_is_symlink(), "{} contains a symlink ({}); refusing", archive.display(), e.path().display());
    }
    Ok(())
}

/// The folder holding Mochi's package (the one with `optiscaler/asi/dlssnr-amd.asi`).
fn mochi_root(dir: &Path) -> Result<PathBuf> {
    for e in walkdir::WalkDir::new(dir).max_depth(3).into_iter().flatten() {
        if e.file_type().is_dir() && e.path().join("optiscaler/asi/dlssnr-amd.asi").is_file() {
            return Ok(e.into_path());
        }
    }
    bail!("{} is not a DLSSNR-AMD Linux package (no optiscaler/asi/dlssnr-amd.asi)", dir.display())
}

fn copy_tree(from: &Path, to: &Path) -> Result<usize> {
    let mut n = 0;
    for e in walkdir::WalkDir::new(from).min_depth(1) {
        let e = e?;
        let dest = to.join(e.path().strip_prefix(from)?);
        if e.file_type().is_dir() {
            std::fs::create_dir_all(&dest)?;
        } else if e.file_type().is_file() {
            std::fs::create_dir_all(dest.parent().unwrap())?;
            std::fs::copy(e.path(), &dest)?;
            n += 1;
        }
    }
    Ok(n)
}

fn copy_file(from: &Path, to: &Path) -> Result<()> {
    std::fs::create_dir_all(to.parent().unwrap())?;
    std::fs::copy(from, to).with_context(|| format!("copy {} -> {}", from.display(), to.display()))?;
    Ok(())
}

/// The two keys Mochi's `patch_ini.py` sets: load the plugins, and free End for NR Control.
pub const INI_KEYS: &[(&str, &str, &str)] = &[("Plugins", "LoadAsiPlugins", "true"), ("Menu", "FGShortcutKey", "-1")];

pub fn patch_optiscaler_ini(text: &str) -> Result<String> {
    let changes: Vec<(String, String, String)> = INI_KEYS.iter().map(|(s, k, v)| (s.to_string(), k.to_string(), v.to_string())).collect();
    optiscaler::set_in(text, &changes)
}

/// NVIDIA DLLs a pack may carry: only the public-SDK dlssd, and only when asked for.
pub(crate) fn is_nvidia_runtime(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    n.starts_with("nvngx") || n == "_nvngx.dll" || n.starts_with("sl.") || n == "nvapi64.dll"
}

/// Build the game-folder layout in `out` (must not exist). Returns notes for the user.
pub fn assemble(parts: &Parts, out: &Path) -> Result<Vec<String>> {
    ensure!(!out.exists(), "{} already exists", out.display());
    let mut notes = Vec::new();
    let tmp = out.with_file_name(format!(".{}.unpack", out.file_name().unwrap().to_string_lossy()));
    let _ = std::fs::remove_dir_all(&tmp);
    let r = (|| -> Result<()> {
        let pkg = if parts.mochi.is_dir() {
            mochi_root(&parts.mochi)?
        } else {
            bsdtar_x(&parts.mochi, &tmp.join("mochi"))?;
            mochi_root(&tmp.join("mochi"))?
        };
        std::fs::create_dir_all(out)?;
        let mut unknown: Vec<String> = std::fs::read_dir(&pkg)?
            .flatten()
            .map(|e| e.file_name().to_string_lossy().to_string())
            .filter(|n| !KNOWN_PACKAGE_ENTRIES.contains(&n.as_str()))
            .collect();
        unknown.sort();
        if !unknown.is_empty() {
            notes.push(format!("Mochi's package has entries kitbash does not know (not in the pack; check a new layout): {}", unknown.join(", ")));
        }
        // OptiScaler as released: Mochi's bundled build, or the one asked for
        let rel = match &parts.optiscaler {
            None => pkg.join("optiscaler/release"),
            Some(o) if o.is_dir() => optiscaler_root(o)?,
            Some(o) => {
                bsdtar_x(o, &tmp.join("optiscaler"))?;
                optiscaler_root(&tmp.join("optiscaler"))?
            }
        };
        if let Some(o) = &parts.optiscaler {
            let v = file_version(&std::fs::read(rel.join("OptiScaler.dll"))?).unwrap_or_else(|| "unknown version".into());
            notes.push(format!("OptiScaler from {} ({v}) instead of the build in Mochi's package", o.display()));
        }
        // OptiScaler.dll (the proxy picker names it), its ini, its OptiScaler\ folder
        copy_file(&rel.join("OptiScaler.dll"), &out.join("OptiScaler.dll"))?;
        let ini = std::fs::read_to_string(rel.join("OptiScaler.ini")).context("OptiScaler.ini in the release")?;
        std::fs::write(out.join("OptiScaler.ini"), patch_optiscaler_ini(&ini)?)?;
        copy_tree(&rel.join("OptiScaler"), &out.join("OptiScaler"))?;
        if rel.join("Licenses").is_dir() {
            copy_tree(&rel.join("Licenses"), &out.join("OptiScaler/Licenses"))?;
        }
        copy_file(&pkg.join("optiscaler/OptiScaler_LICENSE.txt"), &out.join("OptiScaler/Licenses/OptiScaler_LICENSE.txt"))?;
        // Mochi's NR plugin, its menu probe, shaders and settings
        let asi = pkg.join("optiscaler/asi");
        copy_file(&asi.join("dlssnr-amd.asi"), &out.join("OptiScaler/plugins/dlssnr-amd.asi"))?;
        for e in std::fs::read_dir(&asi)?.flatten() {
            let n = e.file_name().to_string_lossy().to_string();
            if n.ends_with("-LICENSE.txt") {
                copy_file(&e.path(), &out.join("OptiScaler/Licenses").join(format!("dlssnr-amd_{n}")))?;
            }
        }
        copy_tree(&pkg.join("dlssnr-amd"), &out.join("dlssnr-amd"))?;
        copy_file(&asi.join("nr_present_probe.exe"), &out.join("dlssnr-amd/nr_present_probe.exe"))?;
        // int4 levels: every folder of int4/dlssnr-amd/ (0.0.9: int4, int4-performance, int4-ultra;
        // 0.1.x: int4 (the Vulkan layer), CC_SILVER_AARDWOLD_OPTIMIZED-balanced/-performance/-ultra,
        // CC_SMALL_FP8_OPTIMIZED-ultra), without the restore tables
        let mut levels = Vec::new();
        if let Ok(rd) = std::fs::read_dir(pkg.join("int4/dlssnr-amd")) {
            for e in rd.flatten().filter(|e| e.path().is_dir()) {
                let lv = e.file_name().to_string_lossy().to_string();
                if copy_int4_level(&e.path(), &out.join("dlssnr-amd").join(&lv))? > 0 {
                    levels.push(lv);
                }
            }
        }
        levels.sort();
        if !levels.is_empty() {
            notes.push(format!("int4 levels: {}", levels.join(", ")));
        }
        copy_file(&pkg.join("LICENSE"), &out.join("dlssnr-amd/LICENSE-DLSSNR-AMD.txt")).or_else(|_| {
            notes.push("Mochi's package has no top-level LICENSE; the MIT notice is in its source archive".into());
            Ok::<(), anyhow::Error>(())
        })?;
        if let Some(z) = &parts.lang {
            let l = tmp.join("lang");
            bsdtar_x(z, &l)?;
            ensure!(l.join("lang").is_dir(), "{} is not a DLSSNR-AMD language pack (no lang/ folder)", z.display());
            let mut n = 0;
            for e in walkdir::WalkDir::new(l.join("lang")).min_depth(1).into_iter().flatten() {
                if e.file_type().is_file() {
                    let dest = out.join("dlssnr-amd/lang").join(e.path().strip_prefix(l.join("lang"))?);
                    ensure!(!dest.exists(), "the language pack's {} would overwrite the package's own", dest.display());
                    copy_file(e.path(), &dest)?;
                    n += 1;
                }
            }
            notes.push(format!("language pack: {n} files into dlssnr-amd/lang/"));
        }
        let style = if parts.wilsjo2_style { "dlssnr-amd-optiscaler.ini" } else { "dlssnr-amd-optiscaler-renodx.ini" };
        copy_file(&pkg.join("ini").join(style), &out.join("dlssnr-amd.ini"))?;
        // vulkan-1.dll forwarding to winevulkan.dll (Mochi installs it unless the game has its own)
        if pkg.join("optiscaler/vulkan-1.dll").is_file() {
            copy_file(&pkg.join("optiscaler/vulkan-1.dll"), &out.join("vulkan-1.dll"))?;
            notes.push("vulkan-1.dll (Mochi's forwarder to winevulkan) is in the pack; if the game ships its own vulkan-1.dll, kitbash backs it up and restores it on uninstall".into());
        }
        // your own model files, when given
        let mut have = Vec::new();
        if let Some(m) = &parts.models {
            for f in MODEL_FILES {
                if m.join(f).is_file() {
                    copy_file(&m.join(f), &out.join("dlssnr-amd").join(f))?;
                    have.push(*f);
                }
            }
        }
        if have.is_empty() {
            notes.push("no NR models in the pack: add your own model files with --models DIR, or NR stays greyed out in NR Control (RR still works)".into());
        } else {
            notes.push(format!("NR models: {}", have.join(", ")));
        }
        // OpenRR's plugin
        let mut openrr_ver: Option<String> = None;
        if let Some(z) = &parts.openrr {
            let o = tmp.join("openrr");
            bsdtar_x(z, &o)?;
            ensure!(o.join("OptiScaler/plugins/openrr-amd.asi").is_file(), "{} has no OptiScaler/plugins/openrr-amd.asi", z.display());
            openrr_ver = std::fs::read(o.join("OptiScaler/plugins/openrr-amd.asi"))
                .ok()
                .and_then(|d| file_version(&d))
                .filter(|v| openrr_version(v).is_some())
                .or_else(|| z.file_name().map(|n| n.to_string_lossy().to_string()).filter(|n| openrr_version(n).is_some()).map(|n| {
                    let (v, p) = openrr_version(&n).unwrap();
                    let base = v.iter().map(u32::to_string).collect::<Vec<_>>().join(".");
                    if p > 0 { format!("{base}plus{p}") } else { base }
                }));
            for e in walkdir::WalkDir::new(&o).min_depth(1) {
                let e = e?;
                if !e.file_type().is_file() {
                    continue;
                }
                let rel = e.path().strip_prefix(&o)?;
                ensure!(!is_nvidia_runtime(&e.file_name().to_string_lossy()), "{} carries {}; refusing", z.display(), rel.display());
                let dest = out.join(rel);
                ensure!(!dest.exists(), "OpenRR's {} would overwrite a file from Mochi's package", rel.display());
                copy_file(e.path(), &dest)?;
            }
            notes.push(format!(
                "OpenRR {}: RR on RDNA4 when the game asks for DLSS Ray Reconstruction and has nvngx_dlssd.dll {}",
                openrr_ver.as_deref().unwrap_or("(version unknown)"),
                openrr_dlssd_versions(openrr_ver.as_deref()).join(" or ")
            ));
        }
        if let Some(d) = &parts.dlssd {
            let data = std::fs::read(d)?;
            let want = openrr_dlssd_versions(openrr_ver.as_deref());
            let got = file_version(&data).unwrap_or_default();
            ensure!(
                want.contains(&got.as_str()),
                "{} is nvngx_dlssd.dll {}; {}",
                d.display(),
                if got.is_empty() { "of unknown version" } else { &got },
                match openrr_ver.as_deref() {
                    Some(v) => format!("OpenRR {v} reads its weights from {} only", want.join(" or ")),
                    None => format!("without --openrr kitbash takes only {}, the version every OpenRR reads", want.join(" or ")),
                }
            );
            match authenticode::check_bytes(&data)? {
                authenticode::SigStatus::Intact { organizations, .. } if organizations.iter().any(|o| o.contains("NVIDIA")) => {}
                _ => bail!("{} is not an intact NVIDIA-signed file", d.display()),
            }
            std::fs::write(out.join("nvngx_dlssd.dll"), data)?;
            notes.push(format!("nvngx_dlssd.dll {got} (NVIDIA public SDK) is in the pack: it replaces the game's own copy, which kitbash backs up"));
        }
        // nothing else from NVIDIA may ride along
        for e in walkdir::WalkDir::new(out).min_depth(1).into_iter().flatten() {
            let n = e.file_name().to_string_lossy().to_string();
            if e.file_type().is_file() && is_nvidia_runtime(&n) && !(parts.dlssd.is_some() && n == "nvngx_dlssd.dll" && e.depth() == 1) {
                bail!("{} is an NVIDIA runtime file; the pack may not carry it", e.path().display());
            }
        }
        Ok(())
    })();
    let _ = std::fs::remove_dir_all(&tmp);
    if r.is_err() {
        let _ = std::fs::remove_dir_all(out);
    }
    r?;
    Ok(notes)
}

// ---------- what a pack (or an assembled folder) can run ----------

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct NetworkState {
    pub name: String,
    /// The weight file the network runs on is in the pack.
    pub ready: bool,
    /// What it needs that is missing (empty when ready), and notes about its levels.
    pub detail: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct PackInfo {
    pub dir: PathBuf,
    pub optiscaler: Option<String>,
    pub openrr: Option<String>,
    pub dlssd: Option<String>,
    /// The dlssd versions this OpenRR reads (empty without OpenRR).
    pub dlssd_ok_for_openrr: Vec<String>,
    /// `[Network] Model` in the pack's dlssnr-amd.ini.
    pub start_model: Option<String>,
    pub networks: Vec<NetworkState>,
    pub warnings: Vec<String>,
}

/// The networks a `dlssnr-amd.ini` offers: the `; CC_… = …` lines under `[Network]` (Mochi lists
/// them there), plus the `Model =` value.
pub fn ini_networks(ini: &str) -> (Vec<String>, Option<String>) {
    let mut nets: Vec<String> = Vec::new();
    let mut model = None;
    let mut in_net = false;
    for l in ini.lines() {
        let t = l.trim();
        if t.starts_with('[') {
            in_net = t.eq_ignore_ascii_case("[Network]");
            continue;
        }
        if !in_net {
            continue;
        }
        if let Some(c) = t.strip_prefix(';') {
            let c = c.trim_start();
            if let Some((name, _)) = c.split_once('=') {
                let name = name.trim();
                if name.starts_with("CC_") && name.chars().all(|ch| ch.is_ascii_uppercase() || ch.is_ascii_digit() || ch == '_') && !nets.iter().any(|n| n == name) {
                    nets.push(name.to_string());
                }
            }
        } else if let Some((k, v)) = t.split_once('=') {
            if k.trim().eq_ignore_ascii_case("Model") {
                model = Some(v.trim().to_string());
            }
        }
    }
    (nets, model)
}

/// What a network needs in `dlssnr-amd/`: its own weights; the OPTIMIZED ones also have int4
/// levels with weights of their own.
fn network_state(dir: &Path, name: &str) -> NetworkState {
    let nr = dir.join("dlssnr-amd");
    let bin = format!("{name}.bin");
    let ready = nr.join(&bin).is_file();
    let mut detail = Vec::new();
    if !ready {
        detail.push(format!("no {bin}: add your own copy (nr assemble --models DIR); greyed out in game without it"));
    }
    if name.ends_with("_OPTIMIZED") {
        let levels: Vec<String> = std::fs::read_dir(&nr)
            .map(|rd| rd.flatten().map(|e| e.file_name().to_string_lossy().to_string()).filter(|n| n.starts_with(&format!("{name}-"))).collect())
            .unwrap_or_default();
        let int4 = nr.join(format!("{name}_INT4.bin")).is_file();
        let has_int4_level = levels.iter().any(|l| nr.join(l).join("settings.txt").is_file());
        if has_int4_level && !int4 {
            detail.push(format!("no {name}_INT4.bin: its int4 levels fall back to a slower one"));
        }
        if name == "CC_SMALL_FP8_OPTIMIZED" && int4 && !nr.join("CC_SMALL_FP8_OPTIMIZED_INT4_SINK.bin").is_file() {
            detail.push("no CC_SMALL_FP8_OPTIMIZED_INT4_SINK.bin: Ultra Performance runs as Performance at 1440p-class sizes".into());
        }
        if ready && detail.is_empty() {
            let mut l = levels.clone();
            l.sort();
            detail.push(if l.is_empty() { "ready".into() } else { format!("ready; level folders: {}", l.join(", ")) });
        }
    } else if ready {
        detail.push("ready".into());
    }
    NetworkState { name: name.into(), ready, detail: detail.join("; ") }
}

/// Read what an NR pack folder carries: OptiScaler / OpenRR / dlssd versions, and for every network
/// its `dlssnr-amd.ini` offers whether the weights are there. Reads files only.
pub fn pack_info(dir: &Path) -> Result<PackInfo> {
    ensure!(dir.join("OptiScaler/plugins/dlssnr-amd.asi").is_file(), "{} is not an NR pack (no OptiScaler/plugins/dlssnr-amd.asi)", dir.display());
    let ver = |p: &Path| std::fs::read(p).ok().and_then(|d| file_version(&d));
    let optiscaler = ver(&dir.join("OptiScaler.dll")).or_else(|| dir.join("OptiScaler.dll").is_file().then(|| "present (no version resource)".into()));
    let openrr = dir.join("OptiScaler/plugins/openrr-amd.asi").is_file().then(|| ver(&dir.join("OptiScaler/plugins/openrr-amd.asi")).unwrap_or_else(|| "unknown".into()));
    let dlssd = dir.join("nvngx_dlssd.dll").is_file().then(|| ver(&dir.join("nvngx_dlssd.dll")).unwrap_or_else(|| "unknown".into()));
    let ini = std::fs::read_to_string(dir.join("dlssnr-amd.ini")).unwrap_or_default();
    let (mut nets, start_model) = ini_networks(&ini);
    if nets.is_empty() {
        nets = MODEL_FILES.iter().filter(|f| !f.contains("_INT4")).map(|f| f.trim_end_matches(".bin").to_string()).collect();
    }
    let networks: Vec<NetworkState> = nets.iter().map(|n| network_state(dir, n)).collect();
    let mut warnings = Vec::new();
    if let Some(m) = &start_model {
        match networks.iter().find(|n| &n.name == m) {
            Some(n) if !n.ready => warnings.push(format!("dlssnr-amd.ini starts with {m}, which can't run: {}", n.detail)),
            None => warnings.push(format!("dlssnr-amd.ini starts with {m}, which this pack does not offer")),
            _ => {}
        }
    }
    let missing: Vec<&str> = networks.iter().filter(|n| !n.ready).map(|n| n.name.as_str()).collect();
    if !missing.is_empty() {
        warnings.push(format!("greyed out in game (no weights): {}", missing.join(", ")));
    }
    let dlssd_ok_for_openrr: Vec<String> = openrr.as_ref().map(|v| openrr_dlssd_versions(Some(v)).into_iter().map(String::from).collect()).unwrap_or_default();
    if let (Some(_), Some(d)) = (&openrr, &dlssd) {
        if !dlssd_ok_for_openrr.contains(d) {
            warnings.push(format!("nvngx_dlssd.dll {d} is not one OpenRR reads ({})", dlssd_ok_for_openrr.join(", ")));
        }
    }
    Ok(PackInfo { dir: dir.to_path_buf(), optiscaler, openrr, dlssd, dlssd_ok_for_openrr, start_model, networks, warnings })
}

// ---------- GOverlay export ----------

/// Loose files GOverlay's DLSS-NR mode copies from the root of `dlss-nr-rdna4/` into games
/// (besides NVIDIA's DLLs and fakenvapi, which kitbash never writes). Taken from the pack's
/// `OptiScaler/` folder.
const GOVERLAY_ROOT_COPIES: &[&str] = &[
    "libxess.dll",
    "libxess_dx11.dll",
    "libxess_fg.dll",
    "libxell.dll",
    "amd_fidelityfx_loader_dx12.dll",
    "amd_fidelityfx_framegeneration_dx12.dll",
    "dlssg_to_fsr3_amd_is_better.dll",
];

/// GOverlay's own data folders ($XDG_DATA_HOME/goverlay and ~/.local/share/goverlay): kitbash
/// never writes there.
fn goverlay_roots() -> Vec<PathBuf> {
    let mut roots = vec![crate::paths::home().join(".local/share/goverlay")];
    if let Some(x) = std::env::var_os("XDG_DATA_HOME") {
        roots.push(PathBuf::from(x).join("goverlay"));
    }
    roots
}

/// `p` resolved as far as it exists (links followed), then compared with `root` resolved the same
/// way: a target that does not exist yet, or a link into `root`, still counts.
fn is_under(p: &Path, root: &Path) -> bool {
    fn resolve(p: &Path) -> PathBuf {
        let p = if p.is_absolute() { p.to_path_buf() } else { std::env::current_dir().unwrap_or_default().join(p) };
        // `.` and `..` lexically first (a path ending in `..` has no file name to walk up by)
        let mut norm = PathBuf::new();
        for c in p.components() {
            match c {
                std::path::Component::CurDir => {}
                std::path::Component::ParentDir => {
                    norm.pop();
                }
                other => norm.push(other),
            }
        }
        let mut probe = norm;
        let mut rest = Vec::new();
        while std::fs::symlink_metadata(&probe).is_err() {
            match (probe.file_name().map(|n| n.to_os_string()), probe.parent()) {
                (Some(n), Some(par)) => {
                    rest.push(n);
                    probe = par.to_path_buf();
                }
                _ => break,
            }
        }
        let mut full = std::fs::canonicalize(&probe).unwrap_or(probe);
        for n in rest.into_iter().rev() {
            full.push(n);
        }
        full
    }
    resolve(p).starts_with(resolve(root))
}

/// Write an NR pack folder in the layout GOverlay's DLSS-NR mode (bgmod `UPSCALER_TYPE=4`) reads:
///
/// * `dlss-nr-rdna4/optiscaler/release/{OptiScaler.dll, OptiScaler.ini, OptiScaler/}` (with
///   `openrr-amd.asi` in `OptiScaler/plugins/`; `dlssnr-amd.asi` goes to `optiscaler/asi/`)
/// * `dlss-nr-rdna4/optiscaler/asi/{dlssnr-amd.asi, nr_present_probe.exe}`, `optiscaler/vulkan-1.dll`
/// * `dlss-nr-rdna4/dlssnr-amd/` (shaders, levels, OPTIMIZED and INT4 weights; bgmod copies it whole)
/// * `dlss-nr-rdna4/ini/dlssnr-amd-optiscaler[-renodx].ini`, `dlss-nr-rdna4/openrr-shared/openrr-amd{,.ini}`
/// * `dlss-nr-rdna4/<FSR/XeSS loose files>` (copies from `OptiScaler/`)
/// * `dlss-nr-models/{CC_SMALL_FP8,CC_SILVER_AARDWOLD}.bin` (bgmod reads the two base models there)
/// * `EXPORT.txt`: what is where, SHA-256 of every file, and how to put it in place by hand.
///
/// NVIDIA DLLs, fakenvapi and `goverlay.vars` are never written. `out` must not exist (or be
/// empty) and must not be inside GOverlay's data folder: putting it in place is the user's step.
pub fn export_goverlay(pack: &Path, out: &Path, label: &str) -> Result<Vec<String>> {
    export_goverlay_to(pack, out, label, &goverlay_roots())
}

fn export_goverlay_to(pack: &Path, out: &Path, label: &str, forbidden: &[PathBuf]) -> Result<Vec<String>> {
    ensure!(!forbidden.iter().any(|g| is_under(out, g)), "{} is inside GOverlay's own folder; export somewhere else and copy it in by hand (see EXPORT.txt)", out.display());
    ensure!(!out.exists() || std::fs::read_dir(out)?.next().is_none(), "{} already exists and is not empty", out.display());
    let info = pack_info(pack)?;
    let root = out.join("dlss-nr-rdna4");
    let models = out.join("dlss-nr-models");
    let mut notes = Vec::new();
    let r = (|| -> Result<()> {
        let rel = root.join("optiscaler/release");
        copy_file(&pack.join("OptiScaler.dll"), &rel.join("OptiScaler.dll"))?;
        copy_file(&pack.join("OptiScaler.ini"), &rel.join("OptiScaler.ini"))?;
        for e in walkdir::WalkDir::new(pack.join("OptiScaler")).min_depth(1).into_iter().flatten() {
            if !e.file_type().is_file() {
                continue;
            }
            let r = e.path().strip_prefix(pack)?;
            if r == Path::new("OptiScaler/plugins/dlssnr-amd.asi") {
                copy_file(e.path(), &root.join("optiscaler/asi/dlssnr-amd.asi"))?;
            } else {
                copy_file(e.path(), &rel.join(r))?;
            }
        }
        if pack.join("vulkan-1.dll").is_file() {
            copy_file(&pack.join("vulkan-1.dll"), &root.join("optiscaler/vulkan-1.dll"))?;
        }
        for e in walkdir::WalkDir::new(pack.join("dlssnr-amd")).min_depth(1).into_iter().flatten() {
            if !e.file_type().is_file() {
                continue;
            }
            let r = e.path().strip_prefix(pack.join("dlssnr-amd"))?;
            let name = r.to_string_lossy();
            if BASE_MODELS.contains(&name.as_ref()) {
                copy_file(e.path(), &models.join(r))?;
            } else {
                if name == "nr_present_probe.exe" {
                    copy_file(e.path(), &root.join("optiscaler/asi/nr_present_probe.exe"))?;
                }
                copy_file(e.path(), &root.join("dlssnr-amd").join(r))?;
            }
        }
        if pack.join("dlssnr-amd.ini").is_file() {
            let ini = std::fs::read_to_string(pack.join("dlssnr-amd.ini"))?;
            let style = if ini.lines().any(|l| l.trim().eq_ignore_ascii_case("[RenoDX]")) { "dlssnr-amd-optiscaler-renodx.ini" } else { "dlssnr-amd-optiscaler.ini" };
            std::fs::create_dir_all(root.join("ini"))?;
            std::fs::write(root.join("ini").join(style), &ini)?;
            notes.push(format!("the pack's dlssnr-amd.ini is in ini/{style}; GOverlay's global dlssnr-amd.ini (with your tuning) is not touched"));
        }
        if pack.join("openrr-amd").is_dir() {
            copy_tree(&pack.join("openrr-amd"), &root.join("openrr-shared/openrr-amd"))?;
            if pack.join("openrr-amd.ini").is_file() {
                copy_file(&pack.join("openrr-amd.ini"), &root.join("openrr-shared/openrr-amd.ini"))?;
            }
        }
        for f in GOVERLAY_ROOT_COPIES {
            if pack.join("OptiScaler").join(f).is_file() {
                copy_file(&pack.join("OptiScaler").join(f), &root.join(f))?;
            }
        }
        // nothing from NVIDIA, ever
        for e in walkdir::WalkDir::new(out).min_depth(1).into_iter().flatten() {
            if e.file_type().is_file() && is_nvidia_runtime(&e.file_name().to_string_lossy()) {
                bail!("{} is an NVIDIA runtime file; the export may not carry it", e.path().display());
            }
        }
        let mut lines = vec![
            format!("kitbash export of {label} for GOverlay's DLSS-NR mode (bgmod UPSCALER_TYPE=4)"),
            format!("OptiScaler {} | OpenRR {} | networks: {}", info.optiscaler.as_deref().unwrap_or("?"), info.openrr.as_deref().unwrap_or("none"), info.networks.iter().map(|n| format!("{}{}", n.name, if n.ready { "" } else { " (NO WEIGHTS)" })).collect::<Vec<_>>().join(", ")),
            String::new(),
            "Put it in place BY HAND (kitbash never writes GOverlay's program or OptiScaler folders). Close GOverlay first: saving its".into(),
            "DLSS-NR page rewrites dlssnr-amd.ini, and its DLSS-NR reinstall would replace this. Then:".into(),
            "  G=~/.local/share/goverlay".into(),
            "  cp -a $G/dlss-nr-rdna4 $G/dlss-nr-rdna4.bak-$(date +%Y%m%d)   # and the same for $G/dlss-nr-models".into(),
            "  rm -rf $G/dlss-nr-rdna4/optiscaler $G/dlss-nr-rdna4/dlssnr-amd $G/dlss-nr-rdna4/openrr-shared/openrr-amd".into(),
            "  cp -a dlss-nr-rdna4/. $G/dlss-nr-rdna4/     # keeps GOverlay's own nvngx_*.dll, fakenvapi.dll, goverlay.vars, model-tools/".into(),
            "  cp -a dlss-nr-models/. $G/dlss-nr-models/".into(),
            "Games get it at their next bgmod launch. Merge new dlssnr-amd.ini keys into gameconfig/global/dlssnr-amd.ini by hand.".into(),
            "Rollback: put the .bak folders back.".into(),
            String::new(),
            "SHA-256 of every file:".into(),
        ];
        let mut files: Vec<PathBuf> = walkdir::WalkDir::new(out).min_depth(1).into_iter().flatten().filter(|e| e.file_type().is_file()).map(|e| e.into_path()).collect();
        files.sort();
        for f in &files {
            lines.push(format!("{}  {}", store::sha256_file(f)?, f.strip_prefix(out)?.display()));
        }
        std::fs::write(out.join("EXPORT.txt"), lines.join("\n") + "\n")?;
        notes.push(format!("{} files; NVIDIA DLLs, fakenvapi and goverlay.vars are not part of the export (GOverlay's own stay)", files.len()));
        Ok(())
    })();
    if r.is_err() {
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&models);
        let _ = std::fs::remove_file(out.join("EXPORT.txt"));
    }
    r?;
    for w in info.warnings {
        notes.push(format!("warning: {w}"));
    }
    Ok(notes)
}

// ---------- system check ----------

/// Vulkan features the Vulkan NR (Mochi) and OpenRR need on RADV.
pub const NEEDED_VK: &[&str] = &["VK_KHR_cooperative_matrix", "VK_EXT_shader_float8", "VK_KHR_pipeline_binary"];

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Check {
    pub ok: bool,
    pub what: String,
    pub detail: String,
}

/// "Mesa 27.0.0-devel (git-…)" -> (27, 0)
pub fn mesa_version(driver_info: &str) -> Option<(u32, u32)> {
    let v = driver_info.split("Mesa ").nth(1)?;
    let mut it = v.split(|c: char| !c.is_ascii_digit()).filter(|x| !x.is_empty());
    Some((it.next()?.parse().ok()?, it.next()?.parse().ok()?))
}

/// "GE-Proton11-11-x86_64" -> (11, 11)
pub fn ge_proton_version(name: &str) -> Option<(u32, u32)> {
    let v = name.strip_prefix("GE-Proton")?;
    let mut it = v.split(|c: char| !c.is_ascii_digit()).filter(|x| !x.is_empty());
    Some((it.next()?.parse().ok()?, it.next()?.parse().ok()?))
}

/// Does this PC have what the NR/RR plugins need? Reads `vulkaninfo` and Steam's compatibility tools.
pub fn system_checks() -> Vec<Check> {
    let mut out = Vec::new();
    let vi = Command::new("vulkaninfo").output().ok().map(|o| String::from_utf8_lossy(&o.stdout).to_string()).unwrap_or_default();
    if vi.is_empty() {
        out.push(Check { ok: false, what: "vulkaninfo".into(), detail: "not found or no output (install vulkan-tools)".into() });
        return out;
    }
    let info = vi.lines().find(|l| l.trim_start().starts_with("driverInfo")).and_then(|l| l.split('=').nth(1)).map(str::trim).unwrap_or("").to_string();
    let radv = vi.lines().any(|l| l.contains("driverName") && l.contains("radv"));
    out.push(Check { ok: radv, what: "RADV (Mesa's AMD Vulkan driver)".into(), detail: if radv { "in use".into() } else { "not found: the Vulkan NR runs on RADV only".into() } });
    let mv = mesa_version(&info);
    for (need, label) in [((26, 2), "Mesa >= 26.2 (Vulkan NR)"), ((26, 3), "Mesa >= 26.3 (OpenRR under Proton)")] {
        out.push(Check { ok: mv.is_some_and(|v| v >= need), what: label.into(), detail: if info.is_empty() { "unknown".into() } else { info.clone() } });
    }
    for e in NEEDED_VK {
        let ok = vi.contains(e);
        out.push(Check { ok, what: (*e).into(), detail: if ok { "exposed".into() } else { "missing".into() } });
    }
    let gfx = vi.lines().find(|l| l.contains("deviceName")).and_then(|l| l.split('=').nth(1)).map(str::trim).unwrap_or("").to_string();
    let rdna4 = gfx.contains("gfx120") || gfx.contains("RX 90");
    out.push(Check { ok: rdna4, what: "RDNA4 GPU (RX 9000)".into(), detail: if gfx.is_empty() { "unknown".into() } else { gfx } });
    let mut ge: Vec<String> = Vec::new();
    for d in [crate::paths::home().join(".steam/root/compatibilitytools.d"), crate::paths::home().join(".local/share/Steam/compatibilitytools.d")] {
        if let Ok(rd) = std::fs::read_dir(d) {
            ge.extend(rd.flatten().map(|e| e.file_name().to_string_lossy().to_string()).filter(|n| !n.contains("aarch64") && ge_proton_version(n).is_some_and(|v| v >= (11, 11))));
        }
    }
    ge.sort();
    ge.dedup();
    out.push(Check {
        ok: !ge.is_empty(),
        what: "GE-Proton 11-11 or newer (what Mochi tested)".into(),
        detail: if ge.is_empty() { "none found in compatibilitytools.d".into() } else { ge.join(", ") },
    });
    let p = which("bsdtar");
    out.push(Check {
        ok: p.is_some(),
        what: "bsdtar (unpacks .tar.gz/.zip/.7z for `nr assemble`)".into(),
        detail: p.map(|p| p.display().to_string()).unwrap_or_else(|| "not found".into()),
    });
    out
}

fn which(name: &str) -> Option<PathBuf> {
    std::env::var_os("PATH").and_then(|p| std::env::split_paths(&p).map(|d| d.join(name)).find(|f| f.is_file()))
}

// ---------- plugins in an installed game ----------

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Plugin {
    pub name: String,
    pub path: PathBuf,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct PluginState {
    /// `[Plugins] LoadAsiPlugins` in the game's OptiScaler.ini (None: no ini).
    pub load_asi: Option<String>,
    pub plugins: Vec<Plugin>,
}

/// The `.asi` plugins OptiScaler would load for a game folder: `OptiScaler/plugins/` (the default
/// `Path=auto`) and a top-level `plugins/` (GOverlay's flat layout).
pub fn plugins_in(dir: &Path) -> PluginState {
    let mut plugins = Vec::new();
    for sub in ["OptiScaler/plugins", "plugins"] {
        if let Ok(rd) = std::fs::read_dir(dir.join(sub)) {
            for e in rd.flatten() {
                let n = e.file_name().to_string_lossy().to_string();
                if n.to_lowercase().ends_with(".asi") {
                    plugins.push(Plugin { name: n, path: e.path() });
                }
            }
        }
    }
    plugins.sort_by(|a, b| a.path.cmp(&b.path));
    let load_asi = std::fs::read_to_string(dir.join("OptiScaler.ini")).ok().map(|t| {
        optiscaler::parse_ini(&t)
            .into_iter()
            .find(|k| k.section.eq_ignore_ascii_case("Plugins") && k.name.eq_ignore_ascii_case("LoadAsiPlugins"))
            .map(|k| k.value)
            .unwrap_or_else(|| "missing".into())
    });
    PluginState { load_asi, plugins }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ini_patch_sets_both_keys_and_keeps_the_rest() {
        let ini = "[Menu]\n; key help\nFGShortcutKey=auto\nOther=1\n[Plugins]\nPath=auto\nLoadAsiPlugins=auto\n";
        let out = patch_optiscaler_ini(ini).unwrap();
        assert!(out.contains("LoadAsiPlugins=true") && out.contains("FGShortcutKey=-1"));
        assert!(out.contains("; key help") && out.contains("Other=1") && out.contains("Path=auto"));
    }

    #[test]
    fn ini_patch_refuses_an_ini_without_the_keys() {
        assert!(patch_optiscaler_ini("[Plugins]\nPath=auto\n").is_err());
    }

    #[test]
    fn version_parsers() {
        assert_eq!(mesa_version("Mesa 27.0.0-devel (git-22c08cc53b)"), Some((27, 0)));
        assert_eq!(mesa_version("Mesa 26.2.1"), Some((26, 2)));
        assert_eq!(mesa_version("AMD proprietary"), None);
        assert_eq!(ge_proton_version("GE-Proton11-11-x86_64"), Some((11, 11)));
        assert_eq!(ge_proton_version("GE-Proton9-20"), Some((9, 20)));
        assert!(ge_proton_version("GE-Proton10-29").unwrap() < (11, 11));
        assert_eq!(ge_proton_version("cachyos-11.0"), None);
    }

    #[test]
    fn nvidia_runtime_names() {
        for n in ["nvngx_dlssnr.dll", "nvngx.dll", "_nvngx.dll", "sl.interposer.dll", "NVNGX_DLSS.DLL"] {
            assert!(is_nvidia_runtime(n), "{n}");
        }
        for n in ["OptiScaler.dll", "dlssnr-amd.asi", "vulkan-1.dll"] {
            assert!(!is_nvidia_runtime(n), "{n}");
        }
    }

    /// A tiny fake of Mochi's package and OpenRR's zip, assembled into the game layout.
    #[test]
    fn assemble_lays_out_the_game_folder() {
        let d = tempfile::tempdir().unwrap();
        let pkg = d.path().join("pkg/DLSSNR-AMD");
        let w = |p: &str, s: &str| {
            let f = pkg.join(p);
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            std::fs::write(f, s).unwrap();
        };
        w("optiscaler/release/OptiScaler.dll", "opti");
        w("optiscaler/release/OptiScaler.ini", "[Menu]\nFGShortcutKey=auto\n[Plugins]\nLoadAsiPlugins=auto\n");
        w("optiscaler/release/OptiScaler/libxess.dll", "x");
        w("optiscaler/release/Licenses/XeSS_LICENSE.txt", "l");
        w("optiscaler/OptiScaler_LICENSE.txt", "gpl");
        w("optiscaler/vulkan-1.dll", "fwd");
        w("optiscaler/asi/dlssnr-amd.asi", "asi");
        w("optiscaler/asi/nr_present_probe.exe", "probe");
        w("optiscaler/asi/DearImGui-LICENSE.txt", "mit");
        w("dlssnr-amd/shaders/a.spv", "spv");
        w("int4/dlssnr-amd/int4-ultra/vit/b30.spv", "q");
        w("int4/dlssnr-amd/int4-ultra/vit/b30.fix.bin", "t");
        w("ini/dlssnr-amd-optiscaler-renodx.ini", "[Network]\n");
        w("ini/dlssnr-amd-optiscaler.ini", "[Network]\n");
        w("LICENSE", "MIT");
        let models = d.path().join("models");
        std::fs::create_dir_all(&models).unwrap();
        std::fs::write(models.join("CC_SMALL_FP8.bin"), "m").unwrap();
        // OpenRR zip
        let rr = d.path().join("rr");
        std::fs::create_dir_all(rr.join("OptiScaler/plugins")).unwrap();
        std::fs::create_dir_all(rr.join("openrr-amd/shaders")).unwrap();
        std::fs::write(rr.join("OptiScaler/plugins/openrr-amd.asi"), "rr").unwrap();
        std::fs::write(rr.join("openrr-amd/shaders/b.spv"), "s").unwrap();
        std::fs::write(rr.join("openrr-amd.ini"), "[x]\n").unwrap();
        let zip = d.path().join("rr.zip");
        let st = Command::new("bsdtar").arg("-a").arg("-cf").arg(&zip).arg("-C").arg(&rr).arg("OptiScaler").arg("openrr-amd").arg("openrr-amd.ini").status();
        if !st.is_ok_and(|s| s.success()) {
            return; // bsdtar not installed
        }
        let out = d.path().join("out");
        let parts = Parts { mochi: d.path().join("pkg"), openrr: Some(zip), models: Some(models), ..Default::default() };
        let notes = assemble(&parts, &out).unwrap();
        for f in [
            "OptiScaler.dll",
            "OptiScaler/libxess.dll",
            "OptiScaler/Licenses/OptiScaler_LICENSE.txt",
            "OptiScaler/Licenses/XeSS_LICENSE.txt",
            "OptiScaler/plugins/dlssnr-amd.asi",
            "OptiScaler/plugins/openrr-amd.asi",
            "dlssnr-amd/shaders/a.spv",
            "dlssnr-amd/nr_present_probe.exe",
            "dlssnr-amd/CC_SMALL_FP8.bin",
            "dlssnr-amd.ini",
            "openrr-amd/shaders/b.spv",
            "openrr-amd.ini",
            "vulkan-1.dll",
            "dlssnr-amd/int4-ultra/vit/b30.spv",
        ] {
            assert!(out.join(f).is_file(), "missing {f}");
        }
        assert!(!out.join("dlssnr-amd/int4-ultra/vit/b30.fix.bin").exists(), "restore tables stay out of the game");
        assert!(std::fs::read_to_string(out.join("OptiScaler.ini")).unwrap().contains("LoadAsiPlugins=true"));
        assert!(notes.iter().any(|n| n.contains("CC_SMALL_FP8.bin")));
        let st = plugins_in(&out);
        assert_eq!(st.load_asi.as_deref(), Some("true"));
        assert_eq!(st.plugins.len(), 2);
        // a second run into the same folder is refused
        assert!(assemble(&parts, &out).is_err());
    }

    #[test]
    fn assemble_refuses_nvidia_files_in_the_openrr_zip() {
        let d = tempfile::tempdir().unwrap();
        let pkg = d.path().join("pkg");
        for (p, s) in [
            ("optiscaler/release/OptiScaler.dll", "o"),
            ("optiscaler/release/OptiScaler.ini", "[Menu]\nFGShortcutKey=auto\n[Plugins]\nLoadAsiPlugins=auto\n"),
            ("optiscaler/release/OptiScaler/x.dll", "x"),
            ("optiscaler/OptiScaler_LICENSE.txt", "l"),
            ("optiscaler/asi/dlssnr-amd.asi", "a"),
            ("optiscaler/asi/nr_present_probe.exe", "p"),
            ("dlssnr-amd/s.spv", "s"),
            ("ini/dlssnr-amd-optiscaler-renodx.ini", "i"),
        ] {
            let f = pkg.join(p);
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            std::fs::write(f, s).unwrap();
        }
        let rr = d.path().join("rr");
        std::fs::create_dir_all(rr.join("OptiScaler/plugins")).unwrap();
        std::fs::write(rr.join("OptiScaler/plugins/openrr-amd.asi"), "rr").unwrap();
        std::fs::write(rr.join("nvngx_dlssd.dll"), "nv").unwrap();
        let zip = d.path().join("rr.zip");
        let st = Command::new("bsdtar").arg("-a").arg("-cf").arg(&zip).arg("-C").arg(&rr).arg("OptiScaler").arg("nvngx_dlssd.dll").status();
        if !st.is_ok_and(|s| s.success()) {
            return;
        }
        let out = d.path().join("out");
        let err = assemble(&Parts { mochi: pkg, openrr: Some(zip), ..Default::default() }, &out).unwrap_err();
        assert!(format!("{err:#}").contains("refusing"), "{err:#}");
        assert!(!out.exists(), "a failed assemble leaves nothing behind");
    }

    #[test]
    fn openrr_versions_and_the_dlssd_they_read() {
        assert_eq!(openrr_version("OpenRR-v0.1.7.1plus6-OptiScaler.zip"), Some((vec![0, 1, 7, 1], 6)));
        assert_eq!(openrr_version("0.1.7.1plus3"), Some((vec![0, 1, 7, 1], 3)));
        assert_eq!(openrr_version("OpenRR-v0.1.7.1plus-OptiScaler.zip"), Some((vec![0, 1, 7, 1], 1)));
        assert_eq!(openrr_version("0.1.7"), Some((vec![0, 1, 7], 0)));
        assert_eq!(openrr_version("openrr.zip"), None);
        assert_eq!(openrr_dlssd_versions(None), vec!["310.9.1.0"]);
        assert_eq!(openrr_dlssd_versions(Some("0.1.7.1plus4")), vec!["310.9.1.0"]);
        assert_eq!(openrr_dlssd_versions(Some("0.1.7.1plus5")), vec!["310.9.1.0", "310.9.16.0"]);
        assert_eq!(openrr_dlssd_versions(Some("OpenRR-v0.1.7.1plus6-OptiScaler.zip")), vec!["310.9.1.0", "310.9.16.0"]);
        assert_eq!(openrr_dlssd_versions(Some("0.1.8")), vec!["310.9.1.0", "310.9.16.0"]);
        assert_eq!(openrr_dlssd_versions(Some("0.1.7")), vec!["310.9.1.0"]);
        // a version kitbash can't read: both, the caller says so
        assert_eq!(openrr_dlssd_versions(Some("weird")), vec!["310.9.1.0", "310.9.16.0"]);
    }

    #[test]
    fn networks_from_the_ini() {
        let ini = "[Network]\n; Which network\nModel = CC_SMALL_FP8_OPTIMIZED\n; CC_SMALL_FP8                  = the default\n; CC_SMALL_FP8_OPTIMIZED        = faster\n;                                 more text = not a network\n; CC_SILVER_AARDWOLD = 310.8.0\n[Other]\n; CC_NOT_HERE = x\n";
        let (nets, model) = ini_networks(ini);
        assert_eq!(nets, vec!["CC_SMALL_FP8", "CC_SMALL_FP8_OPTIMIZED", "CC_SILVER_AARDWOLD"]);
        assert_eq!(model.as_deref(), Some("CC_SMALL_FP8_OPTIMIZED"));
    }

    #[test]
    fn paths_inside_goverlay_are_caught() {
        let d = tempfile::tempdir().unwrap();
        let gov = d.path().join("share/goverlay");
        std::fs::create_dir_all(gov.join("dlss-nr-rdna4")).unwrap();
        assert!(is_under(&gov.join("dlss-nr-rdna4"), &gov));
        assert!(is_under(&gov.join("new/not/yet"), &gov), "a target that does not exist yet");
        assert!(is_under(&d.path().join("share/x/../goverlay/y"), &gov), "dot-dot");
        std::os::unix::fs::symlink(&gov, d.path().join("link")).unwrap();
        assert!(is_under(&d.path().join("link/out"), &gov), "through a symlink");
        assert!(!is_under(&d.path().join("share/goverlay-export"), &gov));
        assert!(!is_under(d.path(), &gov));
    }

    /// A fake of Mochi's 0.1.x Linux package (renamed int4 levels, per-network delta folders).
    fn fake_mochi_010(root: &Path) -> PathBuf {
        let pkg = root.join("pkg/DLSSNR-AMD");
        let w = |p: &str, s: &str| {
            let f = pkg.join(p);
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            std::fs::write(f, s).unwrap();
        };
        w("optiscaler/release/OptiScaler.dll", "opti-1127");
        w("optiscaler/release/OptiScaler.ini", "[Menu]\nFGShortcutKey=auto\n[Plugins]\nLoadAsiPlugins=auto\n");
        w("optiscaler/release/OptiScaler/libxess.dll", "x");
        w("optiscaler/release/OptiScaler/amd_fidelityfx_loader_dx12.dll", "ffx");
        w("optiscaler/release/OptiScaler/plugins/.keep", "");
        w("optiscaler/OptiScaler_LICENSE.txt", "gpl");
        w("optiscaler/asi/dlssnr-amd.asi", "asi");
        w("optiscaler/asi/nr_present_probe.exe", "probe");
        w("dlssnr-amd/shaders/a.spv", "spv");
        w("dlssnr-amd/CC_SMALL_FP8_OPTIMIZED/shaders/b.spv", "spv");
        w("dlssnr-amd/lang/English.txt", "en");
        w("CC_SMALL_FP8_OPTIMIZED/delta_weights.py", "py");
        w("int4/dlssnr-int4-weights", "elf");
        w("int4/dlssnr-amd/int4/layer/VkLayer_dlssnr_int4.json", "{}");
        w("int4/dlssnr-amd/CC_SMALL_FP8_OPTIMIZED-ultra/settings.txt", "s");
        w("int4/dlssnr-amd/CC_SMALL_FP8_OPTIMIZED-ultra/vit-sink/b14.aq.bin", "q");
        w("int4/dlssnr-amd/CC_SMALL_FP8_OPTIMIZED-ultra/vit-sink/b14.fix.bin", "t");
        w("int4/dlssnr-amd/CC_SILVER_AARDWOLD_OPTIMIZED-balanced/settings.txt", "s");
        w("ini/dlssnr-amd-optiscaler-renodx.ini", "[Network]\nModel = CC_SMALL_FP8_OPTIMIZED\n; CC_SMALL_FP8 = a\n; CC_SMALL_FP8_OPTIMIZED = b\n[RenoDX]\n");
        w("ini/dlssnr-amd-optiscaler.ini", "[Network]\nModel = CC_SMALL_FP8\n");
        w("a-new-folder/thing.bin", "?");
        pkg
    }

    #[test]
    fn assemble_follows_the_010_layout_and_reports_what_it_skips() {
        let d = tempfile::tempdir().unwrap();
        fake_mochi_010(d.path());
        // another OptiScaler, as a folder (an unpacked nightly)
        let os = d.path().join("nightly");
        std::fs::create_dir_all(os.join("OptiScaler/plugins")).unwrap();
        std::fs::write(os.join("OptiScaler.dll"), "opti-1203").unwrap();
        std::fs::write(os.join("OptiScaler.ini"), "[Menu]\nFGShortcutKey=auto\n[Plugins]\nLoadAsiPlugins=auto\n").unwrap();
        std::fs::write(os.join("OptiScaler/libxess.dll"), "x2").unwrap();
        // a language pack zip
        let l = d.path().join("l");
        std::fs::create_dir_all(l.join("lang/fonts")).unwrap();
        std::fs::write(l.join("lang/ja.txt"), "ja").unwrap();
        std::fs::write(l.join("lang/fonts/Noto.ttf"), "f").unwrap();
        let zip = d.path().join("lang.zip");
        if !Command::new("bsdtar").arg("-a").arg("-cf").arg(&zip).arg("-C").arg(&l).arg("lang").status().is_ok_and(|s| s.success()) {
            return; // bsdtar not installed
        }
        let models = d.path().join("models");
        std::fs::create_dir_all(&models).unwrap();
        std::fs::write(models.join("CC_SMALL_FP8.bin"), "m").unwrap();
        let out = d.path().join("out");
        let parts = Parts { mochi: d.path().join("pkg"), models: Some(models), optiscaler: Some(os), lang: Some(zip), ..Default::default() };
        let notes = assemble(&parts, &out).unwrap();
        for f in [
            "dlssnr-amd/int4/layer/VkLayer_dlssnr_int4.json",
            "dlssnr-amd/CC_SMALL_FP8_OPTIMIZED-ultra/settings.txt",
            "dlssnr-amd/CC_SMALL_FP8_OPTIMIZED-ultra/vit-sink/b14.aq.bin",
            "dlssnr-amd/CC_SILVER_AARDWOLD_OPTIMIZED-balanced/settings.txt",
            "dlssnr-amd/CC_SMALL_FP8_OPTIMIZED/shaders/b.spv",
            "dlssnr-amd/lang/English.txt",
            "dlssnr-amd/lang/ja.txt",
            "dlssnr-amd/lang/fonts/Noto.ttf",
            "dlssnr-amd/CC_SMALL_FP8.bin",
        ] {
            assert!(out.join(f).is_file(), "missing {f}");
        }
        assert!(!out.join("dlssnr-amd/CC_SMALL_FP8_OPTIMIZED-ultra/vit-sink/b14.fix.bin").exists(), "restore tables stay out");
        assert_eq!(std::fs::read_to_string(out.join("OptiScaler.dll")).unwrap(), "opti-1203", "the OptiScaler asked for");
        assert_eq!(std::fs::read_to_string(out.join("OptiScaler/libxess.dll")).unwrap(), "x2");
        assert!(std::fs::read_to_string(out.join("OptiScaler.ini")).unwrap().contains("LoadAsiPlugins=true"));
        assert!(notes.iter().any(|n| n.contains("a-new-folder")), "unknown package entries are reported: {notes:?}");
        assert!(notes.iter().any(|n| n.contains("instead of the build in Mochi's package")));
        // what can run: CC_SMALL_FP8 yes, CC_SMALL_FP8_OPTIMIZED (the ini's start) has no weights
        let info = pack_info(&out).unwrap();
        assert_eq!(info.start_model.as_deref(), Some("CC_SMALL_FP8_OPTIMIZED"));
        let opt = info.networks.iter().find(|n| n.name == "CC_SMALL_FP8_OPTIMIZED").unwrap();
        assert!(!opt.ready && opt.detail.contains("CC_SMALL_FP8_OPTIMIZED.bin"));
        assert!(info.networks.iter().find(|n| n.name == "CC_SMALL_FP8").unwrap().ready);
        assert!(info.warnings.iter().any(|w| w.contains("starts with CC_SMALL_FP8_OPTIMIZED")));
        // with its weights (but no INT4), the int4 level is reported
        std::fs::write(out.join("dlssnr-amd/CC_SMALL_FP8_OPTIMIZED.bin"), "o").unwrap();
        let opt = pack_info(&out).unwrap().networks.into_iter().find(|n| n.name == "CC_SMALL_FP8_OPTIMIZED").unwrap();
        assert!(opt.ready && opt.detail.contains("_INT4.bin"), "{}", opt.detail);
    }

    #[test]
    fn export_goverlay_writes_its_layout_and_nothing_from_nvidia() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("pack");
        let w = |f: &str, s: &str| {
            let f = p.join(f);
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            std::fs::write(f, s).unwrap();
        };
        w("OptiScaler.dll", "o");
        w("OptiScaler.ini", "[Plugins]\nLoadAsiPlugins=true\n");
        w("OptiScaler/libxess.dll", "x");
        w("OptiScaler/plugins/dlssnr-amd.asi", "a");
        w("OptiScaler/plugins/openrr-amd.asi", "r");
        w("vulkan-1.dll", "v");
        w("nvngx_dlssd.dll", "nv");
        w("dlssnr-amd/CC_SMALL_FP8.bin", "m1");
        w("dlssnr-amd/CC_SILVER_AARDWOLD.bin", "m2");
        w("dlssnr-amd/CC_SMALL_FP8_OPTIMIZED.bin", "m3");
        w("dlssnr-amd/nr_present_probe.exe", "p");
        w("dlssnr-amd/shaders/a.spv", "s");
        w("dlssnr-amd.ini", "[Network]\nModel = CC_SMALL_FP8\n[RenoDX]\n");
        w("openrr-amd/shaders/b.spv", "s");
        w("openrr-amd.ini", "[x]\n");
        let out = d.path().join("export");
        let gov_root = d.path().join("share/goverlay");
        std::fs::create_dir_all(&gov_root).unwrap();
        let forbid = vec![gov_root.clone()];
        export_goverlay_to(&p, &out, "test", &forbid).unwrap();
        let r = out.join("dlss-nr-rdna4");
        for f in [
            "optiscaler/release/OptiScaler.dll",
            "optiscaler/release/OptiScaler.ini",
            "optiscaler/release/OptiScaler/plugins/openrr-amd.asi",
            "optiscaler/asi/dlssnr-amd.asi",
            "optiscaler/asi/nr_present_probe.exe",
            "optiscaler/vulkan-1.dll",
            "dlssnr-amd/CC_SMALL_FP8_OPTIMIZED.bin",
            "dlssnr-amd/shaders/a.spv",
            "ini/dlssnr-amd-optiscaler-renodx.ini",
            "openrr-shared/openrr-amd/shaders/b.spv",
            "openrr-shared/openrr-amd.ini",
            "libxess.dll",
        ] {
            assert!(r.join(f).is_file(), "missing {f}");
        }
        assert!(!r.join("optiscaler/release/OptiScaler/plugins/dlssnr-amd.asi").exists(), "NR plugin goes to optiscaler/asi/");
        assert!(out.join("dlss-nr-models/CC_SMALL_FP8.bin").is_file() && out.join("dlss-nr-models/CC_SILVER_AARDWOLD.bin").is_file());
        assert!(!r.join("dlssnr-amd/CC_SMALL_FP8.bin").exists(), "base models go to dlss-nr-models/");
        assert!(walkdir::WalkDir::new(&out).into_iter().flatten().all(|e| !e.file_name().to_string_lossy().starts_with("nvngx")), "no NVIDIA DLLs");
        let txt = std::fs::read_to_string(out.join("EXPORT.txt")).unwrap();
        assert!(txt.contains("dlss-nr-rdna4/optiscaler/asi/dlssnr-amd.asi") && txt.contains("BY HAND"));
        // a second export into the same (now full) folder is refused
        assert!(export_goverlay_to(&p, &out, "test", &forbid).is_err());
        // so is GOverlay's own folder (a temp stand-in: the test never points at the real one)
        let gov = gov_root.join("dlss-nr-rdna4-new");
        assert!(export_goverlay_to(&p, &gov, "test", &forbid).is_err());
        assert!(!gov.exists());
        // and the real roots include ~/.local/share/goverlay
        assert!(goverlay_roots().iter().any(|r| r.ends_with(".local/share/goverlay")));
    }
}
