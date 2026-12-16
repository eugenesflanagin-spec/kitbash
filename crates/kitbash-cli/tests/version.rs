// kitbash is Copyright (C) 2026 by Eugene Flanagin. Licensed under the MIT License.
//! One version everywhere: the workspace (CLI --version), the GUI's tauri.conf.json and window title,
//! and the page title.

use std::path::Path;

#[test]
fn gui_and_cli_carry_the_workspace_version() {
    let v = env!("CARGO_PKG_VERSION");
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let conf = std::fs::read_to_string(root.join("src-tauri/tauri.conf.json")).unwrap();
    assert!(conf.contains(&format!("\"version\": \"{v}\"")), "tauri.conf.json version is not {v}");
    assert!(conf.contains(&format!("\"title\": \"kitbash {v}\"")), "window title is not kitbash {v}");
    let html = std::fs::read_to_string(root.join("ui/index.html")).unwrap();
    assert!(html.contains(&format!("<title>kitbash {v}</title>")), "ui/index.html title is not kitbash {v}");
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_kitbash")).arg("--version").output().unwrap();
    assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), format!("kitbash {v}"));
}
