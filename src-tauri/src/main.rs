// kitbash is Copyright (C) 2026 by Eugene Flanagin. Licensed under the MIT License.
//! kitbash GUI: thin Tauri command layer over kitbash-core.

use kitbash_core::{requirements, dlssver, drirc, goverlay, install, launchlog, library, log, ngxfsr4, optiscaler, proxy, store, updates, Game, InstallMode, Pack};
use serde::Serialize;
use std::collections::BTreeMap;
use std::path::PathBuf;

type R<T> = Result<T, String>;

fn e(err: anyhow::Error) -> String {
    format!("{err:#}")
}

/// Run blocking core work off the UI thread.
async fn blocking<T: Send + 'static>(f: impl FnOnce() -> anyhow::Result<T> + Send + 'static) -> R<T> {
    tauri::async_runtime::spawn_blocking(f).await.map_err(|x| x.to_string())?.map_err(e)
}

#[tauri::command]
async fn library_cached() -> R<Vec<Game>> {
    blocking(library::cached).await
}

#[tauri::command]
async fn library_scan() -> R<Vec<Game>> {
    blocking(library::scan).await
}

#[tauri::command]
async fn add_game(title: String, exe: PathBuf) -> R<()> {
    blocking(move || library::add_manual(&title, &exe)).await
}

#[derive(Serialize)]
struct PackRow {
    #[serde(flatten)]
    pack: Pack,
    active: bool,
    dir: PathBuf,
    launch_options: String,
}

#[tauri::command]
async fn packs() -> R<Vec<PackRow>> {
    blocking(|| {
        let reg = store::registry()?;
        Ok(store::list()
            .into_iter()
            .map(|p| PackRow {
                active: reg.packs.get(&p.id).is_some_and(|x| x.active == p.version),
                dir: p.dir(),
                launch_options: p.launch_options(),
                pack: p,
            })
            .collect())
    })
    .await
}

#[allow(clippy::too_many_arguments)]
#[tauri::command]
async fn pack_import(
    source: PathBuf,
    id: String,
    version: String,
    name: Option<String>,
    abi: u32,
    overrides: Vec<String>,
    renames: Vec<String>,
    notes: String,
    proxy: Option<String>,
) -> R<Pack> {
    blocking(move || {
        let renames: BTreeMap<String, String> = renames
            .iter()
            .filter_map(|r| r.split_once('=').map(|(a, b)| (a.trim().into(), b.trim().into())))
            .collect();
        store::import(
            &source,
            store::ImportOpts {
                id,
                name: name.filter(|n| !n.is_empty()),
                version,
                abi,
                dll_overrides: overrides,
                renames,
                notes,
                proxy: proxy.filter(|p| !p.is_empty()),
            },
        )
    })
    .await
}

#[tauri::command]
async fn pack_activate(id: String, version: String) -> R<()> {
    blocking(move || store::activate(&id, &version)).await
}

#[tauri::command]
async fn pack_remove(id: String, version: String) -> R<()> {
    blocking(move || store::remove(&id, &version)).await
}

#[tauri::command]
async fn pack_verify(id: String, version: String) -> R<Vec<String>> {
    blocking(move || store::verify(&store::load(&id, &version)?)).await
}

/// `as_name` only matters for loader packs (see `proxy`).
#[tauri::command]
async fn preflight(game: String, pack: String, as_name: Option<String>) -> R<Vec<String>> {
    blocking(move || {
        let (g, p) = (library::find(&game)?, store::active(&pack)?);
        match (&p.proxy, as_name.or_else(|| proxy::plan(&g, &p).ok().and_then(|pl| pl.pick))) {
            (Some(_), Some(n)) => proxy::preflight(&g, &p, &n),
            _ => Ok(install::preflight(&g, &p)),
        }
    })
    .await
}

#[tauri::command]
async fn install_pack(game: String, pack: String, copy: bool, force: bool, as_name: Option<String>) -> R<Game> {
    blocking(move || {
        let g = library::find(&game)?;
        let mode = if copy { InstallMode::Copy } else { InstallMode::Link };
        if store::active(&pack)?.proxy.is_some() {
            proxy::install(&g, &pack, mode, force, as_name.as_deref())?;
        } else {
            install::install(&g, &pack, mode, force)?;
        }
        library::refresh(&game)
    })
    .await
}

#[tauri::command]
async fn uninstall_pack(game: String) -> R<(Game, Vec<String>)> {
    blocking(move || {
        let g = library::find(&game)?;
        let kept = install::uninstall(&g)?;
        proxy::forget(&g)?;
        Ok((library::refresh(&game)?, kept))
    })
    .await
}

#[derive(Serialize)]
struct ProxyView {
    plan: proxy::Plan,
    /// True when the install record has a prefix override to go with the name.
    has_prefix: bool,
}

/// Proxy names for a loader pack (the active install's pack, or `pack`): which are free.
#[tauri::command]
async fn proxy_plan(game: String, pack: Option<String>) -> R<Option<ProxyView>> {
    blocking(move || {
        let g = library::find(&game)?;
        let id = match pack.or_else(|| proxy::record(&g).map(|r| r.pack)) {
            Some(id) => id,
            None => return Ok(None),
        };
        let p = store::active(&id)?;
        if p.proxy.is_none() {
            return Ok(None);
        }
        Ok(Some(ProxyView { plan: proxy::plan(&g, &p)?, has_prefix: g.prefix.is_some() }))
    })
    .await
}

#[derive(Serialize)]
struct InstallRow {
    dir: PathBuf,
    #[serde(flatten)]
    state: kitbash_core::InstallState,
}

#[tauri::command]
async fn installs() -> R<Vec<InstallRow>> {
    blocking(|| Ok(install::installs().into_iter().map(|(dir, state)| InstallRow { dir, state }).collect())).await
}

#[tauri::command]
async fn sync_all() -> R<Vec<install::SyncResult>> {
    blocking(install::sync).await
}

#[derive(Serialize)]
struct UpdatesView {
    available: Vec<updates::Available>,
    errors: Vec<String>,
}

#[tauri::command]
async fn updates_check() -> R<UpdatesView> {
    blocking(|| {
        // download-only sources (inputs for `kitbash nr assemble`) are for the command line
        let (mut available, errors) = updates::check();
        available.retain(|a| !updates::is_raw(a));
        Ok(UpdatesView { available, errors })
    })
    .await
}

/// What the Updates tab gets back from a download: the pack now active, and what was left out of it.
#[derive(Serialize)]
struct Fetched {
    id: String,
    version: String,
    left_out: Vec<String>,
}

#[tauri::command]
async fn updates_fetch(item: updates::Available) -> R<Fetched> {
    blocking(move || updates::fetch_report(&item, false).map(|(p, left_out)| Fetched { id: p.id, version: p.version, left_out })).await
}

#[tauri::command]
async fn pin_game(game: String, on: bool) -> R<Option<String>> {
    blocking(move || {
        let g = library::find(&game)?;
        let v = if on { install::read_state(&g.target_dir()).map(|s| s.version) } else { None };
        updates::pin(&g.key, v.as_deref())?;
        Ok(v)
    })
    .await
}

#[tauri::command]
async fn pinned(game: String) -> R<Option<String>> {
    blocking(move || Ok(updates::pins().get(&game).cloned())).await
}

// ---------- your own DLSS DLLs ----------

#[tauri::command]
async fn dlss_import(path: PathBuf) -> R<dlssver::DllImport> {
    blocking(move || dlssver::import_dll(&path)).await
}

#[tauri::command]
async fn opti_builds() -> R<Vec<optiscaler::Build>> {
    blocking(|| Ok(optiscaler::goverlay_builds())).await
}

#[tauri::command]
async fn opti_import(channel: String) -> R<Fetched> {
    blocking(move || optiscaler::import_goverlay_report(&channel).map(|(p, left_out)| Fetched { id: p.id, version: p.version, left_out })).await
}

#[derive(Serialize)]
struct OptiView {
    ini: Option<optiscaler::IniDoc>,
    log: Option<optiscaler::LogFacts>,
}

#[tauri::command]
async fn opti_game(game: String) -> R<OptiView> {
    blocking(move || {
        let g = library::find(&game)?;
        Ok(OptiView { ini: optiscaler::read_ini(&g).ok(), log: optiscaler::read_log(&g) })
    })
    .await
}

/// changes: [section, key, value] triples
#[tauri::command]
async fn opti_set(game: String, changes: Vec<(String, String, String)>) -> R<optiscaler::IniDoc> {
    blocking(move || optiscaler::write_ini(&library::find(&game)?, &changes)).await
}

#[tauri::command]
async fn gov_status() -> R<goverlay::Status> {
    blocking(|| Ok(goverlay::status())).await
}

#[tauri::command]
async fn gov_set_config(changes: Vec<(String, String)>) -> R<goverlay::Status> {
    blocking(move || goverlay::set_config(&changes)).await
}

#[tauri::command]
async fn gov_set_env(entries: Vec<(String, Option<String>)>) -> R<goverlay::Status> {
    blocking(move || goverlay::set_env(&entries)).await
}

#[tauri::command]
async fn gov_mango() -> R<Vec<goverlay::MangoEntry>> {
    blocking(goverlay::mango).await
}

#[tauri::command]
async fn gov_set_mango(changes: Vec<(String, bool, Option<String>)>) -> R<Vec<goverlay::MangoEntry>> {
    blocking(move || goverlay::set_mango(&changes)).await
}

#[tauri::command]
async fn gov_opti() -> R<optiscaler::IniDoc> {
    blocking(goverlay::optiscaler_ini).await
}

#[tauri::command]
async fn gov_set_opti(changes: Vec<(String, String, String)>) -> R<optiscaler::IniDoc> {
    blocking(move || goverlay::set_optiscaler_ini(&changes)).await
}

#[tauri::command]
async fn ngx_status() -> R<ngxfsr4::Status> {
    blocking(|| Ok(ngxfsr4::status())).await
}

#[tauri::command]
async fn ngx_enable(appid: u32, spoof: bool, ffx: Option<String>) -> R<String> {
    blocking(move || ngxfsr4::enable(appid, spoof, ffx.as_deref())).await
}

#[tauri::command]
async fn ngx_disable(appid: u32) -> R<String> {
    blocking(move || ngxfsr4::disable(appid)).await
}

#[tauri::command]
async fn ngx_launch(appid: u32) -> R<String> {
    blocking(move || ngxfsr4::launch(appid)).await
}

#[derive(Serialize)]
struct NgxLogs {
    logs: Vec<ngxfsr4::LogFile>,
    run: String,
}

#[tauri::command]
async fn ngx_logs(game: String) -> R<NgxLogs> {
    blocking(move || {
        let g = library::find(&game)?;
        let appid = g.steam_appid.ok_or_else(|| anyhow::anyhow!("not a Steam game"))?;
        let dirs: Vec<PathBuf> = g.exe.iter().chain(g.alt_exes.iter()).filter_map(|e| e.parent().map(|d| d.to_path_buf())).collect();
        Ok(NgxLogs { logs: ngxfsr4::logs(appid, &dirs, g.prefix.as_deref()), run: ngxfsr4::run_output(appid) })
    })
    .await
}

#[tauri::command]
async fn launch_log(appid: Option<u32>) -> R<launchlog::LaunchLog> {
    blocking(move || Ok(launchlog::collect(appid))).await
}

#[tauri::command]
async fn dlss_view(game: String) -> R<dlssver::View> {
    blocking(move || dlssver::view(&library::find(&game)?)).await
}

#[tauri::command]
async fn dlss_snapshot(game: String, force: bool) -> R<dlssver::View> {
    blocking(move || {
        let g = library::find(&game)?;
        dlssver::snapshot(&g, force)?;
        dlssver::view(&g)
    })
    .await
}

#[tauri::command]
async fn dlss_apply(game: String, kind: String, choice: String, rel: Option<String>) -> R<dlssver::View> {
    blocking(move || dlssver::apply(&library::find(&game)?, &kind, &choice, rel.as_deref())).await
}

#[tauri::command]
async fn dlss_profiles() -> R<dlssver::Profiles> {
    blocking(|| Ok(dlssver::profiles())).await
}

#[tauri::command]
async fn dlss_save_profile(name: String, choices: std::collections::BTreeMap<String, String>) -> R<dlssver::Profiles> {
    blocking(move || dlssver::save_profile(&name, &choices)).await
}

#[tauri::command]
async fn dlss_delete_profile(name: String) -> R<dlssver::Profiles> {
    blocking(move || dlssver::delete_profile(&name)).await
}

#[tauri::command]
async fn dlss_apply_profile(game: String, name: String) -> R<dlssver::View> {
    blocking(move || dlssver::apply_profile(&library::find(&game)?, &name)).await
}

#[tauri::command]
async fn req_check() -> R<Vec<requirements::Requirement>> {
    blocking(|| Ok(requirements::check())).await
}

#[tauri::command]
async fn req_fetch(id: String) -> R<String> {
    blocking(move || requirements::fetch(&id)).await
}

/// The command that installs a well-known package on this distribution.
#[tauri::command]
fn install_command(name: String) -> String {
    requirements::install_command(&name)
}

#[tauri::command]
fn req_manual_page(id: String) -> Option<String> {
    requirements::manual_page(&id).map(String::from)
}

// ---------- Driver Profiles (drirc Profile Manager's JSON command line) ----------

#[tauri::command]
async fn drirc_overview() -> R<drirc::Overview> {
    blocking(|| Ok(drirc::overview(None))).await
}

/// `game` is a kitbash game key or a program name.
fn drirc_target(game: &str) -> anyhow::Result<(String, Option<Game>)> {
    drirc::resolve_game(game, &library::cached().unwrap_or_default())
}

/// Dry run of a recipe: the diff to show before anything is written.
#[tauri::command]
async fn drirc_plan(recipe: String, game: String) -> R<drirc::RecipePlan> {
    blocking(move || {
        let m = drirc::Manager::locate(None)?;
        let (exe, g) = drirc_target(&game)?;
        drirc::plan_recipe(&m, &recipe, &exe, g.as_ref())
    })
    .await
}

/// Write a recipe the user confirmed. `base` is the file hash the diff was
/// made against; if the file changed since, the manager refuses.
#[tauri::command]
async fn drirc_apply(recipe: String, game: String, base: Option<String>) -> R<Vec<drirc::WriteResult>> {
    blocking(move || {
        let m = drirc::Manager::locate(None)?;
        let (exe, g) = drirc_target(&game)?;
        drirc::apply_recipe(&m, &recipe, &exe, g.as_ref(), base.as_deref())
    })
    .await
}

/// Edit: open drirc Profile Manager's window on the game (it runs on its own).
#[tauri::command]
async fn drirc_open(game: Option<String>) -> R<u32> {
    blocking(move || {
        let m = drirc::Manager::locate(None)?;
        let exe = game.map(|g| drirc_target(&g)).transpose()?.map(|(e, _)| e);
        m.open_gui(exe.as_deref())
    })
    .await
}

/// KITBASH_TAB=<tab id> opens the window on that tab (testing, shortcuts).
#[tauri::command]
fn startup_tab() -> Option<String> {
    std::env::var("KITBASH_TAB").ok().filter(|k| !k.is_empty())
}

/// Game to select at start (`KITBASH_SELECT=<key>`, e.g. from a desktop shortcut).
#[tauri::command]
fn startup_game() -> Option<String> {
    std::env::var("KITBASH_SELECT").ok().filter(|k| !k.is_empty())
}

#[tauri::command]
fn log_tail(lines: usize) -> String {
    log::tail(lines)
}

/// Open a launcher URI (steam://, heroic://, lutris:) or an existing folder
/// with the desktop handler. Anything else is refused.
#[tauri::command]
fn open(target: String) -> R<()> {
    let uri_ok = ["steam://rungameid/", "heroic://launch/", "lutris:rungame/"]
        .iter()
        .any(|p| target.starts_with(p) && !target[p.len()..].contains(['\n', ' ']));
    let p = std::path::Path::new(&target);
    let dir_ok = target.starts_with('/') && p.is_dir();
    // manual games launch their .exe through the desktop's Wine handler
    let exe_ok = target.starts_with('/') && p.is_file() && p.extension().is_some_and(|e| e.eq_ignore_ascii_case("exe"));
    // release notes of update sources, project pages linked from Setup
    let notes_ok = ["https://github.com/", "https://store.steampowered.com/"].iter().any(|p| target.starts_with(p)) && !target.contains(['\n', ' ', '"']);
    if !(uri_ok || dir_ok || exe_ok || notes_ok) {
        return Err(format!("refusing to open {target}"));
    }
    std::process::Command::new("xdg-open")
        .arg(&target)
        .spawn()
        .map(|_| ())
        .map_err(|x| format!("xdg-open {target}: {x}"))
}

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .invoke_handler(tauri::generate_handler![
            library_cached,
            library_scan,
            add_game,
            packs,
            pack_import,
            pack_activate,
            pack_remove,
            pack_verify,
            preflight,
            install_pack,
            uninstall_pack,
            installs,
            sync_all,
            updates_check,
            updates_fetch,
            pin_game,
            pinned,
            dlss_import,
            opti_builds,
            opti_import,
            opti_game,
            opti_set,
            proxy_plan,
            startup_game,
            log_tail,
            startup_tab,
            req_check,
            req_fetch,
            req_manual_page,
            install_command,
            dlss_view,
            dlss_snapshot,
            dlss_apply,
            dlss_profiles,
            dlss_save_profile,
            dlss_delete_profile,
            dlss_apply_profile,
            gov_status,
            gov_set_config,
            gov_set_env,
            gov_mango,
            gov_set_mango,
            gov_opti,
            gov_set_opti,
            launch_log,
            ngx_status,
            ngx_enable,
            ngx_disable,
            ngx_launch,
            ngx_logs,
            drirc_overview,
            drirc_plan,
            drirc_apply,
            drirc_open,
            open
        ])
        .run(tauri::generate_context!())
        .expect("error while running kitbash");
}
