//! Hashes each folder of dictionary files (data/<folder>) for `data_hash`, so the browser asks for
//! `/spell/<hash>/<folder>/...` and the server can cache that URL forever: a new dictionary has a new URL,
//! and the others keep theirs.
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
    let mut dirs: Vec<_> = fs::read_dir(&data).unwrap().flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect();
    dirs.sort();
    let mut arms = String::new();
    for dir in &dirs {
        let mut files = Vec::new();
        walk(dir, &mut files);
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
        arms += &format!("        {:?} => \"{h:016x}\",\n", dir.file_name().unwrap().to_string_lossy());
    }
    let out = Path::new(&env::var("OUT_DIR").unwrap()).join("dict_hash.rs");
    let text = format!(
        "/// Hash of the files this build ships in `folder` (16 hex digits; noughts when there is no such folder).\npub fn data_hash(folder: &str) -> &'static str {{\n    match folder {{\n{arms}        _ => \"0000000000000000\",\n    }}\n}}\n"
    );
    fs::write(out, text).unwrap();
}
