// kitbash is Copyright (C) 2026 by Eugene Flanagin. Licensed under the MIT License.
//! One test per data-safety bug found in the 2026-10-21 review.

use kitbash_core::{install, store, InstallMode};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

static ENV: Mutex<()> = Mutex::new(());

struct Env {
    _g: std::sync::MutexGuard<'static, ()>,
    tmp: tempfile::TempDir,
}

fn env() -> Env {
    let g = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let tmp = tempfile::tempdir().unwrap();
    std::env::set_var("KITBASH_HOME", tmp.path().join("home"));
    Env { _g: g, tmp }
}

fn snapshot(dir: &Path) -> BTreeMap<String, Vec<u8>> {
    walkdir::WalkDir::new(dir)
        .into_iter()
        .filter_map(|e| e.ok())
        .map(|e| {
            let rel = e.path().strip_prefix(dir).unwrap().display().to_string();
            let data = if e.file_type().is_file() { std::fs::read(e.path()).unwrap() } else { b"<dir>".to_vec() };
            (rel, data)
        })
        .collect()
}

fn write(p: &Path, data: &[u8]) {
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, data).unwrap();
}

fn import(src: &Path, id: &str, v: &str, renames: &[(&str, &str)]) -> anyhow::Result<store::Pack> {
    store::import(
        src,
        store::ImportOpts {
            id: id.into(),
            name: None,
            version: v.into(),
            abi: 1,
            dll_overrides: vec![],
            renames: renames.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect(),
            notes: String::new(),
            proxy: None,
        },
    )
}

fn game(root: &Path) -> PathBuf {
    let g = root.join("game");
    write(&g.join("Game.exe"), b"MZ");
    write(&g.join("x.dll"), b"original x");
    g
}

#[test]
fn sync_checks_new_version_before_removing_old() {
    let e = env();
    let g = game(e.tmp.path());
    let src = e.tmp.path().join("src");
    write(&src.join("mod.dll"), b"v1");
    let v1 = import(&src, "m", "1", &[]).unwrap();
    install::install_dir(&g, "t:1", &v1, InstallMode::Link).unwrap();

    write(&src.join("mod.dll"), b"v2");
    let v2 = import(&src, "m", "2", &[]).unwrap();
    std::fs::write(v2.dir().join("mod.dll"), b"corrupted").unwrap();
    let r = install::sync().unwrap();
    assert!(r[0].status.starts_with("skipped"), "{}", r[0].status);
    assert_eq!(install::read_state(&g).unwrap().version, "1", "old install must survive");
    assert_eq!(std::fs::read(g.join("mod.dll")).unwrap(), b"v1");
}

#[test]
fn sync_runs_optiscaler_check() {
    let e = env();
    let g = game(e.tmp.path());
    write(&g.join("OptiScaler.ini"), b"[x]");
    write(&g.join("dxgi.dll"), b"optiscaler loader");
    let src = e.tmp.path().join("src");
    write(&src.join("mod.dll"), b"v1");
    let v1 = import(&src, "m", "1", &[]).unwrap();
    install::install_dir(&g, "t:1", &v1, InstallMode::Link).unwrap();
    import(&src, "m", "2", &[("mod.dll", "dxgi.dll")]).unwrap();
    let r = install::sync().unwrap();
    assert!(r[0].status.starts_with("skipped"), "{}", r[0].status);
    assert_eq!(std::fs::read(g.join("dxgi.dll")).unwrap(), b"optiscaler loader");
}

#[test]
fn kept_modified_files_survive_later_uninstalls() {
    let e = env();
    let g = game(e.tmp.path());
    let src = e.tmp.path().join("src");
    write(&src.join("mod.ini"), b"default");
    let p = import(&src, "m", "1", &[]).unwrap();
    install::install_dir(&g, "t:1", &p, InstallMode::Copy).unwrap();
    std::fs::write(g.join("mod.ini"), b"my tuned settings").unwrap();
    assert_eq!(install::uninstall_dir(&g).unwrap(), vec!["mod.ini".to_string()]);
    install::install_dir(&g, "t:1", &p, InstallMode::Copy).unwrap();
    install::uninstall_dir(&g).unwrap();
    assert_eq!(std::fs::read(g.join(".kitbash/modified/mod.ini")).unwrap(), b"my tuned settings");
}

#[test]
fn duplicate_dest_is_rejected_at_import() {
    let e = env();
    let src = e.tmp.path().join("src");
    write(&src.join("a.dll"), b"a");
    write(&src.join("b.dll"), b"b");
    let err = import(&src, "m", "1", &[("a.dll", "x.dll"), ("b.dll", "X.dll")]).unwrap_err();
    assert!(format!("{err:#}").contains("two pack files"), "{err:#}");
}

#[test]
fn pack_remove_cannot_escape_store() {
    let e = env();
    let victim = e.tmp.path().join("victim");
    write(&victim.join("keep.txt"), b"keep");
    assert!(store::remove("m", "../../../victim").is_err());
    assert!(store::remove("m", victim.to_str().unwrap()).is_err());
    assert!(victim.join("keep.txt").exists());
}

#[test]
fn preexisting_empty_dir_is_kept() {
    let e = env();
    let g = game(e.tmp.path());
    std::fs::create_dir_all(g.join("sub")).unwrap();
    let src = e.tmp.path().join("src");
    write(&src.join("sub/mod.ini"), b"x");
    write(&src.join("new/deep/mod.dll"), b"y");
    let p = import(&src, "m", "1", &[]).unwrap();
    let before = snapshot(&g);
    install::install_dir(&g, "t:1", &p, InstallMode::Link).unwrap();
    install::uninstall_dir(&g).unwrap();
    assert_eq!(snapshot(&g), before);
}

#[test]
fn dest_inside_kitbash_meta_is_rejected() {
    let e = env();
    let src = e.tmp.path().join("src");
    write(&src.join(".kitbash/state.json"), b"{}");
    assert!(import(&src, "m", "1", &[]).is_err());
}

#[test]
fn link_mode_copies_config_so_store_stays_intact() {
    let e = env();
    let g = game(e.tmp.path());
    let src = e.tmp.path().join("src");
    write(&src.join("mod.dll"), b"bin");
    write(&src.join("mod.ini"), b"default");
    let p = import(&src, "m", "1", &[]).unwrap();
    install::install_dir(&g, "t:1", &p, InstallMode::Link).unwrap();
    assert!(std::fs::read_link(g.join("mod.dll")).is_ok(), "binaries are linked");
    assert!(std::fs::read_link(g.join("mod.ini")).is_err(), "configs are copied");
    std::fs::write(g.join("mod.ini"), b"game rewrote it").unwrap();
    assert!(store::verify(&p).unwrap().is_empty(), "store copy untouched");
}

#[test]
fn refuses_to_write_through_symlinked_dir() {
    let e = env();
    let g = game(e.tmp.path());
    let outside = e.tmp.path().join("outside");
    std::fs::create_dir_all(&outside).unwrap();
    std::os::unix::fs::symlink(&outside, g.join("plugins")).unwrap();
    let src = e.tmp.path().join("src");
    write(&src.join("plugins/p.dll"), b"p");
    let p = import(&src, "m", "1", &[]).unwrap();
    assert!(install::install_dir(&g, "t:1", &p, InstallMode::Link).is_err());
    assert!(std::fs::read_dir(&outside).unwrap().next().is_none());
    assert!(!g.join(".kitbash").exists(), "rolled back cleanly");
}

#[test]
fn interrupted_backup_leaves_original_in_place() {
    let e = env();
    let g = game(e.tmp.path());
    let src = e.tmp.path().join("src");
    write(&src.join("x.dll"), b"mod x");
    let p = import(&src, "m", "1", &[]).unwrap();
    // Simulate a crash after state.json was written but before the backup rename.
    let state = serde_json::json!({
        "game_key": "t:1", "pack": "m", "version": "1", "abi": 1, "mode": "link",
        "files": [{ "dest": "x.dll", "sha256": p.files[0].sha256, "backed_up": true }],
        "created_dirs": [], "launch_options": "%command%", "installed_at": "now"
    });
    write(&g.join(".kitbash/state.json"), state.to_string().as_bytes());
    let kept = install::uninstall_dir(&g).unwrap();
    assert!(kept.is_empty(), "original must not be treated as user-modified: {kept:?}");
    assert_eq!(std::fs::read(g.join("x.dll")).unwrap(), b"original x");
    assert!(!g.join(".kitbash").exists());
}
