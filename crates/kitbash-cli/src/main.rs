// kitbash is Copyright (C) 2026 by Eugene Flanagin. Licensed under the MIT License.
use anyhow::{Context, Result};
use clap::{Args, Parser, Subcommand};
use kitbash_core::{requirements, authenticode, dlssver, goverlay, launchlog, drirc, install, nrpack, library, log, optiscaler, proxy, store, updates, InstallMode};
use std::collections::BTreeMap;
use std::path::PathBuf;

#[derive(Parser)]
#[command(name = "kitbash", version, about = "Mod manager for Wine/Proton games: central pack store + per-game installs")]
struct Cli {
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Scan Steam, Heroic, Lutris and manual games
    Scan {
        #[arg(long)]
        json: bool,
        /// Only games that ship an upscaler DLL (DLSS/FSR/XeSS)
        #[arg(long)]
        upscaler: bool,
        /// Only games that ship DLSS themselves
        #[arg(long)]
        dlss: bool,
    },
    /// Add a game by its exe
    AddGame { title: String, exe: PathBuf },
    /// What happened the last time Steam started a game (or APPID)
    LaunchLog {
        appid: Option<u32>,
        #[arg(long)]
        json: bool,
    },
    /// What kitbash can use, what's missing and how to get it (--fetch ID downloads it)
    Setup {
        #[arg(long)]
        fetch: Option<String>,
    },
    /// GOverlay's global launch config, as kitbash sees it
    Goverlay,
    /// DLSS versions in a game: show, snapshot a baseline, swap, profiles
    #[command(subcommand)]
    Dlss(DlssCmd),
    /// Check DLL/EXE Authenticode signatures: was the file changed after signing?
    VerifySig {
        files: Vec<PathBuf>,
        #[arg(long)]
        json: bool,
    },
    /// Pack store commands
    #[command(subcommand)]
    Pack(PackCmd),
    /// Install the active version of a pack into a game
    Install {
        game: String,
        pack: String,
        #[arg(long, value_enum, default_value = "link")]
        mode: ModeArg,
        /// Install despite anti-cheat / OptiScaler collisions
        #[arg(long)]
        force: bool,
        /// Proxy name for packs with a loader (dxgi, winmm, version …); default: dxgi.dll when it is free
        #[arg(long = "as")]
        as_name: Option<String>,
    },
    /// Check pack sources (GOverlay, GitHub, GitLab) for releases newer than the active version
    Updates {
        /// Download/import and activate this pack's newest newer release
        #[arg(long)]
        fetch: Option<String>,
        /// Also fetch when the source publishes no SHA-256 (the download can't be checked)
        #[arg(long)]
        allow_unverified: bool,
    },
    /// Keep a game on its installed pack version (Sync skips it); --off to release
    Pin {
        game: String,
        #[arg(long)]
        off: bool,
    },
    /// OptiScaler: import GOverlay's builds, edit a game's OptiScaler.ini, read its log
    #[command(subcommand)]
    Optiscaler(OptiCmd),
    /// Proxy DLL names for loader packs (OptiScaler and similar): which are free in a game
    #[command(subcommand)]
    Proxy(ProxyCmd),
    /// Remove a pack from a game and restore its original files
    Uninstall {
        /// The game (key or title)
        #[arg(required_unless_present = "dir", conflicts_with = "dir")]
        game: Option<String>,
        /// The folder kitbash installed into, for a game no longer in the library
        #[arg(long)]
        dir: Option<PathBuf>,
    },
    /// Move every managed game to the active pack versions
    Sync,
    /// List managed games
    Status,
    /// OptiScaler + NR/RR pack: DLSSNR-AMD (Vulkan NR) and an RR plugin (OtterRR, OpenRR) as OptiScaler plugins
    #[command(subcommand)]
    Nr(NrCmd),
    /// Mesa drirc driver profiles, through drirc Profile Manager (its JSON command line)
    Drirc(DrircArgs),
    /// OptiScaler .asi plugins in a game and whether OptiScaler loads them
    Plugins {
        game: String,
        /// Set [Plugins] LoadAsiPlugins=true in the game's OptiScaler.ini
        #[arg(long)]
        load_on: bool,
    },
    /// Show the manager log
    Log {
        #[arg(default_value_t = 40)]
        lines: usize,
    },
}

#[derive(Subcommand)]
enum PackCmd {
    /// Import a dir, .zip or single file as a new pack version (becomes active)
    Import {
        source: PathBuf,
        #[arg(long)]
        id: String,
        #[arg(long)]
        version: String,
        #[arg(long)]
        name: Option<String>,
        #[arg(long, default_value_t = 1)]
        abi: u32,
        /// Wine DLL override needed (repeatable), e.g. --override dxgi
        #[arg(long = "override")]
        overrides: Vec<String>,
        /// Install file under another name: --rename OptiScaler.dll=dxgi.dll
        #[arg(long = "rename")]
        renames: Vec<String>,
        #[arg(long, default_value = "")]
        notes: String,
        /// The loader file that can be installed under any proxy DLL name (e.g. OptiScaler.dll)
        #[arg(long)]
        proxy: Option<String>,
    },
    List,
    Activate { id: String, version: String },
    Verify { id: String, version: Option<String> },
    Remove { id: String, version: String },
}

#[derive(Subcommand)]
enum DlssCmd {
    /// DLSS files in GAME, the baseline and the versions available
    Show { game: String },
    /// Put your own nvngx_dlss.dll / nvngx_dlssd.dll / nvngx_dlssg.dll into the store (kitbash never downloads them)
    Import { files: Vec<PathBuf> },
    /// Snapshot the game's current DLSS files as its Baseline (--force retakes)
    Baseline {
        game: String,
        #[arg(long)]
        force: bool,
    },
    /// Put a version into GAME: KIND = sr|rr|fg, VERSION = baseline or a store version.
    /// All files of KIND (DLSS 1.x copies kept) unless --file names one.
    Set {
        game: String,
        kind: String,
        version: String,
        #[arg(long)]
        file: Option<String>,
    },
    /// List profiles, or apply one to GAME
    Profile {
        name: Option<String>,
        #[arg(long)]
        game: Option<String>,
        /// Save NAME with choices like sr=310.9.16 rr=baseline
        #[arg(long = "save", num_args = 1..)]
        save: Vec<String>,
    },
}

#[derive(Subcommand)]
enum NrCmd {
    /// Does this PC have what the NR/RR plugins need (RADV, Mesa, Vulkan features, RDNA4, GE-Proton)?
    System,
    /// Download the newest official DLSSNR-AMD, OtterRR, OpenRR plugin and OptiScaler-nightly release files
    /// (SHA-256 checked). OtterRR is PolyForm Noncommercial 1.0.0: personal, noncommercial use only
    Fetch {
        /// Count prereleases too (OtterRR publishes some builds as prereleases)
        #[arg(long)]
        pre: bool,
        /// Also copy each file into this folder (the download cache can be cleaned)
        #[arg(long)]
        keep: Option<PathBuf>,
    },
    /// Lay out OptiScaler + dlssnr-amd.asi (+ an RR plugin, models) as a game folder, ready for `pack import`
    Assemble {
        /// DLSSNR-AMD's Linux package (.tar.gz or unpacked folder; 0.0.9, 0.1.0 and 0.1.1 layouts)
        #[arg(long)]
        mochi: PathBuf,
        /// An RR plugin release zip: OtterRR (OtterRR-v*.zip), an older OpenRR-ASI build, or upstream
        /// OpenRR's openrr-amd-asi-*.zip. One RR plugin per pack
        #[arg(long, visible_alias = "rr")]
        openrr: Option<PathBuf>,
        /// Your own copy of NVIDIA's nvngx_dlssd.dll, for games that ship another version (OtterRR:
        /// 310.9.1 or 310.9.16; see `nr pack-info`). kitbash never downloads it
        #[arg(long)]
        dlssd: Option<PathBuf>,
        /// Another OptiScaler v10 build (release .7z/.zip or folder) instead of Mochi's bundled one
        #[arg(long)]
        optiscaler: Option<PathBuf>,
        /// Mochi's language pack zip (Chinese, Japanese, Korean menus)
        #[arg(long)]
        lang: Option<PathBuf>,
        /// Folder with YOUR OWN model files (CC_*.bin). kitbash ships, makes and downloads none;
        /// you are responsible for having the right to use them
        #[arg(long)]
        models: Option<PathBuf>,
        /// Plain NR processing instead of the RenoDX style
        #[arg(long)]
        wilsjo2: bool,
        #[arg(long)]
        out: PathBuf,
        /// Also import the result into the store as optiscaler-nr@VERSION
        #[arg(long)]
        import_as: Option<String>,
        /// Make the imported version the active one (default: the active version stays as it was)
        #[arg(long)]
        activate: bool,
    },
    /// What an NR/RR pack carries: OptiScaler, RR plugin and dlssd versions, and which networks have their weights
    PackInfo {
        /// optiscaler-nr@VERSION, VERSION, or a folder
        pack: String,
        #[arg(long)]
        json: bool,
    },
    /// Write an NR pack in the layout GOverlay's DLSS-NR mode reads (never into GOverlay's program or OptiScaler folders)
    ExportGoverlay {
        /// optiscaler-nr@VERSION, VERSION, or a folder
        pack: String,
        /// New or empty folder to write dlss-nr-rdna4/, dlss-nr-models/ and EXPORT.txt into
        out: PathBuf,
    },
}

#[derive(Args)]
#[command(after_help = "GAME is a kitbash game key (steam:APPID), a game title, or a program name (Game-Win64-Shipping.exe).\nAll reads and writes go through drirc Profile Manager's --json command line; writes are backed up first.")]
struct DrircArgs {
    /// Use this drirc file instead of ~/.drirc (also KITBASH_DRIRC)
    #[arg(long, global = true)]
    drirc: Option<PathBuf>,
    #[command(subcommand)]
    cmd: DrircCmd,
}

#[derive(Subcommand)]
enum DrircCmd {
    /// Your profiles in ~/.drirc (--all adds the system ones for games kitbash knows)
    List {
        /// Only profiles that match this program name
        #[arg(long)]
        exe: Option<String>,
        #[arg(long)]
        all: bool,
    },
    /// Every profile that applies to GAME and the options that end up in effect
    Show {
        game: String,
        /// radv, radeonsi, zink or all (default: all)
        #[arg(long)]
        driver: Option<String>,
    },
    /// Set OPTION=VALUE in GAME's own profile (the diff is printed; a backup is made first)
    Set {
        game: String,
        option: String,
        value: String,
        #[arg(long, default_value = "radv")]
        driver: String,
        /// executable (default), application_name_match or executable_regexp
        #[arg(long)]
        match_key: Option<String>,
        /// Show the diff only, write nothing
        #[arg(long)]
        dry_run: bool,
    },
    /// Remove OPTION (or with --all the whole profile) from GAME's own profile
    Unset {
        game: String,
        option: Option<String>,
        #[arg(long)]
        all: bool,
        #[arg(long, default_value = "radv")]
        driver: String,
        #[arg(long)]
        match_key: Option<String>,
        #[arg(long)]
        dry_run: bool,
    },
    /// Open drirc Profile Manager's window on GAME
    Open { game: Option<String> },
    /// Known fixes kitbash can apply, and whether this Mesa has their options
    Recipes,
    /// Apply a recipe to GAME: shows the diff, writes only with --yes
    ApplyRecipe {
        recipe: String,
        game: String,
        /// Write it (without this, only the diff is shown)
        #[arg(long)]
        yes: bool,
    },
}

#[derive(Subcommand)]
enum OptiCmd {
    /// OptiScaler builds GOverlay has downloaded
    Builds,
    /// Import a GOverlay build (edge or stable) as pack `optiscaler`
    Import { channel: String },
    /// Show a game's OptiScaler.ini settings (changed ones only unless --all)
    Ini {
        game: String,
        #[arg(long)]
        all: bool,
    },
    /// Change settings: Section.Key=value …
    Set { game: String, changes: Vec<String> },
    /// What the game's OptiScaler.log says
    Log { game: String },
}

#[derive(Subcommand)]
enum ProxyCmd {
    /// The names a loader pack can use in GAME, which are free, and the one `install` would use
    Names { game: String, pack: String },
}

#[derive(Clone, Copy, clap::ValueEnum)]
enum ModeArg {
    Link,
    Copy,
}

fn main() -> Result<()> {
    // exit quietly when output is cut short (e.g. `kitbash scan | head`)
    unsafe {
        libc::signal(libc::SIGPIPE, libc::SIG_DFL);
    }
    match Cli::parse().cmd {
        Cmd::Scan { json, upscaler, dlss } => {
            let mut games = library::scan()?;
            if upscaler {
                games.retain(|g| !g.upscalers.is_empty());
            }
            if dlss {
                games.retain(|g| g.has_dlss());
            }
            if json {
                println!("{}", serde_json::to_string_pretty(&games)?);
            } else {
                for g in &games {
                    let mut tags = Vec::new();
                    if g.optiscaler.is_some() {
                        tags.push("optiscaler".to_string());
                    }
                    if !g.anticheat.is_empty() {
                        tags.push(format!("AC:{}", g.anticheat.join("+")));
                    }
                    if let Some(m) = &g.managed {
                        tags.push(m.clone());
                    }
                    println!(
                        "{:<22} {:<40} {} [{}]",
                        g.key,
                        g.title.chars().take(40).collect::<String>(),
                        g.upscalers.join(","),
                        tags.join(" ")
                    );
                }
                eprintln!("{} game(s)", games.len());
            }
        }
        Cmd::AddGame { title, exe } => library::add_manual(&title, &exe)?,
        Cmd::LaunchLog { appid, json } => {
            let l = launchlog::collect(appid);
            if json {
                println!("{}", serde_json::to_string_pretty(&l)?);
            } else {
                println!("{} (app {}), started {}", l.title.as_deref().unwrap_or("?"), l.appid.map(|a| a.to_string()).unwrap_or("?".into()), l.started.as_deref().unwrap_or("?"));
                println!("=> {}\n", l.verdict);
                for x in &l.steam {
                    println!("{} {:5} {}", x.time, x.level, x.text);
                }
                for e in l.exits.iter().filter(|e| e.main) {
                    println!("{} exit {} (launch command): {}", e.time, e.code, e.meaning);
                }
                let helpers = l.exits.iter().filter(|e| !e.main).count();
                if helpers > 0 {
                    println!("  + {helpers} helper process exit(s): {}", {
                        let mut c: Vec<String> = l.exits.iter().filter(|e| !e.main).map(|e| e.code.to_string()).collect();
                        c.dedup();
                        c.join(", ")
                    });
                }
                for f in &l.files {
                    println!("\n--- {} ({}, modified {}{})", f.name, f.path.display(), f.modified, if f.fresh { ", during this launch" } else { "" });
                    for x in f.lines.iter().rev().take(15).rev() {
                        println!("  {}", x.text);
                    }
                }
            }
        }
        Cmd::Dlss(d) => match d {
            DlssCmd::Import { files } => {
                for f in &files {
                    let r = dlssver::import_dll(f)?;
                    println!("{}: {}@{} is in the store and active ({})", f.display(), r.pack, r.version, r.kind);
                    if let Some(w) = r.warning {
                        println!("  ! {w}");
                    }
                }
            }
            DlssCmd::Show { game } => {
                let v = dlssver::view(&library::find(&game)?)?;
                for f in &v.files {
                    println!("{:2} {:<60} {:<12} {:<24} {}{}", f.kind, f.rel, f.version.as_deref().unwrap_or("?"), f.signature, f.matches.as_deref().unwrap_or(""), if f.optiscaler { " (OptiScaler's copy)" } else { "" });
                }
                match &v.baseline {
                    Some(b) => println!("baseline: taken {} ({} files)", b.taken_at, b.files.len()),
                    None => println!("baseline: not taken yet (taken automatically before the first change)"),
                }
                for d in v.baseline.iter().flat_map(|b| &b.doubts) {
                    println!("  ? {d}");
                }
                for x in &v.versions {
                    println!("  {} {:<10} {:<40} {}", x.kind, x.id, x.label, x.signature);
                }
                for w in &v.warnings {
                    println!("! {w}");
                }
            }
            DlssCmd::Baseline { game, force } => {
                let b = dlssver::snapshot(&library::find(&game)?, force)?;
                println!("baseline taken {} ({} files)", b.taken_at, b.files.len());
                for d in &b.doubts {
                    println!("  ? {d}");
                }
            }
            DlssCmd::Set { game, kind, version, file } => {
                let v = dlssver::apply(&library::find(&game)?, &kind, &version, file.as_deref())?;
                for f in v.files.iter().filter(|f| f.kind == kind) {
                    println!("{} now {} ({})", f.rel, f.version.as_deref().unwrap_or("?"), f.matches.as_deref().unwrap_or("?"));
                }
            }
            DlssCmd::Profile { name, game, save } => match (name, game) {
                (Some(n), _) if !save.is_empty() => {
                    let choices = save.iter().filter_map(|s| s.split_once('=')).map(|(k, v)| (k.to_string(), v.to_string())).collect();
                    dlssver::save_profile(&n, &choices)?;
                    println!("saved profile {n}");
                }
                (Some(n), Some(g)) => {
                    dlssver::apply_profile(&library::find(&g)?, &n)?;
                    println!("applied {n} to {g}");
                }
                _ => {
                    for (n, c) in dlssver::profiles() {
                        println!("{n}: {}", c.iter().map(|(k, v)| format!("{k}={v}")).collect::<Vec<_>>().join(" "));
                    }
                }
            },
        },
        Cmd::Setup { fetch } => {
            if let Some(id) = fetch {
                println!("{}", requirements::fetch(&id)?);
            } else {
                for r in requirements::check() {
                    let mark = match r.status.as_str() { "ok" => "✓", "warn" => "!", _ if r.optional => "–", _ => "✗" };
                    println!("{mark} {:<48} {}", r.name, r.detail);
                    for a in &r.actions {
                        match a.kind.as_str() {
                            "download" => println!("      kitbash setup --fetch {}   # {}", a.arg, a.label),
                            "command" => println!("      {}   # {}", a.arg, a.label),
                            "url" => println!("      {}   # {}", a.arg, a.label),
                            _ => println!("      ({})", a.label),
                        }
                    }
                }
            }
        }
        Cmd::Goverlay => {
            let s = goverlay::status();
            if !s.installed {
                println!("GOverlay isn't installed; kitbash doesn't need it.");
            } else {
                println!("[Config]");
                for k in &s.config {
                    println!("  {}={}  {}", k.key, k.value, k.help);
                }
                println!("[Env]");
                for e in &s.env {
                    match &e.value {
                        Some(v) => println!("  {}={}", e.key, v),
                        None => println!("  {} (launch wrapper, {})", e.key, if e.found == Some(true) { "installed" } else { "NOT installed" }),
                    }
                }
                for w in &s.warnings {
                    println!("! {w}");
                }
            }
        }
        Cmd::VerifySig { files, json } => {
            let mut modified = false;
            let mut rows = Vec::new();
            for f in &files {
                let r = authenticode::check(f);
                modified |= matches!(r, Ok(authenticode::SigStatus::Modified { .. }));
                if json {
                    rows.push(serde_json::json!({
                        "file": f,
                        "result": r.as_ref().map_err(|e| format!("{e:#}")).map(|s| serde_json::to_value(s).unwrap()),
                    }));
                } else {
                    match r {
                        Ok(s) => println!("{}: {}", f.display(), s.summary()),
                        Err(e) => println!("{}: error: {e:#}", f.display()),
                    }
                }
            }
            if json {
                println!("{}", serde_json::to_string_pretty(&rows)?);
            }
            if modified {
                std::process::exit(1);
            }
        }
        Cmd::Pack(p) => match p {
            PackCmd::Import { source, id, version, name, abi, overrides, renames, notes, proxy } => {
                let renames: BTreeMap<String, String> = renames
                    .iter()
                    .filter_map(|r| r.split_once('=').map(|(a, b)| (a.into(), b.into())))
                    .collect();
                let p = store::import(
                    &source,
                    store::ImportOpts { id, name, version, abi, dll_overrides: overrides, renames, notes, proxy },
                )?;
                println!("imported {}@{} ({} files)\nlaunch options: {}", p.id, p.version, p.files.len(), p.launch_options());
                for f in p.files.iter().filter(|f| authenticode::is_pe_name(&f.src)) {
                    if let Ok(s) = authenticode::check(&p.dir().join(&f.src)) {
                        println!("  signature {}: {}", f.src, s.summary());
                    }
                }
            }
            PackCmd::List => {
                let reg = store::registry()?;
                for p in store::list() {
                    let act = reg.packs.get(&p.id).is_some_and(|e| e.active == p.version);
                    println!("{} {}@{}  ABI {}  {} files  {}", if act { "*" } else { " " }, p.id, p.version, p.abi, p.files.len(), p.name);
                }
            }
            PackCmd::Activate { id, version } => store::activate(&id, &version)?,
            PackCmd::Verify { id, version } => {
                let p = match version {
                    Some(v) => store::load(&id, &v)?,
                    None => store::active(&id)?,
                };
                let bad = store::verify(&p)?;
                if bad.is_empty() {
                    println!("{}@{}: all {} files OK", p.id, p.version, p.files.len());
                } else {
                    anyhow::bail!("{}@{}: damaged: {}", p.id, p.version, bad.join(", "));
                }
            }
            PackCmd::Remove { id, version } => store::remove(&id, &version)?,
        },
        Cmd::Install { game, pack, mode, force, as_name } => {
            let g = library::find(&game)?;
            let mode = match mode {
                ModeArg::Link => InstallMode::Link,
                ModeArg::Copy => InstallMode::Copy,
            };
            if store::active(&pack)?.proxy.is_some() {
                proxy::install(&g, &pack, mode, force, as_name.as_deref())?;
                library::refresh(&g.key)?;
                let r = proxy::record(&g).unwrap_or_default();
                println!("installed {pack} into {} as {}", g.target_dir().display(), r.current);
                match &g.prefix {
                    Some(p) => println!("DLL override {}=native,builtin set in {}; no launch options needed.", r.current.trim_end_matches(".dll"), p.display()),
                    None => println!("No Wine prefix known: add WINEDLLOVERRIDES=\"{}=n,b\" to the launch options.", r.current.trim_end_matches(".dll")),
                }
            } else {
                anyhow::ensure!(as_name.is_none(), "{pack} has no loader file marked (import it with --proxy)");
                let s = install::install(&g, &pack, mode, force)?;
                library::refresh(&g.key)?;
                println!("installed {}@{} into {}", s.pack, s.version, g.target_dir().display());
                println!("Steam launch options: {}", s.launch_options);
            }
        }
        Cmd::Updates { fetch, allow_unverified } => {
            let (av, errs) = updates::check();
            for e in &errs {
                eprintln!("could not check {e}");
            }
            if let Some(pack) = fetch {
                let a = av
                    .iter()
                    .filter(|a| a.pack == pack && a.newer)
                    .max_by(|x, y| updates::version_cmp(&x.version, &y.version))
                    .ok_or_else(|| anyhow::anyhow!("no newer release for {pack} than the active version"))?;
                if updates::is_raw(a) {
                    let f = updates::fetch_raw(a)?;
                    println!("{} {} downloaded and checked: {}", a.pack, a.version, f.display());
                } else {
                    let (p, left) = updates::fetch_report(a, allow_unverified)?;
                    for l in &left {
                        println!("left out: {l}");
                    }
                    println!("{}@{} is now active. Run 'kitbash sync' to move games to it.", p.id, p.version);
                }
            } else {
                let wp = av.iter().map(|a| a.pack.len()).max().unwrap_or(0).max(12);
                let ws = av.iter().map(|a| a.source.len()).max().unwrap_or(0).max(22);
                let wv = av.iter().map(|a| a.version.len()).max().unwrap_or(0).max(12);
                for a in &av {
                    println!(
                        "{:<wp$} {:<ws$} {:<wv$} {}{}",
                        a.pack,
                        a.source,
                        a.version,
                        if a.active.as_deref() == Some(a.version.as_str()) {
                            "active"
                        } else if !a.newer {
                            "not newer"
                        } else if a.in_store {
                            "newer, in store"
                        } else {
                            "newer, available"
                        },
                        a.active.as_ref().filter(|v| v.as_str() != a.version).map(|v| format!(" (active: {v})")).unwrap_or_default()
                    );
                }
            }
        }
        Cmd::Pin { game, off } => {
            let g = library::find(&game)?;
            if off {
                updates::pin(&g.key, None)?;
                println!("{} follows the active pack version again.", g.title);
            } else {
                let s = install::read_state(&g.target_dir()).ok_or_else(|| anyhow::anyhow!("nothing installed in {}", g.title))?;
                updates::pin(&g.key, Some(&s.version))?;
                println!("{} is kept on {}@{}.", g.title, s.pack, s.version);
            }
        }
        Cmd::Optiscaler(o) => match o {
            OptiCmd::Builds => {
                for b in optiscaler::goverlay_builds() {
                    println!("{:<7} {:<36} {}{}", b.channel, b.version, b.dir.display(), if b.imported { "  (in store)" } else { "" });
                }
            }
            OptiCmd::Import { channel } => {
                let (p, left) = optiscaler::import_goverlay_report(&channel)?;
                for l in &left {
                    println!("left out: {l}");
                }
                println!("optiscaler@{} is the active pack ({} files). Install it with: kitbash install <game> optiscaler", p.version, p.files.len());
            }
            OptiCmd::Ini { game, all } => {
                let doc = optiscaler::read_ini(&library::find(&game)?)?;
                println!("{}", doc.path.display());
                for k in doc.keys.iter().filter(|k| all || k.value != "auto") {
                    println!("  [{}] {}={}", k.section, k.name, k.value);
                }
            }
            OptiCmd::Set { game, changes } => {
                let g = library::find(&game)?;
                let ch: Vec<(String, String, String)> = changes
                    .iter()
                    .map(|c| {
                        let (sk, v) = c.split_once('=').ok_or_else(|| anyhow::anyhow!("expected Section.Key=value, got {c}"))?;
                        let (s, k) = sk.split_once('.').ok_or_else(|| anyhow::anyhow!("expected Section.Key=value, got {c}"))?;
                        Ok((s.to_string(), k.to_string(), v.to_string()))
                    })
                    .collect::<Result<_>>()?;
                let doc = optiscaler::write_ini(&g, &ch)?;
                println!("saved {}", doc.path.display());
            }
            OptiCmd::Log { game } => match optiscaler::read_log(&library::find(&game)?) {
                None => println!("No OptiScaler.log in the game folder (OptiScaler writes it when [Log] LogToFile=true)."),
                Some(f) => {
                    println!("{} (written {})", f.path.display(), f.modified);
                    match &f.working_as {
                        Some(n) => println!("OptiScaler loaded as {n}."),
                        None => println!("The log has no \"working as\" line."),
                    }
                    for e in &f.errors {
                        println!("  {e}");
                    }
                }
            },
        },
        Cmd::Proxy(p) => match p {
            ProxyCmd::Names { game, pack } => {
                let g = library::find(&game)?;
                let pl = proxy::plan(&g, &store::active(&pack)?)?;
                for c in &pl.candidates {
                    let mark = if pl.current.as_deref() == Some(c.name.as_str()) { "*" } else if pl.pick.as_deref() == Some(c.name.as_str()) { ">" } else { " " };
                    println!("{mark} {:<12} {}", c.name, c.slot);
                }
                if pl.pick.is_none() {
                    println!("{} is taken: install with --as NAME (one of the free names).", proxy::NAMES[0]);
                }
            }
        },
        Cmd::Uninstall { game: None, dir: Some(dir) } => {
            let s = install::read_state(&dir).ok_or_else(|| anyhow::anyhow!("nothing installed in {} (no .kitbash/state.json)", dir.display()))?;
            let kept = install::uninstall_dir(&dir)?;
            proxy::forget_key(&s.game_key)?;
            println!("uninstalled {}@{} from {}", s.pack, s.version, dir.display());
            if !kept.is_empty() {
                println!("kept files you modified in .kitbash/modified: {}", kept.join(", "));
            }
        }
        Cmd::Uninstall { game, .. } => {
            let game = game.unwrap_or_default();
            let g = library::find(&game)?;
            let kept = install::uninstall(&g)?;
            proxy::forget(&g)?;
            library::refresh(&g.key)?;
            println!("uninstalled from {}", g.target_dir().display());
            if !kept.is_empty() {
                println!("kept files you modified in .kitbash/modified: {}", kept.join(", "));
            }
        }
        Cmd::Sync => {
            for r in install::sync()? {
                println!("{}: {} -> {}: {}", r.dir.display(), r.from, r.to, r.status);
            }
        }
        Cmd::Status => {
            for (d, s) in install::installs() {
                println!("{:<22} {}@{} ({:?})  {}\n    {}", s.game_key, s.pack, s.version, s.mode, d.display(), s.launch_options);
            }
        }
        Cmd::Nr(n) => match n {
            NrCmd::System => {
                for c in nrpack::system_checks() {
                    println!("[{}] {:<46} {}", if c.ok { " ok " } else { "MISS" }, c.what, c.detail);
                }
            }
            NrCmd::Fetch { pre, keep } => {
                let (srcs, warns) = updates::raw_sources_checked(pre);
                let (av, mut errs) = updates::check_sources(&srcs);
                errs.splice(0..0, warns);
                for e in &errs {
                    eprintln!("could not check {e}");
                }
                if let Some(k) = &keep {
                    std::fs::create_dir_all(k)?;
                }
                let mut ok = 0;
                for a in &av {
                    match updates::fetch_raw(a) {
                        Ok(f) => {
                            ok += 1;
                            println!("{} {}: {}", a.pack, a.version, f.display());
                            if a.pack == updates::OTTERRR_PACK {
                                println!("    OtterRR is PolyForm Noncommercial 1.0.0: personal, noncommercial use only (see its LICENSE and NOTICE)");
                            }
                            if let Some(k) = &keep {
                                let to = k.join(f.file_name().unwrap());
                                std::fs::copy(&f, &to)?;
                                println!("    kept as {}  (sha256 {})", to.display(), a.sha256.as_deref().unwrap_or(""));
                            }
                        }
                        Err(e) => eprintln!("{} {}: {e:#}", a.pack, a.version),
                    }
                }
                if ok == 0 {
                    anyhow::bail!("nothing was downloaded");
                }
            }
            NrCmd::PackInfo { pack, json } => {
                let (dir, label) = nr_pack_dir(&pack)?;
                let i = nrpack::pack_info(&dir)?;
                if json {
                    println!("{}", serde_json::to_string_pretty(&i)?);
                } else {
                    println!("{label}  ({})", dir.display());
                    println!("  OptiScaler   {}", i.optiscaler.as_deref().unwrap_or("-"));
                    println!("  NR plugin    {}", if i.nr { "dlssnr-amd.asi" } else { "not in the pack" });
                    let rr = i.rr.map(|k| format!("{} {}", k.label(), i.openrr.as_deref().unwrap_or("?")));
                    println!("  RR plugin    {}", rr.as_deref().unwrap_or("not in the pack"));
                    if let Some(l) = &i.rr_licence {
                        println!("  RR licence   {l}");
                    }
                    match (&i.dlssd, i.rr.is_some()) {
                        (Some(d), true) => println!("  nvngx_dlssd  {d} (this RR plugin reads {})", i.dlssd_ok_for_openrr.join(" or ")),
                        (Some(d), false) => println!("  nvngx_dlssd  {d}"),
                        (None, true) => println!("  nvngx_dlssd  not in the pack: the game's own must be {}", i.dlssd_ok_for_openrr.join(" or ")),
                        (None, false) => {}
                    }
                    println!("  starts with  {}", i.start_model.as_deref().unwrap_or("-"));
                    for n in &i.networks {
                        println!("  [{}] {:<30} {}", if n.ready { " ok " } else { "MISS" }, n.name, n.detail);
                    }
                    for w in &i.warnings {
                        println!("  warning: {w}");
                    }
                }
            }
            NrCmd::ExportGoverlay { pack, out } => {
                let (dir, label) = nr_pack_dir(&pack)?;
                for n in nrpack::export_goverlay(&dir, &out, &label)? {
                    println!("- {n}");
                }
                println!("Exported to {}. Read {} for the manual copy steps.", out.display(), out.join("EXPORT.txt").display());
            }
            NrCmd::Assemble { mochi, openrr, dlssd, optiscaler, lang, models, wilsjo2, out, import_as, activate } => {
                let parts = nrpack::Parts { mochi, openrr, dlssd, models, wilsjo2_style: wilsjo2, optiscaler, lang };
                let notes = nrpack::assemble(&parts, &out)?;
                for n in &notes {
                    println!("- {n}");
                }
                println!("Assembled in {}", out.display());
                if let Some(v) = import_as {
                    let rr = nrpack::pack_info(&out).ok().and_then(|i| i.rr);
                    let was = store::registry()?.packs.get(nrpack::PACK_ID).map(|e| e.active.clone());
                    let p = store::import_with(
                        &out,
                        store::ImportOpts {
                            id: nrpack::PACK_ID.into(),
                            name: Some("OptiScaler + DLSS-NR (Vulkan) + RR plugin".into()),
                            version: v,
                            abi: 1,
                            dll_overrides: vec![],
                            renames: Default::default(),
                            notes: format!(
                                "OptiScaler v10 + dlssnr-amd.asi{} (see `kitbash nr pack-info`)",
                                rr.map(|k| format!(" + {} ({})", k.plugin(), k.label())).unwrap_or_default()
                            ),
                            proxy: Some("OptiScaler.dll".into()),
                        },
                        activate,
                    )?;
                    println!("Imported {}@{} ({} files).", p.id, p.version, p.files.len());
                    match (activate, was) {
                        (false, Some(w)) if w != p.version => {
                            println!("The active version stays {}@{w}. Make this one active with: kitbash pack activate {} {}", p.id, p.id, p.version);
                        }
                        _ => println!("It is now the active version. Install with: kitbash install GAME {}", p.id),
                    }
                }
            }
        },
        Cmd::Drirc(a) => drirc_cmd(a)?,
        Cmd::Plugins { game, load_on } => {
            let g = library::find(&game)?;
            if load_on {
                optiscaler::write_ini(&g, &[("Plugins".into(), "LoadAsiPlugins".into(), "true".into())])?;
            }
            let st = nrpack::plugins_in(&g.target_dir());
            match &st.load_asi {
                Some(v) => println!("{}: [Plugins] LoadAsiPlugins={v}", g.title),
                None => println!("{}: no OptiScaler.ini beside the exe", g.title),
            }
            for p in &st.plugins {
                println!("  {}  ({})", p.name, p.path.display());
            }
            if st.plugins.is_empty() {
                println!("  no .asi plugins");
            }
            for w in &st.warnings {
                println!("  warning: {w}");
            }
        }
        Cmd::Log { lines } => println!("{}", log::tail(lines)),
    }
    Ok(())
}

fn print_write(w: &drirc::WriteResult, warnings: &[String]) {
    for x in warnings {
        println!("! {x}");
    }
    if !w.changed {
        println!("No change: {} already says that.", w.path);
        return;
    }
    print!("{}", w.diff);
    if !w.diff.ends_with('\n') {
        println!();
    }
    if w.dry_run {
        println!("Dry run: nothing was written to {}.", w.path);
    } else {
        println!("Saved {}{}", w.path, w.backup.as_ref().map(|b| format!(" (backup: {b})")).unwrap_or_else(|| " (new file, nothing to back up)".into()));
    }
}

fn game_label(g: &drirc::GameRef) -> String {
    let mut s = format!("{} ({})", g.title, g.key);
    if let Some(n) = &g.nr {
        s.push_str(&format!(" [NR: {n}]"));
    } else if g.optiscaler {
        s.push_str(" [OptiScaler]");
    }
    s
}

fn drirc_cmd(a: DrircArgs) -> Result<()> {
    let m = drirc::Manager::locate(a.drirc)?;
    let games = || library::cached().unwrap_or_default();
    match a.cmd {
        DrircCmd::List { exe, all } => {
            let rows = drirc::profile_rows(m.list(if all { "all" } else { "user" }, None, exe.as_deref())?, &games());
            let rows: Vec<_> = rows
                .into_iter()
                .filter(|r| exe.as_deref().is_none_or(|x| r.exe.as_deref().is_some_and(|e| e.eq_ignore_ascii_case(x))))
                .collect();
            if rows.is_empty() {
                println!("No profiles{}.", exe.map(|x| format!(" for {x}")).unwrap_or_default());
                return Ok(());
            }
            let w_id = rows.iter().map(|r| r.entry.id.len()).max().unwrap_or(0).max(8);
            let w_match = rows.iter().map(|r| r.match_label.chars().count()).max().unwrap_or(0).clamp(5, 60);
            println!("{:<6} {:<8} {:<w_id$} {:<w_match$} {:>7}  Game", "Source", "Driver", "Entry", "Match", "Options");
            for r in &rows {
                let lbl: String = r.match_label.chars().take(60).collect();
                println!(
                    "{:<6} {:<8} {:<w_id$} {:<w_match$} {:>7}  {}",
                    r.entry.source,
                    r.entry.driver,
                    r.entry.id,
                    lbl,
                    r.entry.options.len(),
                    r.games.iter().map(game_label).collect::<Vec<_>>().join(", ")
                );
            }
        }
        DrircCmd::Show { game, driver } => {
            let (exe, g) = drirc::resolve_game(&game, &games())?;
            let d = m.show(&exe, driver.as_deref())?;
            println!("{exe}{}", g.as_ref().map(|g| format!("  ({})", game_label(&drirc::GameRef::of(g)))).unwrap_or_default());
            let entries: Vec<drirc::Entry> = serde_json::from_value(d["entries"].clone()).unwrap_or_default();
            if entries.is_empty() {
                println!("  No profile applies.");
            }
            for (e, st) in entries.iter().zip(d["entries"].as_array().into_iter().flatten()) {
                let state = st.get("match_state").and_then(|v| v.as_str()).unwrap_or("");
                println!("  {} {:<6} {:<8} {}  [{}]{}", if state == "yes" { "*" } else { "?" }, e.source, e.driver, e.id, e.match_label(), if state == "maybe" { " (may apply)" } else { "" });
                for o in &e.options {
                    println!("        {}={}{}", o.name, o.value, if o.status != "known" && !o.status.is_empty() { format!("  ({})", o.status) } else { String::new() });
                }
            }
            if let Some(eff) = d["effective"].as_object() {
                for (drv, opts) in eff {
                    println!("In effect for {drv}:");
                    for (k, v) in opts.as_object().into_iter().flatten() {
                        println!("  {k}={}   from {} ({})", v["value"].as_str().unwrap_or("?"), v["from"].as_str().unwrap_or("?"), v["source"].as_str().unwrap_or("?"));
                    }
                }
            }
        }
        DrircCmd::Set { game, option, value, driver, match_key, dry_run } => {
            let (exe, _) = drirc::resolve_game(&game, &games())?;
            let (w, warn) = m.set(&exe, &option, &value, &driver, match_key.as_deref(), None, dry_run, None)?;
            print_write(&w, &warn);
        }
        DrircCmd::Unset { game, option, all, driver, match_key, dry_run } => {
            anyhow::ensure!(option.is_some() != all, "give an OPTION or --all");
            let (exe, _) = drirc::resolve_game(&game, &games())?;
            let (w, warn) = m.unset(&exe, option.as_deref(), &driver, match_key.as_deref(), dry_run, None)?;
            print_write(&w, &warn);
        }
        DrircCmd::Open { game } => {
            let exe = game.map(|g| drirc::resolve_game(&g, &games())).transpose()?.map(|(e, _)| e);
            let pid = m.open_gui(exe.as_deref())?;
            println!("Opened drirc Profile Manager{} (pid {pid}).", exe.map(|e| format!(" on {e}")).unwrap_or_default());
        }
        DrircCmd::Recipes => {
            let gs = games();
            for r in drirc::recipes()? {
                let problems = drirc::check_recipe(&r, &m.options(&r.driver)?);
                println!("{}  {}  [{}{}]", r.id, r.title, r.driver, if r.from == "built-in" { String::new() } else { format!(", from {}", r.from) });
                for o in &r.options {
                    println!("    {}={}", o.name, o.value);
                }
                println!("    {}", r.why);
                if !r.source.is_empty() {
                    println!("    Source: {}", r.source);
                }
                for kg in &r.games {
                    let have = gs.iter().find(|g| kg.appid.is_some() && g.steam_appid == kg.appid);
                    println!("    Known for: {} ({}){}", kg.title, kg.exe, have.map(|g| format!("  -> in your library as {}", g.key)).unwrap_or_default());
                }
                if problems.is_empty() {
                    println!("    Usable with this Mesa: yes");
                } else {
                    for p in &problems {
                        println!("    NOT usable: {p}");
                    }
                }
            }
        }
        DrircCmd::ApplyRecipe { recipe, game, yes } => {
            let gs = games();
            let (exe, g) = drirc::resolve_game(&game, &gs)?;
            let plan = drirc::plan_recipe(&m, &recipe, &exe, g.as_ref())?;
            let exe = plan.exe.clone();
            println!("Recipe: {} ({})", plan.recipe.title, plan.recipe.id);
            println!("Game:   {exe}{}", plan.game.as_ref().map(|g| format!("  ({})", game_label(g))).unwrap_or_default());
            println!("File:   {}", plan.path);
            if !plan.problems.is_empty() {
                for p in &plan.problems {
                    println!("NOT usable: {p}");
                }
                anyhow::bail!("recipe {} can't be applied with this Mesa", plan.recipe.id);
            }
            for x in plan.already.iter().chain(plan.warnings.iter()) {
                println!("Note:   {x}");
            }
            if !plan.changes() {
                println!("Nothing to change: your profile already has it.");
                return Ok(());
            }
            println!("\nThis change would be made:\n{}", plan.diff());
            if !yes {
                println!("Dry run: nothing was written. Run again with --yes to write it.");
                return Ok(());
            }
            for w in drirc::apply_recipe(&m, &recipe, &exe, g.as_ref(), plan.base_sha256.as_deref())? {
                println!("Saved {}{}", w.path, w.backup.as_ref().map(|b| format!(" (backup: {b})")).unwrap_or_else(|| " (new file, nothing to back up)".into()));
            }
        }
    }
    Ok(())
}

/// `optiscaler-nr@VERSION`, a bare VERSION of it, or a folder -> (folder, label).
fn nr_pack_dir(spec: &str) -> Result<(PathBuf, String)> {
    let p = PathBuf::from(spec);
    if p.is_dir() {
        return Ok((p, spec.to_string()));
    }
    let (id, ver) = spec.split_once('@').unwrap_or((nrpack::PACK_ID, spec));
    let pack = store::load(id, ver).with_context(|| format!("{spec} is neither a folder nor a pack in the store"))?;
    Ok((pack.dir(), format!("{}@{}", pack.id, pack.version)))
}
