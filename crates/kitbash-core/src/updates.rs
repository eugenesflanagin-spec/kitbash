// kitbash is Copyright (C) 2026 by Eugene Flanagin. Licensed under the MIT License.
//! Pack updates. Each pack can have sources in `<config>/sources.json`:
//!
//!   goverlay  — a build GOverlay already downloaded (OptiScaler edge/stable)
//!   github    — the newest release of a GitHub repo, one asset picked by name
//!   gitlab    — the newest release of a gitlab.com project (generic-package
//!               assets carry their SHA-256 in GitLab's package registry)
//!
//! Sources marked `raw` are inputs for `kitbash nr assemble` (an installer
//! package, not a game-folder layout): they are downloaded and checked, never
//! imported as a pack.
//!
//! Update rule: a source's newest release counts as an update only when its
//! version is *newer* than the active one, compared part by part (numbers as
//! numbers, see [`version_cmp`]); a pack with no active version always has one.
//! An older or equal release upstream is listed but not offered as an update.
//!
//! Downloads ([`download`]) stream into a temporary file in the download
//! folder, are checked against the size and SHA-256 the host publishes (when
//! it publishes them), and only then renamed to their final name, so a
//! half-finished or damaged file is never used. An interrupted download starts
//! over. Packs are then unpacked and imported as a new version; games move to
//! it with Sync, except games pinned to their version.

use crate::{install, log, optiscaler, paths, store};
use anyhow::{bail, ensure, Context, Result};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Source {
    pub pack: String,
    /// goverlay | github
    pub kind: String,
    /// goverlay: edge | stable
    #[serde(default)]
    pub channel: Option<String>,
    /// github: owner/repo; gitlab: group/project on gitlab.com
    #[serde(default)]
    pub repo: Option<String>,
    /// github: the asset whose name contains this (case-insensitive)
    #[serde(default)]
    pub asset: Option<String>,
    #[serde(default)]
    pub prerelease: bool,
    /// Loader file for the imported pack (see `proxy`).
    #[serde(default)]
    pub loader: Option<String>,
    /// Download only (an input for `kitbash nr assemble`), never import.
    #[serde(default)]
    pub raw: bool,
}

pub fn default_sources() -> Vec<Source> {
    vec![
        Source {
            pack: optiscaler::PACK_ID.into(),
            kind: "goverlay".into(),
            channel: Some("edge".into()),
            repo: None,
            asset: None,
            prerelease: false,
            loader: Some(optiscaler::LOADER.into()),
            raw: false,
        },
        Source {
            pack: optiscaler::PACK_ID.into(),
            kind: "github".into(),
            channel: None,
            repo: Some("optiscaler/OptiScaler".into()),
            asset: Some(".7z".into()),
            prerelease: false,
            loader: Some(optiscaler::LOADER.into()),
            raw: false,
        },
        // NR pack input for `kitbash nr assemble` (downloaded, never imported as-is):
        // mochizuki0323's DLSSNR-AMD Linux package, MIT, official GitLab release
        Source {
            pack: "dlssnr-amd-package".into(),
            kind: "gitlab".into(),
            channel: None,
            repo: Some("mochizuki0323/DLSSNR-AMD".into()),
            asset: Some("Vulkan-Linux-".into()),
            prerelease: false,
            loader: None,
            raw: true,
        },
        // TheAutomatic's OtterRR (formerly OpenRR-ASI: the same GitHub repository, renamed; GitHub redirects the old name) zip,
        // fetched from its official GitHub release onto the user's machine only (never bundled or redistributed by
        // kitbash). Its own code, parameter packages and binaries are PolyForm Noncommercial 1.0.0 (the upstream OpenRR
        // 0.1.0-0.1.7 and DLSSNR-AMD parts are MIT): personal, noncommercial use only. See CREDITS.md for its required
        // notices. Since v2.0.1 the zip is `OtterRR-v<version>.zip` (earlier `…-OptiScaler.zip`); every release also has
        // a `<zip>.sha256` side file, which [`pick_asset`] skips.
        Source {
            pack: OTTERRR_PACK.into(),
            kind: "github".into(),
            channel: None,
            repo: Some(OTTERRR_REPO.into()),
            asset: Some(".zip".into()),
            prerelease: false,
            loader: None,
            raw: true,
        },
        // Upstream OpenRR's own plugin for the official OptiScaler (`openrr-amd-asi-<version>.zip`, from 0.1.8;
        // OpenNeuralRendering, GPL-3.0-or-later from 0.1.8, MIT up to 0.1.7): `nr assemble --openrr`.
        Source {
            pack: OPENRR_PLUGIN_PACK.into(),
            kind: "github".into(),
            channel: None,
            repo: Some("OpenNeuralRendering/OpenRR".into()),
            asset: Some("openrr-amd-asi-".into()),
            prerelease: false,
            loader: None,
            raw: true,
        },
        // Official OptiScaler v10 nightlies (GPL-3.0, every one is a GitHub prerelease): `nr assemble --optiscaler`
        Source {
            pack: "optiscaler-nightly-package".into(),
            kind: "github".into(),
            channel: None,
            repo: Some("optiscaler/OptiScaler-nightly".into()),
            asset: Some(".7z".into()),
            prerelease: true,
            loader: None,
            raw: true,
        },
    ]
}

/// Download-only source of TheAutomatic's OtterRR release zip.
pub const OTTERRR_PACK: &str = "otterrr-package";
/// OtterRR's repository. `TheAutomatic/OpenRR-ASI` is its old name (GitHub redirects it).
pub const OTTERRR_REPO: &str = "TheAutomatic/OtterRR";
/// Download-only source of upstream OpenRR's plugin zip for the official OptiScaler.
pub const OPENRR_PLUGIN_PACK: &str = "openrr-plugin-package";

/// The `sources.json` layout this kitbash writes. Stored once in `sources.schema` next to `sources.json`; while it is
/// missing, [`load_sources_in`] runs [`migrate_sources`] one time and saves the result. (A later schema needs its
/// own step: running [`migrate_sources`] again would bring back sources the user removed.)
pub const SOURCES_SCHEMA: u32 = 2;

/// Bring a `sources.json` written by kitbash 0.2.0 up to date. Runs once per file (see [`load_sources_in`]), and
/// changes only a file that carries 0.2.0's built-in `openrr-asi-package` (download-only, repo
/// `TheAutomatic/OpenRR-ASI`), the mark of a list kitbash 0.2.0 wrote:
///
/// * that source becomes the OtterRR source: the repository was renamed and v2.0.1's zip no longer ends in
///   `-OptiScaler.zip`;
/// * the download-only sources added since (the OptiScaler nightlies, OpenRR's plugin) are added when missing.
///
/// Any other file, and every source of the user's own (another pack id, or not download-only), is left as written:
/// a list without OtterRR may be a choice.
pub fn migrate_sources(mut v: Vec<Source>) -> Vec<Source> {
    let is_020_builtin = |s: &Source| {
        s.pack == "openrr-asi-package" && s.raw && s.repo.as_deref().is_some_and(|r| r.eq_ignore_ascii_case("TheAutomatic/OpenRR-ASI"))
    };
    if !v.iter().any(is_020_builtin) {
        return v;
    }
    for s in &mut v {
        if is_020_builtin(s) {
            s.pack = OTTERRR_PACK.into();
            s.repo = Some(OTTERRR_REPO.into());
            if s.asset.as_deref().is_none_or(|a| a.eq_ignore_ascii_case("-OptiScaler.zip")) {
                s.asset = Some(".zip".into());
            }
        }
    }
    let mut seen = std::collections::BTreeSet::new();
    v.retain(|s| !s.raw || seen.insert(s.pack.clone()));
    for d in default_sources().into_iter().filter(|d| d.raw) {
        if !v.iter().any(|s| s.pack == d.pack) {
            v.push(d);
        }
    }
    v
}

/// Read the sources from `dir/sources.json` (see [`sources`]); the second value holds warnings for the user.
///
/// * No file: the built-in sources. The schema marker is written, so a `sources.json` the user writes later is
///   taken exactly as written.
/// * A file that does not parse: no sources at all and a warning. Falling back to the built-in list would bring back
///   download sources the user removed.
/// * A file without the schema marker: [`migrate_sources`] runs once (it changes only a list kitbash 0.2.0 wrote),
///   the result is saved and the marker written. After that the file is read as it is, so a source the user removes
///   stays removed.
pub fn load_sources_in(dir: &Path) -> (Vec<Source>, Vec<String>) {
    let file = dir.join("sources.json");
    let marker = dir.join("sources.schema");
    let schema = std::fs::read_to_string(&marker).ok().and_then(|t| t.trim().parse::<u32>().ok()).unwrap_or(0);
    let text = match std::fs::read_to_string(&file) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            if schema < SOURCES_SCHEMA {
                let _ = std::fs::create_dir_all(dir).and_then(|_| std::fs::write(&marker, format!("{SOURCES_SCHEMA}\n")));
            }
            return (default_sources(), Vec::new());
        }
        Err(e) => return (Vec::new(), vec![format!("{}: {e}; no sources are checked", file.display())]),
    };
    let v: Vec<Source> = match serde_json::from_str(&text) {
        Ok(v) => v,
        Err(e) => {
            let w = format!("{}: not valid JSON ({e}); no sources are checked until it is fixed or deleted", file.display());
            log::line(format!("updates: {w}"));
            return (Vec::new(), vec![w]);
        }
    };
    if schema != 0 {
        return (v, Vec::new());
    }
    let m = migrate_sources(v.clone());
    let saved = if m == v { Ok(()) } else { install::write_atomic(&file, serde_json::to_string_pretty(&m).unwrap_or_default().as_bytes()) };
    match saved.and_then(|_| std::fs::write(&marker, format!("{SOURCES_SCHEMA}\n")).map_err(Into::into)) {
        Ok(()) => {
            log::line(format!("updates: {} brought up to date (once, schema {SOURCES_SCHEMA})", file.display()));
            (m, Vec::new())
        }
        Err(e) => (m, vec![format!("{}: could not save the updated list: {e:#}", file.display())]),
    }
}

/// The raw (download-only) sources, for `kitbash nr fetch`. With `pre`, prereleases count too
/// (OtterRR and the old OpenRR-ASI publish some builds as prereleases).
pub fn raw_sources(pre: bool) -> Vec<Source> {
    raw_sources_checked(pre).0
}

/// [`raw_sources`] plus the warnings from reading `sources.json` (see [`load_sources_in`]).
pub fn raw_sources_checked(pre: bool) -> (Vec<Source>, Vec<String>) {
    let (all, warns) = load_sources_in(&paths::config_dir());
    let mut v: Vec<Source> = all.into_iter().filter(|s| s.raw).collect();
    for s in &mut v {
        s.prerelease |= pre;
    }
    (v, warns)
}

/// Checksum and signature side files a release publishes next to its archives (`OtterRR-v2.0.1.zip.sha256`).
const SIDE_FILES: &[&str] = &[".sha256", ".sha512", ".sha1", ".md5", ".asc", ".sig", ".minisig", ".sigstore", ".sbom.json"];

/// The release asset to download: its name contains `want` (case-insensitive), it is not a checksum or signature
/// side file (unless `want` asks for one), and a name that ends with `want` wins over one that only contains it.
/// `names` are the asset names in the release's order; returns the index of the pick.
pub fn pick_asset(names: &[&str], want: &str) -> Option<usize> {
    let want = want.to_lowercase();
    let side = |n: &str| SIDE_FILES.iter().any(|x| n.ends_with(x)) && !SIDE_FILES.iter().any(|x| want.ends_with(x));
    let hits: Vec<(usize, String)> = names.iter().map(|n| n.to_lowercase()).enumerate().filter(|(_, n)| n.contains(&want) && !side(n)).collect();
    hits.iter().find(|(_, n)| n.ends_with(&want)).or(hits.first()).map(|(i, _)| *i)
}

/// Check the given sources (see [`check`]).
pub fn check_sources(srcs: &[Source]) -> (Vec<Available>, Vec<String>) {
    let mut ok = Vec::new();
    let mut errs = Vec::new();
    for s in srcs {
        match check_one(s) {
            Ok(Some(a)) => ok.push(a),
            Ok(None) => {}
            Err(e) => errs.push(format!("{} ({}): {e:#}", s.pack, s.kind)),
        }
    }
    (ok, errs)
}

/// (version, asset URL, SHA-256, size, released at, release page) of a GitLab release asset.
type GitlabAsset = (String, String, Option<String>, Option<u64>, Option<String>, Option<String>);

/// The newest gitlab.com release of `project` with an asset whose name contains `want`
/// (and, for the Linux packages, `x86_64` over `i686`).
fn check_gitlab(project: &str, want: &str) -> Result<Option<GitlabAsset>> {
    let enc = project.replace('/', "%2F");
    let rels = get_json(&format!("https://gitlab.com/api/v4/projects/{enc}/releases?per_page=5"))?;
    let Some(rel) = rels.as_array().and_then(|a| a.iter().find(|r| !r["upcoming_release"].as_bool().unwrap_or(false))) else {
        return Ok(None);
    };
    let want = want.to_lowercase();
    let links = rel["assets"]["links"].as_array().cloned().unwrap_or_default();
    let mut hits: Vec<&serde_json::Value> = links
        .iter()
        .filter(|l| l["name"].as_str().is_some_and(|n| pick_asset(&[n], &want).is_some()))
        .collect();
    hits.sort_by_key(|l| !l["name"].as_str().unwrap_or("").contains("x86_64"));
    let link = hits.first().with_context(|| format!("{project} {}: no asset matching '{want}'", rel["tag_name"]))?;
    let url = link["url"].as_str().context("asset without url")?.to_string();
    // a release link may point anywhere; take only files in this project's own package registry
    let pid = get_json(&format!("https://gitlab.com/api/v4/projects/{enc}"))?["id"].as_u64().with_context(|| format!("{project}: no project id"))?;
    ensure!(
        gitlab_link_in_project(&url, pid, project),
        "{project} {}: the asset {url} is not in the project's own package registry (https://gitlab.com/api/v4/projects/{pid}/…); refusing",
        rel["tag_name"]
    );
    let (sha, size) = gitlab_package_digest(&url).unwrap_or((None, None));
    Ok(Some((
        store_version(rel["tag_name"].as_str().unwrap_or("unknown")),
        url,
        sha,
        size,
        rel["released_at"].as_str().map(String::from),
        rel["_links"]["self"].as_str().map(String::from),
    )))
}

/// SHA-256 and size of a generic-package file, from GitLab's package registry.
/// `url` = https://gitlab.com/api/v4/projects/<id>/packages/generic/<name>/<version>/<file>
fn gitlab_package_digest(url: &str) -> Result<(Option<String>, Option<u64>)> {
    let (pid, name, ver, file) = parse_generic_url(url).context("not a generic-package url")?;
    let pkgs = get_json(&format!("https://gitlab.com/api/v4/projects/{pid}/packages?package_name={name}&package_version={ver}"))?;
    let id = pkgs.as_array().and_then(|a| a.first()).and_then(|p| p["id"].as_u64()).context("package not found")?;
    let files = get_json(&format!("https://gitlab.com/api/v4/projects/{pid}/packages/{id}/package_files?per_page=100"))?;
    let f = files.as_array().and_then(|a| a.iter().find(|f| f["file_name"].as_str() == Some(file.as_str()))).context("file not in package")?;
    Ok((f["file_sha256"].as_str().map(String::from), f["size"].as_u64()))
}

/// Is `url` a file of GitLab project `pid` (`group/project`) on gitlab.com: under
/// `https://gitlab.com/api/v4/projects/<pid or group%2Fproject>/`, with no `..` in it?
fn gitlab_link_in_project(url: &str, pid: u64, project: &str) -> bool {
    let enc = project.replace('/', "%2F");
    let Some(rest) = url.strip_prefix("https://gitlab.com/api/v4/projects/") else { return false };
    let Some((head, _)) = rest.split_once('/') else { return false };
    (head == pid.to_string() || head.eq_ignore_ascii_case(&enc)) && !url.split('/').any(|c| c == ".." || c.eq_ignore_ascii_case("%2e%2e"))
}

fn parse_generic_url(url: &str) -> Option<(String, String, String, String)> {
    let rest = url.split("/api/v4/projects/").nth(1)?;
    let mut it = rest.split('/');
    let pid = it.next()?.to_string();
    (it.next()? == "packages" && it.next()? == "generic").then_some(())?;
    let (name, ver, file) = (it.next()?.to_string(), it.next()?.to_string(), it.next()?.to_string());
    (it.next().is_none() && pid.chars().all(|c| c.is_ascii_digit())).then_some((pid, name, ver, file))
}

/// The pack sources: `<config>/sources.json` when there is one (brought up to date once, see
/// [`load_sources_in`]), otherwise [`default_sources`].
pub fn sources() -> Vec<Source> {
    load_sources_in(&paths::config_dir()).0
}

/// Write `<config>/sources.json` and the schema marker (so it is read exactly as written).
pub fn save_sources(s: &[Source]) -> Result<()> {
    let dir = paths::config_dir();
    install::write_atomic(&dir.join("sources.json"), serde_json::to_string_pretty(s)?.as_bytes())?;
    install::write_atomic(&dir.join("sources.schema"), format!("{SOURCES_SCHEMA}\n").as_bytes())
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Available {
    pub pack: String,
    pub source: String,
    pub active: Option<String>,
    pub version: String,
    /// Already in the store (then "fetch" only activates it).
    pub in_store: bool,
    /// The release is newer than the active version (see [`version_cmp`]).
    pub newer: bool,
    pub url: Option<String>,
    pub sha256: Option<String>,
    pub size: Option<u64>,
    pub published: Option<String>,
    pub notes_url: Option<String>,
}

fn store_version(v: &str) -> String {
    v.trim_start_matches('v').chars().map(|c| if c.is_ascii_alphanumeric() || "-_.".contains(c) { c } else { '-' }).collect()
}

/// Compare two version labels part by part: split at `.`, `-`, `_` and `+`,
/// and at every switch between digits and letters; number parts compare as
/// numbers, other parts as lowercase text, a number sorts after text, and a
/// label that runs out of parts first is the older one. A leading `v` is
/// ignored. "0.10.0" > "0.9.5", "nightly-20261203" > "nightly-20261127",
/// "0.1.7.1plus6" > "0.1.7.1plus3".
pub fn version_cmp(a: &str, b: &str) -> std::cmp::Ordering {
    fn parts(v: &str) -> Vec<String> {
        let v = v.trim().trim_start_matches(['v', 'V']);
        let mut out: Vec<String> = Vec::new();
        let mut cur = String::new();
        for c in v.chars() {
            if ".-_+".contains(c) {
                if !cur.is_empty() {
                    out.push(std::mem::take(&mut cur));
                }
            } else {
                if cur.chars().last().is_some_and(|l| l.is_ascii_digit() != c.is_ascii_digit()) {
                    out.push(std::mem::take(&mut cur));
                }
                cur.push(c.to_ascii_lowercase());
            }
        }
        if !cur.is_empty() {
            out.push(cur);
        }
        out
    }
    use std::cmp::Ordering;
    let (pa, pb) = (parts(a), parts(b));
    for (x, y) in pa.iter().zip(&pb) {
        let o = match (x.parse::<u64>(), y.parse::<u64>()) {
            (Ok(m), Ok(n)) => m.cmp(&n),
            (Ok(_), Err(_)) => Ordering::Greater,
            (Err(_), Ok(_)) => Ordering::Less,
            (Err(_), Err(_)) => x.cmp(y),
        };
        if o != Ordering::Equal {
            return o;
        }
    }
    pa.len().cmp(&pb.len())
}

/// The HTTP client: HTTPS only (also for every redirect, so a redirect can't
/// downgrade to plain HTTP), 15 seconds to connect, 2 minutes of silence before
/// a read gives up. No limit on the whole transfer, so big files on slow lines
/// finish.
fn http(https_only: bool) -> ureq::Agent {
    ureq::AgentBuilder::new()
        .https_only(https_only)
        .timeout_connect(std::time::Duration::from_secs(15))
        .timeout_read(std::time::Duration::from_secs(120))
        .user_agent(concat!("kitbash/", env!("CARGO_PKG_VERSION")))
        .build()
}

/// Largest download accepted when the source doesn't say how big the file is.
const MAX_UNSIZED: u64 = 4 << 30;

/// GET `url` (https:// only); HTTP errors become "URL: HTTP 404"-style messages.
fn get(url: &str) -> Result<ureq::Response> {
    ensure!(url.starts_with("https://"), "{url}: only https:// downloads are allowed");
    get_with(&http(true), url)
}

fn get_with(agent: &ureq::Agent, url: &str) -> Result<ureq::Response> {
    agent.get(url).call().map_err(|e| match e {
        ureq::Error::Status(code, _) => anyhow::anyhow!("{url}: HTTP {code}"),
        ureq::Error::Transport(t) => anyhow::anyhow!("{url}: {t}"),
    })
}

/// GET `url` and parse the reply as JSON.
pub(crate) fn get_json(url: &str) -> Result<serde_json::Value> {
    get(url)?.into_json().with_context(|| format!("{url}: the reply is not JSON"))
}

/// Download `url` into `<cache>/downloads/<file name>` and return that path.
///
/// The body is streamed into a temporary file in the same folder while its
/// SHA-256 is computed. When `size` or `sha256` is given, the result must
/// match, or the temporary file is deleted and nothing is kept. Only a
/// complete, checked file is renamed into place (an atomic rename within one
/// folder). A file already there with the expected SHA-256 is reused.
pub(crate) fn download(url: &str, sha256: Option<&str>, size: Option<u64>) -> Result<PathBuf> {
    ensure!(url.starts_with("https://"), "{url}: only https:// downloads are allowed");
    download_with(&http(true), url, sha256, size)
}

/// Delete temporary download files (`.<name>.<pid>.tmp`) older than a day that
/// an earlier, killed run left behind.
fn sweep_stale_tmp(dir: &Path) {
    let day = std::time::Duration::from_secs(24 * 3600);
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let n = e.file_name().to_string_lossy().to_string();
        let old = e.metadata().and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).is_some_and(|age| age > day);
        if n.starts_with('.') && n.ends_with(".tmp") && old {
            let _ = std::fs::remove_file(e.path());
        }
    }
}

fn download_with(agent: &ureq::Agent, url: &str, sha256: Option<&str>, size: Option<u64>) -> Result<PathBuf> {
    use sha2::{Digest, Sha256};
    use std::io::{Read, Write};
    let name: String = url
        .split(['?', '#'])
        .next()
        .and_then(|u| u.rsplit('/').next())
        .unwrap_or("")
        .chars()
        .filter(|c| !matches!(c, '/' | '\\' | '\0'))
        .collect();
    let name = if name.is_empty() || name.starts_with('.') { "download".to_string() } else { name };
    let dir = paths::cache_dir().join("downloads");
    std::fs::create_dir_all(&dir)?;
    sweep_stale_tmp(&dir);
    let dest = dir.join(&name);
    let want = sha256.map(|h| h.trim().to_lowercase());
    if let (Some(w), true) = (&want, dest.is_file()) {
        if store::sha256_file(&dest).ok().as_deref() == Some(w.as_str()) {
            return Ok(dest);
        }
    }
    let tmp = dir.join(format!(".{name}.{}.tmp", std::process::id()));
    let r = (|| -> Result<()> {
        let mut body = get_with(agent, url)?.into_reader();
        let limit = size.unwrap_or(MAX_UNSIZED);
        let mut out = std::fs::File::create(&tmp)?;
        let mut hash = Sha256::new();
        let mut buf = vec![0u8; 256 * 1024];
        let mut got: u64 = 0;
        loop {
            let n = body.read(&mut buf).with_context(|| format!("{url}: the download stopped after {got} bytes"))?;
            if n == 0 {
                break;
            }
            got += n as u64;
            ensure!(
                got <= limit,
                "{url}: received more than {limit} bytes{}; stopped",
                if size.is_some() { " (the size the source published)" } else { " (the limit for a file of unknown size)" }
            );
            hash.update(&buf[..n]);
            out.write_all(&buf[..n])?;
        }
        out.sync_all()?;
        if let Some(n) = size {
            ensure!(got == n, "{url}: got {got} bytes, expected {n} bytes");
        }
        if let Some(w) = &want {
            let h = hex::encode(hash.finalize());
            ensure!(&h == w, "{url}: the download's SHA-256 is {h}, expected {w}");
        }
        std::fs::rename(&tmp, &dest)?;
        Ok(())
    })();
    if r.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    r?;
    log::line(format!("updates: downloaded {}", dest.display()));
    Ok(dest)
}

fn have(pack: &str) -> Result<(Option<String>, Vec<String>)> {
    let active = store::registry()?.packs.get(pack).map(|e| e.active.clone());
    let all = store::list().into_iter().filter(|p| p.id == pack).map(|p| p.version).collect();
    Ok((active, all))
}

fn check_one(s: &Source) -> Result<Option<Available>> {
    let (active, all) = have(&s.pack)?;
    let mk = |version: String, source: String| Available {
        pack: s.pack.clone(),
        source,
        in_store: all.contains(&version),
        newer: active.as_deref().is_none_or(|a| version_cmp(&version, a) == std::cmp::Ordering::Greater),
        active: active.clone(),
        version,
        url: None,
        sha256: None,
        size: None,
        published: None,
        notes_url: None,
    };
    match s.kind.as_str() {
        "goverlay" => {
            let ch = s.channel.as_deref().unwrap_or("edge");
            Ok(optiscaler::goverlay_builds().into_iter().find(|b| b.channel == ch).map(|b| mk(b.version, format!("GOverlay {ch}"))))
        }
        "github" => {
            let repo = s.repo.as_deref().context("github source without repo")?;
            let rels = get_json(&format!("https://api.github.com/repos/{repo}/releases?per_page=10"))?;
            let rel = rels
                .as_array()
                .context("unexpected GitHub reply")?
                .iter()
                .find(|r| !r["draft"].as_bool().unwrap_or(false) && (s.prerelease || !r["prerelease"].as_bool().unwrap_or(false)));
            let Some(rel) = rel else { return Ok(None) };
            let want = s.asset.as_deref().unwrap_or("");
            let assets = rel["assets"].as_array().cloned().unwrap_or_default();
            let names: Vec<&str> = assets.iter().map(|x| x["name"].as_str().unwrap_or("")).collect();
            let asset = pick_asset(&names, want).map(|i| &assets[i]).with_context(|| format!("{repo} {}: no asset matching '{want}'", rel["tag_name"]))?;
            let mut a = mk(store_version(rel["tag_name"].as_str().unwrap_or("unknown")), format!("GitHub {repo}"));
            a.url = asset["browser_download_url"].as_str().map(String::from);
            a.sha256 = asset["digest"].as_str().and_then(|d| d.strip_prefix("sha256:")).map(String::from);
            a.size = asset["size"].as_u64();
            a.published = rel["published_at"].as_str().map(String::from);
            a.notes_url = rel["html_url"].as_str().map(String::from);
            Ok(Some(a))
        }
        "gitlab" => {
            let repo = s.repo.as_deref().context("gitlab source without repo")?;
            let Some((version, url, sha, size, published, notes)) = check_gitlab(repo, s.asset.as_deref().unwrap_or(""))? else { return Ok(None) };
            let mut a = mk(version, format!("GitLab {repo}"));
            a.url = Some(url);
            a.sha256 = sha;
            a.size = size;
            a.published = published;
            a.notes_url = notes;
            Ok(Some(a))
        }
        k => bail!("unknown source kind {k}"),
    }
}

/// Check every source. Sources that fail (offline …) come back as errors
/// next to the ones that worked.
pub fn check() -> (Vec<Available>, Vec<String>) {
    let (srcs, warns) = load_sources_in(&paths::config_dir());
    let (ok, mut errs) = check_sources(&srcs);
    errs.splice(0..0, warns);
    (ok, errs)
}

/// Unpack an archive into a fresh dir; returns the dir to import (the single
/// top-level folder if the archive has one).
fn unpack(archive: &Path, into: &Path) -> Result<PathBuf> {
    let r = unpack_inner(archive, into);
    if r.is_err() {
        // a refused archive leaves nothing behind (no half-unpacked tree, no symlink)
        let _ = std::fs::remove_dir_all(into);
    }
    r
}

fn unpack_inner(archive: &Path, into: &Path) -> Result<PathBuf> {
    let _ = std::fs::remove_dir_all(into);
    std::fs::create_dir_all(into)?;
    let n = archive.to_string_lossy().to_lowercase();
    if n.ends_with(".7z") {
        // sevenz-rust joins entry names onto the destination as-is: refuse
        // absolute names and ".." so an archive can't write outside `into`
        sevenz_rust::decompress_file_with_extract_fn(archive, into, |entry, reader, dest| {
            let name = std::path::Path::new(entry.name());
            if name.is_absolute() || name.components().any(|c| !matches!(c, std::path::Component::Normal(_) | std::path::Component::CurDir)) {
                return Err(sevenz_rust::Error::other(format!("archive entry {} points outside the folder; refusing", entry.name())));
            }
            sevenz_rust::default_entry_extract_fn(entry, reader, dest)
        })
        .with_context(|| format!("unpack {}", archive.display()))?;
    } else if n.ends_with(".zip") {
        store::unzip_checked(archive, into)?;
    } else {
        // other formats (.rar, .tar.*): only if a system unpacker exists
        let st = Command::new("bsdtar")
            .arg("-xf")
            .arg(archive)
            .arg("-C")
            .arg(into)
            .status()
            .with_context(|| format!("{} needs bsdtar (libarchive) to unpack", archive.display()))?;
        ensure!(st.success(), "unpacking {} failed", archive.display());
    }
    // refuse anything that escaped (absolute paths / ..): everything must be under `into`
    for e in walkdir::WalkDir::new(into).min_depth(1) {
        let e = e?;
        ensure!(!e.path_is_symlink(), "archive contains a symlink ({}); refusing", e.path().display());
    }
    let entries: Vec<_> = std::fs::read_dir(into)?.flatten().collect();
    Ok(match entries.as_slice() {
        [one] if one.path().is_dir() => one.path(),
        _ => into.to_path_buf(),
    })
}

/// Is `a` from a download-only source (see `Source::raw`)?
pub fn is_raw(a: &Available) -> bool {
    raw_sources(false).iter().any(|s| s.pack == a.pack)
}

/// Download a raw source's file (checked like any other download); returns its path.
pub fn fetch_raw(a: &Available) -> Result<PathBuf> {
    ensure!(is_raw(a), "{} is imported with fetch, not downloaded raw", a.pack);
    ensure!(a.sha256.is_some(), "{} {}: the source publishes no SHA-256; download it by hand and check it", a.pack, a.version);
    let url = a.url.as_deref().context("nothing to download")?;
    let p = download(url, a.sha256.as_deref(), a.size)?;
    log::line(format!("updates: {}@{} downloaded to {} (sha256 {})", a.pack, a.version, p.display(), a.sha256.as_deref().unwrap_or("")));
    Ok(p)
}

/// Get `a` into the store and make it the active version. Refuses a download
/// whose source publishes no SHA-256 (see [`fetch_opts`]).
pub fn fetch(a: &Available) -> Result<store::Pack> {
    fetch_opts(a, false)
}

/// [`fetch`], with `allow_unverified` letting a download without a published
/// SHA-256 through (the user asked for it explicitly).
/// What `updates --fetch` leaves out of an unpacked download before importing it (deleted from `root`; returns
/// what and why):
///
/// * at the top, the installer notes and scripts OptiScaler's own setup removes from the game folder
///   (`!! EXTRACT ALL FILES TO GAME FOLDER !!`, `setup_linux.sh`, `setup_windows.bat`, `remove_optiscaler.sh`), and
///   for a loader source (`loader` set) its `.md` notes;
/// * at any depth, every NVIDIA runtime and every script that downloads NVIDIA files
///   ([`crate::nrpack::is_nvidia_file`]; OptiScaler v10's `OptiScaler/Streamlined_fetcher_windows.bat`).
pub fn prune_download(root: &Path, loader: bool) -> Result<Vec<String>> {
    let mut gone = Vec::new();
    for e in std::fs::read_dir(root)?.flatten() {
        let n = e.file_name().to_string_lossy().to_lowercase();
        let doc = loader && n.ends_with(".md") && e.path().is_file();
        if doc || n.starts_with("!!") || ["setup_windows.bat", "setup_linux.sh", "remove_optiscaler.sh"].contains(&n.as_str()) {
            if e.path().is_dir() {
                std::fs::remove_dir_all(e.path())?;
            } else {
                std::fs::remove_file(e.path())?;
            }
            gone.push(format!("{} (installer note or script)", e.file_name().to_string_lossy()));
        }
    }
    for f in crate::nrpack::drop_nvidia_files(root)? {
        gone.push(format!("{f} (an NVIDIA file or downloader)"));
    }
    Ok(gone)
}

pub fn fetch_opts(a: &Available, allow_unverified: bool) -> Result<store::Pack> {
    // the pack id becomes part of the staging path below; the GUI hands it over from the page
    ensure!(store::valid_id(&a.pack), "{:?} is not a valid pack id ([A-Za-z0-9._-])", a.pack);
    ensure!(!is_raw(a), "{} is a download-only input; use `kitbash nr fetch`", a.pack);
    if a.in_store {
        store::activate(&a.pack, &a.version)?;
        return store::load(&a.pack, &a.version);
    }
    let src = sources().into_iter().find(|s| s.pack == a.pack && a.source.ends_with(s.channel.as_deref().or(s.repo.as_deref()).unwrap_or("")));
    if a.source.starts_with("GOverlay") {
        let ch = a.source.trim_start_matches("GOverlay ").to_string();
        return optiscaler::import_goverlay(&ch);
    }
    let url = a.url.as_deref().context("nothing to download")?;
    ensure!(
        a.sha256.is_some() || allow_unverified,
        "{} {}: the source publishes no SHA-256, so the download can't be checked. Download it by hand and import it, or allow it with `kitbash updates --fetch {} --allow-unverified`",
        a.pack,
        a.version,
        a.pack
    );
    if a.sha256.is_none() {
        log::line(format!("updates: {} {}: downloading WITHOUT a published SHA-256 (allowed by the user)", a.pack, a.version));
    }
    let file = download(url, a.sha256.as_deref(), a.size)?;
    let stage = paths::data_dir().join(format!(".update-{}-{}", a.pack, std::process::id()));
    let r = (|| {
        let single_dll = file.to_string_lossy().to_lowercase().ends_with(".dll");
        if single_dll {
            let name = file.file_name().unwrap_or_default().to_string_lossy().to_string();
            ensure!(!crate::nrpack::is_nvidia_file(&name), "{} {}: {name} is an NVIDIA file; kitbash never imports those from a download", a.pack, a.version);
        }
        let root = if single_dll { file.clone() } else { unpack(&file, &stage)? };
        if root.is_dir() {
            for gone in prune_download(&root, src.as_ref().is_some_and(|s| s.loader.is_some()))? {
                log::line(format!("updates: {} {}: left out {gone}", a.pack, a.version));
            }
        }
        store::import(
            &root,
            store::ImportOpts {
                id: a.pack.clone(),
                name: None,
                version: a.version.clone(),
                abi: store::registry()?.packs.get(&a.pack).map(|e| e.abi).unwrap_or(1),
                dll_overrides: vec![],
                renames: Default::default(),
                notes: format!("from {}", a.source),
                proxy: src.and_then(|s| s.loader),
            },
        )
    })();
    let _ = std::fs::remove_dir_all(&stage);
    let p = r?;
    log::line(format!("updates: {}@{} fetched from {}", p.id, p.version, a.source));
    Ok(p)
}

// ---------- per-game pins ----------

fn pins_path() -> PathBuf {
    paths::data_dir().join("pins.json")
}

/// game key -> the version it is kept on.
pub fn pins() -> BTreeMap<String, String> {
    std::fs::read_to_string(pins_path()).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}

pub fn pin(game_key: &str, version: Option<&str>) -> Result<()> {
    let _l = install::lock()?;
    let mut p = pins();
    match version {
        Some(v) => p.insert(game_key.into(), v.into()),
        None => p.remove(game_key),
    };
    install::write_atomic(&pins_path(), serde_json::to_string_pretty(&p)?.as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_compare_part_by_part() {
        use std::cmp::Ordering::*;
        assert_eq!(version_cmp("0.10.0", "0.9.5"), Greater);
        assert_eq!(version_cmp("v0.9.5", "0.9.5"), Equal);
        assert_eq!(version_cmp("nightly-20261203", "nightly-20261127"), Greater);
        assert_eq!(version_cmp("0.1.7.1plus6", "0.1.7.1plus3"), Greater);
        assert_eq!(version_cmp("0.1.7.1", "0.1.7"), Greater);
        assert_eq!(version_cmp("0.1.0-hotfix", "0.1.0"), Greater);
        assert_eq!(version_cmp("1.0", "1.0.1"), Less);
        // the 12-16 upstream releases
        assert_eq!(version_cmp("0.1.1-alpha-hotfix", "0.1.1-alpha"), Greater);
        assert_eq!(version_cmp("0.1.1-alpha", "0.1.0-hotfix"), Greater);
        assert_eq!(version_cmp("2.0.1", "0.1.8plus2"), Greater, "OtterRR after the last OpenRR-ASI build");
        assert_eq!(version_cmp("2.0.1", "2.0.0-alpha"), Greater);
        assert_eq!(version_cmp("nightly-20261216", "nightly-20261215"), Greater);
    }

    /// Serve `body` once over plain HTTP on 127.0.0.1; returns the URL.
    fn serve_once(body: &'static [u8], name: &str) -> String {
        use std::io::{Read, Write};
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        std::thread::spawn(move || {
            if let Ok((mut c, _)) = l.accept() {
                let mut req = [0u8; 2048];
                let _ = c.read(&mut req);
                let _ = write!(c, "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len());
                let _ = c.write_all(body);
            }
        });
        format!("http://127.0.0.1:{port}/files/{name}")
    }

    #[test]
    fn download_checks_then_renames_and_keeps_nothing_bad() {
        let d = tempfile::tempdir().unwrap();
        std::env::set_var("KITBASH_HOME", d.path());
        let good = "b94d27b9934d3e08a52e52d7da7dabfac484efe37a5380ee9088f7ace2efcde9"; // sha256("hello world")
        let ag = http(false);
        let f = download_with(&ag, &serve_once(b"hello world", "a.bin"), Some(good), Some(11)).unwrap();
        assert_eq!(std::fs::read(&f).unwrap(), b"hello world");
        assert!(f.ends_with("downloads/a.bin"));
        // a wrong checksum keeps neither the file nor a temporary
        let e = download_with(&ag, &serve_once(b"hello world", "b.bin"), Some(&"0".repeat(64)), None).unwrap_err();
        assert!(format!("{e:#}").contains("SHA-256"));
        let left: Vec<_> = std::fs::read_dir(f.parent().unwrap()).unwrap().flatten().map(|e| e.file_name()).collect();
        assert_eq!(left, ["a.bin"], "{left:?}");
        // the wrong size is refused too
        assert!(download_with(&ag, &serve_once(b"short", "c.bin"), None, Some(99)).is_err());
        // more bytes than the published size stop the download, and nothing is kept
        let e = download_with(&ag, &serve_once(b"much longer than five", "d.bin"), None, Some(5)).unwrap_err();
        assert!(format!("{e:#}").contains("more than 5 bytes"), "{e:#}");
        assert!(!f.parent().unwrap().join("d.bin").exists());
        // a file already there with the right checksum is reused without a request
        assert_eq!(download_with(&ag, "http://127.0.0.1:9/files/a.bin", Some(good), None).unwrap(), f);
        // the public entry point refuses plain http
        assert!(format!("{:#}", download("http://127.0.0.1:9/files/a.bin", None, None).unwrap_err()).contains("https://"));
        // stale temporaries from a killed run are swept, fresh ones kept
        let dir = f.parent().unwrap();
        let stale = dir.join(".x.bin.1.tmp");
        let fresh = dir.join(".y.bin.2.tmp");
        std::fs::write(&stale, b"x").unwrap();
        std::fs::write(&fresh, b"y").unwrap();
        let two_days = std::time::SystemTime::now() - std::time::Duration::from_secs(2 * 24 * 3600);
        std::fs::File::options().write(true).open(&stale).unwrap().set_modified(two_days).unwrap();
        sweep_stale_tmp(dir);
        assert!(!stale.exists() && fresh.exists());
    }

    #[test]
    fn gitlab_generic_urls() {
        let u = "https://gitlab.com/api/v4/projects/88319462/packages/generic/dlssnr-amd/0.0.9/DLSSNR-AMD-Vulkan-Linux-0.0.9-x86_64.tar.gz";
        assert_eq!(
            parse_generic_url(u),
            Some(("88319462".into(), "dlssnr-amd".into(), "0.0.9".into(), "DLSSNR-AMD-Vulkan-Linux-0.0.9-x86_64.tar.gz".into()))
        );
        assert_eq!(parse_generic_url("https://gitlab.com/x/-/archive/v1/a.tar.gz"), None);
        assert_eq!(parse_generic_url("https://gitlab.com/api/v4/projects/1/packages/generic/a/b/c/d"), None);
    }

    /// Only files in the source's own project registry on gitlab.com are taken.
    #[test]
    fn gitlab_links_must_be_the_projects_own() {
        let p = "mochizuki0323/DLSSNR-AMD";
        let ok = "https://gitlab.com/api/v4/projects/88319462/packages/generic/dlssnr-amd/0.1.1/x.tar.gz";
        assert!(gitlab_link_in_project(ok, 88319462, p));
        assert!(gitlab_link_in_project("https://gitlab.com/api/v4/projects/mochizuki0323%2FDLSSNR-AMD/packages/generic/a/1/x", 1, p));
        for bad in [
            "https://gitlab.com/api/v4/projects/1/packages/generic/dlssnr-amd/0.1.1/x.tar.gz",
            "https://example.com/api/v4/projects/88319462/packages/generic/a/1/x",
            "http://gitlab.com/api/v4/projects/88319462/packages/generic/a/1/x",
            "https://gitlab.com.evil.example/api/v4/projects/88319462/x",
            "https://gitlab.com/api/v4/projects/88319462/../1/packages/generic/a/1/x",
            "https://gitlab.com/someone/else/-/uploads/abc/x.tar.gz",
        ] {
            assert!(!gitlab_link_in_project(bad, 88319462, p), "{bad}");
        }
    }

    #[test]
    fn default_sources_mark_nr_inputs_raw() {
        let s = default_sources();
        assert!(s.iter().filter(|x| x.raw).all(|x| x.loader.is_none()));
        assert!(s.iter().any(|x| x.kind == "gitlab" && x.raw));
        // OptiScaler nightlies are all GitHub prereleases: the source must count them
        let n = s.iter().find(|x| x.pack == "optiscaler-nightly-package").expect("nightly source");
        assert!(n.raw && n.prerelease && n.repo.as_deref() == Some("optiscaler/OptiScaler-nightly"));
        // OtterRR counts prereleases only when asked (`nr fetch --pre`)
        let o = s.iter().find(|x| x.pack == OTTERRR_PACK).expect("OtterRR source");
        assert!(o.raw && !o.prerelease && o.repo.as_deref() == Some("TheAutomatic/OtterRR"));
        assert!(s.iter().any(|x| x.pack == OPENRR_PLUGIN_PACK && x.raw && x.repo.as_deref() == Some("OpenNeuralRendering/OpenRR")));
        // only the projects' own official releases
        for x in &s {
            let r = x.repo.as_deref().unwrap_or("");
            assert!(
                r.is_empty()
                    || r.starts_with("optiscaler/")
                    || ["mochizuki0323/DLSSNR-AMD", "TheAutomatic/OtterRR", "OpenNeuralRendering/OpenRR"].contains(&r),
                "unexpected source {r}"
            );
        }
    }

    /// The assets the releases really publish (2026-12-16): OtterRR v2.0.1 and v1.0.3, OpenRR 0.2.0, an OptiScaler
    /// nightly, DLSSNR-AMD 0.1.1-alpha-hotfix.
    #[test]
    fn assets_are_picked_by_name_and_side_files_skipped() {
        let otter2 = ["OtterRR-v2.0.1.zip.sha256", "OtterRR-v2.0.1.zip"];
        assert_eq!(pick_asset(&otter2, ".zip"), Some(1), "the .sha256 side file is never the download");
        let otter1 = ["OtterRR-v1.0.3-OptiScaler.zip", "OtterRR-v1.0.3-OptiScaler.zip.sha256"];
        assert_eq!(pick_asset(&otter1, ".zip"), Some(0));
        // kitbash 0.2.0's filter finds nothing in v2.0.1 (why the source changed) and still skips the side file
        assert_eq!(pick_asset(&otter2, "-OptiScaler.zip"), None);
        assert_eq!(pick_asset(&["OtterRR-v2.0.0-alpha-OptiScaler.zip.sha256"], "-OptiScaler.zip"), None);
        // asking for the side file itself works
        assert_eq!(pick_asset(&otter2, ".zip.sha256"), Some(0));
        let openrr = ["openrr-0.2.0.zip", "openrr-amd-asi-0.2.0.zip", "openrr-gfx11-0.2.0.zip", "SHA256SUMS.txt"];
        assert_eq!(pick_asset(&openrr, "openrr-amd-asi-"), Some(1));
        assert_eq!(pick_asset(&["OptiScaler_v10.0.0-pre1_20261216_dc0e2a1f.7z"], ".7z"), Some(0));
        let mochi = ["DLSSNR-AMD-lang-CJK-0.1.1-alpha-hotfix.zip", "DLSSNR-AMD-Vulkan-Linux-0.1.1-alpha-hotfix-x86_64.tar.gz"];
        assert_eq!(pick_asset(&mochi, "Vulkan-Linux-"), Some(1));
        assert_eq!(pick_asset(&mochi, "nothing"), None);
    }

    #[test]
    fn old_sources_json_is_brought_up_to_date() {
        // what kitbash 0.2.0 wrote, plus a source the user added
        let old: Vec<Source> = serde_json::from_str(
            r#"[{"pack":"optiscaler","kind":"goverlay","channel":"edge","loader":"OptiScaler.dll"},
                {"pack":"dlssnr-amd-package","kind":"gitlab","repo":"mochizuki0323/DLSSNR-AMD","asset":"Vulkan-Linux-","raw":true},
                {"pack":"openrr-asi-package","kind":"github","repo":"TheAutomatic/OpenRR-ASI","asset":"-OptiScaler.zip","raw":true},
                {"pack":"mine","kind":"github","repo":"someone/thing","asset":".zip"}]"#,
        )
        .unwrap();
        let v = migrate_sources(old);
        let o = v.iter().find(|s| s.pack == OTTERRR_PACK).expect("OpenRR-ASI became OtterRR");
        assert_eq!((o.repo.as_deref(), o.asset.as_deref()), (Some(OTTERRR_REPO), Some(".zip")));
        assert!(!v.iter().any(|s| s.pack == "openrr-asi-package"));
        assert_eq!(v.iter().filter(|s| s.pack == OTTERRR_PACK).count(), 1, "no duplicate");
        for p in ["optiscaler-nightly-package", OPENRR_PLUGIN_PACK, "dlssnr-amd-package"] {
            assert!(v.iter().any(|s| s.pack == p), "{p} added or kept");
        }
        assert!(v.iter().any(|s| s.pack == "mine" && s.repo.as_deref() == Some("someone/thing")), "the user's own source stays");
        // a current list is left as it is
        assert_eq!(migrate_sources(default_sources()), default_sources());
    }

    /// Only kitbash 0.2.0's own download-only OpenRR-ASI source is renamed; a pack of the user's on the old repo
    /// keeps its id, repo and filter.
    #[test]
    fn migration_renames_only_the_builtin_openrr_asi_source() {
        let mine: Vec<Source> = serde_json::from_str(
            r#"[{"pack":"my-rr","kind":"github","repo":"TheAutomatic/OpenRR-ASI","asset":"-OptiScaler.zip"},
                {"pack":"openrr-asi-package","kind":"github","repo":"TheAutomatic/OpenRR-ASI","asset":"-OptiScaler.zip"}]"#,
        )
        .unwrap();
        assert_eq!(migrate_sources(mine.clone()), mine, "non-raw sources on the old repo are the user's own; nothing is added");
    }

    fn write_sources(dir: &Path, json: &str) {
        std::fs::create_dir_all(dir).unwrap();
        std::fs::write(dir.join("sources.json"), json).unwrap();
    }

    /// The migration runs once: a download source the user removes afterwards is not added back.
    #[test]
    fn migration_runs_once_and_removed_sources_stay_removed() {
        crate::testutil::sandbox();
        let d = tempfile::tempdir().unwrap();
        let dir = d.path();
        write_sources(dir, r#"[{"pack":"openrr-asi-package","kind":"github","repo":"TheAutomatic/OpenRR-ASI","asset":"-OptiScaler.zip","raw":true}]"#);
        let (v, w) = load_sources_in(dir);
        assert!(w.is_empty(), "{w:?}");
        assert!(v.iter().any(|s| s.pack == OTTERRR_PACK) && v.iter().any(|s| s.pack == OPENRR_PLUGIN_PACK));
        assert_eq!(std::fs::read_to_string(dir.join("sources.schema")).unwrap().trim(), SOURCES_SCHEMA.to_string());
        let saved: Vec<Source> = serde_json::from_str(&std::fs::read_to_string(dir.join("sources.json")).unwrap()).unwrap();
        assert_eq!(saved, v, "the migrated list was saved");
        // the user removes OtterRR (PolyForm Noncommercial) and OpenRR's plugin
        let kept: Vec<Source> = v.into_iter().filter(|s| s.pack != OTTERRR_PACK && s.pack != OPENRR_PLUGIN_PACK).collect();
        write_sources(dir, &serde_json::to_string(&kept).unwrap());
        let (again, w) = load_sources_in(dir);
        assert!(w.is_empty(), "{w:?}");
        assert_eq!(again, kept, "removed sources stay removed");
        assert!(!again.iter().any(|s| s.pack == OTTERRR_PACK));
    }

    /// No sources.json yet: the built-in list, and a file the user writes later is read exactly as written.
    #[test]
    fn fresh_config_reads_a_later_sources_json_as_written() {
        crate::testutil::sandbox();
        let d = tempfile::tempdir().unwrap();
        let dir = d.path().join("config");
        let (v, w) = load_sources_in(&dir);
        assert_eq!((v, w), (default_sources(), Vec::new()));
        assert!(dir.join("sources.schema").is_file());
        let only = r#"[{"pack":"optiscaler","kind":"goverlay","channel":"edge","loader":"OptiScaler.dll"}]"#;
        write_sources(&dir, only);
        let (v, _) = load_sources_in(&dir);
        assert_eq!(v.len(), 1, "no download-only source added to the user's own file");
    }

    /// A sources.json the user wrote (or restored) without the marker, before kitbash ever read one, is not a 0.2.0
    /// list: it is taken as written, OtterRR is not added, and the file is not rewritten.
    #[test]
    fn a_users_list_without_the_marker_is_taken_as_written() {
        crate::testutil::sandbox();
        let d = tempfile::tempdir().unwrap();
        let mine = r#"[{"pack":"dlssnr-amd-package","kind":"gitlab","repo":"mochizuki0323/DLSSNR-AMD","asset":"Vulkan-Linux-","raw":true}]"#;
        write_sources(d.path(), mine);
        let (v, w) = load_sources_in(d.path());
        assert!(w.is_empty(), "{w:?}");
        assert_eq!(v.len(), 1, "nothing added: {v:?}");
        assert!(!v.iter().any(|s| s.pack == OTTERRR_PACK));
        assert_eq!(std::fs::read_to_string(d.path().join("sources.json")).unwrap(), mine, "the file is not rewritten");
        assert!(d.path().join("sources.schema").is_file());
        assert_eq!(load_sources_in(d.path()).0, v);
    }

    /// A typo in sources.json is reported, and nothing is checked or downloaded (the built-in list would bring back
    /// sources the user removed). The file is not touched.
    #[test]
    fn malformed_sources_json_warns_and_checks_nothing() {
        crate::testutil::sandbox();
        let d = tempfile::tempdir().unwrap();
        let bad = r#"[{"pack":"optiscaler","kind":"goverlay",}]"#;
        write_sources(d.path(), bad);
        let (v, w) = load_sources_in(d.path());
        assert!(v.is_empty());
        assert_eq!(w.len(), 1);
        assert!(w[0].contains("sources.json: not valid JSON"), "{w:?}");
        assert_eq!(std::fs::read_to_string(d.path().join("sources.json")).unwrap(), bad, "the file is left alone");
        assert!(!d.path().join("sources.schema").exists(), "no marker until the file is read once");
    }

    /// `updates --fetch` leaves out installer notes at the top and NVIDIA files and downloaders at any depth.
    #[test]
    fn fetched_downloads_are_pruned_at_any_depth() {
        let d = tempfile::tempdir().unwrap();
        let r = d.path();
        for (f, c) in [
            ("OptiScaler.dll", "o"),
            ("README.md", "notes"),
            ("!! EXTRACT ALL FILES TO GAME FOLDER !!", ""),
            ("setup_linux.sh", "#!/bin/sh"),
            ("OptiScaler/libxess.dll", "x"),
            ("OptiScaler/Streamlined_fetcher_windows.bat", "@echo off"),
            ("OptiScaler/extra/deeper/streamlined_fetcher_linux.sh", "#!/bin/sh"),
            ("OptiScaler/extra/nvngx_dlss.dll", "nv"),
            ("OptiScaler/sl.interposer.dll", "sl"),
            ("OptiScaler/fakenvapi.dll", "fake"),
            ("docs/guide.md", "kept: not at the top"),
        ] {
            std::fs::create_dir_all(r.join(f).parent().unwrap()).unwrap();
            std::fs::write(r.join(f), c).unwrap();
        }
        let gone = prune_download(r, true).unwrap();
        assert_eq!(gone.len(), 7, "{gone:?}");
        for f in ["README.md", "!! EXTRACT ALL FILES TO GAME FOLDER !!", "setup_linux.sh", "OptiScaler/Streamlined_fetcher_windows.bat", "OptiScaler/extra/deeper/streamlined_fetcher_linux.sh", "OptiScaler/extra/nvngx_dlss.dll", "OptiScaler/sl.interposer.dll"] {
            assert!(!r.join(f).exists(), "{f} left in");
        }
        for f in ["OptiScaler.dll", "OptiScaler/libxess.dll", "OptiScaler/fakenvapi.dll", "docs/guide.md"] {
            assert!(r.join(f).is_file(), "{f} removed");
        }
        // a source without a loader keeps its .md files
        std::fs::write(r.join("README.md"), "notes").unwrap();
        assert!(prune_download(r, false).unwrap().is_empty());
        assert!(r.join("README.md").is_file());
    }

    /// The GUI hands the pack id over; one that is not a plain name is refused before anything is downloaded.
    #[test]
    fn fetch_refuses_a_bad_pack_id_first() {
        let a = Available {
            pack: "../../evil".into(),
            source: "x".into(),
            active: None,
            version: "1".into(),
            in_store: false,
            newer: true,
            url: Some("https://example.invalid/x.zip".into()),
            sha256: None,
            size: None,
            published: None,
            notes_url: None,
        };
        let e = fetch_opts(&a, true).unwrap_err();
        assert!(format!("{e:#}").contains("not a valid pack id"), "{e:#}");
    }

    /// A zip with the given entries: (name, Some(contents)) for a file, (name, None) for a symlink to /etc/hostname.
    pub(crate) fn hostile_zip(path: &Path, entries: &[(&str, Option<&str>)]) {
        use std::io::Write;
        let mut w = zip::ZipWriter::new(std::fs::File::create(path).unwrap());
        let o = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
        for (name, body) in entries {
            match body {
                Some(b) => {
                    w.start_file(*name, o).unwrap();
                    w.write_all(b.as_bytes()).unwrap();
                }
                None => w.add_symlink(*name, "/etc/hostname", o).unwrap(),
            }
        }
        w.finish().unwrap();
    }

    /// Hostile archives into `updates --fetch`'s unpacker: `../` and absolute names, symlinks and hardlinks, as zip,
    /// tar and 7z. Each is refused, or (absolute names in a tar: bsdtar strips the leading `/`) kept inside the
    /// folder; nothing is ever written beside it.
    #[test]
    fn hostile_archives_never_write_outside_the_folder() {
        let d = tempfile::tempdir().unwrap();
        let base = d.path().join("work");
        std::fs::create_dir_all(&base).unwrap();
        let outside = |name: &str| d.path().join(name).exists() || base.join(name).exists();
        // zip: refused before anything is written
        for (n, entries) in [
            ("dotdot.zip", vec![("../escaped.txt", Some("x"))]),
            ("abs.zip", vec![("/tmp/kitbash-abs-escaped.txt", Some("x"))]),
            ("link.zip", vec![("passwd-link", None), ("a.dll", Some("MZ"))]),
            ("link-then-file.zip", vec![("dir", None), ("dir/through.txt", Some("x"))]),
        ] {
            let z = d.path().join(n);
            hostile_zip(&z, &entries);
            let into = base.join(format!("{n}.out"));
            let e = unpack(&z, &into).unwrap_err();
            assert!(format!("{e:#}").contains("refusing"), "{n}: {e:#}");
            assert!(!into.exists(), "{n}: the refused archive's folder is gone");
        }
        assert!(!outside("escaped.txt") && !Path::new("/tmp/kitbash-abs-escaped.txt").exists());
        if !crate::testutil::have_bsdtar("hostile tar/7z") {
            return;
        }
        let src = d.path().join("src");
        std::fs::create_dir_all(&src).unwrap();
        std::fs::write(src.join("x.txt"), "x").unwrap();
        std::fs::write(src.join("a"), "a").unwrap();
        std::fs::hard_link(src.join("a"), src.join("b")).unwrap();
        std::os::unix::fs::symlink("/etc/hostname", src.join("link")).unwrap();
        let victim = d.path().join("victim.txt");
        std::fs::write(&victim, "secret").unwrap();
        // options first, then the member names (resolved in src)
        let tar = |name: &str, args: &[&str]| {
            let a = d.path().join(name);
            let split = args.iter().position(|x| !x.starts_with('-') && !x.starts_with(',') && *x != "7zip").unwrap_or(args.len());
            let st = Command::new("bsdtar").arg("-cf").arg(&a).args(&args[..split]).arg("-C").arg(&src).args(&args[split..]).status().unwrap();
            assert!(st.success(), "building {name}");
            a
        };
        let v = victim.display().to_string();
        let cases = [
            ("dotdot.tar", tar("dotdot.tar", &["-P", "-s", ",^x.txt$,../escaped.txt,", "x.txt"]), true),
            ("link.tar", tar("link.tar", &["link", "x.txt"]), true),
            ("hardlink-dotdot.tar", tar("hardlink-dotdot.tar", &["-P", "-s", ",^a$,../victim.txt,", "a", "b"]), true),
            // absolute names and absolute hardlink targets: bsdtar unpacks them inside the folder
            ("abs.tar", tar("abs.tar", &["-P", "-s", &format!(",^x.txt$,{},", d.path().join("abs-escaped.txt").display()), "x.txt"]), false),
            ("hardlink-abs.tar", tar("hardlink-abs.tar", &["-P", "-s", &format!(",^a$,{v},"), "a", "b"]), false),
            ("dotdot.7z", tar("dotdot.7z", &["--format", "7zip", "-P", "-s", ",^x.txt$,../escaped7.txt,", "x.txt"]), true),
            ("abs.7z", tar("abs.7z", &["--format", "7zip", "-P", "-s", &format!(",^x.txt$,{},", d.path().join("abs7-escaped.txt").display()), "x.txt"]), true),
        ];
        for (n, a, refused) in cases {
            let into = base.join(format!("{n}.out"));
            let r = unpack(&a, &into);
            if refused {
                assert!(r.is_err(), "{n} was not refused");
                assert!(!into.exists(), "{n}: the refused archive's folder is gone");
            }
            for e in walkdir::WalkDir::new(&into).min_depth(1).into_iter().flatten() {
                assert!(!e.path_is_symlink(), "{n}: symlink {} left", e.path().display());
            }
        }
        // the same 7z writer with a plain name unpacks fine, so the refusals above are the path guard's
        let ok7 = tar("ok.7z", &["--format", "7zip", "x.txt"]);
        let root = unpack(&ok7, &base.join("ok7.out")).unwrap();
        assert_eq!(std::fs::read_to_string(root.join("x.txt")).unwrap(), "x");
        let e = unpack(&d.path().join("dotdot.7z"), &base.join("dd7.out")).unwrap_err();
        assert!(format!("{e:#}").contains("points outside the folder"), "{e:#}");
        for f in ["escaped.txt", "escaped7.txt", "abs-escaped.txt", "abs7-escaped.txt"] {
            assert!(!outside(f), "{f} was written outside the folder");
        }
        assert_eq!(std::fs::read_to_string(&victim).unwrap(), "secret");
    }

    #[test]
    fn versions_become_store_safe() {
        assert_eq!(store_version("v0.9.4"), "0.9.4");
        assert_eq!(store_version("edge 2026/10"), "edge-2026-10");
    }

    #[test]
    fn unpack_picks_single_top_folder() {
        let d = tempfile::tempdir().unwrap();
        let src = d.path().join("src/OptiScaler");
        std::fs::create_dir_all(&src).unwrap();
        std::fs::write(src.join("OptiScaler.dll"), b"x").unwrap();
        let zip = d.path().join("a.zip");
        let st = Command::new("bsdtar").arg("-a").arg("-cf").arg(&zip).arg("-C").arg(d.path().join("src")).arg("OptiScaler").status();
        if !st.is_ok_and(|s| s.success()) {
            assert!(!crate::testutil::have_bsdtar("updates"), "bsdtar is installed but failed");
            return;
        }
        let root = unpack(&zip, &d.path().join("out")).unwrap();
        assert!(root.ends_with("OptiScaler") && root.join("OptiScaler.dll").is_file());
    }
}
