//! Hashes the dictionary files (data/) into `DICT_HASH`, so the browser asks for
//! `/spell/<hash>/<lang>/...` and the server can cache that URL forever: a new dictionary has a new URL.
use std::{env, fs, path::Path};

fn walk(dir: &Path, out: &mut Vec<std::path::PathBuf>) {
    let Ok(rd) = fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let p = e.path();
        if p.is_dir() {
            walk(&p, out);
        } else {
            out.push(p);
        }
    }
}

fn main() {
    println!("cargo:rerun-if-changed=data");
    let data = Path::new(&env::var("CARGO_MANIFEST_DIR").unwrap()).join("data");
    let mut files = Vec::new();
    walk(&data, &mut files);
    files.sort();
    // FNV-1a 64-bit over each file's relative path and bytes.
    let mut h: u64 = 0xcbf29ce484222325;
    let mut eat = |b: &[u8]| {
        for &x in b {
            h ^= x as u64;
            h = h.wrapping_mul(0x100000001b3);
        }
    };
    for f in &files {
        eat(f.strip_prefix(&data).unwrap().to_string_lossy().as_bytes());
        eat(&fs::read(f).unwrap_or_default());
    }
    let out = Path::new(&env::var("OUT_DIR").unwrap()).join("dict_hash.rs");
    fs::write(out, format!("/// Hash of the dictionary files this build ships (16 hex digits).\npub const DICT_HASH: &str = \"{h:016x}\";\n"))
        .unwrap();
}
