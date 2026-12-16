// kitbash is Copyright (C) 2026 by Eugene Flanagin. Licensed under the MIT License.
//! "OptiScaler + NR/RR" pack.
//!
//! The official OptiScaler (v10 line) loads `.asi` plugins from `OptiScaler/plugins/` when
//! `[Plugins] LoadAsiPlugins=true`. Community projects ship their AMD runtimes that way:
//!
//! * mochizuki0323's DLSSNR-AMD ("Mochi", gitlab.com/mochizuki0323/DLSSNR-AMD, MIT): neural
//!   rendering as Vulkan compute on the game's own RADV device under Proton (`dlssnr-amd.asi`).
//!   Package layouts 0.0.9 and 0.1.x (0.1.0-hotfix, 0.1.1-alpha-hotfix with `compat.json`).
//! * Ray Reconstruction on RDNA4, one plugin per pack ([`RrKind`]):
//!   - TheAutomatic's OtterRR (github.com/TheAutomatic/OtterRR, PolyForm Noncommercial 1.0.0):
//!     `OtterRR.asi` + `OtterRR/` + `OtterRR.ini`. The same repository was called OpenRR-ASI, whose
//!     builds up to 0.1.8plus2 are `openrr-amd.asi` + `openrr-amd/` + `openrr-amd.ini`.
//!   - OpenNeuralRendering's own plugin (github.com/OpenNeuralRendering/OpenRR, GPL-3.0-or-later
//!     from 0.1.8): `openrr-amd-asi-<version>.zip`, the same file names, `plugins/` at the top.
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
    // 0.1.1: the package's layout version (see [`PACKAGE_LAYOUT_SCHEMA`])
    "compat.json",
];

/// The `layoutSchema` in DLSSNR-AMD's `compat.json` (0.1.1-alpha-hotfix: 1) that kitbash knows. A package without
/// `compat.json` (0.0.9, 0.1.0-hotfix) is read the 0.1.x way too.
pub const PACKAGE_LAYOUT_SCHEMA: u64 = 1;

// ---------- assembling the pack ----------

/// What goes into the pack. `mochi` is Mochi's Linux release (.tar.gz) or its unpacked folder.
#[derive(Debug, Clone, Default)]
pub struct Parts {
    pub mochi: PathBuf,
    /// An RR plugin release zip: OtterRR (`OtterRR-v<version>.zip`), an older OpenRR-ASI build
    /// (`OpenRR-v<version>-OptiScaler.zip`) or upstream OpenRR's `openrr-amd-asi-<version>.zip`.
    /// What it is comes from its files ([`RrKind`]).
    pub openrr: Option<PathBuf>,
    /// The user's own copy of NVIDIA's `nvngx_dlssd.dll`, for games that ship another version than the
    /// RR plugin reads ([`rr_dlssd_versions`]).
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
/// A plain release ("0.1.7") has plus 0. Also reads OtterRR's ("OtterRR-v2.0.1.zip", "2.0.0-alpha" -> [2, 0, 0])
/// and upstream OpenRR's ("openrr-amd-asi-0.2.0.zip") names.
pub fn openrr_version(s: &str) -> Option<(Vec<u32>, u32)> {
    let s = s.rsplit('/').next().unwrap_or(s);
    let s = s.strip_suffix(".zip").unwrap_or(s);
    let s = ["OpenRR-", "OtterRR-", "openrr-amd-asi-"].iter().find_map(|p| s.strip_prefix(p)).unwrap_or(s);
    let s = s.split("-OptiScaler").next().unwrap_or(s).trim_start_matches('v');
    // "2.0.0-alpha": the numbers before a pre-release label
    let s = s.split('-').next().unwrap_or(s);
    let (nums, plus) = match s.split_once("plus") {
        Some((n, p)) => (n, if p.is_empty() { 1 } else { p.parse().ok()? }),
        None => (s, 0),
    };
    let v: Vec<u32> = nums.split('.').map(|x| x.parse().ok()).collect::<Option<_>>()?;
    (!v.is_empty()).then_some((v, plus))
}

/// The `nvngx_dlssd.dll` versions (first three parts) an OpenRR-ASI build reads its weights from.
/// plus5 (2026-12-01) added 310.9.16 to 310.9.1. An OpenRR whose version can't be read gets
/// both, with the caller saying so.
pub fn openrr_dlssd_versions(openrr: Option<&str>) -> Vec<&'static str> {
    let newer = match openrr.and_then(openrr_version) {
        Some((v, plus)) => (v.as_slice(), plus) >= (&[0, 1, 7, 1][..], 5),
        None => openrr.is_some(),
    };
    if newer {
        vec!["310.9.1", "310.9.16"]
    } else {
        vec!["310.9.1"]
    }
}

/// Which Ray Reconstruction plugin a pack (or an RR release zip) carries.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum RrKind {
    /// TheAutomatic's OtterRR 1.0 and newer: `OptiScaler/plugins/OtterRR.asi`, `OtterRR/`, `OtterRR.ini`.
    /// PolyForm Noncommercial 1.0.0.
    Otterrr,
    /// TheAutomatic's OpenRR-ASI builds (the same repository before its rename, up to 0.1.8plus2):
    /// `OptiScaler/plugins/openrr-amd.asi`, `openrr-amd/`, `openrr-amd.ini`. PolyForm Noncommercial 1.0.0.
    OpenrrAsi,
    /// OpenNeuralRendering's own plugin (`openrr-amd-asi-<version>.zip`, 0.1.8 and newer), with the same file
    /// names. GPL-3.0-or-later.
    Openrr,
}

impl RrKind {
    /// What the project calls itself.
    pub fn label(self) -> &'static str {
        match self {
            RrKind::Otterrr => "OtterRR",
            RrKind::OpenrrAsi => "OpenRR-ASI",
            RrKind::Openrr => "OpenRR (upstream plugin)",
        }
    }
    /// The plugin's file in `OptiScaler/plugins/`.
    pub fn plugin(self) -> &'static str {
        match self {
            RrKind::Otterrr => OTTERRR_ASI,
            _ => OPENRR_ASI,
        }
    }
    /// The plugin's licence (SPDX). OpenRR's own plugin zips start at 0.1.8, which is GPL-3.0-or-later.
    pub fn licence(self) -> &'static str {
        match self {
            RrKind::Otterrr | RrKind::OpenrrAsi => "PolyForm-Noncommercial-1.0.0 (personal, noncommercial use only)",
            RrKind::Openrr => "GPL-3.0-or-later",
        }
    }
    /// Where the project lives.
    pub fn home(self) -> &'static str {
        match self {
            RrKind::Otterrr | RrKind::OpenrrAsi => "https://github.com/TheAutomatic/OtterRR",
            RrKind::Openrr => "https://github.com/OpenNeuralRendering/OpenRR",
        }
    }
    fn key(self) -> &'static str {
        match self {
            RrKind::Otterrr => "otterrr",
            RrKind::OpenrrAsi => "openrr-asi",
            RrKind::Openrr => "openrr",
        }
    }
    /// The plugin's data folder and settings file beside OptiScaler.dll.
    pub fn data(self) -> (&'static str, &'static str) {
        match self {
            RrKind::Otterrr => ("OtterRR", "OtterRR.ini"),
            _ => ("openrr-amd", "openrr-amd.ini"),
        }
    }
}

/// What `nr assemble` writes about the RR plugin it put in a pack (kind, version, licence, source zip), so
/// `nr pack-info` never has to guess between the two plugins called `openrr-amd.asi`.
pub const RR_RECORD: &str = "OptiScaler/Licenses/RR-PLUGIN.txt";

fn write_rr_record(out: &Path, kind: RrKind, version: Option<&str>, zip: &Path) -> Result<()> {
    let text = format!(
        "RR plugin in this pack (written by kitbash nr assemble)\nkind: {}\nname: {}\nversion: {}\nlicence: {}\nproject: {}\nfrom: {} (sha256 {})\n",
        kind.key(),
        kind.label(),
        version.unwrap_or("unknown"),
        kind.licence(),
        kind.home(),
        zip.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default(),
        store::sha256_file(zip)?
    );
    std::fs::write(out.join(RR_RECORD), text)?;
    Ok(())
}

/// (kind, version) from a pack's [`RR_RECORD`]; None when there is none or it can't be read.
fn read_rr_record(dir: &Path) -> Option<(RrKind, Option<String>)> {
    let text = std::fs::read_to_string(dir.join(RR_RECORD)).ok()?;
    let field = |k: &str| text.lines().find_map(|l| l.strip_prefix(k)).map(|v| v.trim().to_string());
    let kind = match field("kind:")?.as_str() {
        "otterrr" => RrKind::Otterrr,
        "openrr-asi" => RrKind::OpenrrAsi,
        "openrr" => RrKind::Openrr,
        _ => return None,
    };
    Some((kind, field("version:").filter(|v| v != "unknown")))
}

pub const OTTERRR_ASI: &str = "OtterRR.asi";
pub const OPENRR_ASI: &str = "openrr-amd.asi";

/// The `nvngx_dlssd.dll` versions (first three parts) an RR plugin of this kind and version reads its weights from:
///
/// * OtterRR: 310.9.1 and 310.9.16 (its README, v2.0.1).
/// * OpenRR-ASI: as [`openrr_dlssd_versions`] says.
/// * upstream OpenRR's plugin: 310.9.1 and 310.9.16 (0.1.8); 0.2.0 added 310.7.128 and 310.9.0.
pub fn rr_dlssd_versions(kind: RrKind, version: Option<&str>) -> Vec<&'static str> {
    match kind {
        RrKind::Otterrr => vec!["310.9.1", "310.9.16"],
        RrKind::OpenrrAsi => openrr_dlssd_versions(version.or(Some(""))),
        RrKind::Openrr => match version.and_then(openrr_version) {
            Some((v, _)) if v.as_slice() >= &[0, 2][..] => vec!["310.7.128", "310.9.0", "310.9.1", "310.9.16"],
            _ => vec!["310.9.1", "310.9.16"],
        },
    }
}

/// Is FileVersion `got` ("310.9.16.0") one of `want` ("310.9.16")? The first three parts decide.
pub fn dlssd_version_ok(got: &str, want: &[&str]) -> bool {
    let three = |v: &str| -> Option<Vec<u32>> {
        let p: Vec<u32> = v.split('.').map(|x| x.trim().parse().ok()).collect::<Option<_>>()?;
        (p.len() >= 3).then(|| p[..3].to_vec())
    };
    three(got).is_some_and(|g| want.iter().any(|w| three(w).as_ref() == Some(&g)))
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

/// Helper scripts that download NVIDIA files, which OptiScaler v10 nightlies ship in `OptiScaler/`
/// (`Streamlined_fetcher_windows.bat` fetches NVIDIA's Streamline DLLs). kitbash keeps them out of packs:
/// NVIDIA files are always the user's own, and a Windows batch file does nothing in a Proton game folder.
pub fn is_nvidia_fetcher(name: &str) -> bool {
    name.to_ascii_lowercase().starts_with("streamlined_fetcher")
}

/// Is this a file no pack may carry: an NVIDIA runtime ([`is_nvidia_runtime`]) or a script that downloads NVIDIA
/// files ([`is_nvidia_fetcher`])? The one test for every download kitbash turns into a pack (GOverlay import,
/// `updates --fetch`, `nr assemble`).
pub fn is_nvidia_file(name: &str) -> bool {
    is_nvidia_runtime(name) || is_nvidia_fetcher(name)
}

/// Delete every [`is_nvidia_file`] under `dir`, at any depth; returns their paths relative to `dir`, sorted.
pub fn drop_nvidia_files(dir: &Path) -> Result<Vec<String>> {
    drop_files_where(dir, is_nvidia_file)
}

/// Delete every file under `dir` whose name `pred` matches, at any depth; returns their relative paths, sorted.
fn drop_files_where(dir: &Path, pred: fn(&str) -> bool) -> Result<Vec<String>> {
    let mut gone = Vec::new();
    if !dir.is_dir() {
        return Ok(gone);
    }
    for e in walkdir::WalkDir::new(dir).min_depth(1) {
        let e = e?;
        if e.file_type().is_file() && pred(&e.file_name().to_string_lossy()) {
            std::fs::remove_file(e.path())?;
            gone.push(e.path().strip_prefix(dir)?.to_string_lossy().to_string());
        }
    }
    gone.sort();
    Ok(gone)
}

/// Build the game-folder layout in `out` (must not exist). Returns notes for the user.
pub fn assemble(parts: &Parts, out: &Path) -> Result<Vec<String>> {
    ensure!(!out.exists(), "{} already exists", out.display());
    let name = out
        .file_name()
        .with_context(|| format!("--out {} names no folder; give the new folder's path, e.g. ~/packs/nr-otter", out.display()))?;
    let mut notes = Vec::new();
    // kitbash's own scratch folder beside the result; one that is already there is never touched
    let tmp = out.with_file_name(format!(".{}.kitbash-unpack-{}", name.to_string_lossy(), std::process::id()));
    ensure!(!tmp.exists(), "{} already exists (left by an interrupted run?); delete it and try again", tmp.display());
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
        if let Some(schema) = package_layout_schema(&pkg)? {
            ensure!(
                schema <= PACKAGE_LAYOUT_SCHEMA,
                "Mochi's package says layoutSchema {schema} in compat.json; this kitbash knows {PACKAGE_LAYOUT_SCHEMA}. Update kitbash, or use an older package"
            );
            notes.push(format!("DLSSNR-AMD package layout {schema} (compat.json)"));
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
        let gone = drop_nvidia_files(&out.join("OptiScaler"))?;
        if !gone.is_empty() {
            notes.push(format!("left out of the pack: {} (NVIDIA files, or scripts that download NVIDIA's Streamline DLLs; kitbash never fetches NVIDIA files)", gone.join(", ")));
        }
        if rel.join("Licenses").is_dir() {
            copy_tree(&rel.join("Licenses"), &out.join("OptiScaler/Licenses"))?;
        }
        copy_file(&pkg.join("optiscaler/OptiScaler_LICENSE.txt"), &out.join("OptiScaler/Licenses/OptiScaler_LICENSE.txt"))?;
        // 0.1.1: where the bundled OptiScaler's source is (GPL-3.0 source offer); only for Mochi's own build
        if parts.optiscaler.is_none() && pkg.join("optiscaler/OptiScaler_SOURCE.txt").is_file() {
            copy_file(&pkg.join("optiscaler/OptiScaler_SOURCE.txt"), &out.join("OptiScaler/Licenses/OptiScaler_SOURCE.txt"))?;
        }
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
        // the RR plugin: OtterRR, OpenRR-ASI or upstream OpenRR's own
        let rr = match &parts.openrr {
            Some(z) => Some(add_rr_plugin(z, &tmp.join("rr"), out, &mut notes)?),
            None => None,
        };
        if let Some(d) = &parts.dlssd {
            let data = std::fs::read(d)?;
            let want = match &rr {
                Some((kind, v)) => rr_dlssd_versions(*kind, v.as_deref()),
                None => vec!["310.9.1"],
            };
            let got = file_version(&data).unwrap_or_default();
            ensure!(
                dlssd_version_ok(&got, &want),
                "{} is nvngx_dlssd.dll {}; {}",
                d.display(),
                if got.is_empty() { "of unknown version" } else { &got },
                match &rr {
                    Some((kind, v)) => format!("{} {} reads its weights from {} only", kind.label(), v.as_deref().unwrap_or("(version unknown)"), want.join(" or ")),
                    None => format!("without --openrr kitbash takes only {}, the version every RR plugin reads", want.join(" or ")),
                }
            );
            match authenticode::check_bytes(&data)? {
                authenticode::SigStatus::Intact { organizations, .. } if organizations.iter().any(|o| o.contains("NVIDIA")) => {}
                _ => bail!("{} is not an intact NVIDIA-signed file", d.display()),
            }
            std::fs::write(out.join("nvngx_dlssd.dll"), data)?;
            notes.push(format!("nvngx_dlssd.dll {got} (NVIDIA public SDK) is in the pack: it replaces the game's own copy, which kitbash backs up"));
        }
        // NVIDIA downloader scripts from any input (the RR zip, the language pack, Mochi's own folders), at any
        // depth: left out. NVIDIA runtimes are refused below instead (the user's --dlssd is the one allowed).
        let late = drop_files_where(out, is_nvidia_fetcher)?;
        if !late.is_empty() {
            notes.push(format!("left out of the pack: {} (scripts that download NVIDIA's Streamline DLLs; kitbash never fetches NVIDIA files)", late.join(", ")));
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

/// `layoutSchema` from the package's `compat.json` (DLSSNR-AMD 0.1.1 and newer); None when the package has none.
fn package_layout_schema(pkg: &Path) -> Result<Option<u64>> {
    let text = match std::fs::read_to_string(pkg.join("compat.json")) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e).context("compat.json in Mochi's package can't be read"),
    };
    let v: serde_json::Value = serde_json::from_str(&text).context("compat.json in Mochi's package is not JSON")?;
    if let Some(c) = v["component"].as_str() {
        ensure!(c == "dlssnr", "compat.json in Mochi's package is for {c:?}, not dlssnr");
    }
    match &v["layoutSchema"] {
        serde_json::Value::Null => Ok(None),
        s => Ok(Some(s.as_u64().with_context(|| format!("compat.json in Mochi's package has layoutSchema {s}, not a whole number"))?)),
    }
}

/// Files at the top of an RR release zip that are its licence and notices: they go to `OptiScaler/Licenses/`
/// with the project's name in front, like OptiScaler's own.
fn is_notice_file(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    ["license", "licence", "copying", "notice", "third_party", "third-party", "theautomatic-permission", "mit-permission"].iter().any(|p| n.starts_with(p))
}

/// Check the files a release's own `SHA256SUMS.txt` lists (`HEX  path` or `HEX *path` lines; a line naming a file
/// outside the folder is refused). Every listed file must be there and match. Returns how many were checked.
fn verify_sums(root: &Path) -> Result<usize> {
    let text = match std::fs::read_to_string(root.join("SHA256SUMS.txt")) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(0),
        Err(e) => return Err(e).context("the RR zip's SHA256SUMS.txt can't be read as text; refusing"),
    };
    let mut n = 0;
    for l in text.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')) {
        let (hex, path) = l.split_once(char::is_whitespace).with_context(|| format!("SHA256SUMS.txt: unreadable line {l:?}"))?;
        let path = path.trim().trim_start_matches('*').replace('\\', "/");
        ensure!(hex.len() == 64 && hex.chars().all(|c| c.is_ascii_hexdigit()), "SHA256SUMS.txt: {hex:?} is not a SHA-256");
        ensure!(!path.starts_with('/') && !path.split('/').any(|c| c == ".."), "SHA256SUMS.txt lists {path}; refusing");
        let f = root.join(&path);
        ensure!(f.is_file(), "SHA256SUMS.txt lists {path}, which the zip does not have");
        ensure!(store::sha256_file(&f)?.eq_ignore_ascii_case(hex), "{path} does not match the zip's own SHA256SUMS.txt");
        n += 1;
    }
    Ok(n)
}

/// Unpack an RR plugin release zip into `tmp` and copy it into the pack `out` in the game-folder layout:
///
/// * OtterRR / OpenRR-ASI zips already have it (`OptiScaler/plugins/<plugin>.asi`, the data folder, the ini);
/// * upstream OpenRR's `openrr-amd-asi-*.zip` keeps the plugin in `plugins/` at the top: it goes to
///   `OptiScaler/plugins/` (OptiScaler's own plugins folder, `[Plugins] Path=auto`); its LICENSE and notices go to
///   `OptiScaler/Licenses/OpenRR_*`, and every file its `SHA256SUMS.txt` lists is checked first.
///
/// Nothing from NVIDIA may be in the zip, and nothing may overwrite a file already in the pack. Returns the kind and
/// the plugin's version.
fn add_rr_plugin(zip: &Path, tmp: &Path, out: &Path, notes: &mut Vec<String>) -> Result<(RrKind, Option<String>)> {
    bsdtar_x(zip, tmp)?;
    let has = |p: &str| tmp.join(p).is_file();
    let otter = has("OptiScaler/plugins/OtterRR.asi");
    let asi_old = has("OptiScaler/plugins/openrr-amd.asi");
    let asi_top = has("plugins/openrr-amd.asi");
    ensure!(
        [otter, asi_old, asi_top].iter().filter(|x| **x).count() == 1,
        "{} {}",
        zip.display(),
        if otter || asi_old || asi_top {
            "carries more than one RR plugin; refusing (OtterRR's README: remove openrr-amd.asi when moving to OtterRR)"
        } else {
            "is not an RR plugin release (no OptiScaler/plugins/OtterRR.asi, OptiScaler/plugins/openrr-amd.asi or plugins/openrr-amd.asi)"
        }
    );
    let plugin_src = if otter { "OptiScaler/plugins/OtterRR.asi" } else if asi_old { "OptiScaler/plugins/openrr-amd.asi" } else { "plugins/openrr-amd.asi" };
    let data = std::fs::read(tmp.join(plugin_src))?;
    let version = file_version(&data).or_else(|| {
        zip.file_name().map(|n| n.to_string_lossy().to_string()).and_then(|n| openrr_version(&n).map(|(v, p)| {
            let base = v.iter().map(u32::to_string).collect::<Vec<_>>().join(".");
            if p > 0 { format!("{base}plus{p}") } else { base }
        }))
    });
    // the zip's layout says whose it is: OptiScaler/plugins/ = TheAutomatic's, plugins/ at the top = upstream OpenRR's
    let kind = if otter {
        RrKind::Otterrr
    } else if asi_top {
        RrKind::Openrr
    } else {
        RrKind::OpenrrAsi
    };
    let checked = verify_sums(tmp)?;
    let (data_dir, ini) = kind.data();
    let licence_prefix = match kind {
        RrKind::Otterrr => "OtterRR",
        RrKind::OpenrrAsi => "OpenRR-ASI",
        RrKind::Openrr => "OpenRR",
    };
    let mut other = Vec::new();
    for e in walkdir::WalkDir::new(tmp).min_depth(1) {
        let e = e?;
        if !e.file_type().is_file() {
            continue;
        }
        let rel = e.path().strip_prefix(tmp)?.to_string_lossy().replace('\\', "/");
        let name = e.file_name().to_string_lossy().to_string();
        ensure!(!is_nvidia_runtime(&name), "{} carries {rel}; refusing", zip.display());
        let top = !rel.contains('/');
        let dest = if rel == "SHA256SUMS.txt" {
            continue;
        } else if let Some(r) = rel.strip_prefix("plugins/").filter(|_| asi_top) {
            format!("OptiScaler/plugins/{r}")
        } else if top && is_notice_file(&name) {
            format!("OptiScaler/Licenses/{licence_prefix}_{name}")
        } else if top && name != ini {
            other.push(rel.clone());
            rel
        } else {
            rel
        };
        ensure!(!out.join(&dest).exists(), "the RR plugin's {dest} would overwrite a file already in the pack");
        copy_file(e.path(), &out.join(&dest))?;
    }
    ensure!(out.join(data_dir).is_dir(), "{} has no {data_dir}/ folder: the plugin can't find its kernels without it", zip.display());
    let want = rr_dlssd_versions(kind, version.as_deref());
    notes.push(format!(
        "{} {}: Ray Reconstruction when the game asks for DLSS RR and has nvngx_dlssd.dll {} (your own copy; kitbash never ships it)",
        kind.label(),
        version.as_deref().unwrap_or("(version unknown)"),
        want.join(" or ")
    ));
    if checked > 0 {
        notes.push(format!("{checked} files of the RR zip match its own SHA256SUMS.txt"));
    } else if kind == RrKind::Openrr {
        notes.push("the RR zip has no SHA256SUMS.txt (OpenRR's releases ship one): its files were not checked against it".into());
    }
    if !other.is_empty() {
        other.sort();
        notes.push(format!("other files at the top of the RR zip, copied beside OptiScaler.dll: {}", other.join(", ")));
    }
    match kind {
        RrKind::Otterrr | RrKind::OpenrrAsi => {
            // OtterRR/OtterRR_NOTICE.txt, openrr-amd/OpenRR_NOTICE.txt (0.1.8 builds)
            let notice = std::fs::read_dir(out.join(data_dir))
                .into_iter()
                .flatten()
                .flatten()
                .map(|e| e.file_name().to_string_lossy().to_string())
                .find(|n| n.to_ascii_lowercase().ends_with("_notice.txt"))
                .map(|n| format!("{data_dir}/{n}"));
            notes.push(format!(
                "{} is PolyForm Noncommercial 1.0.0: personal, noncommercial use only; its required notices are in {}",
                kind.label(),
                notice.as_deref().unwrap_or("its release zip")
            ))
        }
        RrKind::Openrr => notes.push("OpenRR is GPL-3.0-or-later (0.1.8 and newer): its LICENSE is in OptiScaler/Licenses/".into()),
    }
    write_rr_record(out, kind, version.as_deref(), zip)?;
    Ok((kind, version))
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
    /// The pack carries Mochi's NR plugin (`OptiScaler/plugins/dlssnr-amd.asi`).
    pub nr: bool,
    /// The RR plugin the pack carries (`otterrr`, `openrr-asi`, `openrr`); None without one.
    pub rr: Option<RrKind>,
    /// The RR plugin's version (kept under its kitbash 0.2.0 name).
    pub openrr: Option<String>,
    /// The RR plugin's licence ([`RrKind::licence`]); None without one.
    pub rr_licence: Option<String>,
    pub dlssd: Option<String>,
    /// The dlssd versions (first three parts) this RR plugin reads (empty without one).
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

/// Warnings about the RR plugins in one plugins folder (`names` = the `.asi` file names there):
/// two RR plugins at once, and an RR plugin renamed to load late (OtterRR's README: never `*-loadlate.asi`).
pub fn rr_plugin_warnings(names: &[String]) -> Vec<String> {
    let is_rr = |n: &str| {
        let n = n.to_ascii_lowercase();
        n.starts_with("otterrr") || n.starts_with("openrr-amd")
    };
    let rr: Vec<&String> = names.iter().filter(|n| is_rr(n)).collect();
    let mut w = Vec::new();
    if rr.len() > 1 {
        w.push(format!(
            "more than one RR plugin ({}): only one may load. Moving to OtterRR, remove openrr-amd.asi, the openrr-amd/ folder and openrr-ngx-host.dll (OtterRR's README)",
            rr.iter().map(|s| s.as_str()).collect::<Vec<_>>().join(", ")
        ));
    }
    for n in rr.iter().filter(|n| n.to_ascii_lowercase().contains("-loadlate")) {
        w.push(format!("{n}: an RR plugin must not load late (rename it without -loadlate); it misses the device start-up"));
    }
    w
}

/// Read what an NR/RR pack folder carries: OptiScaler / RR plugin / dlssd versions, and for every network
/// its `dlssnr-amd.ini` offers whether the weights are there. Reads files only.
pub fn pack_info(dir: &Path) -> Result<PackInfo> {
    let plugins = dir.join("OptiScaler/plugins");
    let nr = plugins.join("dlssnr-amd.asi").is_file();
    let otter = plugins.join(OTTERRR_ASI);
    let openrr_amd = plugins.join(OPENRR_ASI);
    ensure!(
        dir.join("OptiScaler.dll").is_file() && (nr || otter.is_file() || openrr_amd.is_file()),
        "{} is not an NR/RR pack (no OptiScaler.dll with OptiScaler/plugins/dlssnr-amd.asi, {OTTERRR_ASI} or {OPENRR_ASI})",
        dir.display()
    );
    let ver = |p: &Path| std::fs::read(p).ok().and_then(|d| file_version(&d));
    let optiscaler = ver(&dir.join("OptiScaler.dll")).or_else(|| dir.join("OptiScaler.dll").is_file().then(|| "present (no version resource)".into()));
    let mut warnings = Vec::new();
    // what `nr assemble` recorded, when it matches the plugin that is there
    let record = read_rr_record(dir).filter(|(k, _)| plugins.join(k.plugin()).is_file());
    let (rr, openrr) = if otter.is_file() {
        (Some(RrKind::Otterrr), ver(&otter))
    } else if openrr_amd.is_file() {
        // both projects call the plugin openrr-amd.asi. Packs from kitbash 0.2.0 have no record: `nr assemble`
        // filed upstream OpenRR's licence and notices as OptiScaler/Licenses/OpenRR_* (OpenRR_LICENSE,
        // OpenRR_LICENSE.txt …), TheAutomatic's as OpenRR-ASI_* or not at all
        let upstream_files = std::fs::read_dir(dir.join("OptiScaler/Licenses"))
            .map(|rd| rd.flatten().any(|e| e.file_name().to_string_lossy().to_ascii_lowercase().starts_with("openrr_")))
            .unwrap_or(false);
        let kind = match record {
            Some((k, _)) => k,
            None if upstream_files => RrKind::Openrr,
            None => RrKind::OpenrrAsi,
        };
        (Some(kind), ver(&openrr_amd))
    } else {
        (None, None)
    };
    let openrr = rr.map(|k| {
        openrr
            .or_else(|| record.as_ref().filter(|(rk, _)| *rk == k).and_then(|(_, v)| v.clone()))
            .unwrap_or_else(|| "unknown".into())
    });
    let rr_licence = rr.map(|k| k.licence().to_string());
    let names: Vec<String> = std::fs::read_dir(&plugins)
        .map(|rd| rd.flatten().map(|e| e.file_name().to_string_lossy().to_string()).filter(|n| n.to_ascii_lowercase().ends_with(".asi")).collect())
        .unwrap_or_default();
    warnings.extend(rr_plugin_warnings(&names));
    if let Some(k) = rr {
        let (data_dir, _) = k.data();
        if !dir.join(data_dir).is_dir() {
            warnings.push(format!("{} without its {data_dir}/ folder: it can't load its kernels", k.plugin()));
        }
    }
    let opti_ini = std::fs::read_to_string(dir.join("OptiScaler.ini")).unwrap_or_default();
    let load = optiscaler::parse_ini(&opti_ini)
        .into_iter()
        .find(|k| k.section.eq_ignore_ascii_case("Plugins") && k.name.eq_ignore_ascii_case("LoadAsiPlugins"))
        .map(|k| k.value);
    if !load.as_deref().is_some_and(|v| v.eq_ignore_ascii_case("true")) {
        warnings.push(format!("OptiScaler.ini has [Plugins] LoadAsiPlugins={}: OptiScaler loads no plugin", load.as_deref().unwrap_or("(missing)")));
    }
    let dlssd = dir.join("nvngx_dlssd.dll").is_file().then(|| ver(&dir.join("nvngx_dlssd.dll")).unwrap_or_else(|| "unknown".into()));
    let ini = std::fs::read_to_string(dir.join("dlssnr-amd.ini")).unwrap_or_default();
    let (mut nets, start_model) = ini_networks(&ini);
    if nets.is_empty() && nr {
        nets = MODEL_FILES.iter().filter(|f| !f.contains("_INT4")).map(|f| f.trim_end_matches(".bin").to_string()).collect();
    }
    let networks: Vec<NetworkState> = nets.iter().map(|n| network_state(dir, n)).collect();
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
    let dlssd_ok_for_openrr: Vec<String> = rr.map(|k| rr_dlssd_versions(k, openrr.as_deref()).into_iter().map(String::from).collect()).unwrap_or_default();
    if let (Some(k), Some(d)) = (rr, &dlssd) {
        let want: Vec<&str> = dlssd_ok_for_openrr.iter().map(String::as_str).collect();
        if !dlssd_version_ok(d, &want) {
            warnings.push(format!("nvngx_dlssd.dll {d} is not one {} reads ({})", k.label(), want.join(", ")));
        }
    }
    Ok(PackInfo { dir: dir.to_path_buf(), optiscaler, nr, rr, openrr, rr_licence, dlssd, dlssd_ok_for_openrr, start_model, networks, warnings })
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
/// * `dlss-nr-rdna4/optiscaler/release/{OptiScaler.dll, OptiScaler.ini, OptiScaler/}` (`dlssnr-amd.asi` goes to
///   `optiscaler/asi/`)
/// * `dlss-nr-rdna4/optiscaler/asi/{dlssnr-amd.asi, nr_present_probe.exe}`, `optiscaler/vulkan-1.dll`
/// * `dlss-nr-rdna4/dlssnr-amd/` (shaders, levels, OPTIMIZED and INT4 weights; bgmod copies it whole)
/// * `dlss-nr-rdna4/ini/dlssnr-amd-optiscaler[-renodx].ini`
/// * `dlss-nr-rdna4/<FSR/XeSS loose files>` (copies from `OptiScaler/`)
/// * `dlss-nr-models/{CC_SMALL_FP8,CC_SILVER_AARDWOLD}.bin` (bgmod reads the two base models there)
/// * `EXPORT.txt`: what is where, SHA-256 of every file, and how to put it in place by hand.
///
/// NVIDIA DLLs, fakenvapi and `goverlay.vars` are never written. The RR plugin is left out (any kind): GOverlay 2.1's
/// bgmod copies `optiscaler/release/OptiScaler/` into games but none of an RR plugin's data folder or ini, so a plugin
/// in the export would load without its kernels. `out` must not exist (or be empty) and must not be inside GOverlay's
/// data folder: putting it in place is the user's step.
pub fn export_goverlay(pack: &Path, out: &Path, label: &str) -> Result<Vec<String>> {
    export_goverlay_to(pack, out, label, &goverlay_roots())
}

fn export_goverlay_to(pack: &Path, out: &Path, label: &str, forbidden: &[PathBuf]) -> Result<Vec<String>> {
    ensure!(!forbidden.iter().any(|g| is_under(out, g)), "{} is inside GOverlay's own folder; export somewhere else and copy it in by hand (see EXPORT.txt)", out.display());
    ensure!(!out.exists() || std::fs::read_dir(out)?.next().is_none(), "{} already exists and is not empty", out.display());
    let info = pack_info(pack)?;
    ensure!(info.nr, "{} has no NR plugin (dlssnr-amd.asi); GOverlay's DLSS-NR mode has nothing to take from it", pack.display());
    let rr_files: Vec<String> = ["OtterRR.asi", "openrr-amd.asi"].iter().map(|f| format!("OptiScaler/plugins/{f}").to_ascii_lowercase()).collect();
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
            if rr_files.contains(&r.to_string_lossy().to_ascii_lowercase()) || r == Path::new(RR_RECORD) {
                continue;
            }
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
        if let Some(k) = info.rr {
            notes.push(format!(
                "{} is not in the export: GOverlay's DLSS-NR mode (2.1) deploys no RR plugin data ({}/, {}); install the pack with kitbash instead, or add the plugin by hand as its README says",
                k.label(),
                k.data().0,
                k.data().1
            ));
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
            format!(
                "OptiScaler {} | RR plugin: {} | networks: {}",
                info.optiscaler.as_deref().unwrap_or("?"),
                info.rr.map(|k| format!("{} {} (not exported)", k.label(), info.openrr.as_deref().unwrap_or("?"))).unwrap_or_else(|| "none".into()),
                info.networks.iter().map(|n| format!("{}{}", n.name, if n.ready { "" } else { " (NO WEIGHTS)" })).collect::<Vec<_>>().join(", ")
            ),
            String::new(),
            "Put it in place BY HAND (kitbash never writes GOverlay's program or OptiScaler folders). Close GOverlay first: saving its".into(),
            "DLSS-NR page rewrites dlssnr-amd.ini, and its DLSS-NR reinstall would replace this. Then:".into(),
            "  G=~/.local/share/goverlay".into(),
            "  cp -a $G/dlss-nr-rdna4 $G/dlss-nr-rdna4.bak-$(date +%Y%m%d)   # and the same for $G/dlss-nr-models".into(),
            "  rm -rf $G/dlss-nr-rdna4/optiscaler $G/dlss-nr-rdna4/dlssnr-amd".into(),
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

/// "Mesa 26.2.8" -> (26, 2, 8); "Mesa 27.0.0-devel (git-…)" -> (27, 0, 0); a missing patch number is 0.
pub fn mesa_version3(driver_info: &str) -> Option<(u32, u32, u32)> {
    let v = driver_info.split("Mesa ").nth(1)?;
    let mut it = v.split(|c: char| !c.is_ascii_digit()).filter(|x| !x.is_empty());
    let (a, b) = (it.next()?.parse().ok()?, it.next()?.parse().ok()?);
    let c = v.split_whitespace().next().unwrap_or("").split('.').nth(2).and_then(|p| p.split(|c: char| !c.is_ascii_digit()).next()).and_then(|p| p.parse().ok()).unwrap_or(0);
    Some((a, b, c))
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
    let mv3 = mesa_version3(&info);
    for (need, label) in [
        ((26, 2, 0), "Mesa >= 26.2 (Vulkan NR)"),
        ((26, 2, 8), "Mesa >= 26.2.8 (OtterRR under Proton, per its README)"),
        ((26, 3, 0), "Mesa >= 26.3 (OpenRR-ASI 0.1.x and upstream OpenRR under Proton)"),
    ] {
        out.push(Check { ok: mv3.is_some_and(|v| v >= need), what: label.into(), detail: if info.is_empty() { "unknown".into() } else { info.clone() } });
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
    /// Problems kitbash can see: two RR plugins, an RR plugin set to load late, leftovers of OpenRR-ASI beside
    /// OtterRR, plugins that OptiScaler is not told to load.
    pub warnings: Vec<String>,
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
    let mut warnings = Vec::new();
    for sub in ["OptiScaler/plugins", "plugins"] {
        let names: Vec<String> = plugins.iter().filter(|p| p.path.parent() == Some(dir.join(sub).as_path())).map(|p| p.name.clone()).collect();
        warnings.extend(rr_plugin_warnings(&names));
    }
    let has_otter = plugins.iter().any(|p| p.name.eq_ignore_ascii_case(OTTERRR_ASI));
    if has_otter && (dir.join("openrr-ngx-host.dll").exists() || dir.join("openrr-amd").is_dir()) {
        warnings.push("OtterRR is here with OpenRR-ASI leftovers (openrr-amd/ or openrr-ngx-host.dll): OtterRR's README says to delete them".into());
    }
    if !plugins.is_empty() && load_asi.as_deref().is_some_and(|v| !v.eq_ignore_ascii_case("true")) {
        warnings.push(format!("[Plugins] LoadAsiPlugins={}: OptiScaler loads none of these (kitbash plugins GAME --load-on)", load_asi.as_deref().unwrap_or("")));
    }
    PluginState { load_asi, plugins, warnings }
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
            assert!(!crate::testutil::have_bsdtar("nrpack"), "bsdtar is installed but failed");
            return;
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
            assert!(!crate::testutil::have_bsdtar("nrpack"), "bsdtar is installed but failed");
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
        assert_eq!(openrr_dlssd_versions(None), vec!["310.9.1"]);
        assert_eq!(openrr_dlssd_versions(Some("0.1.7.1plus4")), vec!["310.9.1"]);
        assert_eq!(openrr_dlssd_versions(Some("0.1.7.1plus5")), vec!["310.9.1", "310.9.16"]);
        assert_eq!(openrr_dlssd_versions(Some("OpenRR-v0.1.7.1plus6-OptiScaler.zip")), vec!["310.9.1", "310.9.16"]);
        assert_eq!(openrr_dlssd_versions(Some("0.1.8")), vec!["310.9.1", "310.9.16"]);
        assert_eq!(openrr_dlssd_versions(Some("0.1.7")), vec!["310.9.1"]);
        // a version kitbash can't read: both, the caller says so
        assert_eq!(openrr_dlssd_versions(Some("weird")), vec!["310.9.1", "310.9.16"]);
        // the names OtterRR and upstream OpenRR give their zips
        assert_eq!(openrr_version("OtterRR-v2.0.1.zip"), Some((vec![2, 0, 1], 0)));
        assert_eq!(openrr_version("OtterRR-v1.0.3-OptiScaler.zip"), Some((vec![1, 0, 3], 0)));
        assert_eq!(openrr_version("OtterRR-v2.0.0-alpha-OptiScaler.zip"), Some((vec![2, 0, 0], 0)));
        assert_eq!(openrr_version("openrr-amd-asi-0.2.0.zip"), Some((vec![0, 2, 0], 0)));
        assert_eq!(openrr_version("OpenRR-v0.1.8plus2-OptiScaler.zip"), Some((vec![0, 1, 8], 2)));
    }

    #[test]
    fn each_rr_plugin_reads_its_own_dlssd_versions() {
        assert_eq!(rr_dlssd_versions(RrKind::Otterrr, Some("2.0.1")), vec!["310.9.1", "310.9.16"]);
        assert_eq!(rr_dlssd_versions(RrKind::Otterrr, None), vec!["310.9.1", "310.9.16"]);
        assert_eq!(rr_dlssd_versions(RrKind::OpenrrAsi, Some("0.1.7.1plus3")), vec!["310.9.1"]);
        assert_eq!(rr_dlssd_versions(RrKind::OpenrrAsi, Some("0.1.8plus2")), vec!["310.9.1", "310.9.16"]);
        assert_eq!(rr_dlssd_versions(RrKind::Openrr, Some("0.1.8")), vec!["310.9.1", "310.9.16"]);
        assert_eq!(rr_dlssd_versions(RrKind::Openrr, Some("0.2.0")), vec!["310.7.128", "310.9.0", "310.9.1", "310.9.16"]);
        assert_eq!(rr_dlssd_versions(RrKind::Openrr, None), vec!["310.9.1", "310.9.16"]);
        // the first three parts decide; the fourth (".0") does not
        assert!(dlssd_version_ok("310.9.16.0", &["310.9.1", "310.9.16"]));
        assert!(dlssd_version_ok("310.9.1.0", &["310.9.1"]));
        assert!(!dlssd_version_ok("310.9.10.0", &["310.9.1"]), "310.9.10 is not 310.9.1");
        assert!(!dlssd_version_ok("310.8.0.0", &["310.9.1", "310.9.16"]));
        assert!(!dlssd_version_ok("", &["310.9.1"]));
        assert!(!dlssd_version_ok("310.9", &["310.9.1"]));
        assert_eq!(mesa_version3("Mesa 26.2.8"), Some((26, 2, 8)));
        assert_eq!(mesa_version3("Mesa 27.0.0-devel (git-22c08cc53b)"), Some((27, 0, 0)));
        assert_eq!(mesa_version3("Mesa 26.3"), Some((26, 3, 0)));
        assert!(mesa_version3("Mesa 26.2.7").unwrap() < (26, 2, 8));
        assert_eq!(mesa_version3("AMD proprietary"), None);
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
    /// Zip the files `files` (relative path, contents) with bsdtar; None when bsdtar is not installed.
    fn zip_of(root: &Path, name: &str, files: &[(&str, &str)]) -> Option<PathBuf> {
        if !crate::testutil::have_bsdtar(name) {
            return None;
        }
        let src = root.join(format!("{name}.src"));
        for (p, s) in files {
            let f = src.join(p);
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            std::fs::write(f, s).unwrap();
        }
        let zip = root.join(name);
        let st = Command::new("bsdtar").arg("-a").arg("-cf").arg(&zip).arg("-C").arg(&src).arg(".").status();
        st.is_ok_and(|s| s.success()).then_some(zip)
    }

    /// DLSSNR-AMD 0.1.1-alpha-hotfix: no top folder, `compat.json`, `OptiScaler_SOURCE.txt`, a performance tier.
    fn fake_mochi_011(root: &Path) -> PathBuf {
        let pkg = root.join("pkg011");
        let w = |p: &str, s: &str| {
            let f = pkg.join(p);
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            std::fs::write(f, s).unwrap();
        };
        w("compat.json", r#"{"component":"dlssnr","layoutSchema":1}"#);
        w("README.txt", "r");
        w("install.sh", "#!/bin/sh\n");
        w("lumenite.py", "py");
        w("model-tools/x.py", "py");
        w("reshade/a.fx", "fx");
        w("vulkan/x.json", "{}");
        w("optiscaler/release/OptiScaler.dll", "opti-1127");
        w("optiscaler/release/OptiScaler.ini", "[Menu]\nFGShortcutKey=auto\n[Plugins]\nLoadAsiPlugins=auto\n");
        w("optiscaler/release/OptiScaler/libxess.dll", "x");
        w("optiscaler/release/OptiScaler/amd_fidelityfx_upscaler_dx12.dll", "ffx");
        w("optiscaler/release/OptiScaler/plugins/.keep", "");
        w("optiscaler/release/OptiScaler/Streamlined_fetcher_windows.bat", "@echo off");
        w("optiscaler/release/OptiScaler/tools/Streamlined_fetcher_linux.sh", "#!/bin/sh");
        w("optiscaler/OptiScaler_LICENSE.txt", "gpl");
        w("optiscaler/OptiScaler_SOURCE.txt", "source offer");
        w("optiscaler/asi/dlssnr-amd.asi", "asi");
        w("optiscaler/asi/nr_present_probe.exe", "probe");
        w("optiscaler/asi/DearImGui-LICENSE.txt", "mit");
        w("optiscaler/asi/Inter-LICENSE.txt", "ofl");
        w("dlssnr-amd/shaders/a.spv", "spv");
        w("dlssnr-amd/shaders/frame-reuse/r.spv", "spv");
        w("dlssnr-amd/CC_SMALL_FP8_OPTIMIZED-performance/shaders/p.spv", "spv");
        w("dlssnr-amd/lang/English.txt", "en");
        w("CC_SMALL_FP8_OPTIMIZED/delta_weights.py", "py");
        w("CC_SILVER_AARDWOLD_OPTIMIZED/delta_weights.py", "py");
        w("int4/dlssnr-amd/int4/layer/VkLayer_dlssnr_int4.json", "{}");
        w("ini/dlssnr-amd-optiscaler-renodx.ini", "[Network]\nModel = CC_SMALL_FP8\n; CC_SMALL_FP8 = a\n; CC_SILVER_AARDWOLD = b\n[RenoDX]\n");
        w("ini/dlssnr-amd-optiscaler.ini", "[Network]\nModel = CC_SMALL_FP8\n");
        w("ini/dlssnr-amd-addon.ini", "[Network]\n");
        pkg
    }

    /// OtterRR v2.0.1's zip layout, with stand-in files.
    const OTTERRR_ZIP: &[(&str, &str)] = &[
        ("OptiScaler/plugins/OtterRR.asi", "otter"),
        ("OtterRR.ini", "[OtterRR]\n"),
        ("OtterRR/aco/gfx1201/k.bin", "k"),
        ("OtterRR/shaders/s.spv", "s"),
        ("OtterRR/patches/Balanced.json", "{}"),
        ("OtterRR/OtterRR_LICENSE.txt", "PolyForm Noncommercial License 1.0.0"),
        ("OtterRR/OtterRR_NOTICE.txt", "Required Notice: Copyright TheAutomatic"),
    ];

    /// A sums file that is there but not text, and a layoutSchema that is not a number, are errors, not "none".
    #[test]
    fn unreadable_sums_and_odd_layout_schema_are_errors() {
        let d = tempfile::tempdir().unwrap();
        assert_eq!(verify_sums(d.path()).unwrap(), 0, "no file: nothing to check");
        std::fs::write(d.path().join("SHA256SUMS.txt"), [0xffu8, 0xfe, 0x00, 0x41]).unwrap();
        assert!(format!("{:#}", verify_sums(d.path()).unwrap_err()).contains("can't be read as text"));
        assert_eq!(package_layout_schema(d.path()).unwrap(), None, "no compat.json");
        std::fs::write(d.path().join("compat.json"), r#"{"component":"dlssnr"}"#).unwrap();
        assert_eq!(package_layout_schema(d.path()).unwrap(), None);
        std::fs::write(d.path().join("compat.json"), r#"{"component":"dlssnr","layoutSchema":1}"#).unwrap();
        assert_eq!(package_layout_schema(d.path()).unwrap(), Some(1));
        for odd in [r#""1""#, "1.5", "-1"] {
            std::fs::write(d.path().join("compat.json"), format!(r#"{{"component":"dlssnr","layoutSchema":{odd}}}"#)).unwrap();
            assert!(format!("{:#}", package_layout_schema(d.path()).unwrap_err()).contains("not a whole number"), "{odd}");
        }
    }

    /// Downloader scripts outside OptiScaler's own tree (in the RR zip, at its top, in Mochi's data folder) are left
    /// out of the pack too.
    #[test]
    fn assemble_drops_nvidia_downloaders_from_every_input() {
        let d = tempfile::tempdir().unwrap();
        let pkg = fake_mochi_011(d.path());
        std::fs::create_dir_all(pkg.join("dlssnr-amd/tools")).unwrap();
        std::fs::write(pkg.join("dlssnr-amd/tools/Streamlined_fetcher_linux.sh"), "#!/bin/sh").unwrap();
        let mut files = OTTERRR_ZIP.to_vec();
        files.push(("OptiScaler/Streamlined_fetcher_windows.bat", "@echo off"));
        files.push(("Streamlined_fetcher_top.bat", "@echo off"));
        let Some(zip) = zip_of(d.path(), "OtterRR-v2.0.1.zip", &files) else { return };
        let out = d.path().join("out");
        let notes = assemble(&Parts { mochi: pkg, openrr: Some(zip), ..Default::default() }, &out).unwrap();
        let left: Vec<String> = walkdir::WalkDir::new(&out)
            .into_iter()
            .flatten()
            .filter(|e| is_nvidia_fetcher(&e.file_name().to_string_lossy()))
            .map(|e| e.path().display().to_string())
            .collect();
        assert!(left.is_empty(), "{left:?}");
        let n = notes.iter().filter(|n| n.starts_with("left out of the pack")).cloned().collect::<Vec<_>>().join(" | ");
        for f in ["dlssnr-amd/tools/Streamlined_fetcher_linux.sh", "OptiScaler/Streamlined_fetcher_windows.bat", "Streamlined_fetcher_top.bat"] {
            assert!(n.contains(f), "{f} not reported: {n}");
        }
        assert!(out.join("OptiScaler/plugins/OtterRR.asi").is_file());
    }

    #[test]
    fn assemble_takes_the_011_package_and_otterrr() {
        let d = tempfile::tempdir().unwrap();
        let pkg = fake_mochi_011(d.path());
        let Some(zip) = zip_of(d.path(), "OtterRR-v2.0.1.zip", OTTERRR_ZIP) else { return };
        let out = d.path().join("out");
        let parts = Parts { mochi: pkg.clone(), openrr: Some(zip), ..Default::default() };
        let notes = assemble(&parts, &out).unwrap();
        for f in [
            "OptiScaler.dll",
            "OptiScaler/plugins/dlssnr-amd.asi",
            "OptiScaler/plugins/OtterRR.asi",
            "OptiScaler/Licenses/OptiScaler_LICENSE.txt",
            "OptiScaler/Licenses/OptiScaler_SOURCE.txt",
            "OtterRR/OtterRR_NOTICE.txt",
            "OtterRR/patches/Balanced.json",
            "OtterRR.ini",
            "dlssnr-amd/shaders/frame-reuse/r.spv",
            "dlssnr-amd/CC_SMALL_FP8_OPTIMIZED-performance/shaders/p.spv",
        ] {
            assert!(out.join(f).is_file(), "missing {f}");
        }
        assert!(!out.join("compat.json").exists(), "the package's compat.json is not a game file");
        assert!(!out.join("OptiScaler/Streamlined_fetcher_windows.bat").exists(), "no NVIDIA downloader in the pack");
        assert!(!out.join("OptiScaler/tools/Streamlined_fetcher_linux.sh").exists(), "not one folder deeper either");
        assert!(notes.iter().any(|n| n.contains("tools/Streamlined_fetcher_linux.sh")), "{notes:?}");
        assert!(notes.iter().any(|n| n.contains("Streamlined_fetcher_windows.bat")), "{notes:?}");
        assert!(!notes.iter().any(|n| n.contains("does not know")), "0.1.1 has no unknown entries: {notes:?}");
        assert!(notes.iter().any(|n| n.contains("layout 1")), "{notes:?}");
        assert!(notes.iter().any(|n| n.starts_with("OtterRR 2.0.1") && n.contains("310.9.1 or 310.9.16")), "{notes:?}");
        assert!(notes.iter().any(|n| n.contains("PolyForm Noncommercial")));
        let info = pack_info(&out).unwrap();
        assert_eq!(info.rr, Some(RrKind::Otterrr));
        assert!(info.rr_licence.as_deref().unwrap().starts_with("PolyForm-Noncommercial-1.0.0"));
        assert!(std::fs::read_to_string(out.join(RR_RECORD)).unwrap().contains("kind: otterrr\n"));
        assert!(info.nr);
        assert_eq!(info.dlssd_ok_for_openrr, vec!["310.9.1", "310.9.16"]);
        assert!(info.warnings.iter().all(|w| !w.contains("RR plugin")), "{:?}", info.warnings);
        let st = plugins_in(&out);
        assert_eq!(st.plugins.len(), 2);
        assert!(st.warnings.is_empty(), "{:?}", st.warnings);
        // OpenRR-ASI's leftovers beside OtterRR are pointed out
        std::fs::write(out.join("OptiScaler/plugins/openrr-amd.asi"), "old").unwrap();
        std::fs::write(out.join("openrr-ngx-host.dll"), "old").unwrap();
        let st = plugins_in(&out);
        assert!(st.warnings.iter().any(|w| w.contains("more than one RR plugin")), "{:?}", st.warnings);
        assert!(st.warnings.iter().any(|w| w.contains("leftovers")), "{:?}", st.warnings);
        assert!(pack_info(&out).unwrap().warnings.iter().any(|w| w.contains("more than one RR plugin")));
        // and so is an RR plugin set to load late
        std::fs::remove_file(out.join("OptiScaler/plugins/openrr-amd.asi")).unwrap();
        std::fs::rename(out.join("OptiScaler/plugins/OtterRR.asi"), out.join("OptiScaler/plugins/OtterRR-loadlate.asi")).unwrap();
        assert!(plugins_in(&out).warnings.iter().any(|w| w.contains("must not load late")));
        // GOverlay export leaves OtterRR out
        std::fs::rename(out.join("OptiScaler/plugins/OtterRR-loadlate.asi"), out.join("OptiScaler/plugins/OtterRR.asi")).unwrap();
        let gov = d.path().join("gov");
        std::fs::create_dir_all(&gov).unwrap();
        let ex = d.path().join("export");
        let n = export_goverlay_to(&out, &ex, "t", std::slice::from_ref(&gov)).unwrap();
        assert!(n.iter().any(|x| x.starts_with("OtterRR is not in the export")), "{n:?}");
        assert!(walkdir::WalkDir::new(&ex).into_iter().flatten().all(|e| !e.file_name().to_string_lossy().to_lowercase().contains("otterrr")));
        assert!(walkdir::WalkDir::new(&ex).into_iter().flatten().all(|e| e.file_name() != "RR-PLUGIN.txt"), "the RR record stays with the plugin");
    }

    /// The RR plugin's kind in a pack folder: kitbash's record decides; without one (packs from kitbash 0.2.0),
    /// upstream OpenRR's licence files (`OpenRR_LICENSE`, `OpenRR_LICENSE.txt`, `OpenRR_COPYING` …) mark its
    /// plugin, anything else is OpenRR-ASI. Each kind gets its own dlssd list and licence. No bsdtar needed.
    #[test]
    fn pack_info_reads_the_rr_kind_from_record_or_licence_names() {
        let d = tempfile::tempdir().unwrap();
        let pack = |name: &str, extra: &[(&str, &str)]| {
            let p = d.path().join(name);
            let mut files = vec![
                ("OptiScaler.dll", "o"),
                ("OptiScaler.ini", "[Plugins]\nLoadAsiPlugins=true\n"),
                ("OptiScaler/plugins/openrr-amd.asi", "rr"),
                ("openrr-amd/shaders/a.spv", "s"),
            ];
            files.extend_from_slice(extra);
            for (f, c) in files {
                std::fs::create_dir_all(p.join(f).parent().unwrap()).unwrap();
                std::fs::write(p.join(f), c).unwrap();
            }
            pack_info(&p).unwrap()
        };
        for lic in ["OpenRR_LICENSE", "OpenRR_LICENSE.txt", "OpenRR_COPYING", "openrr_license.md"] {
            let i = pack(lic, &[(&format!("OptiScaler/Licenses/{lic}"), "gpl")]);
            assert_eq!(i.rr, Some(RrKind::Openrr), "{lic}");
            assert_eq!(i.rr_licence.as_deref(), Some("GPL-3.0-or-later"));
        }
        for (name, lic) in [("asi-none", None), ("asi-own", Some("OptiScaler/Licenses/OpenRR-ASI_LICENSE"))] {
            let extra: Vec<(&str, &str)> = lic.map(|l| (l, "polyform")).into_iter().collect();
            let i = pack(name, &extra);
            assert_eq!(i.rr, Some(RrKind::OpenrrAsi), "{name}");
            assert!(i.rr_licence.as_deref().unwrap().starts_with("PolyForm-Noncommercial-1.0.0"));
        }
        // the record wins and carries the version; 0.2.0 reads 310.7.128 too
        let rec = "kind: openrr\nversion: 0.2.0\n";
        let i = pack("rec", &[(RR_RECORD, rec)]);
        assert_eq!((i.rr, i.openrr.as_deref()), (Some(RrKind::Openrr), Some("0.2.0")));
        assert_eq!(i.dlssd_ok_for_openrr, vec!["310.7.128", "310.9.0", "310.9.1", "310.9.16"]);
        // a record for a plugin that is not there is ignored
        let i = pack("stale", &[(RR_RECORD, "kind: otterrr\nversion: 2.0.1\n")]);
        assert_eq!((i.rr, i.openrr.as_deref()), (Some(RrKind::OpenrrAsi), Some("unknown")));
    }

    /// `nr assemble --mochi` with a hostile tar: a symlink, or a `../` name, is refused and nothing is left.
    #[test]
    fn assemble_refuses_hostile_mochi_tars() {
        if !crate::testutil::have_bsdtar("assemble_refuses_hostile_mochi_tars") {
            return;
        }
        let d = tempfile::tempdir().unwrap();
        let pkg = fake_mochi_011(d.path());
        std::os::unix::fs::symlink("/etc", pkg.join("etc-link")).unwrap();
        let tgz = d.path().join("link.tar.gz");
        assert!(Command::new("bsdtar").arg("-czf").arg(&tgz).arg("-C").arg(&pkg).arg(".").status().unwrap().success());
        let out = d.path().join("o-link");
        let e = assemble(&Parts { mochi: tgz, ..Default::default() }, &out).unwrap_err();
        assert!(format!("{e:#}").contains("symlink"), "{e:#}");
        assert!(!out.exists(), "nothing left behind");
        assert_eq!(std::fs::read_dir(d.path()).unwrap().flatten().filter(|e| e.file_name().to_string_lossy().contains("kitbash-unpack")).count(), 0);
        std::fs::remove_file(pkg.join("etc-link")).unwrap();
        let tgz = d.path().join("dotdot.tar.gz");
        let st = Command::new("bsdtar").arg("-czf").arg(&tgz).args(["-P", "-s", ",^\\./README.txt$,../escaped.txt,"]).arg("-C").arg(&pkg).arg(".").status().unwrap();
        assert!(st.success());
        assert!(assemble(&Parts { mochi: tgz, ..Default::default() }, &d.path().join("o-dd")).is_err());
        assert!(!d.path().join("escaped.txt").exists());
    }

    /// `--dlssd` takes only a file whose version the RR plugin reads; anything else is refused before the
    /// signature is even looked at, and nothing is left behind.
    #[test]
    fn assemble_dlssd_gate_refuses_an_unknown_file() {
        let d = tempfile::tempdir().unwrap();
        let pkg = fake_mochi_011(d.path());
        let fake = d.path().join("nvngx_dlssd.dll");
        std::fs::write(&fake, "not a DLL").unwrap();
        let out = d.path().join("o");
        let e = assemble(&Parts { mochi: pkg, dlssd: Some(fake), ..Default::default() }, &out).unwrap_err();
        assert!(format!("{e:#}").contains("of unknown version"), "{e:#}");
        assert!(format!("{e:#}").contains("310.9.1"), "{e:#}");
        assert!(!out.exists());
    }

    /// `--out` must name a new folder; a sibling `.<name>.unpack` folder (not kitbash's) is left alone.
    #[test]
    fn assemble_out_must_name_a_folder_and_leaves_siblings_alone() {
        let d = tempfile::tempdir().unwrap();
        let pkg = fake_mochi_011(d.path());
        let e = assemble(&Parts { mochi: pkg.clone(), ..Default::default() }, &d.path().join("missing/..")).unwrap_err();
        assert!(format!("{e:#}").contains("names no folder"), "{e:#}");
        let sibling = d.path().join(".nr.unpack");
        std::fs::create_dir_all(&sibling).unwrap();
        std::fs::write(sibling.join("mine.txt"), "the user's").unwrap();
        assemble(&Parts { mochi: pkg, ..Default::default() }, &d.path().join("nr")).unwrap();
        assert_eq!(std::fs::read_to_string(sibling.join("mine.txt")).unwrap(), "the user's");
    }

    #[test]
    fn assemble_refuses_a_newer_package_layout_and_two_rr_plugins() {
        let d = tempfile::tempdir().unwrap();
        let pkg = fake_mochi_011(d.path());
        std::fs::write(pkg.join("compat.json"), r#"{"component":"dlssnr","layoutSchema":2}"#).unwrap();
        let e = assemble(&Parts { mochi: pkg.clone(), ..Default::default() }, &d.path().join("o1")).unwrap_err();
        assert!(format!("{e:#}").contains("layoutSchema 2"), "{e:#}");
        std::fs::write(pkg.join("compat.json"), r#"{"component":"something-else","layoutSchema":1}"#).unwrap();
        assert!(assemble(&Parts { mochi: pkg.clone(), ..Default::default() }, &d.path().join("o2")).is_err());
        std::fs::write(pkg.join("compat.json"), r#"{"component":"dlssnr","layoutSchema":1}"#).unwrap();
        // a zip with both OtterRR and OpenRR-ASI's plugin
        let mut both = OTTERRR_ZIP.to_vec();
        both.push(("OptiScaler/plugins/openrr-amd.asi", "rr"));
        let Some(zip) = zip_of(d.path(), "both.zip", &both) else { return };
        let e = assemble(&Parts { mochi: pkg.clone(), openrr: Some(zip), ..Default::default() }, &d.path().join("o3")).unwrap_err();
        assert!(format!("{e:#}").contains("more than one RR plugin"), "{e:#}");
        // a zip that is no RR plugin at all
        let zip = zip_of(d.path(), "other.zip", &[("readme.txt", "hi")]).unwrap();
        let e = assemble(&Parts { mochi: pkg.clone(), openrr: Some(zip), ..Default::default() }, &d.path().join("o4")).unwrap_err();
        assert!(format!("{e:#}").contains("not an RR plugin release"), "{e:#}");
        // an OtterRR zip without its data folder
        let zip = zip_of(d.path(), "bare.zip", &[("OptiScaler/plugins/OtterRR.asi", "o"), ("OtterRR.ini", "i")]).unwrap();
        let e = assemble(&Parts { mochi: pkg, openrr: Some(zip), ..Default::default() }, &d.path().join("o5")).unwrap_err();
        assert!(format!("{e:#}").contains("no OtterRR/ folder"), "{e:#}");
    }

    #[test]
    fn assemble_maps_upstream_openrrs_plugin_zip_and_checks_its_sums() {
        let d = tempfile::tempdir().unwrap();
        let pkg = fake_mochi_011(d.path());
        let sha = |s: &str| {
            use sha2::Digest;
            hex::encode(sha2::Sha256::digest(s.as_bytes()))
        };
        let sums = format!("{}  plugins/openrr-amd.asi\n{}  openrr-amd/shaders/a.spv\n", sha("rr"), sha("spv"));
        let files = [
            ("plugins/openrr-amd.asi", "rr"),
            ("openrr-amd.ini", "[OpenRR]\n"),
            ("openrr-amd/shaders/a.spv", "spv"),
            ("LICENSE", "GPL-3.0-or-later"),
            ("THIRD_PARTY.md", "t"),
            ("THEAUTOMATIC-PERMISSION.md", "p"),
            ("SHA256SUMS.txt", sums.as_str()),
        ];
        let Some(zip) = zip_of(d.path(), "openrr-amd-asi-0.2.0.zip", &files) else { return };
        let out = d.path().join("out");
        let notes = assemble(&Parts { mochi: pkg.clone(), openrr: Some(zip), ..Default::default() }, &out).unwrap();
        for f in [
            "OptiScaler/plugins/openrr-amd.asi",
            "openrr-amd/shaders/a.spv",
            "openrr-amd.ini",
            "OptiScaler/Licenses/OpenRR_LICENSE",
            "OptiScaler/Licenses/OpenRR_THIRD_PARTY.md",
            "OptiScaler/Licenses/OpenRR_THEAUTOMATIC-PERMISSION.md",
        ] {
            assert!(out.join(f).is_file(), "missing {f}");
        }
        assert!(!out.join("plugins").exists() && !out.join("LICENSE").exists() && !out.join("SHA256SUMS.txt").exists());
        assert!(notes.iter().any(|n| n.starts_with("OpenRR (upstream plugin) 0.2.0") && n.contains("310.7.128")), "{notes:?}");
        assert!(notes.iter().any(|n| n.contains("2 files of the RR zip match")), "{notes:?}");
        assert!(notes.iter().any(|n| n.contains("GPL-3.0-or-later")));
        let info = pack_info(&out).unwrap();
        assert_eq!(info.rr, Some(RrKind::Openrr));
        assert_eq!(info.openrr.as_deref(), Some("0.2.0"), "the version from kitbash's record (the stand-in has no version resource)");
        assert_eq!(info.rr_licence.as_deref(), Some("GPL-3.0-or-later"));
        assert!(info.dlssd_ok_for_openrr.contains(&"310.7.128".to_string()), "{:?}", info.dlssd_ok_for_openrr);
        let rec = std::fs::read_to_string(out.join(RR_RECORD)).unwrap();
        assert!(rec.contains("kind: openrr\n") && rec.contains("from: openrr-amd-asi-0.2.0.zip (sha256 "), "{rec}");
        // a licence file named LICENSE.txt: assemble and pack-info still agree, also without the record
        let mut txt = files.to_vec();
        txt[3] = ("LICENSE.txt", "GPL-3.0-or-later");
        let zip = zip_of(d.path(), "openrr-amd-asi-0.2.0b.zip", &txt).unwrap();
        let out_txt = d.path().join("out-txt");
        let n = assemble(&Parts { mochi: pkg.clone(), openrr: Some(zip), ..Default::default() }, &out_txt).unwrap();
        assert!(n.iter().any(|n| n.starts_with("OpenRR (upstream plugin)")), "{n:?}");
        assert!(out_txt.join("OptiScaler/Licenses/OpenRR_LICENSE.txt").is_file());
        assert_eq!(pack_info(&out_txt).unwrap().rr, Some(RrKind::Openrr));
        std::fs::remove_file(out_txt.join(RR_RECORD)).unwrap();
        assert_eq!(pack_info(&out_txt).unwrap().rr, Some(RrKind::Openrr), "a kitbash 0.2.0 pack: OpenRR_LICENSE.txt");
        // a file that does not match the zip's own SHA256SUMS.txt is refused
        let mut bad = files.to_vec();
        bad[2] = ("openrr-amd/shaders/a.spv", "tampered");
        let zip = zip_of(d.path(), "openrr-amd-asi-0.2.1.zip", &bad).unwrap();
        let e = assemble(&Parts { mochi: pkg.clone(), openrr: Some(zip), ..Default::default() }, &d.path().join("o2")).unwrap_err();
        assert!(format!("{e:#}").contains("does not match the zip's own SHA256SUMS.txt"), "{e:#}");
        // and so is a sums line that leaves the folder
        let mut esc = files.to_vec();
        let evil = format!("{}  ../outside\n", sha("x"));
        esc[6] = ("SHA256SUMS.txt", evil.as_str());
        let zip = zip_of(d.path(), "openrr-amd-asi-0.2.2.zip", &esc).unwrap();
        assert!(assemble(&Parts { mochi: pkg, openrr: Some(zip), ..Default::default() }, &d.path().join("o3")).is_err());
    }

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
            assert!(!crate::testutil::have_bsdtar("nrpack"), "bsdtar is installed but failed");
            return;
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
            "optiscaler/asi/dlssnr-amd.asi",
            "optiscaler/asi/nr_present_probe.exe",
            "optiscaler/vulkan-1.dll",
            "dlssnr-amd/CC_SMALL_FP8_OPTIMIZED.bin",
            "dlssnr-amd/shaders/a.spv",
            "ini/dlssnr-amd-optiscaler-renodx.ini",
            "libxess.dll",
        ] {
            assert!(r.join(f).is_file(), "missing {f}");
        }
        assert!(!r.join("optiscaler/release/OptiScaler/plugins/dlssnr-amd.asi").exists(), "NR plugin goes to optiscaler/asi/");
        // the RR plugin stays out: GOverlay 2.1 deploys none of its data
        assert!(!r.join("optiscaler/release/OptiScaler/plugins/openrr-amd.asi").exists());
        assert!(!r.join("openrr-shared").exists() && !r.join("openrr-amd").exists());
        assert!(out.join("dlss-nr-models/CC_SMALL_FP8.bin").is_file() && out.join("dlss-nr-models/CC_SILVER_AARDWOLD.bin").is_file());
        assert!(!r.join("dlssnr-amd/CC_SMALL_FP8.bin").exists(), "base models go to dlss-nr-models/");
        assert!(walkdir::WalkDir::new(&out).into_iter().flatten().all(|e| !e.file_name().to_string_lossy().starts_with("nvngx")), "no NVIDIA DLLs");
        let txt = std::fs::read_to_string(out.join("EXPORT.txt")).unwrap();
        assert!(txt.contains("dlss-nr-rdna4/optiscaler/asi/dlssnr-amd.asi") && txt.contains("BY HAND"));
        assert!(txt.contains("RR plugin: OpenRR-ASI unknown (not exported)"), "EXPORT.txt says the RR plugin was left out");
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
