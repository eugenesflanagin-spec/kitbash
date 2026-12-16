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

    // zips with a symlink, a `../` name or an absolute name are refused before anything is written, and leave no
    // empty store/<id>/ folder behind
    for (id, name, link) in [("ziplink", "passwd-link", true), ("zipdotdot", "../escaped.dll", false), ("zipabs", "/tmp/kitbash-abs.dll", false)] {
        let z = tmp.path().join(format!("{id}.zip"));
        let mut w = zip::ZipWriter::new(std::fs::File::create(&z).unwrap());
        let o = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
        if link {
            w.add_symlink(name, "/etc/hostname", o).unwrap();
        } else {
            w.start_file(name, o).unwrap();
            std::io::Write::write_all(&mut w, b"MZ").unwrap();
        }
        w.start_file("a.dll", o).unwrap();
        std::io::Write::write_all(&mut w, b"MZ").unwrap();
        w.finish().unwrap();
        let e = store::import(&z, opts(id, "1")).unwrap_err();
        assert!(format!("{e:#}").contains("refusing"), "{id}: {e:#}");
        assert!(!paths::store_dir().join(id).exists(), "{id}: empty store/{id}/ left behind");
    }
    assert!(!tmp.path().join("escaped.dll").exists() && !std::path::Path::new("/tmp/kitbash-abs.dll").exists());

    // a folder with a symbolic link is refused like a zip with one, and a backslash in a file name (zip or folder)
    // is refused instead of being recorded as a folder separator
    let ml = tmp.path().join("modlink");
    std::fs::create_dir_all(&ml).unwrap();
    std::fs::write(ml.join("a.dll"), b"MZ").unwrap();
    std::os::unix::fs::symlink("/etc/hostname", ml.join("passwd-link")).unwrap();
    let e = store::import(&ml, opts("dirlink", "1")).unwrap_err();
    assert!(format!("{e:#}").contains("symbolic link"), "{e:#}");
    assert!(!paths::store_dir().join("dirlink").exists());
    let mb = tmp.path().join("modbs");
    std::fs::create_dir_all(&mb).unwrap();
    std::fs::write(mb.join("a\\b.dll"), b"MZ").unwrap();
    let e = store::import(&mb, opts("dirbs", "1")).unwrap_err();
    assert!(format!("{e:#}").contains("backslash"), "{e:#}");
    let zb = tmp.path().join("bs.zip");
    let mut w = zip::ZipWriter::new(std::fs::File::create(&zb).unwrap());
    w.start_file("sub\\x.dll", zip::write::SimpleFileOptions::default()).unwrap();
    std::io::Write::write_all(&mut w, b"MZ").unwrap();
    w.finish().unwrap();
    assert!(store::import(&zb, opts("zipbs", "1")).is_err());
    assert!(!paths::store_dir().join("zipbs").exists() && !paths::store_dir().join("dirbs").exists());

    // importing without activating keeps the active version, in one step
    let m2 = tmp.path().join("mod2");
    std::fs::create_dir_all(&m2).unwrap();
    std::fs::write(m2.join("a.dll"), b"MZ2").unwrap();
    store::import(&m, opts("keep", "1")).unwrap();
    store::import_with(&m2, opts("keep", "2"), false).unwrap();
    assert_eq!(store::registry().unwrap().packs["keep"].active, "1", "--import-as without --activate");
    store::import_with(&m2, opts("first", "1"), false).unwrap();
    assert_eq!(store::registry().unwrap().packs["first"].active, "1", "a pack's first version becomes active");

    // a good import, then a damaged registry
    store::import(&m, opts("good", "1")).unwrap();
    assert!(store::active("good").is_ok());
    std::fs::write(paths::store_dir().join("registry.json"), b"{ not json").unwrap();
    let e = store::registry().unwrap_err();
    assert!(format!("{e:#}").contains("damaged"), "{e:#}");
    assert!(store::active("good").is_err(), "a damaged registry must not read as empty");
}
