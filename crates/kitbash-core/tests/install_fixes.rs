// kitbash is Copyright (C) 2026 by Eugene Flanagin. Licensed under the MIT License.
//! Install and sync behaviour added in 0.3.0: file names matched without regard to case (as Wine does), what sync
//! reports when it keeps edited files or leaves an old plugin folder, and a link-mode install of an OptiScaler v10
//! style pack. Tiny synthetic files only; every test uses its own temporary KITBASH_HOME.

use kitbash_core::{install, store, InstallMode};
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Mutex;

/// KITBASH_HOME is process-wide: one test at a time.
static ENV: Mutex<()> = Mutex::new(());

fn snapshot(dir: &Path) -> BTreeMap<String, Vec<u8>> {
    walkdir::WalkDir::new(dir)
        .into_iter()
        .filter_map(|e| e.ok())
        .filter(|e| !e.path().strip_prefix(dir).unwrap().starts_with(".kitbash"))
        .map(|e| {
            let rel = e.path().strip_prefix(dir).unwrap().display().to_string();
            let data = if e.file_type().is_file() { std::fs::read(e.path()).unwrap() } else { b"<dir>".to_vec() };
            (rel, data)
        })
        .collect()
}

fn write(root: &Path, files: &[(&str, &str)]) {
    for (p, s) in files {
        let f = root.join(p);
        std::fs::create_dir_all(f.parent().unwrap()).unwrap();
        std::fs::write(f, s).unwrap();
    }
}

fn import(src: &Path, id: &str, version: &str) -> store::Pack {
    store::import(
        src,
        store::ImportOpts {
            id: id.into(),
            name: None,
            version: version.into(),
            abi: 1,
            dll_overrides: vec![],
            renames: Default::default(),
            notes: String::new(),
            proxy: None,
        },
    )
    .unwrap()
}

fn names(dir: &Path) -> Vec<String> {
    let mut v: Vec<String> = std::fs::read_dir(dir).unwrap().flatten().map(|e| e.file_name().to_string_lossy().to_string()).filter(|n| n != ".kitbash").collect();
    v.sort();
    v
}

/// A game ships `Vulkan-1.dll`, `NVNGX_DLSSD.DLL` and a `Plugins/` folder; the pack has `vulkan-1.dll`,
/// `nvngx_dlssd.dll` and `plugins/x.asi`. Each game file is backed up and replaced under its own spelling (no second
/// copy beside it), and uninstall gives the folder back byte for byte.
#[test]
fn pack_files_replace_game_files_that_differ_only_in_case() {
    let _g = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let tmp = tempfile::tempdir().unwrap();
    std::env::set_var("KITBASH_HOME", tmp.path().join("home"));
    let root = tmp.path().join("game");
    write(&root, &[("game.exe", "MZ"), ("Vulkan-1.dll", "the game's own"), ("NVNGX_DLSSD.DLL", "game dlssd"), ("Plugins/readme.txt", "game")]);
    let before = snapshot(&root);
    let src = tmp.path().join("pack");
    write(&src, &[("vulkan-1.dll", "fwd"), ("nvngx_dlssd.dll", "user dlssd"), ("plugins/x.asi", "asi")]);
    let p = import(&src, "casepack", "1");

    let st = install::install_dir(&root, "manual:case", &p, InstallMode::Copy).unwrap();
    assert_eq!(names(&root), ["NVNGX_DLSSD.DLL", "Plugins", "Vulkan-1.dll", "game.exe"].map(String::from), "no second copy beside the game's file");
    assert_eq!(std::fs::read_to_string(root.join("Vulkan-1.dll")).unwrap(), "fwd");
    assert_eq!(std::fs::read_to_string(root.join("NVNGX_DLSSD.DLL")).unwrap(), "user dlssd");
    assert_eq!(std::fs::read_to_string(root.join("Plugins/x.asi")).unwrap(), "asi", "placed in the game's own folder");
    assert_eq!(st.files.iter().filter(|f| f.backed_up).count(), 2);
    assert_eq!(std::fs::read_to_string(root.join(".kitbash/backup/Vulkan-1.dll")).unwrap(), "the game's own");

    install::uninstall_dir(&root).unwrap();
    assert_eq!(snapshot(&root), before, "uninstall restores the original names and contents");
    assert!(!root.join(".kitbash").exists());
}

/// Sync from an OpenRR-ASI pack to an OtterRR pack after the user edited OptiScaler.ini and the old plugin wrote
/// a cache file into its folder: the status names the kept ini and the folder left behind.
#[test]
fn sync_reports_kept_edits_and_leftover_plugin_folder() {
    let _g = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let tmp = tempfile::tempdir().unwrap();
    std::env::set_var("KITBASH_HOME", tmp.path().join("home"));
    let root = tmp.path().join("game");
    write(&root, &[("game.exe", "MZ")]);
    let base: &[(&str, &str)] = &[("OptiScaler.dll", "opti"), ("OptiScaler.ini", "[FlipMeter]\nTargetFps=auto\n")];
    let v1 = tmp.path().join("v1");
    write(&v1, base);
    write(&v1, &[("OptiScaler/plugins/openrr-amd.asi", "rr"), ("openrr-amd/shaders/b.spv", "s")]);
    let p1 = import(&v1, "nrsync", "1");
    install::install_dir(&root, "manual:nrsync", &p1, InstallMode::Copy).unwrap();
    std::fs::write(root.join("OptiScaler.ini"), "[FlipMeter]\nTargetFps=117\n").unwrap();
    std::fs::write(root.join("openrr-amd/cache.bin"), "plugin wrote this").unwrap();

    let v2 = tmp.path().join("v2");
    write(&v2, base);
    write(&v2, &[("OptiScaler/plugins/OtterRR.asi", "otter"), ("OtterRR/shaders/b.spv", "s")]);
    import(&v2, "nrsync", "2");
    let r = install::sync().unwrap();
    assert_eq!(r.len(), 1);
    let status = &r[0].status;
    assert!(status.starts_with("updated"), "{status}");
    assert!(status.contains("kept your edited OptiScaler.ini in .kitbash/modified/"), "{status}");
    assert!(status.contains("left openrr-amd/"), "{status}");
    assert!(!status.contains("shaders"), "only the top folder is named: {status}");
    assert_eq!(std::fs::read_to_string(root.join(".kitbash/modified/OptiScaler.ini")).unwrap(), "[FlipMeter]\nTargetFps=117\n");
    assert_eq!(std::fs::read_to_string(root.join("OptiScaler.ini")).unwrap(), "[FlipMeter]\nTargetFps=auto\n");
    assert!(root.join("openrr-amd/cache.bin").is_file(), "a file kitbash didn't place is never deleted");
    assert!(!root.join("openrr-amd/shaders").exists());

    // a plain sync with nothing kept says only "updated"
    let v3 = tmp.path().join("v3");
    write(&v3, base);
    write(&v3, &[("OptiScaler/plugins/OtterRR.asi", "otter 2"), ("OtterRR/shaders/b.spv", "s")]);
    import(&v3, "nrsync", "3");
    assert_eq!(install::sync().unwrap()[0].status, "updated", "the leftover folder is named once, not on every sync");

    // the folder stays kitbash's across syncs: once the plugin's file is gone, uninstall removes it
    std::fs::remove_file(root.join("openrr-amd/cache.bin")).unwrap();
    install::uninstall_dir(&root).unwrap();
    assert!(!root.join("openrr-amd").exists(), "a folder kitbash created is not forgotten across a sync");
    assert!(!root.join("OtterRR").exists() && !root.join("OptiScaler").exists());
}

/// The placing step itself (what `install --force` reaches) never lets a pack file take a game folder's place, and
/// a refused install leaves the game folder as it was.
#[test]
fn a_pack_file_never_replaces_a_game_folder() {
    let _g = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let tmp = tempfile::tempdir().unwrap();
    std::env::set_var("KITBASH_HOME", tmp.path().join("home"));
    let root = tmp.path().join("game");
    write(&root, &[("game.exe", "MZ"), ("Plugins/theirs.asi", "game's own")]);
    let v = tmp.path().join("v");
    write(&v, &[("a.dll", "a"), ("plugins", "a file")]);
    let p = import(&v, "swap", "1");
    let e = install::install_dir(&root, "manual:swap", &p, InstallMode::Copy).unwrap_err();
    assert!(format!("{e:#}").contains("the game has a folder with that name"), "{e:#}");
    assert_eq!(std::fs::read_to_string(root.join("Plugins/theirs.asi")).unwrap(), "game's own");
    assert!(!root.join("a.dll").exists(), "a refused install is rolled back");
}

/// Link mode with an OptiScaler v10 style pack: DLLs and plugins are links into the store, configuration files are
/// copies the user can edit, and uninstall leaves nothing behind.
#[test]
fn v10_pack_link_mode_install_and_uninstall() {
    let _g = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path().join("home");
    std::env::set_var("KITBASH_HOME", &home);
    let root = tmp.path().join("game");
    write(&root, &[("game.exe", "MZ"), ("vulkan-1.dll", "the game's own")]);
    let before = snapshot(&root);
    let src = tmp.path().join("v10");
    write(
        &src,
        &[
            ("OptiScaler.dll", "opti 10"),
            ("OptiScaler.ini", "[Plugins]\nLoadAsiPlugins=true\n"),
            ("OptiScaler/libxess.dll", "xess"),
            ("OptiScaler/D3D12_OptiScaler/D3D12Core.dll", "agility"),
            ("OptiScaler/plugins/OtterRR.asi", "otter"),
            ("OtterRR.ini", "[OtterRR]\n"),
            ("vulkan-1.dll", "fwd"),
        ],
    );
    let p = import(&src, "v10link", "1");
    install::install_dir(&root, "manual:v10link", &p, InstallMode::Link).unwrap();
    for linked in ["OptiScaler.dll", "OptiScaler/libxess.dll", "OptiScaler/D3D12_OptiScaler/D3D12Core.dll", "OptiScaler/plugins/OtterRR.asi", "vulkan-1.dll"] {
        let t = std::fs::read_link(root.join(linked)).unwrap_or_else(|_| panic!("{linked} is a link"));
        assert!(t.starts_with(home.join("data/store")), "{linked} -> {}", t.display());
    }
    for copied in ["OptiScaler.ini", "OtterRR.ini"] {
        assert!(root.join(copied).symlink_metadata().unwrap().file_type().is_file(), "{copied} is a copy");
    }
    assert_eq!(std::fs::read_to_string(root.join("vulkan-1.dll")).unwrap(), "fwd");
    install::uninstall_dir(&root).unwrap();
    assert_eq!(snapshot(&root), before);
    assert!(!root.join(".kitbash").exists() && !root.join("OptiScaler").exists());
}
