//! A big file's earlier content goes to the Bin before a new version takes its place. When that copy
//! stops half way (a full disk, a server that stops), no part of it may pass for the whole file.

use super::*;
use std::cell::Cell;

#[derive(Clone, Copy, PartialEq)]
enum Stop {
    No,
    Full,
    Killed,
}

thread_local! {
    static STOP: Cell<Stop> = const { Cell::new(Stop::No) };
}

const BIG: u64 = MAX_VERSIONED_OTHER + 1;

/// The copy into the Bin stops with half of it written.
pub(super) fn stops_half_way(at: &Path, data: &[u8]) -> io::Result<()> {
    let stop = STOP.get();
    if stop == Stop::No {
        return Ok(());
    }
    fs::write(at, &data[..data.len() / 2])?;
    if stop == Stop::Killed {
        panic!("the server stops here");
    }
    Err(io::Error::from_raw_os_error(libc::ENOSPC))
}

fn q(name: &str) -> HashMap<String, String> {
    [("space", "ann"), ("who", "ann"), ("name", name)].map(|(k, v)| (k.to_string(), v.to_string())).into()
}

/// What is left after a new version of ann's big film whose copy into the Bin stopped half way: what the
/// Bin page lists (name, size), and the sizes of her films once everything listed is put back.
fn after(stop: Stop) -> (Value, Vec<(String, u64)>) {
    let root = crate::testapp::temp_folder("starsheets-bincopy");
    let film = root.join("ann/film.bin");
    fs::create_dir_all(root.join("ann")).unwrap();
    fs::File::create(&film).unwrap().set_len(BIG).unwrap();
    let store = Store { root, keep: 3, spaces: true };
    let index = store.synced_index().unwrap();
    let id = index.iter().find(|(_, p)| *p == "ann/film.bin").map(|(id, _)| id.clone()).unwrap();

    STOP.set(stop);
    let put = std::panic::AssertUnwindSafe(|| store.route_said("PUT", &["files".to_string(), id.clone()], &q(""), Some("*"), b"newer"));
    let answer = std::panic::catch_unwind(put);
    STOP.set(Stop::No);
    match &answer {
        Ok(r) => println!("the answer: {:?}", r.as_ref().err()),
        Err(_) => println!("the answer: none, the server stopped"),
    }
    assert!(!matches!(answer, Ok(Ok(_))), "the new version is refused");
    assert_eq!(fs::metadata(&film).unwrap().len(), BIG, "the file stays as it was");

    let listed = store.route_bin_said("GET", &["bin".into()], &q(""), &mut store.load_index(), None).unwrap();
    let Reply::Json(listed, 200) = listed else { panic!("no list of the Bin") };
    println!("the Bin page: {listed}");
    for row in listed.as_array().unwrap() {
        let name = row["name"].as_str().unwrap();
        let back = store.route_bin_said("POST", &["bin".into(), "restore".into()], &q(name), &mut store.load_index(), None);
        match back {
            Ok(Reply::Json(v, code)) => println!("put back: {code} {v}"),
            Ok(_) => println!("put back: another answer"),
            Err(e) => println!("put back: {e:?}"),
        }
    }
    let mut films: Vec<(String, u64)> = fs::read_dir(store.root.join("ann"))
        .unwrap()
        .flatten()
        .filter(|e| e.file_type().unwrap().is_file())
        .map(|e| (e.file_name().to_string_lossy().into_owned(), e.metadata().unwrap().len()))
        .collect();
    films.sort();
    println!("her files then: {films:?}");
    (listed, films)
}

#[test]
fn a_copy_to_the_bin_on_a_full_disk_leaves_no_half_file() {
    let (listed, films) = after(Stop::Full);
    assert_eq!(films, [("film.bin".to_string(), BIG)], "no half film is put back");
    assert_eq!(listed, json!([]), "the Bin lists nothing that isn't whole");
}

#[test]
fn a_copy_to_the_bin_cut_off_by_a_stop_leaves_no_half_file() {
    let (listed, films) = after(Stop::Killed);
    assert_eq!(films, [("film.bin".to_string(), BIG)], "no half film is put back");
    assert_eq!(listed, json!([]), "the Bin lists nothing that isn't whole");
}
