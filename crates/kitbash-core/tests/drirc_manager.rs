// kitbash is Copyright (C) 2026 by Eugene Flanagin. Licensed under the MIT License.
//! kitbash <-> drirc Profile Manager, only through its `--json` command line.
//!
//! Every test uses a temp drirc file (`--drirc`) and a temp HOME/cache for the
//! manager process. The real ~/.drirc is hashed before and after and must not
//! change. Tests that need the real manager run only when you ask for them with
//! `KITBASH_TEST_REAL_DRIRC_MANAGER=1` (and it is installed): `cargo test` never starts an outside program on
//! its own.

use kitbash_core::drirc::{self, Manager};
use kitbash_core::library::Launch;
use kitbash_core::Game;
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};

/// kitbash's own state (manager.log, ~/.config/kitbash recipes) goes to one
/// temp KITBASH_HOME for the whole file, never the real one.
fn sandbox_kitbash_home() {
    static HOME: std::sync::OnceLock<tempfile::TempDir> = std::sync::OnceLock::new();
    let d = HOME.get_or_init(|| tempfile::tempdir().unwrap());
    std::env::set_var("KITBASH_HOME", d.path());
}

fn real_drirc_hash() -> Option<String> {
    let p = dirs::home_dir()?.join(".drirc");
    std::fs::read(p).ok().map(|b| hex::encode(Sha256::digest(b)))
}

fn skipped() {
    use std::io::Write;
    let _ = writeln!(std::io::stderr(), "skipped: real drirc-profile-manager (set KITBASH_TEST_REAL_DRIRC_MANAGER=1 to run it)");
}

/// The installed launcher, or None (test skipped): only with KITBASH_TEST_REAL_DRIRC_MANAGER=1.
fn real_bin() -> Option<PathBuf> {
    if std::env::var_os("KITBASH_TEST_REAL_DRIRC_MANAGER").is_none_or(|v| v != "1") {
        return None;
    }
    let p = dirs::home_dir()?.join(".local/bin/drirc-profile-manager");
    p.is_file().then_some(p)
}

fn manager(bin: PathBuf, tmp: &Path) -> Manager {
    let home = tmp.join("home");
    std::fs::create_dir_all(&home).unwrap();
    // the temp HOME hides any Mesa source tree the manager would find; pass one on when the
    // caller set DRIRC_PM_MESA_SRC (read-only)
    let mut env = vec![
        ("HOME".to_string(), home.display().to_string()),
        ("XDG_CACHE_HOME".to_string(), home.join(".cache").display().to_string()),
        ("XDG_CONFIG_HOME".to_string(), home.join(".config").display().to_string()),
        ("DRIRC_PM_CACHE".to_string(), home.join(".cache/dpm").display().to_string()),
    ];
    if let Some(src) = std::env::var_os("DRIRC_PM_MESA_SRC").map(PathBuf::from).filter(|p| p.is_dir()) {
        env.push(("DRIRC_PM_MESA_SRC".into(), src.display().to_string()));
    }
    Manager { bin, drirc: Some(tmp.join("drirc.xml")), env }
}

fn game(key: &str, title: &str, exe: &Path, appid: u32, opti: bool, managed: Option<&str>) -> Game {
    Game {
        key: key.into(),
        source: "steam".into(),
        title: title.into(),
        root: exe.parent().unwrap().to_path_buf(),
        exe: Some(exe.to_path_buf()),
        alt_exes: vec![],
        prefix: None,
        launch: Launch { kind: "uri".into(), target: format!("steam://rungameid/{appid}"), via: "Steam".into() },
        steam_appid: Some(appid),
        upscalers: vec![],
        optiscaler: opti.then(|| exe.parent().unwrap().to_path_buf()),
        anticheat: vec![],
        managed: managed.map(String::from),
    }
}

fn write_shim(dir: &Path, body: &str) -> PathBuf {
    use std::os::unix::fs::PermissionsExt;
    let p = dir.join("fake-dpm");
    std::fs::write(&p, format!("#!/bin/sh\n{body}\n")).unwrap();
    std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
    p
}

#[test]
fn recipe_dry_run_then_apply_with_expected_hash() {
    sandbox_kitbash_home();
    let Some(bin) = real_bin() else { return skipped() };
    let before = real_drirc_hash();
    let tmp = tempfile::tempdir().unwrap();
    let m = manager(bin, tmp.path());
    let f = tmp.path().join("drirc.xml");

    // every built-in recipe only uses options the manager's catalogue knows
    for r in drirc::recipes().unwrap() {
        let cat = m.options(&r.driver).unwrap();
        assert!(drirc::check_recipe(&r, &cat).is_empty(), "{}: {:?}", r.id, drirc::check_recipe(&r, &cat));
    }

    let exe = "BoundaryBenchmark-Win64-Shipping.exe";
    let plan = drirc::plan_recipe(&m, "rdna4-glass-flicker", exe, None).unwrap();
    assert!(plan.problems.is_empty());
    assert!(plan.changes());
    assert!(plan.diff().contains("radv_flush_inv_db_on_dst_access"), "{}", plan.diff());
    assert!(plan.diff().contains("application_name_match=\"BoundaryBenchmark-Win64-Shipping.exe\""));
    assert_eq!(plan.base_sha256, None, "no file yet");
    assert!(!f.exists(), "a dry run must not create the file");

    let done = drirc::apply_recipe(&m, "rdna4-glass-flicker", exe, None, plan.base_sha256.as_deref()).unwrap();
    assert_eq!(done.len(), 1);
    let text = std::fs::read_to_string(&f).unwrap();
    assert!(text.contains(r#"<option name="radv_flush_inv_db_on_dst_access" value="true" />"#), "{text}");
    assert!(text.contains(r#"name="Boundary: Benchmark""#));

    // the plan is stale now: applying it again with the old hash is refused
    let err = drirc::apply_recipe(&m, "rdna4-glass-flicker", exe, None, None).unwrap_err();
    let me = err.downcast_ref::<drirc::ManagerError>().expect("manager error");
    assert_eq!(me.code, "conflict");

    // a fresh plan sees nothing left to do
    let again = drirc::plan_recipe(&m, "rdna4-glass-flicker", exe, None).unwrap();
    assert!(!again.changes());
    assert!(again.already.iter().any(|a| a.contains("drirc.xml")), "{:?}", again.already);

    // list shows the profile, joined to a kitbash game with its OptiScaler/NR state
    let gdir = tmp.path().join("g");
    std::fs::create_dir_all(&gdir).unwrap();
    let gexe = gdir.join(exe);
    std::fs::write(&gexe, b"").unwrap();
    let games = vec![game("steam:1420640", "Boundary: Benchmark", &gexe, 1420640, true, Some("optiscaler-nr@0.0.9-nr"))];
    let rows = drirc::profile_rows(m.list("user", None, None).unwrap(), &games);
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].exe.as_deref(), Some(exe));
    assert_eq!(rows[0].match_key.as_deref(), Some("application_name_match"));
    assert_eq!(rows[0].games.len(), 1);
    assert!(rows[0].games[0].optiscaler);
    assert_eq!(rows[0].games[0].nr.as_deref(), Some("OptiScaler + NR/RR"));

    // set + unset by game key, with a backup, back to the recipe-only file
    let other = gdir.join("Other.exe");
    std::fs::write(&other, b"").unwrap();
    let games = vec![game("steam:9", "Other", &other, 9, false, None)];
    let (key_exe, g) = drirc::resolve_game("steam:9", &games).unwrap();
    assert_eq!((key_exe.as_str(), g.is_some()), ("Other.exe", true));
    let (dry, _) = m.set(&key_exe, "radv_disable_dcc", "true", "radv", None, None, true, None).unwrap();
    assert!(dry.dry_run && dry.changed);
    assert_eq!(std::fs::read_to_string(&f).unwrap(), text, "dry run wrote");
    let (w, _) = m.set(&key_exe, "radv_disable_dcc", "true", "radv", None, None, false, None).unwrap();
    assert!(w.backup.as_deref().is_some_and(|b| Path::new(b).is_file()));
    let bad = m.set(&key_exe, "radv_disable_dcc", "maybe", "radv", None, None, false, None).unwrap_err();
    assert_eq!(bad.downcast_ref::<drirc::ManagerError>().unwrap().code, "invalid_value");
    m.unset(&key_exe, None, "radv", None, false, None).unwrap();
    assert_eq!(std::fs::read_to_string(&f).unwrap(), text, "set + unset --all must give the same bytes back");

    assert_eq!(real_drirc_hash(), before, "the real ~/.drirc changed");
}

#[test]
fn recipe_with_unknown_option_is_refused() {
    sandbox_kitbash_home();
    let Some(bin) = real_bin() else { return skipped() };
    let tmp = tempfile::tempdir().unwrap();
    let m = manager(bin, tmp.path());
    let r = drirc::Recipe {
        id: "x".into(),
        title: "X".into(),
        driver: "radv".into(),
        match_key: None,
        options: vec![drirc::RecipeOption { name: "radv_no_such_option_kitbash".into(), value: "true".into() }],
        why: String::new(),
        source: String::new(),
        games: vec![],
        from: String::new(),
    };
    let p = drirc::check_recipe(&r, &m.options("radv").unwrap());
    assert_eq!(p.len(), 1, "{p:?}");
    assert!(!tmp.path().join("drirc.xml").exists());
}

#[test]
fn errors_schema_and_gui_argv_through_a_fake_manager() {
    sandbox_kitbash_home();
    let tmp = tempfile::tempdir().unwrap();
    let t = tmp.path();

    // an error reply: code and message come through, exit code ignored
    let m = Manager {
        bin: write_shim(t, r#"echo '{"schema_version": 1, "ok": false, "command": "set", "error": {"code": "locked", "message": "busy"}}'; exit 5"#),
        drirc: Some(t.join("d.xml")),
        env: vec![],
    };
    let e = m.run(&["set", "a", "b", "c"]).unwrap_err();
    let me = e.downcast_ref::<drirc::ManagerError>().unwrap();
    assert_eq!((me.code.as_str(), me.message.as_str()), ("locked", "busy"));

    // a newer schema is refused instead of misread
    std::fs::remove_file(t.join("fake-dpm")).unwrap();
    let m = Manager { bin: write_shim(t, r#"echo '{"schema_version": 2, "ok": true, "data": {}}'"#), drirc: None, env: vec![] };
    assert!(format!("{:#}", m.run(&["info"]).unwrap_err()).contains("schema 2"));

    // no JSON at all
    std::fs::remove_file(t.join("fake-dpm")).unwrap();
    let m = Manager { bin: write_shim(t, "echo oops >&2; exit 1"), drirc: None, env: vec![] };
    assert!(format!("{:#}", m.run(&["info"]).unwrap_err()).contains("no JSON"));

    // unknown keys are ignored; --json and --drirc are always passed
    std::fs::remove_file(t.join("fake-dpm")).unwrap();
    let argv = t.join("argv");
    let m = Manager {
        bin: write_shim(
            t,
            &format!(
                r#"printf '%s\n' "$@" >> '{}'; echo '{{"schema_version": 1, "ok": true, "command": "list", "future": 1, "data": {{"count": 0, "entries": [], "new": true}}, "warnings": []}}'"#,
                argv.display()
            ),
        ),
        drirc: Some(t.join("d.xml")),
        env: vec![],
    };
    assert!(m.list("user", None, None).unwrap().is_empty());
    let a = std::fs::read_to_string(&argv).unwrap();
    assert!(a.starts_with(&format!("--json\n--drirc\n{}\nlist\n--source\nuser\n", t.join("d.xml").display())), "{a}");

    // the GUI deep link: gui --exe EXE, not waited for
    std::fs::write(&argv, "").unwrap();
    let pid = m.open_gui(Some("Game-Win64-Shipping.exe")).unwrap();
    assert!(pid > 0);
    for _ in 0..50 {
        if std::fs::read_to_string(&argv).unwrap().contains("Game-Win64") {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    assert_eq!(std::fs::read_to_string(&argv).unwrap(), format!("--drirc\n{}\ngui\n--exe\nGame-Win64-Shipping.exe\n", t.join("d.xml").display()));

    // a missing launcher is a clear "not installed"
    let m = Manager { bin: t.join("nope"), drirc: None, env: vec![] };
    let e = m.run(&["info"]).unwrap_err();
    assert!(drirc::is_not_installed(&e));
    assert!(format!("{e:#}").contains("KITBASH_DRIRC_PM"));
}

#[test]
fn game_argument_resolution() {
    sandbox_kitbash_home();
    let tmp = tempfile::tempdir().unwrap();
    let exe = tmp.path().join("Boundary-Win64-Shipping.exe");
    let games = vec![game("steam:1", "Boundary", &exe, 1, false, None)];
    assert_eq!(drirc::resolve_game("steam:1", &games).unwrap().0, "Boundary-Win64-Shipping.exe");
    assert_eq!(drirc::resolve_game("boundary", &games).unwrap().0, "Boundary-Win64-Shipping.exe");
    let (e, g) = drirc::resolve_game("boundary-win64-shipping.exe", &games).unwrap();
    assert_eq!((e.as_str(), g.map(|g| g.key)), ("Boundary-Win64-Shipping.exe", Some("steam:1".to_string())));
    assert_eq!(drirc::resolve_game("Other.exe", &games).unwrap().1, None);
    assert!(drirc::resolve_game("steam:404", &games).is_err());
    assert!(drirc::resolve_game("/abs/Game.exe", &games).is_err());
}

#[test]
fn recipe_uses_its_own_exe_for_a_game_it_names() {
    sandbox_kitbash_home();
    let r = drirc::recipe("rdna4-glass-flicker").unwrap();
    let tmp = tempfile::tempdir().unwrap();
    // kitbash picked another exe as the main one; the recipe's exe must win for app 1420640
    let g = game("steam:1420640", "Boundary", &tmp.path().join("BoundaryLauncher.exe"), 1420640, false, None);
    assert_eq!(drirc::recipe_exe(&r, "BoundaryLauncher.exe", Some(&g)), "BoundaryBenchmark-Win64-Shipping.exe");
    let other = game("steam:5", "Other", &tmp.path().join("Other.exe"), 5, false, None);
    assert_eq!(drirc::recipe_exe(&r, "Other.exe", Some(&other)), "Other.exe");
    assert_eq!(drirc::recipe_exe(&r, "X.exe", None), "X.exe");
}
