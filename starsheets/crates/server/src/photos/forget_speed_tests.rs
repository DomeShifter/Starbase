//! Card 341 (R14): "Delete face data" no longer scans every key for every file. The OLD
//! `drop_crops` loop is kept here verbatim as the reference; both run on the same generated
//! folder of crops and must leave the same files. Timings print with `--nocapture`.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::time::Instant;

use super::tmp;
use crate::photos::forget::drop_crops_in;

struct Lcg(u64);
impl Lcg {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        self.0 >> 33
    }
}

/// `drop_crops` before card 341 (verbatim but for taking the folder).
fn old_drop_crops(base: &Path, thumbs: Option<&[String]>) {
    let dirs: Vec<PathBuf> = match thumbs {
        Some(t) => {
            t.iter().filter(|k| k.len() > 2 && k.is_char_boundary(2)).map(|k| base.join(&k[..2])).collect::<HashSet<_>>().into_iter().collect()
        }
        None => std::fs::read_dir(base).map(|r| r.flatten().map(|e| e.path()).collect()).unwrap_or_default(),
    };
    for dir in dirs {
        for e in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            let ours = thumbs.is_none_or(|t| t.iter().any(|k| name.starts_with(&format!("{k}-"))));
            if ours && name.contains("-face") {
                let _ = std::fs::remove_file(e.path());
            }
        }
    }
}

fn key(i: usize) -> String {
    format!("{:016x}{:016x}", (i as u64).wrapping_mul(0x9E3779B97F4A7C15), i as u64 ^ 0xABCDEF)
}

/// n keys, each with a thumb and two face crops (`full`), or one face crop.
fn make(root: &Path, n: usize, full: bool) -> Vec<String> {
    let keys: Vec<String> = (0..n).map(key).collect();
    make_files(root, &keys, full);
    keys
}

fn make_files(root: &Path, keys: &[String], full: bool) {
    for k in keys {
        let d = root.join(&k[..2]);
        std::fs::create_dir_all(&d).unwrap();
        let names =
            if full { vec![format!("{k}-480.jpg"), format!("{k}-face0.jpg"), format!("{k}-face1.jpg")] } else { vec![format!("{k}-face0.jpg")] };
        for f in names {
            std::fs::write(d.join(f), b"x").unwrap();
        }
    }
}

fn listing(root: &Path) -> Vec<String> {
    let mut v = Vec::new();
    for d in std::fs::read_dir(root).unwrap().flatten() {
        for f in std::fs::read_dir(d.path()).unwrap().flatten() {
            v.push(format!("{}/{}", d.file_name().to_string_lossy(), f.file_name().to_string_lossy()));
        }
    }
    v.sort();
    v
}

#[test]
fn drop_crops_matches_the_old_loop_for_a_chosen_subset_and_for_all() {
    let mut r = Lcg(7);
    let n = 600;
    for subset in [true, false] {
        let (a, b) = (tmp("fsp-old"), tmp("fsp-new"));
        let (ka, kb) = (make(&a, n, true), make(&b, n, true));
        assert_eq!(ka, kb);
        // A key that is a prefix of another must not catch it: "<k>-" has to follow.
        let pick: Vec<String> = ka.iter().filter(|_| r.next().is_multiple_of(3)).cloned().chain(["ab".to_string(), format!("{}x", ka[0])]).collect();
        let t: Option<&[String]> = subset.then_some(&pick[..]);
        old_drop_crops(&a, t);
        drop_crops_in(&b, t);
        let (la, lb) = (listing(&a), listing(&b));
        assert_eq!(la, lb);
        let faces = la.iter().filter(|f| f.contains("-face")).count();
        if subset {
            assert!(faces > 0 && faces < 2 * n, "some crops kept, some gone: {faces}");
            assert_eq!(la.len() - faces, n, "thumbs never touched");
        } else {
            assert_eq!(faces, 0);
        }
    }
}

#[test]
fn drop_crops_timing_at_20k_and_100k() {
    for (n, old_n) in [(20_000usize, 20_000usize), (100_000, 2_000)] {
        let (a, b) = (tmp("fsp-old"), tmp("fsp-new"));
        let keys = make(&b, n, false);
        let all: Vec<String> = keys.clone();
        let t = Instant::now();
        drop_crops_in(&b, Some(&all));
        let new_ms = t.elapsed().as_millis();
        // The old loop is quadratic: at 100k it runs on a fiftieth of the files and the key list
        // stays whole, so its time here is one fiftieth of the real figure (printed x50).
        // Files for every (n / old_n)-th key only, spread over the whole key list, so the old
        // loop's search for a matching key is as long as on a full library.
        let stride = n / old_n;
        let some: Vec<String> = keys.iter().step_by(stride).cloned().collect();
        make_files(&a, &some, false);
        let all_old = keys.clone();
        let t = Instant::now();
        old_drop_crops(&a, Some(&all_old));
        let old_ms = t.elapsed().as_millis() * (n / old_n) as u128;
        println!("drop_crops {n} photos: old {old_ms} ms -> new {new_ms} ms");
        assert!(listing(&b).iter().all(|f| !f.contains("-face")));
    }
}

/// Hand-built odd names: case-distinct keys, a dash inside a key, a key that prefixes another,
/// a key's crop in another key's folder, an empty key and a folder named like a crop. The exact
/// set of files left must equal the old loop's AND the written expectation (so a lowercasing or
/// key-dropping change fails here).
#[test]
fn drop_crops_odd_names_match_the_old_loop_and_the_exact_set() {
    let files = [
        "Ab/Ab12-face0.jpg",
        "Ab/Ab12-480.jpg",
        "Ab/AB12-face0.jpg",
        "ab/ab12-face0.jpg",
        "ab/ab12x-face0.jpg",
        "ab/ab1-2-face0.jpg",
        "ab/ab-face0.jpg",
        "ab/Ab12-face9.jpg",
        "cd/cd34-face0.jpg",
        "cd/cd34-face1.jpg",
        "cd/cd3-face0.jpg",
        "cd/cd34/",
    ];
    let build = |root: &Path| {
        for f in files {
            let p = root.join(f);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            if f.ends_with('/') {
                // a folder whose name looks like a crop: removing it fails, the loop carries on
                std::fs::create_dir_all(root.join("cd/cd34-face7.jpg")).unwrap();
            } else {
                std::fs::write(p, b"x").unwrap();
            }
        }
    };
    let s = |v: &[&str]| v.iter().map(|x| x.to_string()).collect::<Vec<_>>();
    let cases: Vec<(Option<Vec<String>>, Vec<&str>)> = vec![
        (
            Some(s(&["Ab12", "ab1-2", "cd34", ""])),
            vec![
                "Ab/AB12-face0.jpg",
                "Ab/Ab12-480.jpg",
                "ab/ab-face0.jpg",
                "ab/ab12-face0.jpg",
                "ab/ab12x-face0.jpg",
                "cd/cd3-face0.jpg",
                "cd/cd34",
                "cd/cd34-face7.jpg",
            ],
        ),
        (
            Some(s(&["ab12"])),
            vec![
                "Ab/AB12-face0.jpg",
                "Ab/Ab12-480.jpg",
                "Ab/Ab12-face0.jpg",
                "ab/Ab12-face9.jpg",
                "ab/ab-face0.jpg",
                "ab/ab12x-face0.jpg",
                "ab/ab1-2-face0.jpg",
                "cd/cd3-face0.jpg",
                "cd/cd34",
                "cd/cd34-face0.jpg",
                "cd/cd34-face1.jpg",
                "cd/cd34-face7.jpg",
            ],
        ),
        (Some(vec![]), files.iter().filter(|f| !f.ends_with('/')).copied().chain(["cd/cd34-face7.jpg"]).collect()),
        (None, vec!["Ab/Ab12-480.jpg", "cd/cd34-face7.jpg"]),
    ];
    for (keys, mut want) in cases {
        let (a, b) = (tmp("fsp-odd-old"), tmp("fsp-odd-new"));
        build(&a);
        build(&b);
        old_drop_crops(&a, keys.as_deref());
        drop_crops_in(&b, keys.as_deref());
        let (la, lb) = (listing(&a), listing(&b));
        assert_eq!(la, lb, "old and new differ for {keys:?}");
        want.sort();
        assert_eq!(lb, want, "exact files left for {keys:?}");
    }
}
