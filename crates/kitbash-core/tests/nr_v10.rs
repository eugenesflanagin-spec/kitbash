// kitbash is Copyright (C) 2026 by Eugene Flanagin. Licensed under the MIT License.
//! OptiScaler v10-shaped NR/RR packs end to end: import, install under a proxy name, sync from an
//! OpenRR-ASI pack to an OtterRR pack (OtterRR's README: the old plugin, its folder and its ini must go),
//! uninstall, and get the game folder back byte for byte. Tiny synthetic files only.

use kitbash_core::library::Launch;
use kitbash_core::{install, nrpack, proxy, store, Game, InstallMode};
use std::collections::BTreeMap;
use std::path::Path;

const USER_REG: &str = "WINE REGISTRY Version 2\n;; All keys relative to \\\\User\\\\S-1\n\n#arch=win64\n\n[Software\\\\Wine\\\\DllOverrides] 1700000000\n#time=1da\n";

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

fn write(root: &Path, files: &[(&str, &str)]) {
    for (p, s) in files {
        let f = root.join(p);
        std::fs::create_dir_all(f.parent().unwrap()).unwrap();
        std::fs::write(f, s).unwrap();
    }
}

/// What `nr assemble` writes, OptiScaler v10 style: everything but OptiScaler.dll/.ini in `OptiScaler/`.
const BASE: &[(&str, &str)] = &[
    ("OptiScaler.dll", "opti 10"),
    ("OptiScaler.ini", "[Plugins]\nPath=auto\nLoadAsiPlugins=true\n"),
    ("OptiScaler/libxess.dll", "xess"),
    ("OptiScaler/amd_fidelityfx_upscaler_dx12.dll", "ffx"),
    ("OptiScaler/D3D12_OptiScaler/D3D12Core.dll", "agility"),
    ("OptiScaler/Licenses/OptiScaler_LICENSE.txt", "gpl"),
    ("OptiScaler/plugins/dlssnr-amd.asi", "nr"),
    ("dlssnr-amd/shaders/a.spv", "spv"),
    ("dlssnr-amd.ini", "[Network]\nModel = CC_SMALL_FP8\n"),
    ("vulkan-1.dll", "fwd"),
];

fn import(src: &Path, version: &str) -> store::Pack {
    store::import(
        src,
        store::ImportOpts {
            id: nrpack::PACK_ID.into(),
            name: None,
            version: version.into(),
            abi: 1,
            dll_overrides: vec![],
            renames: Default::default(),
            notes: String::new(),
            proxy: Some("OptiScaler.dll".into()),
        },
    )
    .unwrap()
}

#[test]
fn v10_nr_pack_installs_syncs_to_otterrr_and_uninstalls_cleanly() {
    let tmp = tempfile::tempdir().unwrap();
    std::env::set_var("KITBASH_HOME", tmp.path().join("home"));
    let root = tmp.path().join("game");
    let pfx = tmp.path().join("pfx");
    std::fs::create_dir_all(&pfx).unwrap();
    std::fs::write(pfx.join("user.reg"), USER_REG).unwrap();
    // the game: its exe, its own vulkan-1.dll and nvngx_dlssd.dll (the user's), an OptiScaler-free folder
    write(&root, &[("game.exe", "MZ"), ("vulkan-1.dll", "the game's own"), ("nvngx_dlssd.dll", "user's dlssd")]);
    let before = snapshot(&root);

    // version 1: OpenRR-ASI
    let v1 = tmp.path().join("v1");
    write(&v1, BASE);
    write(&v1, &[("OptiScaler/plugins/openrr-amd.asi", "rr"), ("openrr-amd/shaders/b.spv", "s"), ("openrr-amd.ini", "[x]\n")]);
    import(&v1, "0.1.0-openrrasi");
    assert_eq!(nrpack::pack_info(&store::active(nrpack::PACK_ID).unwrap().dir()).unwrap().rr, Some(nrpack::RrKind::OpenrrAsi));
    let g = Game {
        key: "manual:nrv10".into(),
        source: "manual".into(),
        title: "NR v10 test".into(),
        root: root.clone(),
        exe: Some(root.join("game.exe")),
        alt_exes: vec![],
        prefix: Some(pfx.clone()),
        launch: Launch { kind: "exe".into(), target: String::new(), via: "manual".into() },
        steam_appid: None,
        upscalers: vec![],
        optiscaler: None,
        anticheat: vec![],
        managed: None,
    };
    proxy::install(&g, nrpack::PACK_ID, InstallMode::Copy, false, None).unwrap();
    assert!(root.join("dxgi.dll").is_file() && !root.join("OptiScaler.dll").exists(), "installed under the default proxy name");
    assert_eq!(std::fs::read_to_string(root.join("vulkan-1.dll")).unwrap(), "fwd");
    assert!(root.join("OptiScaler/plugins/openrr-amd.asi").is_file() && root.join("openrr-amd.ini").is_file());
    // OptiScaler's own copies in its OptiScaler/ folder are not the game's upscalers
    let t = kitbash_core::library::inspect_tree(&root);
    assert_eq!(t.optiscaler.as_deref(), Some(root.as_path()));
    assert!(
        !t.upscalers.iter().any(|u| u == "libxess.dll" || u == "amd_fidelityfx_upscaler_dx12.dll"),
        "libxess/FSR in OptiScaler/ are OptiScaler's: {:?}",
        t.upscalers
    );
    let st = nrpack::plugins_in(&root);
    assert_eq!(st.load_asi.as_deref(), Some("true"));
    assert_eq!(st.plugins.len(), 2);
    assert!(st.warnings.is_empty(), "{:?}", st.warnings);

    // version 2: OtterRR; sync swaps the plugin and removes every OpenRR-ASI file
    let v2 = tmp.path().join("v2");
    write(&v2, BASE);
    write(&v2, &[("OptiScaler/plugins/OtterRR.asi", "otter"), ("OtterRR/shaders/b.spv", "s"), ("OtterRR.ini", "[OtterRR]\n")]);
    import(&v2, "0.1.1-otterrr2.0.1");
    let r = install::sync().unwrap();
    assert_eq!(r[0].status, "updated");
    assert!(root.join("OptiScaler/plugins/OtterRR.asi").is_file() && root.join("OtterRR/shaders/b.spv").is_file());
    for gone in ["OptiScaler/plugins/openrr-amd.asi", "openrr-amd", "openrr-amd.ini"] {
        assert!(!root.join(gone).exists(), "{gone} left behind by sync");
    }
    assert!(root.join("dxgi.dll").is_file(), "sync keeps the proxy name");
    let st = nrpack::plugins_in(&root);
    assert!(st.warnings.is_empty(), "{:?}", st.warnings);

    install::uninstall(&g).unwrap();
    proxy::forget(&g).unwrap();
    assert_eq!(snapshot(&root), before, "uninstall gives the game folder back");
    assert_eq!(std::fs::read_to_string(pfx.join("user.reg")).unwrap(), USER_REG);
}
