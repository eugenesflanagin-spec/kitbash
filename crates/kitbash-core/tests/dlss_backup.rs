// kitbash is Copyright (C) 2026 by Eugene Flanagin. Licensed under the MIT License.
//! A DLSS swap must never touch kitbash's own backups: a pack replaces the
//! game's nvngx_dlssd.dll (the original goes to .kitbash/backup), then a DLSS
//! swap runs, then uninstall must still give back the original bytes.

use kitbash_core::library::Launch;
use kitbash_core::{dlssver, install, store, Game, InstallMode};

fn opts(id: &str, v: &str) -> store::ImportOpts {
    store::ImportOpts { id: id.into(), name: None, version: v.into(), abi: 1, dll_overrides: vec![], renames: Default::default(), notes: String::new(), proxy: None }
}

#[test]
fn dlss_swap_keeps_kitbash_backups_intact() {
    let tmp = tempfile::tempdir().unwrap();
    std::env::set_var("KITBASH_HOME", tmp.path().join("home"));
    let root = tmp.path().join("game");
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(root.join("Game.exe"), b"MZ game").unwrap();
    std::fs::write(root.join("nvngx_dlssd.dll"), b"ORIGINAL dlssd").unwrap();
    let game = Game {
        key: "manual:dlsstest".into(),
        source: "manual".into(),
        title: "DLSS test".into(),
        root: root.clone(),
        exe: Some(root.join("Game.exe")),
        alt_exes: vec![],
        prefix: None,
        launch: Launch { kind: "exe".into(), target: String::new(), via: "manual".into() },
        steam_appid: None,
        upscalers: vec![],
        optiscaler: None,
        anticheat: vec![],
        managed: None,
    };

    // a mod pack that ships its own nvngx_dlssd.dll
    let m = tmp.path().join("mod");
    std::fs::create_dir_all(&m).unwrap();
    std::fs::write(m.join("nvngx_dlssd.dll"), b"MOD dlssd").unwrap();
    let p = store::import(&m, opts("dlssmod", "1")).unwrap();
    install::install_dir(&root, &game.key, &p, InstallMode::Copy).unwrap();

    // a DLSS version in the store, swapped in
    let d = tmp.path().join("dll");
    std::fs::create_dir_all(&d).unwrap();
    std::fs::write(d.join("nvngx_dlssd.dll"), b"STORE dlssd").unwrap();
    store::import(&d, opts("nvngx-dlssd", "9.9")).unwrap();
    let v = dlssver::apply(&game, "rr", "9.9", None).unwrap();
    assert!(v.files.iter().all(|f| !f.rel.contains(".kitbash")), "the scan must not list kitbash's backups: {:?}", v.files.iter().map(|f| &f.rel).collect::<Vec<_>>());
    assert_eq!(std::fs::read(root.join("nvngx_dlssd.dll")).unwrap(), b"STORE dlssd");

    install::uninstall_dir(&root).unwrap();
    assert_eq!(std::fs::read(root.join("nvngx_dlssd.dll")).unwrap(), b"ORIGINAL dlssd", "uninstall must restore the original");
}
