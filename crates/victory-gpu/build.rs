//! Fingerprints the translator independently of the checkout path and CRLF.
use std::{fs, io::{self, Read}, path::Path};

fn files(root: &Path, dir: &str, names: &mut Vec<String>, watch: &mut Vec<String>) -> io::Result<()> {
    watch.push(dir.to_owned());
    for entry in fs::read_dir(root.join(dir))? {
        let entry = entry?;
        let name = entry.file_name();
        let name = name.to_str().ok_or_else(|| io::Error::other("non-UTF-8 translator path"))?;
        let relative = format!("{dir}/{name}");
        let kind = entry.file_type()?;
        if kind.is_dir() {
            files(root, &relative, names, watch)?;
        } else if kind.is_file() {
            names.push(relative);
        } else {
            return Err(io::Error::other(format!("unsupported translator input: {relative}")));
        }
    }
    Ok(())
}

fn normalize_crlf(bytes: &mut Vec<u8>) {
    let mut read = 0;
    let mut write = 0;
    while read < bytes.len() {
        if bytes[read] == b'\r' && bytes.get(read + 1) == Some(&b'\n') {
            read += 1;
        }
        bytes[write] = bytes[read];
        read += 1;
        write += 1;
    }
    bytes.truncate(write);
}

fn frame(hash: &mut blake3::Hasher, bytes: &[u8]) {
    hash.update(&(bytes.len() as u64).to_le_bytes());
    hash.update(bytes);
}

pub fn fingerprint(root: &Path) -> io::Result<(blake3::Hash, Vec<String>)> {
    let mut names = [
        "crates/victory-shader/Cargo.toml", "crates/victory-gpu/src/shader_cache.rs",
        "Cargo.lock", "rust-toolchain.toml",
    ].map(str::to_owned).to_vec();
    let mut watch = vec!["crates/victory-gpu/build.rs".to_owned()];
    files(root, "crates/victory-shader/src", &mut names, &mut watch)?;
    names.sort_unstable();
    let mut hash = blake3::Hasher::new();
    hash.update(b"victory-translator-inputs-v2\0");
    hash.update(&(names.len() as u64).to_le_bytes());
    let mut bytes = Vec::new();
    for name in names {
        bytes.clear();
        fs::File::open(root.join(&name))?.read_to_end(&mut bytes)?;
        normalize_crlf(&mut bytes);
        frame(&mut hash, name.as_bytes());
        frame(&mut hash, &bytes);
        watch.push(name);
    }
    Ok((hash.finalize(), watch))
}

fn main() -> io::Result<()> {
    let here = std::env::var_os("CARGO_MANIFEST_DIR")
        .ok_or_else(|| io::Error::other("CARGO_MANIFEST_DIR missing"))?;
    let root = Path::new(&here).join("../..");
    let (hash, watch) = fingerprint(&root)?;
    for path in watch {
        println!("cargo:rerun-if-changed={}", root.join(path).display());
    }
    println!("cargo:rustc-env=VICTORY_TRANSLATOR={}", hash.to_hex());
    Ok(())
}
