// kitbash is Copyright (C) 2026 by Eugene Flanagin. Licensed under the MIT License.
//! Mesa drirc profiles through drirc Profile Manager.
//!
//! kitbash never reads or writes driconf XML itself. Every call spawns
//! `drirc-profile-manager --json …` and parses the one JSON object it prints
//! (schema 1, see the manager's docs/CLI-JSON.md). Writes go through the
//! manager's lock, validation, backup and atomic rename.

use crate::{library, log, paths, Game};
use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

pub const BIN: &str = "drirc-profile-manager";
pub const SCHEMA: u64 = 1;
const BUILTIN_RECIPES: &str = include_str!("../data/drirc-recipes.json");

/// An error the manager reported (`error.code` + `error.message`).
#[derive(Debug, Clone, Serialize)]
pub struct ManagerError {
    pub code: String,
    pub message: String,
}

impl std::fmt::Display for ManagerError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "drirc Profile Manager: {} ({})", self.message, self.code)
    }
}
impl std::error::Error for ManagerError {}

/// The manager is not installed where kitbash looks for it.
#[derive(Debug, Clone)]
pub struct NotInstalled {
    pub looked: Vec<PathBuf>,
    /// PATH was searched too.
    pub path: bool,
}

impl std::fmt::Display for NotInstalled {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "drirc Profile Manager is not installed. kitbash looked for {}{}. \
             It is a separate program (not yet published); install it, or point KITBASH_DRIRC_PM at its launcher.",
            self.looked.iter().map(|p| p.display().to_string()).collect::<Vec<_>>().join(", "),
            if self.path { format!(" and for `{BIN}` on PATH") } else { String::new() }
        )
    }
}
impl std::error::Error for NotInstalled {}

/// True when `err` (anywhere in its chain) means "the manager isn't installed".
pub fn is_not_installed(err: &anyhow::Error) -> bool {
    err.chain().any(|c| c.downcast_ref::<NotInstalled>().is_some())
}

fn on_path(name: &str) -> Option<PathBuf> {
    std::env::var_os("PATH")?.to_str()?.split(':').filter(|d| !d.is_empty()).map(|d| Path::new(d).join(name)).find(|p| is_exec(p))
}

fn is_exec(p: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    std::fs::metadata(p).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
}

/// One `--json` reply's `data` and `warnings`.
#[derive(Debug, Clone)]
pub struct Reply {
    pub data: Value,
    pub warnings: Vec<String>,
}

/// Handle on the manager's command line. `drirc` is passed as `--drirc`
/// (tests always set it; `None` = the manager's default, `~/.drirc`).
#[derive(Debug, Clone)]
pub struct Manager {
    pub bin: PathBuf,
    pub drirc: Option<PathBuf>,
    /// Extra environment for the manager process (tests: HOME, caches).
    pub env: Vec<(String, String)>,
}

impl Manager {
    /// Find the launcher: `KITBASH_DRIRC_PM`, then `~/.local/bin`, then PATH.
    /// The desktop menu starts kitbash-gui with a short PATH, so `~/.local/bin`
    /// is checked by name. `drirc` falls back to `KITBASH_DRIRC`.
    pub fn locate(drirc: Option<PathBuf>) -> Result<Manager> {
        let drirc = drirc.or_else(|| std::env::var_os("KITBASH_DRIRC").filter(|v| !v.is_empty()).map(PathBuf::from));
        let mut looked = Vec::new();
        if let Some(p) = std::env::var_os("KITBASH_DRIRC_PM").filter(|v| !v.is_empty()).map(PathBuf::from) {
            if is_exec(&p) {
                return Ok(Manager { bin: p, drirc, env: vec![] });
            }
            looked.push(p);
            return Err(NotInstalled { looked, path: false }.into());
        }
        let local = paths::home().join(".local/bin").join(BIN);
        if is_exec(&local) {
            return Ok(Manager { bin: local, drirc, env: vec![] });
        }
        looked.push(local);
        match on_path(BIN) {
            Some(p) => Ok(Manager { bin: p, drirc, env: vec![] }),
            None => Err(NotInstalled { looked, path: true }.into()),
        }
    }

    fn command(&self) -> Command {
        let mut c = Command::new(&self.bin);
        c.envs(self.env.iter().map(|(k, v)| (k, v)));
        c.arg("--json");
        if let Some(d) = &self.drirc {
            c.arg("--drirc").arg(d);
        }
        c
    }

    /// Run one command and return its `data`. A reply with `ok: false`
    /// becomes a [`ManagerError`].
    pub fn run(&self, args: &[&str]) -> Result<Reply> {
        let out = self
            .command()
            .args(args)
            .stdin(Stdio::null())
            .output()
            .map_err(|e| -> anyhow::Error {
                if e.kind() == std::io::ErrorKind::NotFound {
                    NotInstalled { looked: vec![self.bin.clone()], path: false }.into()
                } else {
                    anyhow::anyhow!("could not start {}: {e}", self.bin.display())
                }
            })?;
        let stdout = String::from_utf8_lossy(&out.stdout);
        let line = stdout.lines().rev().find(|l| l.trim_start().starts_with('{')).unwrap_or("");
        let v: Value = serde_json::from_str(line).with_context(|| {
            let err = String::from_utf8_lossy(&out.stderr);
            format!(
                "drirc Profile Manager printed no JSON for `{}` (exit {}){}",
                args.join(" "),
                out.status.code().map(|c| c.to_string()).unwrap_or("signal".into()),
                err.lines().last().map(|l| format!(": {l}")).unwrap_or_default()
            )
        })?;
        let schema = v.get("schema_version").and_then(Value::as_u64).unwrap_or(0);
        if schema != SCHEMA {
            bail!("drirc Profile Manager speaks JSON schema {schema}; kitbash understands schema {SCHEMA}. Update kitbash or the manager.");
        }
        if v.get("ok").and_then(Value::as_bool) != Some(true) {
            let e = v.get("error").cloned().unwrap_or(Value::Null);
            let s = |k: &str| e.get(k).and_then(Value::as_str).unwrap_or("").to_string();
            return Err(ManagerError { code: s("code"), message: s("message") }.into());
        }
        let warnings = v
            .get("warnings")
            .and_then(Value::as_array)
            .map(|a| a.iter().filter_map(|w| w.as_str().map(String::from)).collect())
            .unwrap_or_default();
        Ok(Reply { data: v.get("data").cloned().unwrap_or(Value::Null), warnings })
    }

    pub fn info(&self) -> Result<Info> {
        Ok(serde_json::from_value(self.run(&["info"])?.data)?)
    }

    /// `source` = all | system | user.
    pub fn list(&self, source: &str, driver: Option<&str>, search: Option<&str>) -> Result<Vec<Entry>> {
        let mut a = vec!["list", "--source", source];
        if let Some(d) = driver {
            a.extend(["--driver", d]);
        }
        if let Some(s) = search {
            a.extend(["--search", s]);
        }
        let d = self.run(&a)?.data;
        Ok(serde_json::from_value(d.get("entries").cloned().unwrap_or(Value::Array(vec![])))?)
    }

    /// `show EXE`, with the Vulkan application name taken to be EXE (what
    /// vkd3d-proton and DXVK report), so `application_name_match` entries
    /// count as effective.
    pub fn show(&self, exe: &str, driver: Option<&str>) -> Result<Value> {
        let mut a = vec!["show", exe, "--app-name", exe];
        if let Some(d) = driver {
            a.extend(["--driver", d]);
        }
        Ok(self.run(&a)?.data)
    }

    pub fn options(&self, driver: &str) -> Result<Vec<OptionInfo>> {
        let d = self.run(&["options", "--driver", driver])?.data;
        Ok(serde_json::from_value(d.get("options").cloned().unwrap_or(Value::Array(vec![])))?)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn set(&self, exe: &str, option: &str, value: &str, driver: &str, match_key: Option<&str>, name: Option<&str>, dry_run: bool, expect: Option<&str>) -> Result<(WriteResult, Vec<String>)> {
        let mut a = vec!["set", exe, option, value, "--driver", driver];
        if let Some(k) = match_key {
            a.extend(["--match-key", k]);
        }
        if let Some(n) = name {
            a.extend(["--name", n]);
        }
        if dry_run {
            a.push("--dry-run");
        }
        if let Some(h) = expect {
            a.extend(["--expect-sha256", h]);
        }
        let r = self.run(&a)?;
        if !dry_run {
            log::line(format!("drirc set {exe} {option}={value} ({driver})"));
        }
        Ok((serde_json::from_value(r.data)?, r.warnings))
    }

    /// `option = None` removes the whole profile (`--all`).
    pub fn unset(&self, exe: &str, option: Option<&str>, driver: &str, match_key: Option<&str>, dry_run: bool, expect: Option<&str>) -> Result<(WriteResult, Vec<String>)> {
        let mut a = vec!["unset", exe];
        match option {
            Some(o) => a.push(o),
            None => a.push("--all"),
        }
        a.extend(["--driver", driver]);
        if let Some(k) = match_key {
            a.extend(["--match-key", k]);
        }
        if dry_run {
            a.push("--dry-run");
        }
        if let Some(h) = expect {
            a.extend(["--expect-sha256", h]);
        }
        let r = self.run(&a)?;
        if !dry_run {
            log::line(format!("drirc unset {exe} {} ({driver})", option.unwrap_or("--all")));
        }
        Ok((serde_json::from_value(r.data)?, r.warnings))
    }

    /// Open the manager's window on EXE (`gui --exe`). It runs on its own
    /// (own process group, no stdin) and kitbash does not wait for it; a
    /// thread reaps it when the window closes. Returns the process id.
    pub fn open_gui(&self, exe: Option<&str>) -> Result<u32> {
        use std::os::unix::process::CommandExt;
        let mut c = Command::new(&self.bin);
        c.envs(self.env.iter().map(|(k, v)| (k, v)));
        if let Some(d) = &self.drirc {
            c.arg("--drirc").arg(d);
        }
        c.arg("gui");
        if let Some(e) = exe {
            c.args(["--exe", e]);
        }
        let mut child = c
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .process_group(0)
            .spawn()
            .map_err(|e| -> anyhow::Error {
                if e.kind() == std::io::ErrorKind::NotFound {
                    NotInstalled { looked: vec![self.bin.clone()], path: false }.into()
                } else {
                    anyhow::anyhow!("could not start {}: {e}", self.bin.display())
                }
            })?;
        let pid = child.id();
        log::line(format!("drirc: opened drirc Profile Manager{} (pid {pid})", exe.map(|e| format!(" on {e}")).unwrap_or_default()));
        std::thread::spawn(move || {
            let _ = child.wait();
        });
        Ok(pid)
    }
}

// ---------- manager JSON shapes (unknown keys are ignored) ----------

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct EntryOption {
    pub name: String,
    pub value: String,
    pub status: String,
    pub description: String,
    pub value_error: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Entry {
    pub id: String,
    pub file: String,
    /// "system" or "user"
    pub source: String,
    pub line: u64,
    /// "application" or "engine"
    pub kind: String,
    pub name: String,
    pub driver: String,
    #[serde(rename = "match")]
    pub matches: BTreeMap<String, String>,
    pub options: Vec<EntryOption>,
    pub editable: bool,
    pub warnings: Vec<String>,
}

impl Entry {
    /// The program name this entry matches by name, and how.
    pub fn exe(&self) -> Option<(&str, &str)> {
        ["executable", "application_name_match"].iter().find_map(|k| self.matches.get(*k).map(|v| (*k, v.as_str())))
    }
    /// Plain words for the match: `Executable X`, `Every Application`, ….
    pub fn match_label(&self) -> String {
        if self.matches.is_empty() {
            return "Every Application".into();
        }
        self.matches
            .iter()
            .map(|(k, v)| {
                let k = match k.as_str() {
                    "executable" => "Executable",
                    "executable_regexp" => "Executable Pattern",
                    "application_name_match" => "Vulkan App Name",
                    "application_versions" => "App Versions",
                    "engine_name_match" => "Engine Name",
                    "engine_versions" => "Engine Versions",
                    "blake3" | "sha1" => "Binary Hash",
                    o => o,
                };
                format!("{k} {v}")
            })
            .collect::<Vec<_>>()
            .join(", ")
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct WriteResult {
    pub changed: bool,
    pub dry_run: bool,
    pub backup: Option<String>,
    pub diff: String,
    pub old_sha256: Option<String>,
    pub new_sha256: Option<String>,
    pub path: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct OptionInfo {
    pub name: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub default: Value,
    pub description: String,
    pub drivers: Vec<String>,
    pub installed: BTreeMap<String, bool>,
    pub status: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct DrircFile {
    pub path: String,
    pub exists: bool,
    pub sha256: Option<String>,
    pub backup_dir: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct MesaInfo {
    pub installed: Option<Value>,
    pub catalogue_origin: Option<String>,
    pub source_git: Option<String>,
    pub source_matches_installed: Option<bool>,
    pub option_count: Option<u64>,
    pub note: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Info {
    pub app_version: String,
    pub drirc: DrircFile,
    pub system_files: Vec<String>,
    pub system_warnings: Vec<String>,
    pub mesa: MesaInfo,
}

// ---------- games ----------

/// What a `<game>` argument means: a kitbash game key (its main exe's file
/// name is used) or else a plain program name such as `Game-Win64-Shipping.exe`.
pub fn resolve_game(arg: &str, games: &[Game]) -> Result<(String, Option<Game>)> {
    let lower = arg.to_lowercase();
    let hit = games.iter().find(|g| g.key == arg).or_else(|| {
        let t: Vec<&Game> = games.iter().filter(|g| g.title.to_lowercase() == lower).collect();
        (t.len() == 1).then(|| t[0])
    });
    if let Some(g) = hit {
        let exe = g
            .exe
            .as_ref()
            .and_then(|e| e.file_name())
            .map(|n| n.to_string_lossy().into_owned())
            .ok_or_else(|| anyhow::anyhow!("{} has no known exe; pass the program name instead (e.g. Game-Win64-Shipping.exe)", g.title))?;
        return Ok((exe, Some(g.clone())));
    }
    if arg.contains(':') && !lower.ends_with(".exe") {
        bail!("no game with key {arg} (run `kitbash scan`?)");
    }
    if arg.contains('/') {
        bail!("give the program's file name, not a path: {arg}");
    }
    // a known game's own exe: use its real spelling (Mesa compares names exactly)
    for g in games {
        if let Some(n) = exe_names(g).into_iter().find(|n| n.eq_ignore_ascii_case(arg)) {
            return Ok((n, Some(g.clone())));
        }
    }
    Ok((arg.to_string(), None))
}

fn exe_names(g: &Game) -> Vec<String> {
    g.exe.iter().chain(g.alt_exes.iter()).filter_map(|e| e.file_name()).map(|n| n.to_string_lossy().into_owned()).collect()
}

/// kitbash's view of a game next to a drirc profile.
#[derive(Debug, Clone, Serialize)]
pub struct GameRef {
    pub key: String,
    pub title: String,
    /// The game folder has an OptiScaler install.
    pub optiscaler: bool,
    /// `<pack>@<version>` kitbash installed, if any.
    pub managed: Option<String>,
    /// NR route in use: "OptiScaler + NR/RR" (optiscaler-nr pack).
    pub nr: Option<String>,
}

impl GameRef {
    pub fn of(g: &Game) -> GameRef {
        let pack = g.managed.as_deref().map(|m| m.split('@').next().unwrap_or(m));
        GameRef {
            key: g.key.clone(),
            title: g.title.clone(),
            optiscaler: g.optiscaler.is_some() || pack.is_some_and(|p| p.starts_with("optiscaler")),
            managed: g.managed.clone(),
            nr: match pack {
                Some(crate::nrpack::PACK_ID) => Some("OptiScaler + NR/RR".into()),
                _ => None,
            },
        }
    }
}

/// One row of the Driver Profiles tab.
#[derive(Debug, Clone, Serialize)]
pub struct ProfileRow {
    #[serde(flatten)]
    pub entry: Entry,
    pub exe: Option<String>,
    pub match_key: Option<String>,
    pub match_label: String,
    pub games: Vec<GameRef>,
}

/// Every user profile, plus the system profiles for games kitbash knows.
pub fn profile_rows(entries: Vec<Entry>, games: &[Game]) -> Vec<ProfileRow> {
    let mut rows: Vec<ProfileRow> = entries
        .into_iter()
        .filter_map(|e| {
            let (key, exe) = e.exe().map(|(k, x)| (Some(k.to_string()), Some(x.to_string()))).unwrap_or((None, None));
            let gs: Vec<GameRef> = exe
                .as_deref()
                .map(|x| games.iter().filter(|g| exe_names(g).iter().any(|n| n.eq_ignore_ascii_case(x))).map(GameRef::of).collect())
                .unwrap_or_default();
            (e.source == "user" || !gs.is_empty()).then(|| ProfileRow { match_label: e.match_label(), exe, match_key: key, games: gs, entry: e })
        })
        .collect();
    rows.sort_by(|a, b| {
        (a.entry.source != "user")
            .cmp(&(b.entry.source != "user"))
            .then_with(|| a.games.is_empty().cmp(&b.games.is_empty()))
            .then_with(|| a.entry.name.to_lowercase().cmp(&b.entry.name.to_lowercase()))
    });
    rows
}

// ---------- recipes ----------

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RecipeOption {
    pub name: String,
    pub value: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RecipeGame {
    pub exe: String,
    pub title: String,
    #[serde(default)]
    pub appid: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Recipe {
    pub id: String,
    pub title: String,
    pub driver: String,
    /// How the profile matches the game: executable | application_name_match | executable_regexp.
    #[serde(default)]
    pub match_key: Option<String>,
    pub options: Vec<RecipeOption>,
    pub why: String,
    #[serde(default)]
    pub source: String,
    /// Games the fix is known for (others can still get it).
    #[serde(default)]
    pub games: Vec<RecipeGame>,
    /// "built-in" or the user file it came from.
    #[serde(default, skip_deserializing)]
    pub from: String,
}

#[derive(Deserialize)]
struct RecipeFile {
    recipes: Vec<Recipe>,
}

pub fn user_recipes_file() -> PathBuf {
    paths::config_dir().join("drirc-recipes.json")
}

/// Built-in recipes, then `~/.config/kitbash/drirc-recipes.json` (same id replaces).
pub fn recipes() -> Result<Vec<Recipe>> {
    let mut all: Vec<Recipe> = serde_json::from_str::<RecipeFile>(BUILTIN_RECIPES)?.recipes;
    all.iter_mut().for_each(|r| r.from = "built-in".into());
    let uf = user_recipes_file();
    if let Ok(t) = std::fs::read_to_string(&uf) {
        let extra = serde_json::from_str::<RecipeFile>(&t).with_context(|| format!("reading {}", uf.display()))?.recipes;
        for mut r in extra {
            r.from = uf.display().to_string();
            match all.iter_mut().find(|x| x.id == r.id) {
                Some(x) => *x = r,
                None => all.push(r),
            }
        }
    }
    Ok(all)
}

pub fn recipe(id: &str) -> Result<Recipe> {
    let all = recipes()?;
    all.iter().find(|r| r.id == id).cloned().ok_or_else(|| {
        anyhow::anyhow!("no recipe {id}; known: {}", all.iter().map(|r| r.id.as_str()).collect::<Vec<_>>().join(", "))
    })
}

/// Problems with a recipe's options against the manager's catalogue for its
/// driver: unknown options, or ones the installed Mesa lacks. Empty = usable.
pub fn check_recipe(r: &Recipe, catalogue: &[OptionInfo]) -> Vec<String> {
    r.options
        .iter()
        .filter_map(|o| match catalogue.iter().find(|c| c.name == o.name) {
            None => Some(format!("{} is not in the {} option catalogue of this Mesa", o.name, r.driver)),
            Some(c) if c.installed.get(&r.driver) == Some(&false) => Some(format!("{} is in the catalogue but not in the installed {} driver", o.name, r.driver)),
            Some(_) => None,
        })
        .collect()
}

/// A recipe ready to apply to one program: the dry-run diff of each option
/// and the file hash it was made against.
#[derive(Debug, Clone, Serialize)]
pub struct RecipePlan {
    pub recipe: Recipe,
    pub exe: String,
    pub match_key: Option<String>,
    /// sha256 of the drirc file the preview was made from (`None` = no file yet).
    pub base_sha256: Option<String>,
    pub path: String,
    pub steps: Vec<WriteResult>,
    /// Options that already have the recipe's value, and from where.
    pub already: Vec<String>,
    pub problems: Vec<String>,
    pub warnings: Vec<String>,
    pub game: Option<GameRef>,
}

impl RecipePlan {
    pub fn changes(&self) -> bool {
        self.steps.iter().any(|s| s.changed)
    }
    /// Every step's diff, one after the other.
    pub fn diff(&self) -> String {
        self.steps.iter().map(|s| s.diff.as_str()).filter(|d| !d.is_empty()).collect::<Vec<_>>().join("\n")
    }
}

fn profile_name(r: &Recipe, exe: &str, game: Option<&Game>) -> String {
    r.games
        .iter()
        .find(|g| g.exe.eq_ignore_ascii_case(exe))
        .map(|g| g.title.clone())
        .or_else(|| game.map(|g| g.title.clone()))
        .unwrap_or_else(|| exe.to_string())
}

/// The program name a recipe is written for: when the game is one the recipe
/// names (same Steam app id), the recipe's exe wins over kitbash's main-exe
/// guess; otherwise EXE as given.
pub fn recipe_exe(r: &Recipe, exe: &str, game: Option<&Game>) -> String {
    game.and_then(|g| g.steam_appid)
        .and_then(|id| r.games.iter().find(|rg| rg.appid == Some(id)))
        .map(|rg| rg.exe.clone())
        .unwrap_or_else(|| exe.to_string())
}

/// Dry run of a recipe for EXE. Nothing is written.
pub fn plan_recipe(m: &Manager, recipe_id: &str, exe: &str, game: Option<&Game>) -> Result<RecipePlan> {
    let r = recipe(recipe_id)?;
    let exe = &recipe_exe(&r, exe, game);
    let problems = check_recipe(&r, &m.options(&r.driver)?);
    let info = m.info()?;
    let mut plan = RecipePlan {
        exe: exe.to_string(),
        match_key: r.match_key.clone(),
        base_sha256: info.drirc.sha256.clone(),
        path: info.drirc.path.clone(),
        steps: vec![],
        already: vec![],
        problems,
        warnings: vec![],
        game: game.map(GameRef::of),
        recipe: r.clone(),
    };
    if !plan.problems.is_empty() {
        return Ok(plan);
    }
    let shown = m.show(exe, Some(&r.driver))?;
    for o in &r.options {
        if let Some(eff) = shown.pointer(&format!("/effective/{}/{}", r.driver, o.name)) {
            if eff.get("value").and_then(Value::as_str) == Some(o.value.as_str()) {
                plan.already.push(format!(
                    "{}={} is already in effect from {} ({})",
                    o.name,
                    o.value,
                    eff.get("from").and_then(Value::as_str).unwrap_or("?"),
                    eff.get("source").and_then(Value::as_str).unwrap_or("?")
                ));
            }
        }
    }
    let name = profile_name(&r, exe, game);
    let expect = plan.base_sha256.clone().unwrap_or_else(|| "absent".into());
    for o in &r.options {
        let (w, warn) = m.set(exe, &o.name, &o.value, &r.driver, r.match_key.as_deref(), Some(&name), true, Some(&expect))?;
        plan.warnings.extend(warn);
        plan.steps.push(w);
    }
    Ok(plan)
}

/// Write a planned recipe. `base_sha256` is the hash the user saw the diff
/// for; if the file changed since, the manager refuses with `conflict`.
pub fn apply_recipe(m: &Manager, recipe_id: &str, exe: &str, game: Option<&Game>, base_sha256: Option<&str>) -> Result<Vec<WriteResult>> {
    let r = recipe(recipe_id)?;
    let exe = &recipe_exe(&r, exe, game);
    let problems = check_recipe(&r, &m.options(&r.driver)?);
    if !problems.is_empty() {
        bail!("recipe {} can't be used with this Mesa: {}", r.id, problems.join("; "));
    }
    let name = profile_name(&r, exe, game);
    let mut expect = base_sha256.unwrap_or("absent").to_string();
    let mut done = Vec::new();
    for o in &r.options {
        let (w, _) = m.set(exe, &o.name, &o.value, &r.driver, r.match_key.as_deref(), Some(&name), false, Some(&expect))?;
        if let Some(h) = &w.new_sha256 {
            expect = h.clone();
        }
        done.push(w);
    }
    log::line(format!("drirc recipe {} applied to {exe}", r.id));
    Ok(done)
}

/// Data for the GUI tab: manager info, profile rows, recipes with their check.
#[derive(Debug, Clone, Serialize)]
pub struct Overview {
    pub installed: bool,
    /// Why it isn't usable (not installed, or the error it gave).
    pub error: Option<String>,
    pub bin: Option<PathBuf>,
    pub info: Option<Info>,
    pub rows: Vec<ProfileRow>,
    pub recipes: Vec<RecipeView>,
}

#[derive(Debug, Clone, Serialize)]
pub struct RecipeView {
    #[serde(flatten)]
    pub recipe: Recipe,
    pub problems: Vec<String>,
    /// kitbash games among the recipe's known games.
    pub known: Vec<GameRef>,
}

pub fn overview(drirc: Option<PathBuf>) -> Overview {
    let mut ov = Overview { installed: false, error: None, bin: None, info: None, rows: vec![], recipes: vec![] };
    let m = match Manager::locate(drirc) {
        Ok(m) => m,
        Err(e) => {
            ov.error = Some(format!("{e:#}"));
            return ov;
        }
    };
    ov.installed = true;
    ov.bin = Some(m.bin.clone());
    let games = library::cached().unwrap_or_default();
    let res = (|| -> Result<()> {
        ov.info = Some(m.info()?);
        ov.rows = profile_rows(m.list("all", None, None)?, &games);
        let mut catalogues: BTreeMap<String, Vec<OptionInfo>> = BTreeMap::new();
        for r in recipes()? {
            if !catalogues.contains_key(&r.driver) {
                catalogues.insert(r.driver.clone(), m.options(&r.driver)?);
            }
            let known = games
                .iter()
                .filter(|g| r.games.iter().any(|rg| rg.appid.is_some() && rg.appid == g.steam_appid || exe_names(g).iter().any(|n| n.eq_ignore_ascii_case(&rg.exe))))
                .map(GameRef::of)
                .collect();
            ov.recipes.push(RecipeView { problems: check_recipe(&r, &catalogues[&r.driver]), known, recipe: r });
        }
        Ok(())
    })();
    if let Err(e) = res {
        ov.error = Some(format!("{e:#}"));
    }
    ov
}
