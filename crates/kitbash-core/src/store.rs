// kitbash is Copyright (C) 2026 by Eugene Flanagin. Licensed under the MIT License.
//! Central versioned pack store. One copy of each mod version lives in
//! `store/<id>/<version>/`; `registry.json` records the active version and its
//! ABI, so installed games can be re-synced (or refused) when it changes.

use crate::{log, paths};
use anyhow::{bail, ensure, Context, Result};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct PackFile {
    /// Path inside the pack version dir.
    pub src: String,
    /// Path relative to the game's target dir (exe dir). Lets a pack rename,
    /// e.g. `OptiScaler.dll` -> `dxgi.dll`.
    pub dest: String,
    pub sha256: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Pack {
    pub id: String,
    pub name: String,
    pub version: String,
    /// Bump when the on-disk layout/config format changes incompatibly.
    pub abi: u32,
    pub files: Vec<PackFile>,
    /// Wine DLL names that need `n,b` so Proton loads the local copy.
    pub dll_overrides: Vec<String>,
    #[serde(default)]
    pub notes: String,
    /// The loader file (by dest or src name) that may be installed under any
    /// proxy DLL name; see `proxy`.
    #[serde(default)]
    pub proxy: Option<String>,
}

impl Pack {
    pub fn dir(&self) -> PathBuf {
        paths::store_dir().join(&self.id).join(&self.version)
    }
    pub fn launch_options(&self) -> String {
        if self.dll_overrides.is_empty() {
            return "%command%".into();
        }
        let o: Vec<String> = self.dll_overrides.iter().map(|d| format!("{d}=n,b")).collect();
        format!("WINEDLLOVERRIDES=\"{}\" %command%", o.join(";"))
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct RegEntry {
    pub active: String,
    pub abi: u32,
    pub path: PathBuf,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Registry {
    pub packs: BTreeMap<String, RegEntry>,
}

fn registry_path() -> PathBuf {
    paths::store_dir().join("registry.json")
}

/// The registry of active versions. A missing file is an empty registry; a
/// file that can't be read or parsed is an error, never silently "empty" (that
/// would make every pack look inactive and the next write would lose them all).
pub fn registry() -> Result<Registry> {
    let p = registry_path();
    match std::fs::read_to_string(&p) {
        Ok(t) => serde_json::from_str(&t).with_context(|| {
            format!("{} is damaged; fix or remove it (each pack's versions are still in the store; activate them again)", p.display())
        }),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Registry::default()),
        Err(e) => Err(e).with_context(|| format!("reading {}", p.display())),
    }
}

fn save_registry(r: &Registry) -> Result<()> {
    std::fs::create_dir_all(paths::store_dir())?;
    let tmp = registry_path().with_extension("json.tmp");
    std::fs::write(&tmp, serde_json::to_string_pretty(r)?)?;
    std::fs::rename(tmp, registry_path())?;
    Ok(())
}

pub fn sha256_file(p: &Path) -> Result<String> {
    let mut f = std::fs::File::open(p).with_context(|| format!("open {}", p.display()))?;
    let mut h = Sha256::new();
    std::io::copy(&mut f, &mut h)?;
    Ok(hex::encode(h.finalize()))
}

/// A pack id or version kitbash accepts: `[A-Za-z0-9._-]`, not `.` or `..` (it becomes a folder name).
pub fn valid_id(s: &str) -> bool {
    !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c)) && s != "." && s != ".."
}

pub struct ImportOpts {
    pub id: String,
    pub name: Option<String>,
    pub version: String,
    pub abi: u32,
    pub dll_overrides: Vec<String>,
    /// `src=dest` renames applied while importing.
    pub renames: BTreeMap<String, String>,
    pub notes: String,
    pub proxy: Option<String>,
}

/// Unpack a zip into `into`, refusing first (before anything is written) an entry that is a symlink or whose name
/// leaves the folder (absolute, `..`). `pack import` and `updates --fetch` go through this. Every other archive is
/// handled differently: tar and 7z downloads (`updates --fetch`) and every archive `nr assemble` reads, zips
/// included, are unpacked into kitbash's own staging folder first (bsdtar itself refuses `..` names and hardlinks
/// that leave the folder, and keeps an absolute name inside it; the 7z reader refuses absolute and `..` names), then
/// checked, and a refused archive's folder is deleted.
pub(crate) fn unzip_checked(zip: &Path, into: &Path) -> Result<()> {
    let mut z = zip::ZipArchive::new(std::fs::File::open(zip)?).with_context(|| format!("{} is not a zip", zip.display()))?;
    for i in 0..z.len() {
        let f = z.by_index_raw(i)?;
        ensure!(!f.is_symlink(), "{} contains a symlink ({}); refusing", zip.display(), f.name());
        ensure!(f.enclosed_name().is_some(), "{} contains {}, which points outside the folder; refusing", zip.display(), f.name());
    }
    z.extract(into).with_context(|| format!("unpack {}", zip.display()))?;
    Ok(())
}

/// Copy a directory or .zip into the store as a new pack version and make it active.
pub fn import(source: &Path, o: ImportOpts) -> Result<Pack> {
    import_with(source, o, true)
}

/// [`import`], but with `activate` false the active version stays as it is (the new version becomes active only
/// when the pack has none yet). One lock for the whole step, so no `sync` can see the new version in between.
pub fn import_with(source: &Path, o: ImportOpts, activate: bool) -> Result<Pack> {
    let _l = crate::install::lock()?;
    ensure!(valid_id(&o.id), "pack id must be [A-Za-z0-9._-]");
    ensure!(valid_id(&o.version), "version must be [A-Za-z0-9._-]");
    let dest = paths::store_dir().join(&o.id).join(&o.version);
    ensure!(!dest.exists(), "{}@{} already in the store", o.id, o.version);
    let id_dir = paths::store_dir().join(&o.id);
    let staging = id_dir.join(format!(".{}.partial", o.version));
    let _ = std::fs::remove_dir_all(&staging);
    std::fs::create_dir_all(&staging)?;
    // a refused import leaves no empty store/<id>/ behind (remove_dir only removes an empty folder)
    let discard = || {
        let _ = std::fs::remove_dir_all(&staging);
        let _ = std::fs::remove_dir(&id_dir);
    };
    let r = (|| -> Result<()> {
        if source.is_dir() {
            for e in walkdir::WalkDir::new(source).min_depth(1) {
                let e = e?;
                let rel = e.path().strip_prefix(source)?;
                let to = staging.join(rel);
                // like a zip with a symlink: refused, rather than imported without it
                ensure!(!e.path_is_symlink(), "{} is a symbolic link; kitbash imports only plain files and folders", rel.display());
                if e.file_type().is_dir() {
                    std::fs::create_dir_all(&to)?;
                } else if e.file_type().is_file() {
                    std::fs::create_dir_all(to.parent().unwrap())?;
                    std::fs::copy(e.path(), &to)?;
                }
            }
        } else if source.extension().is_some_and(|x| x.eq_ignore_ascii_case("zip")) {
            unzip_checked(source, &staging)?;
        } else if source.is_file() {
            std::fs::copy(source, staging.join(source.file_name().unwrap()))?;
        } else {
            bail!("{} not found", source.display());
        }
        Ok(())
    })();
    if let Err(e) = r {
        discard();
        return Err(e);
    }
    let built = (|| -> Result<Pack> {
        ensure!(
            !staging.join("pack.json").exists(),
            "the mod has its own pack.json at the top level, a name kitbash needs for itself; put the mod's files in a subfolder and import that"
        );
        let mut files = Vec::new();
        for e in walkdir::WalkDir::new(&staging).min_depth(1) {
            let e = e?;
            if !e.file_type().is_file() {
                continue;
            }
            let src = e.path().strip_prefix(&staging)?.to_string_lossy().to_string();
            // a backslash in a Linux file name would be read as a folder separator later (the game is a Windows
            // program); the file would then not be found at install
            ensure!(!src.contains('\\'), "{src:?} has a backslash in its name; rename it (or use folders) and import again");
            let dest = o.renames.get(&src).cloned().unwrap_or_else(|| src.clone());
            files.push(PackFile { sha256: sha256_file(e.path())?, src, dest });
        }
        ensure!(!files.is_empty(), "pack is empty");
        files.sort_by(|a, b| a.dest.cmp(&b.dest));
        let pack = Pack {
            name: o.name.clone().unwrap_or_else(|| o.id.clone()),
            id: o.id.clone(),
            version: o.version.clone(),
            abi: o.abi,
            files,
            dll_overrides: o.dll_overrides.clone(),
            notes: o.notes.clone(),
            proxy: o.proxy.clone(),
        };
        if let Some(px) = &pack.proxy {
            ensure!(pack.files.iter().any(|f| f.dest.eq_ignore_ascii_case(px) || f.src.eq_ignore_ascii_case(px)), "--proxy {px} is not a file in the pack");
        }
        let problems = crate::install::pack_dest_problems(&pack);
        ensure!(problems.is_empty(), "{}", problems.join("; "));
        std::fs::write(staging.join("pack.json"), serde_json::to_string_pretty(&pack)?)?;
        Ok(pack)
    })();
    let pack = match built {
        Ok(p) => p,
        Err(e) => {
            discard();
            return Err(e);
        }
    };
    if let Err(e) = std::fs::rename(&staging, &dest) {
        discard();
        return Err(e.into());
    }
    log::line(format!("store: imported {}@{} (ABI {}, {} files) into {}", pack.id, pack.version, pack.abi, pack.files.len(), dest.display()));
    let has_active = registry()?.packs.contains_key(&pack.id);
    if activate || !has_active {
        activate_inner(&pack.id, &pack.version)?;
    }
    Ok(pack)
}

pub fn load(id: &str, version: &str) -> Result<Pack> {
    ensure!(valid_id(id) && valid_id(version), "invalid pack id/version: {id}@{version}");
    let p = paths::store_dir().join(id).join(version).join("pack.json");
    let t = std::fs::read_to_string(&p).with_context(|| format!("{id}@{version} not in store"))?;
    Ok(serde_json::from_str(&t)?)
}

/// Active version of a pack.
pub fn active(id: &str) -> Result<Pack> {
    let r = registry()?;
    let e = r.packs.get(id).with_context(|| format!("pack {id} not in store"))?;
    load(id, &e.active)
}

pub fn activate(id: &str, version: &str) -> Result<()> {
    let _l = crate::install::lock()?;
    activate_inner(id, version)
}

fn activate_inner(id: &str, version: &str) -> Result<()> {
    let p = load(id, version)?;
    let mut r = registry()?;
    r.packs.insert(id.into(), RegEntry { active: version.into(), abi: p.abi, path: p.dir() });
    save_registry(&r)?;
    log::line(format!("store: registered {id}@{version} (ABI {}) as active", p.abi));
    Ok(())
}

/// Every pack version in the store.
pub fn list() -> Vec<Pack> {
    let mut out = Vec::new();
    let Ok(ids) = std::fs::read_dir(paths::store_dir()) else { return out };
    for id in ids.flatten().filter(|e| e.path().is_dir()) {
        let Ok(vers) = std::fs::read_dir(id.path()) else { continue };
        for v in vers.flatten() {
            if let Ok(t) = std::fs::read_to_string(v.path().join("pack.json")) {
                if let Ok(p) = serde_json::from_str::<Pack>(&t) {
                    out.push(p);
                }
            }
        }
    }
    out.sort_by(|a, b| (&a.id, &a.version).cmp(&(&b.id, &b.version)));
    out
}

/// Re-hash every file of a pack version against its manifest.
pub fn verify(p: &Pack) -> Result<Vec<String>> {
    let mut bad = Vec::new();
    for f in &p.files {
        let path = p.dir().join(&f.src);
        if sha256_file(&path).ok().as_deref() != Some(f.sha256.as_str()) {
            bad.push(f.src.clone());
        }
    }
    Ok(bad)
}

/// Delete a pack version that no game uses (clears it as active, too).
pub fn remove(id: &str, version: &str) -> Result<()> {
    let _l = crate::install::lock()?;
    ensure!(valid_id(id) && valid_id(version), "invalid pack id/version: {id}@{version}");
    let dir = paths::store_dir().join(id).join(version);
    ensure!(dir.join("pack.json").is_file(), "{id}@{version} not in store");
    let canon = std::fs::canonicalize(&dir)?;
    ensure!(canon.starts_with(std::fs::canonicalize(paths::store_dir())?), "{} is outside the store", canon.display());
    let users: Vec<_> = crate::install::installs()
        .into_iter()
        .filter(|(_, s)| s.pack == id && s.version == version)
        .collect();
    ensure!(users.is_empty(), "{id}@{version} still installed in {} game(s)", users.len());
    std::fs::remove_dir_all(&canon)?;
    let mut r = registry()?;
    if r.packs.get(id).is_some_and(|e| e.active == version) {
        r.packs.remove(id);
        save_registry(&r)?;
    }
    log::line(format!("store: removed {id}@{version}"));
    Ok(())
}
