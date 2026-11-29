#[allow(dead_code)]
#[path = "../build.rs"]
mod build_script;

use std::{fs, path::Path};

fn put(root: &Path, name: &str, bytes: &[u8]) {
    let path = root.join(name);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, bytes).unwrap();
}

fn fixture() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    for name in [
        "Cargo.lock", "rust-toolchain.toml",
        "crates/victory-shader/Cargo.toml",
        "crates/victory-gpu/src/shader_cache.rs",
        "crates/victory-shader/src/a/mod.rs",
        "crates/victory-shader/src/b/mod.rs",
    ] {
        put(dir.path(), name, b"line\n");
    }
    dir
}

fn hash(root: &Path) -> blake3::Hash {
    build_script::fingerprint(root).unwrap().0
}

#[test]
fn checkout_paths_and_crlf_do_not_change_the_hash() {
    let a = fixture();
    let b = fixture();
    put(b.path(), "crates/victory-shader/src/a/mod.rs", b"line\r\n");
    assert_eq!(hash(a.path()), hash(b.path()));
    put(b.path(), "crates/victory-shader/src/a/mod.rs", b"li\rne\n");
    assert_ne!(hash(a.path()), hash(b.path()));
}

#[test]
fn names_and_file_boundaries_are_part_of_the_hash() {
    let a = fixture();
    let b = fixture();
    let p = "crates/victory-shader/src/a/mod.rs";
    let q = "crates/victory-shader/src/b/mod.rs";
    put(a.path(), p, b"x");
    put(a.path(), q, b"yz");
    put(b.path(), p, b"xy");
    put(b.path(), q, b"z");
    assert_ne!(hash(a.path()), hash(b.path()));
    put(b.path(), p, b"yz");
    put(b.path(), q, b"x");
    assert_ne!(hash(a.path()), hash(b.path()));
    fs::rename(a.path().join(p), a.path().join("crates/victory-shader/src/a/other.rs")).unwrap();
    assert_ne!(hash(a.path()), hash(b.path()));
}

#[test]
fn nested_directories_are_watched_and_missing_inputs_fail() {
    let a = fixture();
    let (_, watch) = build_script::fingerprint(a.path()).unwrap();
    assert!(watch.iter().any(|p| p == "crates/victory-shader/src/a"));
    fs::remove_file(a.path().join("Cargo.lock")).unwrap();
    assert!(build_script::fingerprint(a.path()).is_err());
}
