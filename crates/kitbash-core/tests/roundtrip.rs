// kitbash is Copyright (C) 2026 by Eugene Flanagin. Licensed under the MIT License.
//! Install/uninstall must leave a game dir byte-identical.

use kitbash_core::{install, store, InstallMode};
use std::collections::BTreeMap;
use std::path::Path;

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

#[test]
fn roundtrip_link_and_copy_and_sync() {
    let tmp = tempfile::tempdir().unwrap();
    std::env::set_var("KITBASH_HOME", tmp.path().join("home"));

    let game = tmp.path().join("game");
    std::fs::create_dir_all(game.join("bin")).unwrap();
    std::fs::write(game.join("bin/Game.exe"), b"MZ game").unwrap();
    std::fs::write(game.join("bin/dxgi.dll"), b"original dxgi").unwrap();

    let src = tmp.path().join("pack");
    std::fs::create_dir_all(src.join("sub")).unwrap();
    std::fs::write(src.join("Mod.dll"), b"mod v1").unwrap();
    std::fs::write(src.join("sub/mod.ini"), b"[x]").unwrap();

    let opts = |v: &str| store::ImportOpts {
        id: "testmod".into(),
        name: None,
        version: v.into(),
        abi: 1,
        dll_overrides: vec!["dxgi".into()],
        renames: [("Mod.dll".to_string(), "dxgi.dll".to_string())].into(),
        notes: String::new(),
        proxy: None,
    };
    let p1 = store::import(&src, opts("1.0")).unwrap();
    assert_eq!(p1.launch_options(), "WINEDLLOVERRIDES=\"dxgi=n,b\" %command%");

    let target = game.join("bin");
    let before = snapshot(&game);
    for mode in [InstallMode::Link, InstallMode::Copy] {
        install::install_dir(&target, "test:1", &p1, mode).unwrap();
        assert_eq!(std::fs::read(target.join("dxgi.dll")).unwrap(), b"mod v1");
        assert!(install::install_dir(&target, "test:1", &p1, mode).is_err(), "double install refused");
        install::uninstall_dir(&target).unwrap();
        assert_eq!(snapshot(&game), before, "{mode:?} round-trip not identical");
    }

    // sync moves a linked install to a new same-ABI version
    install::install_dir(&target, "test:1", &p1, InstallMode::Link).unwrap();
    std::fs::write(src.join("Mod.dll"), b"mod v2").unwrap();
    store::import(&src, opts("2.0")).unwrap();
    let r = install::sync().unwrap();
    assert_eq!(r[0].status, "updated");
    assert_eq!(std::fs::read(target.join("dxgi.dll")).unwrap(), b"mod v2");
    install::uninstall_dir(&target).unwrap();
    assert_eq!(snapshot(&game), before);
}

#[test]
fn refuses_to_replace_optiscaler_proxy_even_when_hash_differs() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    std::fs::write(dir.join("OptiScaler.dll"), b"opti v1").unwrap();
    std::fs::write(dir.join("OptiScaler.ini"), b"[x]").unwrap();
    std::fs::write(dir.join("dxgi.dll"), b"opti v2, updated separately").unwrap();
    let mk = |dest: &str| store::Pack {
        id: "p".into(), name: "p".into(), version: "1".into(), abi: 1,
        files: vec![store::PackFile { src: "a.dll".into(), dest: dest.into(), sha256: String::new() }],
        dll_overrides: vec![], notes: String::new(), proxy: None,
    };
    assert_eq!(install::proxy_conflicts(dir, None, &mk("dxgi.dll")).len(), 1);
    assert!(install::proxy_conflicts(dir, None, &mk("version.dll")).is_empty());
}
