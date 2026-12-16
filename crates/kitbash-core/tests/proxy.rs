// kitbash is Copyright (C) 2026 by Eugene Flanagin. Licensed under the MIT License.
//! Proxy names end to end: install under the default name with a prefix
//! override, reinstall under a chosen name, sync, uninstall, and get the
//! prefix back.

use kitbash_core::library::Launch;
use kitbash_core::{install, proxy, store, Game, InstallMode};
use std::path::Path;

/// Both tests point KITBASH_HOME somewhere else; run them one at a time.
static SERIAL: std::sync::Mutex<()> = std::sync::Mutex::new(());

const USER_REG: &str = "WINE REGISTRY Version 2\n;; All keys relative to \\\\User\\\\S-1\n\n#arch=win64\n\n[Software\\\\Wine\\\\DllOverrides] 1700000000\n#time=1da\n\"d3dcompiler_47\"=\"native,builtin\"\n";

fn game(root: &Path, prefix: &Path) -> Game {
    Game {
        key: "manual:proxytest".into(),
        source: "manual".into(),
        title: "Proxy test".into(),
        root: root.into(),
        exe: Some(root.join("game.exe")),
        alt_exes: vec![],
        prefix: Some(prefix.into()),
        launch: Launch { kind: "exe".into(), target: String::new(), via: "manual".into() },
        steam_appid: None,
        upscalers: vec![],
        optiscaler: None,
        anticheat: vec![],
        managed: None,
    }
}

#[test]
fn install_rename_and_uninstall_restore_everything() {
    let _s = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let tmp = tempfile::tempdir().unwrap();
    std::env::set_var("KITBASH_HOME", tmp.path().join("home"));
    let root = tmp.path().join("game");
    let pfx = tmp.path().join("pfx");
    std::fs::create_dir_all(&root).unwrap();
    std::fs::create_dir_all(&pfx).unwrap();
    std::fs::write(pfx.join("user.reg"), USER_REG).unwrap();
    std::fs::write(root.join("game.exe"), b"MZ").unwrap();
    let src = tmp.path().join("src");
    std::fs::create_dir_all(&src).unwrap();
    std::fs::write(src.join("OptiScaler.dll"), b"opti").unwrap();
    std::fs::write(src.join("OptiScaler.ini"), b"[Log]\n").unwrap();
    store::import(
        &src,
        store::ImportOpts {
            id: "optiscaler".into(),
            name: None,
            version: "0.9".into(),
            abi: 1,
            dll_overrides: vec![],
            renames: Default::default(),
            notes: String::new(),
            proxy: Some("OptiScaler.dll".into()),
        },
    )
    .unwrap();
    let g = game(&root, &pfx);

    proxy::install(&g, "optiscaler", InstallMode::Copy, false, None).unwrap();
    assert!(root.join("dxgi.dll").is_file());
    assert!(!root.join("OptiScaler.dll").exists());
    let reg = std::fs::read_to_string(pfx.join("user.reg")).unwrap();
    assert!(reg.contains("\"dxgi\"=\"native,builtin\""));
    assert_eq!(install::read_state(&root).unwrap().launch_options, "WINEDLLOVERRIDES=\"dxgi=n,b\" %command%");

    // the user picks another name: uninstall, then install with --as
    install::uninstall(&g).unwrap();
    proxy::forget(&g).unwrap();
    assert_eq!(std::fs::read_to_string(pfx.join("user.reg")).unwrap(), USER_REG);
    proxy::install(&g, "optiscaler", InstallMode::Copy, false, Some("d3d12")).unwrap();
    assert!(!root.join("dxgi.dll").exists() && root.join("d3d12.dll").is_file());
    let reg = std::fs::read_to_string(pfx.join("user.reg")).unwrap();
    assert!(!reg.contains("\"dxgi\"=") && reg.contains("\"d3d12\"=\"native,builtin\""));
    assert_eq!(proxy::record(&g).unwrap().current, "d3d12.dll");

    // a new version synced in keeps the proxy name; a pinned game stays put
    std::fs::write(src.join("OptiScaler.dll"), b"opti 2").unwrap();
    store::import(
        &src,
        store::ImportOpts {
            id: "optiscaler".into(),
            name: None,
            version: "1.0".into(),
            abi: 1,
            dll_overrides: vec![],
            renames: Default::default(),
            notes: String::new(),
            proxy: Some("OptiScaler.dll".into()),
        },
    )
    .unwrap();
    kitbash_core::updates::pin(&g.key, Some("0.9")).unwrap();
    let r = install::sync().unwrap();
    assert!(r[0].status.contains("pinned"), "{}", r[0].status);
    kitbash_core::updates::pin(&g.key, None).unwrap();
    install::sync().unwrap();
    assert_eq!(std::fs::read(root.join("d3d12.dll")).unwrap(), b"opti 2");
    assert!(!root.join("OptiScaler.dll").exists());
    assert_eq!(install::read_state(&root).unwrap().version, "1.0");

    install::uninstall(&g).unwrap();
    proxy::forget(&g).unwrap();
    assert_eq!(std::fs::read_to_string(pfx.join("user.reg")).unwrap(), USER_REG);
    assert!(proxy::record(&g).is_none());
    assert_eq!(std::fs::read_dir(&root).unwrap().count(), 1, "only game.exe is left");
}

#[test]
fn sync_skips_a_version_whose_folder_is_blocked_by_a_file() {
    let _s = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let tmp = tempfile::tempdir().unwrap();
    std::env::set_var("KITBASH_HOME", tmp.path().join("home"));
    let root = tmp.path().join("game");
    let pfx = tmp.path().join("pfx");
    std::fs::create_dir_all(&root).unwrap();
    std::fs::create_dir_all(&pfx).unwrap();
    std::fs::write(pfx.join("user.reg"), USER_REG).unwrap();
    std::fs::write(root.join("game.exe"), b"MZ").unwrap();
    // a regular FILE named "plugins" where version 2 needs a folder
    std::fs::write(root.join("plugins"), b"not a folder").unwrap();
    let src = tmp.path().join("src");
    std::fs::create_dir_all(&src).unwrap();
    std::fs::write(src.join("OptiScaler.dll"), b"opti 1").unwrap();
    let opts = |v: &str| store::ImportOpts {
        id: "optiscaler".into(),
        name: None,
        version: v.into(),
        abi: 1,
        dll_overrides: vec![],
        renames: Default::default(),
        notes: String::new(),
        proxy: Some("OptiScaler.dll".into()),
    };
    store::import(&src, opts("1")).unwrap();
    let g = game(&root, &pfx);
    proxy::install(&g, "optiscaler", InstallMode::Copy, false, None).unwrap();
    assert_eq!(std::fs::read(root.join("dxgi.dll")).unwrap(), b"opti 1");

    std::fs::create_dir_all(src.join("plugins")).unwrap();
    std::fs::write(src.join("plugins/extra.asi"), b"asi").unwrap();
    std::fs::write(src.join("OptiScaler.dll"), b"opti 2").unwrap();
    store::import(&src, opts("2")).unwrap();
    let r = install::sync().unwrap();
    assert!(r[0].status.contains("is a file, not a folder"), "{}", r[0].status);
    // the game keeps version 1 under its proxy name
    assert_eq!(std::fs::read(root.join("dxgi.dll")).unwrap(), b"opti 1");
    assert!(!root.join("OptiScaler.dll").exists());
    install::uninstall(&g).unwrap();
    proxy::forget(&g).unwrap();
}
