// kitbash is Copyright (C) 2026 by Eugene Flanagin. Licensed under the MIT License.
//! Store safety: a failed import leaves no staging folder behind, a mod's own
//! top-level pack.json is refused instead of overwritten, and a damaged
//! registry.json is an error rather than an empty store.

use kitbash_core::{paths, store};

fn opts(id: &str, v: &str) -> store::ImportOpts {
    store::ImportOpts { id: id.into(), name: None, version: v.into(), abi: 1, dll_overrides: vec![], renames: Default::default(), notes: String::new(), proxy: None }
}

fn leftovers(id: &str) -> Vec<String> {
    std::fs::read_dir(paths::store_dir().join(id)).into_iter().flatten().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect()
}

#[test]
fn store_refuses_cleanly() {
    let tmp = tempfile::tempdir().unwrap();
    std::env::set_var("KITBASH_HOME", tmp.path().join("home"));

    // a mod that ships its own pack.json
    let m = tmp.path().join("mod");
    std::fs::create_dir_all(&m).unwrap();
    std::fs::write(m.join("pack.json"), b"{\"theirs\":true}").unwrap();
    std::fs::write(m.join("a.dll"), b"MZ").unwrap();
    let e = store::import(&m, opts("withjson", "1")).unwrap_err();
    assert!(format!("{e:#}").contains("pack.json"), "{e:#}");
    assert!(leftovers("withjson").is_empty(), "no .partial left: {:?}", leftovers("withjson"));

    // --proxy naming a file the pack doesn't have
    std::fs::remove_file(m.join("pack.json")).unwrap();
    let mut o = opts("badproxy", "1");
    o.proxy = Some("OptiScaler.dll".into());
    assert!(store::import(&m, o).is_err());
    assert!(leftovers("badproxy").is_empty(), "{:?}", leftovers("badproxy"));

    // a good import, then a damaged registry
    store::import(&m, opts("good", "1")).unwrap();
    assert!(store::active("good").is_ok());
    std::fs::write(paths::store_dir().join("registry.json"), b"{ not json").unwrap();
    let e = store::registry().unwrap_err();
    assert!(format!("{e:#}").contains("damaged"), "{e:#}");
    assert!(store::active("good").is_err(), "a damaged registry must not read as empty");
}
