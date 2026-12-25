//! Card 193 S1: uploads in pieces (store/uploads.rs). A break, a repeat, another person, a crash:
//! never a half file under the real name, never an id twice.

use super::uploads::{CHECK_LEN, CRASH_AT, FREE_BYTES, MAX_UPLOAD_BYTES, NO_HARD_LINKS, PART_GONE, STALE_AFTER};
use super::*;

fn store() -> (PathBuf, Store) {
    let dir = crate::testapp::temp_folder("starsheets-pieces");
    let root = dir.join("a");
    fs::create_dir_all(root.join("ann/Up")).unwrap();
    let store = Store { root, keep: 3, spaces: true };
    store.save_index(&Index::new()).unwrap();
    (dir, store)
}

fn q(pairs: &[(&str, &str)]) -> HashMap<String, String> {
    pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect()
}

fn path(parts: &[&str]) -> Vec<String> {
    parts.iter().map(|s| s.to_string()).collect()
}

fn start(store: &Store, who: &str, name: &str, size: usize, key: &str) -> R<Reply> {
    let size = size.to_string();
    store.route_said(
        "POST",
        &path(&["files", "uploads"]),
        &q(&[("folder", "ann/Up"), ("name", name), ("size", &size), ("key", key), ("as_is", "1"), ("who", who)]),
        None,
        b"",
    )
}

fn started(store: &Store, who: &str, name: &str, size: usize, key: &str) -> (String, u64) {
    match start(store, who, name, size, key) {
        Ok(Reply::Json(v, 200)) => (v["upload"].as_str().unwrap().to_string(), v["offset"].as_u64().unwrap()),
        other => panic!("start: {:?}", other.map(|_| ())),
    }
}

fn put(store: &Store, who: &str, id: &str, offset: usize, bytes: &[u8]) -> R<Reply> {
    let off = offset.to_string();
    store.route_said("PUT", &path(&["files", "uploads", id]), &q(&[("offset", &off), ("who", who)]), None, bytes)
}

/// A resume: start again, then send the ranges the server asks for (every resume with bytes
/// held must prove them, card 193 S4 data review 2) from `bytes`; gives (id, offset).
fn resumed(store: &Store, who: &str, name: &str, bytes: &[u8], key: &str) -> (String, u64) {
    let v = json(start(store, who, name, bytes.len(), key));
    let id = v["upload"].as_str().unwrap().to_string();
    let mut c = v["check"].as_array().cloned().unwrap_or_default();
    while let Some(r) = c.first() {
        let (at, len) = (r[0].as_u64().unwrap() as usize, r[1].as_u64().unwrap() as usize);
        let off = at.to_string();
        let q = q(&[("offset", &off), ("check", "1"), ("who", who)]);
        let r = json(store.route_said("PUT", &path(&["files", "uploads", &id]), &q, None, &bytes[at..at + len]));
        c = r["check"].as_array().cloned().unwrap_or_default();
    }
    (id, v["offset"].as_u64().unwrap())
}

fn code(r: &R<Reply>) -> u16 {
    match r {
        Ok(Reply::Json(_, c)) => *c,
        Ok(_) => 0,
        Err(b) => b.code,
    }
}

fn json(r: R<Reply>) -> Value {
    match r {
        Ok(Reply::Json(v, _)) => v,
        other => panic!("not json: {:?}", other.map(|_| ())),
    }
}

/// What a listing of the folder shows (no hidden names).
fn visible(store: &Store) -> Vec<String> {
    let mut v: Vec<String> = fs::read_dir(store.full("ann/Up"))
        .unwrap()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().to_string())
        .filter(|n| !n.starts_with('.'))
        .collect();
    v.sort();
    v
}

fn hidden(store: &Store) -> Vec<String> {
    fs::read_dir(store.full("ann/Up"))
        .unwrap()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().to_string())
        .filter(|n| n.starts_with('.'))
        .collect()
}

fn data(n: usize) -> Vec<u8> {
    (0..n).map(|i| (i * 7 % 251) as u8).collect()
}

/// The ids as a restarted server reads them (memory dropped, journal + file read again).
fn ids_after_restart(store: &Store) -> Index {
    snap::forget(&store.index_path());
    store.load_index()
}

#[test]
fn pieces_make_the_whole_file_with_one_id() {
    let (dir, store) = store();
    let bytes = data(30_000);
    let (id, off) = started(&store, "ann", "film.mp4", bytes.len(), "k1");
    assert_eq!(off, 0);
    assert_eq!(json(put(&store, "ann", &id, 0, &bytes[..10_000]))["offset"], 10_000);
    assert!(visible(&store).is_empty(), "nothing under a real name before the last piece");
    assert_eq!(json(put(&store, "ann", &id, 10_000, &bytes[10_000..20_000]))["offset"], 20_000);
    let r = put(&store, "ann", &id, 20_000, &bytes[20_000..]);
    assert_eq!(code(&r), 201);
    let v = json(r);
    assert_eq!(v["name"], "film.mp4");
    assert_eq!(fs::read(store.full("ann/Up/film.mp4")).unwrap(), bytes);
    assert!(hidden(&store).is_empty(), "the part file is gone: {:?}", hidden(&store));
    let ids = ids_after_restart(&store);
    assert_eq!(ids.values().filter(|p| *p == "ann/Up/film.mp4").count(), 1);
    assert_eq!(ids.get(v["id"].as_str().unwrap()).map(String::as_str), Some("ann/Up/film.mp4"));
    assert!(store.upload_record(&id).is_none(), "the record is gone");
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn a_break_mid_file_carries_on_from_what_arrived() {
    let (dir, store) = store();
    let bytes = data(25_000);
    let (id, _) = started(&store, "ann", "big.bin", bytes.len(), "same-file");
    put(&store, "ann", &id, 0, &bytes[..10_000]).unwrap();
    // The connection broke halfway through the next piece: a server restart, then the same
    // person picks the same file again (same key).
    snap::forget(&store.index_path());
    let (again, off) = resumed(&store, "ann", "big.bin", &bytes, "same-file");
    assert_eq!((again.as_str(), off), (id.as_str(), 10_000));
    assert_eq!(code(&put(&store, "ann", &id, 10_000, &bytes[10_000..])), 201);
    assert_eq!(fs::read(store.full("ann/Up/big.bin")).unwrap(), bytes);
    assert_eq!(visible(&store), vec!["big.bin"]);
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn bytes_past_the_last_safe_count_are_cut_off() {
    let (dir, store) = store();
    let bytes = data(20_000);
    let (id, _) = started(&store, "ann", "x.bin", bytes.len(), "k");
    put(&store, "ann", &id, 0, &bytes[..8_000]).unwrap();
    // A crash mid-piece left junk after the counted bytes.
    let part = store.full("ann/Up").join(format!(".{id}.part.tmp"));
    let mut f = fs::OpenOptions::new().append(true).open(&part).unwrap();
    std::io::Write::write_all(&mut f, &[0; 3000]).unwrap();
    drop(f);
    assert_eq!(resumed(&store, "ann", "x.bin", &bytes, "k").1, 8_000);
    assert_eq!(code(&put(&store, "ann", &id, 8_000, &bytes[8_000..])), 201);
    assert_eq!(fs::read(store.full("ann/Up/x.bin")).unwrap(), bytes);
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn repeated_and_out_of_order_pieces() {
    let (dir, store) = store();
    let bytes = data(30_000);
    let (id, _) = started(&store, "ann", "r.bin", bytes.len(), "k");
    put(&store, "ann", &id, 0, &bytes[..10_000]).unwrap();
    // A gap: refused, with where to carry on.
    let r = put(&store, "ann", &id, 20_000, &bytes[20_000..]);
    assert_eq!(code(&r), 409);
    assert_eq!(json(r)["offset"], 10_000);
    // The same piece again: nothing changes.
    let r = put(&store, "ann", &id, 0, &bytes[..10_000]);
    assert_eq!((code(&r), json(r)["offset"].as_u64()), (200, Some(10_000)));
    // Different bytes over what arrived: refused, nothing changes.
    let mut wrong = bytes[..10_000].to_vec();
    wrong[5] ^= 1;
    assert_eq!(code(&put(&store, "ann", &id, 0, &wrong)), 409);
    // Overlapping the end: only the new tail is added.
    assert_eq!(json(put(&store, "ann", &id, 5_000, &bytes[5_000..20_000]))["offset"], 20_000);
    // More than the size given: refused before writing.
    let mut over = bytes[20_000..].to_vec();
    over.push(1);
    assert_eq!(code(&put(&store, "ann", &id, 20_000, &over)), 413);
    assert_eq!(code(&put(&store, "ann", &id, 20_000, &bytes[20_000..])), 201);
    // The last piece sent again after it finished: the upload is gone, no second file.
    assert_eq!(code(&put(&store, "ann", &id, 20_000, &bytes[20_000..])), 404);
    assert_eq!(fs::read(store.full("ann/Up/r.bin")).unwrap(), bytes);
    assert_eq!(visible(&store), vec!["r.bin"]);
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn another_person_cannot_touch_the_upload() {
    let (dir, store) = store();
    let bytes = data(20_000);
    let (id, _) = started(&store, "ann", "mine.bin", bytes.len(), "shared-key");
    put(&store, "ann", &id, 0, &bytes[..10_000]).unwrap();
    for (m, body) in [("PUT", &bytes[10_000..]), ("GET", &b""[..]), ("DELETE", &b""[..])] {
        let r = store.route_said(m, &path(&["files", "uploads", &id]), &q(&[("offset", "10000"), ("who", "bob")]), None, body);
        assert_eq!(code(&r), 404, "{m} by bob");
    }
    // The same key from bob is his own, new upload.
    let (bobs, off) = started(&store, "bob", "mine.bin", bytes.len(), "shared-key");
    assert_ne!(bobs, id);
    assert_eq!(off, 0);
    // Ann's is untouched and finishes.
    assert_eq!(code(&put(&store, "ann", &id, 10_000, &bytes[10_000..])), 201);
    assert_eq!(fs::read(store.full("ann/Up/mine.bin")).unwrap(), bytes);
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn too_big_is_refused_before_anything_is_written() {
    let (dir, store) = store();
    let r = start(&store, "ann", "huge.bin", 0, "k");
    assert_eq!(code(&r), 200, "an empty file is fine");
    let size = (MAX_UPLOAD_BYTES + 1).to_string();
    let r = store.route_said(
        "POST",
        &path(&["files", "uploads"]),
        &q(&[("folder", "ann/Up"), ("name", "huge.bin"), ("size", &size), ("who", "ann")]),
        None,
        b"",
    );
    assert_eq!(code(&r), 413);
    assert_eq!(hidden(&store).len(), 1, "only the empty file's part: {:?}", hidden(&store));
    let r = store.route_said(
        "POST",
        &path(&["files", "uploads"]),
        &q(&[("folder", "ann/Nope"), ("name", "a"), ("size", "5"), ("who", "ann")]),
        None,
        b"",
    );
    assert_eq!(code(&r), 404, "no such folder");
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn a_finished_upload_never_replaces_a_file() {
    let (dir, store) = store();
    fs::write(store.full("ann/Up/a.txt"), b"keep me").unwrap();
    let (id, _) = started(&store, "ann", "a.txt", 3, "k");
    let v = json(put(&store, "ann", &id, 0, b"new"));
    assert_eq!(v["name"], "a (2).txt");
    assert_eq!(fs::read(store.full("ann/Up/a.txt")).unwrap(), b"keep me");
    assert_eq!(fs::read(store.full("ann/Up/a (2).txt")).unwrap(), b"new");
    let _ = fs::remove_dir_all(dir);
}

/// A crash mid-piece or just before the file is put in place: nothing under the real name;
/// carrying on finishes it once; left alone, the sweep removes every trace.
#[test]
fn a_crash_before_the_rename_leaves_nothing_half_visible() {
    for carry_on in [true, false] {
        let (dir, store) = store();
        let bytes = data(12_000);
        let (id, _) = started(&store, "ann", "c.bin", bytes.len(), "k");
        put(&store, "ann", &id, 0, &bytes[..6_000]).unwrap();
        CRASH_AT.with(|c| c.set("finish"));
        let r = put(&store, "ann", &id, 6_000, &bytes[6_000..]);
        CRASH_AT.with(|c| c.set(""));
        assert!(r.is_err(), "the simulated crash");
        assert!(visible(&store).is_empty(), "nothing under a real name: {:?}", visible(&store));
        snap::forget(&store.index_path());
        if carry_on {
            assert_eq!(code(&put(&store, "ann", &id, 6_000, &bytes[6_000..])), 201);
            assert_eq!(visible(&store), vec!["c.bin"]);
            assert_eq!(fs::read(store.full("ann/Up/c.bin")).unwrap(), bytes);
        } else {
            let t = std::time::SystemTime::now() - STALE_AFTER - std::time::Duration::from_secs(60);
            fs::File::options().write(true).open(store.meta().join("uploads").join(format!("{id}.json"))).unwrap().set_modified(t).unwrap();
            assert_eq!(store.sweep_uploads(), 1);
            assert!(visible(&store).is_empty() && hidden(&store).is_empty(), "{:?}", hidden(&store));
            assert!(ids_after_restart(&store).is_empty());
        }
        assert!(hidden(&store).is_empty());
        let _ = fs::remove_dir_all(dir);
    }
}

/// A crash after the file is in place but before its id line: the retry gives it one id, no
/// second copy. A crash after the id line: the same id again, never two.
#[test]
fn a_crash_before_or_after_the_journal_gives_one_file_one_id() {
    for step in ["placed", "journal"] {
        let (dir, store) = store();
        let bytes = data(9_000);
        let (id, _) = started(&store, "ann", "j.bin", bytes.len(), "k");
        put(&store, "ann", &id, 0, &bytes[..4_000]).unwrap();
        CRASH_AT.with(|c| c.set(step));
        let r = put(&store, "ann", &id, 4_000, &bytes[4_000..]);
        CRASH_AT.with(|c| c.set(""));
        assert!(r.is_err(), "{step}: the simulated crash");
        // Whole or nothing under the real name.
        assert_eq!(fs::read(store.full("ann/Up/j.bin")).unwrap(), bytes, "{step}");
        // Restart; the client sends the last piece again (it never got an answer).
        snap::forget(&store.index_path());
        let r = put(&store, "ann", &id, 4_000, &bytes[4_000..]);
        assert_eq!(code(&r), 201, "{step}");
        let fid = json(r)["id"].as_str().unwrap().to_string();
        assert_eq!(visible(&store), vec!["j.bin"], "{step}: no second copy");
        let ids = ids_after_restart(&store);
        assert_eq!(ids.values().filter(|p| *p == "ann/Up/j.bin").count(), 1, "{step}: one id");
        assert_eq!(ids.get(&fid).map(String::as_str), Some("ann/Up/j.bin"), "{step}");
        assert!(hidden(&store).is_empty(), "{step}: {:?}", hidden(&store));
        let _ = fs::remove_dir_all(dir);
    }
}

/// Uploads untouched for a day go; younger ones and real files stay.
#[test]
fn the_sweep_removes_only_day_old_uploads() {
    let (dir, store) = store();
    fs::write(store.full("ann/Up/real.txt"), b"real").unwrap();
    fs::write(store.full("ann/Up/.someone.part.tmp"), b"not ours").unwrap();
    let (old, _) = started(&store, "ann", "old.bin", 100, "old");
    let (young, _) = started(&store, "ann", "young.bin", 100, "young");
    put(&store, "ann", &old, 0, &[1; 50]).unwrap();
    put(&store, "ann", &young, 0, &[1; 50]).unwrap();
    let age = |id: &str, secs: u64| {
        let t = std::time::SystemTime::now() - std::time::Duration::from_secs(secs);
        fs::File::options().write(true).open(store.meta().join("uploads").join(format!("{id}.json"))).unwrap().set_modified(t).unwrap();
    };
    age(&old, STALE_AFTER.as_secs() + 3600);
    age(&young, STALE_AFTER.as_secs() - 3600);
    assert_eq!(store.sweep_uploads(), 1);
    assert!(store.upload_record(&old).is_none());
    assert!(!store.full("ann/Up").join(format!(".{old}.part.tmp")).exists());
    assert!(store.upload_record(&young).is_some());
    assert!(store.full("ann/Up").join(format!(".{young}.part.tmp")).exists());
    assert_eq!(fs::read(store.full("ann/Up/real.txt")).unwrap(), b"real");
    assert!(store.full("ann/Up/.someone.part.tmp").exists(), "a name it didn't make stays");
    // Unfinished bytes are not in Storage used (card 193 Q6 undecided: as today).
    let used = json(store.route_said("GET", &path(&["usage"]), &q(&[("space", "ann")]), None, b""))["used"].as_u64().unwrap();
    assert_eq!(used, 4, "only real.txt");
    let _ = fs::remove_dir_all(dir);
}

/// The single-request upload works as before (and leaves no upload records).
#[test]
fn the_old_single_upload_is_unchanged() {
    let (dir, store) = store();
    let r = store.route_said("POST", &path(&["files"]), &q(&[("folder", "ann/Up"), ("name", "one.txt"), ("as_is", "1")]), None, b"hello");
    assert_eq!(code(&r), 201);
    let v = json(r);
    assert_eq!(v["name"], "one.txt");
    assert_eq!(fs::read(store.full("ann/Up/one.txt")).unwrap(), b"hello");
    assert!(!store.meta().join("uploads").exists());
    assert_eq!(ids_after_restart(&store).get(v["id"].as_str().unwrap()).map(String::as_str), Some("ann/Up/one.txt"));
    let _ = fs::remove_dir_all(dir);
}

fn fresh() -> (PathBuf, Store) {
    store()
}

fn crash(step: &'static str) {
    CRASH_AT.with(|c| c.set(step));
}

fn record_of(store: &Store, id: &str) -> PathBuf {
    store.meta().join("uploads").join(format!("{id}.json"))
}

fn age(path: &Path, secs: u64) {
    let t = std::time::SystemTime::now() - std::time::Duration::from_secs(secs);
    fs::File::options().write(true).open(path).unwrap().set_modified(t).unwrap();
}

/// Review 1 M1: a crash after the hard link but before the record says where it went. The retry
/// must find that file again, never put a second copy beside it.
#[test]
fn a_crash_between_the_link_and_the_record_gives_one_copy() {
    for step in ["linked", "claimed"] {
        let (dir, store) = store();
        let bytes = data(7_000);
        let (id, _) = started(&store, "ann", "film.mp4", bytes.len(), "k");
        put(&store, "ann", &id, 0, &bytes[..3_000]).unwrap();
        crash(step);
        let r = put(&store, "ann", &id, 3_000, &bytes[3_000..]);
        crash("");
        assert!(r.is_err(), "{step}: the simulated crash");
        snap::forget(&store.index_path());
        let r = put(&store, "ann", &id, 3_000, &bytes[3_000..]);
        assert_eq!(code(&r), 201, "{step}");
        let fid = json(r)["id"].as_str().unwrap().to_string();
        assert_eq!(visible(&store), vec!["film.mp4"], "{step}: no second copy");
        assert_eq!(fs::read(store.full("ann/Up/film.mp4")).unwrap(), bytes, "{step}");
        let ids = ids_after_restart(&store);
        assert_eq!(ids.get(&fid).map(String::as_str), Some("ann/Up/film.mp4"), "{step}");
        assert_eq!(ids.len(), 1, "{step}: one id");
        assert!(hidden(&store).is_empty(), "{step}: {:?}", hidden(&store));
        let _ = fs::remove_dir_all(dir);
    }
}

/// Review 1 M2: on a disk without hard links the file is put in place by a rename over a claimed
/// empty name. A retry must never rename over a file someone saved there meanwhile, and a part
/// file that went missing mid-upload is an error, never an empty file carried on from 0.
#[test]
fn the_rename_way_never_overwrites_a_file_or_carries_on_from_nothing() {
    NO_HARD_LINKS.with(|c| c.set(true));
    let bytes = data(5_000);
    // Straight through, and a crash after the name was claimed (then carried on).
    for step in ["", "claimed", "placed"] {
        let (dir, store) = store();
        let (id, _) = started(&store, "ann", "r.bin", bytes.len(), "k");
        put(&store, "ann", &id, 0, &bytes[..2_000]).unwrap();
        crash(step);
        let r = put(&store, "ann", &id, 2_000, &bytes[2_000..]);
        crash("");
        if !step.is_empty() {
            assert!(r.is_err(), "{step}: the simulated crash");
            snap::forget(&store.index_path());
            assert_eq!(code(&put(&store, "ann", &id, 2_000, &bytes[2_000..])), 201, "{step}");
        }
        assert_eq!(visible(&store), vec!["r.bin"], "{step}");
        assert_eq!(fs::read(store.full("ann/Up/r.bin")).unwrap(), bytes, "{step}");
        assert_eq!(ids_after_restart(&store).len(), 1, "{step}: one id");
        assert!(hidden(&store).is_empty(), "{step}: {:?}", hidden(&store));
        let _ = fs::remove_dir_all(dir);
    }
    // Someone saved a file under the claimed name before the retry: it stays as it is.
    let (dir, store) = fresh();
    let (id, _) = started(&store, "ann", "r.bin", bytes.len(), "k");
    put(&store, "ann", &id, 0, &bytes[..2_000]).unwrap();
    crash("claimed");
    assert!(put(&store, "ann", &id, 2_000, &bytes[2_000..]).is_err());
    crash("");
    fs::write(store.full("ann/Up/r.bin"), b"saved meanwhile").unwrap();
    let r = put(&store, "ann", &id, 2_000, &bytes[2_000..]);
    assert_eq!(code(&r), 201);
    assert_eq!(fs::read(store.full("ann/Up/r.bin")).unwrap(), b"saved meanwhile", "never overwritten");
    let name = json(r)["name"].as_str().unwrap().to_string();
    assert_eq!(fs::read(store.full("ann/Up").join(&name)).unwrap(), bytes, "{name}");
    let _ = fs::remove_dir_all(dir);
    // The bytes so far went missing mid-upload: an error, not an empty file carried on.
    let (dir, store) = fresh();
    let (id, _) = started(&store, "ann", "m.bin", bytes.len(), "k");
    put(&store, "ann", &id, 0, &bytes[..2_000]).unwrap();
    fs::remove_file(store.full("ann/Up").join(format!(".{id}.part.tmp"))).unwrap();
    let get = store.route_said("GET", &path(&["files", "uploads", &id]), &q(&[("who", "ann")]), None, b"");
    assert_eq!(code(&get), 410);
    assert_eq!(code(&put(&store, "ann", &id, 2_000, &bytes[2_000..])), 410);
    assert!(hidden(&store).is_empty(), "no empty part made again: {:?}", hidden(&store));
    // Starting again under the same key begins from nothing, as a new upload.
    let (again, offset) = started(&store, "ann", "m.bin", bytes.len(), "k");
    assert_eq!(offset, 0);
    assert_eq!(code(&put(&store, "ann", &again, 0, &bytes)), 201);
    assert_eq!(fs::read(store.full("ann/Up/m.bin")).unwrap(), bytes);
    let _ = fs::remove_dir_all(dir);
    NO_HARD_LINKS.with(|c| c.set(false));
}

/// Review 1 M3: the room on the disk counts what the other unfinished uploads still need, when
/// one starts and again for each piece.
#[test]
fn free_space_counts_the_other_open_uploads() {
    let (dir, store) = store();
    FREE_BYTES.with(|c| c.set(Some(1_000)));
    let (a, _) = started(&store, "ann", "a.bin", 600, "a");
    assert_eq!(code(&start(&store, "bob", "b.bin", 600, "b")), 507, "600 + 600 > 1000 free");
    assert_eq!(code(&start(&store, "ann", "c.bin", 300, "c")), 200, "600 + 300 fit");
    put(&store, "ann", &a, 0, &[1; 100]).unwrap();
    // Something else took space: a (500 still to come) + c (300) no longer fit in 700.
    FREE_BYTES.with(|c| c.set(Some(700)));
    assert_eq!(code(&put(&store, "ann", &a, 100, &[1; 100])), 507);
    FREE_BYTES.with(|c| c.set(Some(800)));
    assert_eq!(code(&put(&store, "ann", &a, 100, &[1; 100])), 200);
    FREE_BYTES.with(|c| c.set(None));
    let _ = fs::remove_dir_all(dir);
}

/// Review 1 L6: a part file left behind when its folder was moved away mid-upload (no record
/// points at it any more) goes with the daily sweep; other people's dot files stay.
#[test]
fn the_sweep_removes_a_part_left_in_a_moved_folder() {
    let (dir, store) = store();
    fs::create_dir_all(store.full("ann/Up/Sub")).unwrap();
    let start_in = |name: &str, key: &str| {
        let r = store.route_said(
            "POST",
            &path(&["files", "uploads"]),
            &q(&[("folder", "ann/Up/Sub"), ("name", name), ("size", "100"), ("key", key), ("who", "ann")]),
            None,
            b"",
        );
        json(r)["upload"].as_str().unwrap().to_string()
    };
    let (old, young) = (start_in("old.bin", "o"), start_in("young.bin", "y"));
    for id in [&old, &young] {
        put(&store, "ann", id, 0, &[1; 50]).unwrap();
    }
    fs::rename(store.full("ann/Up/Sub"), store.full("ann/Moved")).unwrap();
    fs::write(store.full("ann/Moved/.someone.part.tmp"), b"not ours").unwrap();
    let part = |id: &str| store.full("ann/Moved").join(format!(".{id}.part.tmp"));
    age(&record_of(&store, &old), STALE_AFTER.as_secs() + 60);
    age(&part(&old), STALE_AFTER.as_secs() + 60);
    age(&store.full("ann/Moved/.someone.part.tmp"), STALE_AFTER.as_secs() + 60);
    assert_eq!(store.sweep_uploads(), 1);
    assert!(!part(&old).exists(), "the orphan went");
    assert!(part(&young).exists(), "a young one stays (its upload may still find it)");
    assert!(store.full("ann/Moved/.someone.part.tmp").exists(), "a name it didn't make stays");
    let _ = fs::remove_dir_all(dir);
}

/// Unfinished bytes never show: not in the file list or the ids listings and searches read, and their name is one backups skip
/// (`*.tmp`, backup.rs SKIP).
#[test]
fn parts_are_hidden_from_listing_search_and_backup() {
    let (dir, store) = store();
    let (id, _) = started(&store, "ann", "secret plan.txt", 100, "k");
    put(&store, "ann", &id, 0, &[b'x'; 40]).unwrap();
    let names = |v: &Value| v.to_string();
    let json = |r: R<Reply>| match r {
        Ok(Reply::Json(v, _)) => v,
        Ok(_) => panic!("a file, not a listing"),
        Err(b) => panic!("{} {}", b.code, b.msg),
    };
    // The ids every listing and search reads from (a walk of the folders).
    let ids = store.synced_index().unwrap();
    assert!(ids.values().all(|p| !p.contains(".part")), "{ids:?}");
    let all = json(store.route_said("GET", &path(&["files"]), &q(&[]), None, b""));
    assert!(!names(&all).contains(&id), "{all}");
    let part = format!(".{id}.part.tmp");
    assert_eq!(hidden(&store), vec![part.clone()]);
    assert!(part.starts_with('.') && part.ends_with(".tmp"));
    let _ = fs::remove_dir_all(dir);
}

/// Review 2 R1 + gap: the daily walk leaves other shares alone, and an old part whose record
/// still points at it (a paused upload), even when found by a second path, stays.
#[test]
fn the_walk_skips_shares_and_keeps_a_paused_upload() {
    let (dir, store) = store();
    let old = STALE_AFTER.as_secs() + 60;
    // An orphan on a mounted share is not the walk's business; the same orphan elsewhere goes.
    fs::create_dir_all(store.full("ann/starbase-mounts/Share")).unwrap();
    let orphan = format!(".{}.part.tmp", "a".repeat(32));
    let (on_share, elsewhere) = (store.full("ann/starbase-mounts/Share").join(&orphan), store.full("ann/Up").join(&orphan));
    for p in [&on_share, &elsewhere] {
        fs::write(p, b"x").unwrap();
        age(p, old);
    }
    assert_eq!(store.sweep_orphan_parts(), 1);
    assert!(on_share.exists(), "share left alone");
    assert!(!elsewhere.exists(), "orphan elsewhere went");
    // A paused upload: record fresh, part old. It stays, found by its own path or another.
    let (id, _) = started(&store, "ann", "p.bin", 100, "k");
    put(&store, "ann", &id, 0, &[1; 50]).unwrap();
    let part = store.full("ann/Up").join(format!(".{id}.part.tmp"));
    age(&part, old);
    fs::create_dir_all(store.full("ann/Other")).unwrap();
    let second = store.full("ann/Other").join(format!(".{id}.part.tmp"));
    fs::hard_link(&part, &second).unwrap();
    assert_eq!(store.sweep_orphan_parts(), 0);
    assert!(part.exists() && second.exists(), "paused upload kept");
    // With a second name the part is never written (data review 3, item 1): the client is told to
    // start again, and both names keep their bytes.
    assert_eq!(code(&put(&store, "ann", &id, 50, &[1; 50])), 410);
    assert!(part.exists() && second.exists());
    let _ = fs::remove_dir_all(dir);
}

/// Review 2 R2 + R3: after a crash that left the file placed, starting under the same key
/// carries on (no "film (2)"); a folder being moved is refused before anything is answered.
#[test]
fn a_placed_upload_is_finished_not_started_again_and_a_busy_folder_waits() {
    let (dir, store) = store();
    let bytes = data(4_000);
    let (id, _) = started(&store, "ann", "film.mp4", bytes.len(), "k");
    put(&store, "ann", &id, 0, &bytes[..2_000]).unwrap();
    crash("placed");
    assert!(put(&store, "ann", &id, 2_000, &bytes[2_000..]).is_err());
    crash("");
    snap::forget(&store.index_path());
    let (again, offset) = started(&store, "ann", "film.mp4", bytes.len(), "k");
    assert_eq!((again.as_str(), offset), (id.as_str(), bytes.len() as u64), "same upload, all received");
    // Busy folder: refused even though the finish is already done.
    store.save_transfer("t1", &json!({"kind": "move", "src": "ann/Up", "target": "ann/Elsewhere", "state": "running"})).unwrap();
    assert_eq!(code(&put(&store, "ann", &id, bytes.len(), b"")), 409);
    store.save_transfer("t1", &json!({"kind": "move", "src": "ann/Up", "state": "closed"})).unwrap();
    assert_eq!(code(&put(&store, "ann", &id, bytes.len(), b"")), 201);
    assert_eq!(visible(&store), vec!["film.mp4"], "one copy");
    let _ = fs::remove_dir_all(dir);
}

/// Review 2 R4: the part gone at the hard link is a 410, not "a disk without hard links" (no
/// stray empty file, no 500).
#[test]
fn a_part_gone_at_the_link_is_410_not_a_stray_file() {
    let (dir, store) = store();
    let bytes = data(3_000);
    let (id, _) = started(&store, "ann", "gone.bin", bytes.len(), "k");
    put(&store, "ann", &id, 0, &bytes[..1_000]).unwrap();
    PART_GONE.with(|c| c.set(true));
    let r = put(&store, "ann", &id, 1_000, &bytes[1_000..]);
    PART_GONE.with(|c| c.set(false));
    assert_eq!(code(&r), 410);
    assert!(visible(&store).is_empty(), "{:?}", visible(&store));
    let _ = fs::remove_dir_all(dir);
}

/// N1: after the 410 at the link, the same key starts a fresh upload at offset 0 (never "done"
/// from a POST while the PUT says 410), and it completes once.
#[test]
fn after_a_410_at_the_link_the_same_key_starts_afresh_and_completes_once() {
    let (dir, store) = store();
    let bytes = data(3_000);
    let (id, _) = started(&store, "ann", "again.bin", bytes.len(), "k1");
    put(&store, "ann", &id, 0, &bytes[..1_000]).unwrap();
    PART_GONE.with(|c| c.set(true));
    let r = put(&store, "ann", &id, 1_000, &bytes[1_000..]);
    PART_GONE.with(|c| c.set(false));
    assert_eq!(code(&r), 410);
    let (id2, off) = started(&store, "ann", "again.bin", bytes.len(), "k1");
    assert_eq!(off, 0, "a fresh upload, not 'already done'");
    assert_eq!(code(&put(&store, "ann", &id2, 0, &bytes)), 201);
    assert_eq!(visible(&store), vec!["again.bin"], "one file");
    let _ = fs::remove_dir_all(dir);
}

/// Card 193 S4 (S1 review follow-up a): after a crash between "claimed" and the link, starting
/// again with the same key carries on from the complete part (offset = size), not from 0.
#[test]
fn a_crash_after_the_claim_resumes_from_the_part_not_from_zero() {
    let (dir, store) = store();
    let bytes = data(5_000);
    let (id, _) = started(&store, "ann", "clip.mp4", bytes.len(), "kc");
    put(&store, "ann", &id, 0, &bytes[..2_000]).unwrap();
    crash("claimed");
    let r = put(&store, "ann", &id, 2_000, &bytes[2_000..]);
    crash("");
    assert!(r.is_err(), "the simulated crash");
    snap::forget(&store.index_path());
    let (id2, off) = resumed(&store, "ann", "clip.mp4", &bytes, "kc");
    assert_eq!((id2.as_str(), off), (id.as_str(), 5_000), "same upload, nothing to send again");
    assert_eq!(code(&put(&store, "ann", &id, 5_000, b"")), 201);
    assert_eq!(visible(&store), vec!["clip.mp4"], "one file");
    assert_eq!(fs::read(store.full("ann/Up/clip.mp4")).unwrap(), bytes);
    let _ = fs::remove_dir_all(dir);
}

/// Follow-up b: a key reused for a different file drops its old record, which then no longer
/// counts towards the limit (no wrong 429 at exactly the limit).
#[test]
fn a_dropped_record_does_not_count_towards_the_limit() {
    let (dir, store) = store();
    for i in 0..super::uploads::MAX_OPEN_PER_PERSON {
        started(&store, "ann", &format!("f{i}.bin"), 10, &format!("k{i}"));
    }
    assert_eq!(code(&start(&store, "ann", "new.bin", 10, "fresh")), 429, "the limit holds");
    let r = start(&store, "ann", "other.bin", 20, "k0");
    assert_eq!(code(&r), 200, "the old k0 upload was dropped, so there is room");
    let _ = fs::remove_dir_all(dir);
}

/// Card 193 S4: `GET files/uploads` lists the person's own unfinished uploads with their safe
/// offset; another person's never show.
#[test]
fn the_list_shows_only_my_unfinished_uploads() {
    let (dir, store) = store();
    let bytes = data(3_000);
    let (id, _) = started(&store, "ann", "a.bin", bytes.len(), "ka");
    put(&store, "ann", &id, 0, &bytes[..1_000]).unwrap();
    started(&store, "bob", "b.bin", 10, "kb");
    let (done, _) = started(&store, "ann", "c.bin", 4, "kd");
    assert_eq!(code(&put(&store, "ann", &done, 0, b"abcd")), 201);
    let list = |who: &str| json(store.route_said("GET", &path(&["files", "uploads"]), &q(&[("who", who)]), None, b""));
    let v = list("ann");
    let ups = v["uploads"].as_array().unwrap();
    assert_eq!(ups.len(), 1, "{v}");
    assert_eq!((ups[0]["upload"].as_str(), ups[0]["key"].as_str(), ups[0]["offset"].as_u64()), (Some(id.as_str()), Some("ka"), Some(1_000)));
    assert_eq!(list("bob")["uploads"].as_array().unwrap().len(), 1);
    assert_eq!(list("cy")["uploads"].as_array().unwrap().len(), 0);
    let _ = fs::remove_dir_all(dir);
}

// ---- Card 193 S4 data review: a different file never carries on from another file's bytes;
// two tabs never write into one part.

fn tab_q<'a>(tab: &'a str, more: &[(&'a str, &'a str)]) -> HashMap<String, String> {
    let mut v = vec![("who", "ann"), ("tab", tab)];
    v.extend_from_slice(more);
    q(&v)
}

fn start_tab(store: &Store, tab: &str, size: usize) -> R<Reply> {
    let size = size.to_string();
    let q = tab_q(tab, &[("folder", "ann/Up"), ("name", "DSC00001.ARW"), ("size", &size), ("key", "ann/Up/DSC00001.ARW:x"), ("as_is", "1")]);
    store.route_said("POST", &path(&["files", "uploads"]), &q, None, b"")
}

fn put_tab(store: &Store, tab: &str, id: &str, offset: u64, bytes: &[u8], check: bool) -> R<Reply> {
    let off = offset.to_string();
    let mut more = vec![("offset", off.as_str())];
    if check {
        more.push(("check", "1"));
    }
    store.route_said("PUT", &path(&["files", "uploads", id]), &tab_q(tab, &more), None, bytes)
}

/// The ranges the server asks a new sender to send again.
fn checks(v: &Value) -> Vec<(u64, u64)> {
    v["check"].as_array().unwrap().iter().map(|r| (r[0].as_u64().unwrap(), r[1].as_u64().unwrap())).collect()
}

fn other_file(n: usize) -> Vec<u8> {
    (0..n).map(|i| (i * 13 % 241) as u8).collect()
}

/// Same name and size, different bytes (a camera's numbering): the new page must send the first,
/// middle and last received range again; the first difference deletes the part, and the file
/// starts again from 0. Appending before the ranges are proved is refused.
#[test]
fn a_different_file_with_the_same_key_starts_again_from_zero() {
    let (dir, store) = store();
    let n = 4 * CHECK_LEN as usize;
    let (old, new) = (data(n), other_file(n));
    let id = json(start_tab(&store, "t1", n))["upload"].as_str().unwrap().to_string();
    assert_eq!(code(&put_tab(&store, "t1", &id, 0, &old[..3 * CHECK_LEN as usize], false)), 200);
    // Tab t1 went away (lease over); a new page picks the other file.
    let rec = record_of(&store, &id);
    let mut v: Value = serde_json::from_slice(&fs::read(&rec).unwrap()).unwrap();
    v["seen"] = json!(0);
    fs::write(&rec, v.to_string()).unwrap();
    let v = json(start_tab(&store, "t2", n));
    let have = 3 * CHECK_LEN;
    assert_eq!(v["offset"].as_u64(), Some(have));
    let c = checks(&v);
    assert_eq!(c, vec![(0, CHECK_LEN), (have / 2 - CHECK_LEN / 2, CHECK_LEN), (have - CHECK_LEN, CHECK_LEN)]);
    // Adding before the check is refused.
    assert_eq!(code(&put_tab(&store, "t2", &id, have, &new[have as usize..], false)), 409);
    // A range the server did not ask for is refused (never trusted).
    assert_eq!(code(&put_tab(&store, "t2", &id, 5, &new[5..10], true)), 400);
    let r = json(put_tab(&store, "t2", &id, 0, &new[..CHECK_LEN as usize], true));
    assert_eq!((r["restart"].as_bool(), r["offset"].as_u64()), (Some(true), Some(0)), "{r}");
    assert!(!rec.exists(), "the other file's part is deleted");
    let v = json(start_tab(&store, "t2", n));
    assert_eq!((v["offset"].as_u64(), checks(&v).len()), (Some(0), 0));
    let id2 = v["upload"].as_str().unwrap().to_string();
    assert_eq!(code(&put_tab(&store, "t2", &id2, 0, &new, false)), 201);
    assert_eq!(fs::read(store.full("ann/Up/DSC00001.ARW")).unwrap(), new);
    let _ = fs::remove_dir_all(dir);
}

/// The same file on a new page: the ranges match, then it carries on (no bytes sent twice
/// beyond the checked ranges) and the finished file is whole.
#[test]
fn the_same_file_on_a_new_page_proves_the_ranges_then_carries_on() {
    let (dir, store) = store();
    let n = 5 * CHECK_LEN as usize / 2;
    let bytes = data(n);
    let id = json(start_tab(&store, "t1", n))["upload"].as_str().unwrap().to_string();
    let have = 2 * CHECK_LEN;
    put_tab(&store, "t1", &id, 0, &bytes[..have as usize], false).unwrap();
    let rec = record_of(&store, &id);
    let mut v: Value = serde_json::from_slice(&fs::read(&rec).unwrap()).unwrap();
    v["seen"] = json!(0);
    fs::write(&rec, v.to_string()).unwrap();
    let mut c = checks(&json(start_tab(&store, "t2", n)));
    assert_eq!(c.len(), 3);
    while let Some((at, len)) = c.first().copied() {
        let r = json(put_tab(&store, "t2", &id, at, &bytes[at as usize..(at + len) as usize], true));
        assert_eq!(r["offset"].as_u64(), Some(have));
        c = checks(&r);
    }
    assert_eq!(code(&put_tab(&store, "t2", &id, have, &bytes[have as usize..], false)), 201);
    assert_eq!(fs::read(store.full("ann/Up/DSC00001.ARW")).unwrap(), bytes);
    let _ = fs::remove_dir_all(dir);
}

/// Two tabs, same file key: the second never adds to or deletes the part the first is
/// writing (423: it waits), until the first has been quiet for the lease.
#[test]
fn a_second_tab_waits_while_the_first_is_sending() {
    let (dir, store) = store();
    let bytes = data(3_000);
    let id = json(start_tab(&store, "t1", 3_000))["upload"].as_str().unwrap().to_string();
    assert_eq!(code(&put_tab(&store, "t1", &id, 0, &bytes[..1_000], false)), 200);
    assert_eq!(code(&start_tab(&store, "t2", 3_000)), 423);
    assert_eq!(code(&put_tab(&store, "t2", &id, 1_000, &bytes[1_000..], false)), 423);
    assert_eq!(code(&store.route_said("DELETE", &path(&["files", "uploads", &id]), &tab_q("t2", &[]), None, b"")), 423);
    // The first tab carries on undisturbed.
    assert_eq!(code(&put_tab(&store, "t1", &id, 1_000, &bytes[1_000..2_000], false)), 200);
    // Quiet for the lease: the second tab may take it over (after proving the bytes); the first
    // can then no longer add to it.
    let rec = record_of(&store, &id);
    let mut v: Value = serde_json::from_slice(&fs::read(&rec).unwrap()).unwrap();
    v["seen"] = json!(0);
    fs::write(&rec, v.to_string()).unwrap();
    let v = json(start_tab(&store, "t2", 3_000));
    assert_eq!((v["offset"].as_u64(), checks(&v).is_empty()), (Some(2_000), false));
    assert_eq!(code(&put_tab(&store, "t1", &id, 2_000, &bytes[2_000..], false)), 423);
    let _ = fs::remove_dir_all(dir);
}

/// Card 193 S4 data review 2, blocker 1: on the SAME page, a second file with the same key
/// (two same-name, same-size files) must prove the held bytes too. It never carries on from the
/// first file's part: the first difference deletes the part and it starts again from 0.
#[test]
fn the_same_tab_never_resumes_a_different_file_onto_the_part() {
    let (dir, store) = store();
    let n = 4 * CHECK_LEN as usize;
    let (card1, card2) = (data(n), other_file(n));
    let id = json(start_tab(&store, "t1", n))["upload"].as_str().unwrap().to_string();
    let have = 3 * CHECK_LEN;
    assert_eq!(code(&put_tab(&store, "t1", &id, 0, &card1[..have as usize], false)), 200);
    // Same tab, same key: the second file's start must be asked for the check ranges.
    let v = json(start_tab(&store, "t1", n));
    assert_eq!(v["offset"].as_u64(), Some(have));
    assert_eq!(checks(&v).len(), 3, "same tab still proves the held bytes: {v}");
    // Appending card 2's tail without the check is refused.
    assert_eq!(code(&put_tab(&store, "t1", &id, have, &card2[have as usize..], false)), 409);
    let r = json(put_tab(&store, "t1", &id, 0, &card2[..CHECK_LEN as usize], true));
    assert_eq!((r["restart"].as_bool(), r["offset"].as_u64()), (Some(true), Some(0)), "{r}");
    let v = json(start_tab(&store, "t1", n));
    assert_eq!(v["offset"].as_u64(), Some(0));
    let id2 = v["upload"].as_str().unwrap().to_string();
    assert_eq!(code(&put_tab(&store, "t1", &id2, 0, &card2, false)), 201);
    assert_eq!(fs::read(store.full("ann/Up/DSC00001.ARW")).unwrap(), card2, "card 2 whole, no mix");
    let _ = fs::remove_dir_all(dir);
}

// ---- Card 193 S4 data review 3.

/// Item 1: a part that is also a placed file's second name (a crash between the hard link and
/// the journal line, then James moved the file) is never cut or written: the piece is refused
/// with 410, and the next start begins a new part. The moved file keeps its bytes.
#[test]
fn a_part_with_a_second_name_is_never_cut_or_written() {
    let (dir, store) = store();
    let bytes = data(3_000);
    let id = json(start_tab(&store, "t1", 3_000))["upload"].as_str().unwrap().to_string();
    assert_eq!(code(&put_tab(&store, "t1", &id, 0, &bytes[..1_000], false)), 200);
    let part = store.full("ann/Up").join(format!(".{id}.part.tmp"));
    let moved = store.full("ann/Up/moved.ARW");
    fs::hard_link(&part, &moved).unwrap();
    // A later piece would have been written into the moved file.
    assert_eq!(code(&put_tab(&store, "t1", &id, 1_000, &bytes[1_000..2_000], false)), 410);
    assert_eq!(fs::read(&moved).unwrap(), bytes[..1_000], "the moved file is untouched");
    // A record that holds fewer safe bytes than the file would have cut it short.
    let rec = record_of(&store, &id);
    let mut v: Value = serde_json::from_slice(&fs::read(&rec).unwrap()).unwrap();
    v["done"] = json!(500);
    fs::write(&rec, v.to_string()).unwrap();
    let v = json(start_tab(&store, "t1", 3_000));
    assert_eq!((v["offset"].as_u64(), checks(&v).len()), (Some(0), 0), "a new part from 0: {v}");
    assert_ne!(v["upload"].as_str(), Some(id.as_str()));
    assert_eq!(fs::read(&moved).unwrap(), bytes[..1_000], "never cut short");
    assert!(!part.exists(), "only the part's own name went");
    let _ = fs::remove_dir_all(dir);
}

/// A difference in the middle range, or only in the last range, also deletes the part and
/// starts the file again from 0 (the first ranges matched).
#[test]
fn a_difference_in_the_middle_or_last_range_starts_again() {
    for bad in [1usize, 2] {
        let (dir, store) = store();
        let n = 4 * CHECK_LEN as usize;
        let have = 3 * CHECK_LEN;
        let old = data(n);
        let (id, rec) = {
            let id = json(start_tab(&store, "t1", n))["upload"].as_str().unwrap().to_string();
            assert_eq!(code(&put_tab(&store, "t1", &id, 0, &old[..have as usize], false)), 200);
            let rec = record_of(&store, &id);
            let mut v: Value = serde_json::from_slice(&fs::read(&rec).unwrap()).unwrap();
            v["seen"] = json!(0);
            fs::write(&rec, v.to_string()).unwrap();
            (id, rec)
        };
        // The new file equals the old one except inside check range `bad`.
        let v = json(start_tab(&store, "t2", n));
        let c = checks(&v);
        assert_eq!(c.len(), 3);
        let mut new = old.clone();
        let (at, len) = c[bad];
        new[(at + len / 2) as usize] ^= 0xff;
        for (i, (at, len)) in c.iter().copied().enumerate() {
            let r = json(put_tab(&store, "t2", &id, at, &new[at as usize..(at + len) as usize], true));
            if i < bad {
                assert_eq!((r["restart"].as_bool(), r["offset"].as_u64()), (None, Some(have)), "range {i} matched: {r}");
            } else {
                assert_eq!((r["restart"].as_bool(), r["offset"].as_u64()), (Some(true), Some(0)), "range {i} differs: {r}");
                break;
            }
        }
        assert!(!rec.exists(), "the part is deleted (bad range {bad})");
        let v = json(start_tab(&store, "t2", n));
        assert_eq!((v["offset"].as_u64(), checks(&v).len()), (Some(0), 0));
        let _ = fs::remove_dir_all(dir);
    }
}

/// Card 314: the list of unfinished uploads leaves out a part another tab is still sending (its
/// lease), shows it once the lease has lapsed, and Cancel on a held part is refused.
#[test]
fn the_waiting_list_leaves_out_a_part_another_tab_is_sending() {
    let (dir, store) = store();
    let bytes = data(3_000);
    let id = json(start_tab(&store, "t1", 3_000))["upload"].as_str().unwrap().to_string();
    assert_eq!(code(&put_tab(&store, "t1", &id, 0, &bytes[..1_000], false)), 200);
    let list =
        |tab: &str| json(store.route_said("GET", &path(&["files", "uploads"]), &tab_q(tab, &[]), None, b""))["uploads"].as_array().unwrap().len();
    // Tab B: not shown, and Cancel is refused (the part stays).
    assert_eq!(list("t2"), 0);
    assert_eq!(code(&store.route_said("DELETE", &path(&["files", "uploads", &id]), &tab_q("t2", &[]), None, b"")), 423);
    assert!(store.upload_record(&id).is_some());
    // Tab A itself still sees its own.
    assert_eq!(list("t1"), 1);
    // After A's lease lapses it is shown to B.
    let rec = record_of(&store, &id);
    let mut v: Value = serde_json::from_slice(&fs::read(&rec).unwrap()).unwrap();
    v["seen"] = json!(0);
    fs::write(&rec, v.to_string()).unwrap();
    assert_eq!(list("t2"), 1);
    let _ = fs::remove_dir_all(dir);
}

/// Card 535: an upload in pieces lands where a file was removed outside Starbase: it gets an id of its own,
/// with or without hard links, and after a stop on the way.
#[test]
fn an_upload_takes_no_id_of_an_earlier_file() {
    let bytes = data(3_000);
    for links in [true, false] {
        for step in ["", "claimed", "placed", "journal"] {
            let (dir, store) = store();
            store.save_index(&[("earlier".to_string(), "ann/Up/f.bin".to_string())].into()).unwrap();
            NO_HARD_LINKS.with(|c| c.set(!links));
            let (id, _) = started(&store, "ann", "f.bin", bytes.len(), "k");
            crash(step);
            let mut r = put(&store, "ann", &id, 0, &bytes);
            crash("");
            if !step.is_empty() {
                assert!(r.is_err(), "control: links {links}, {step}");
                snap::forget(&store.index_path());
                r = put(&store, "ann", &id, 0, &bytes);
            }
            NO_HARD_LINKS.with(|c| c.set(false));
            assert_eq!(code(&r), 201, "links {links}, {step}");
            let own = json(r)["id"].as_str().unwrap().to_string();
            assert_ne!(own, "earlier", "links {links}, {step}");
            assert_eq!(ids_after_restart(&store), [(own, "ann/Up/f.bin".to_string())].into(), "links {links}, {step}");
            let _ = fs::remove_dir_all(dir);
        }
    }
}

/// Card 535: the file is there again just before the upload takes its name: it keeps its id, the upload gets
/// the next name. And when the last step fails, the ids left there are given back.
#[test]
fn an_upload_that_does_not_take_the_name_gives_the_ids_back() {
    let bytes = data(3_000);
    let earlier = || -> Index { [("earlier".to_string(), "ann/Up/f.bin".to_string())].into() };
    let (dir, store) = store();
    store.save_index(&earlier()).unwrap();
    let (id, _) = started(&store, "ann", "f.bin", bytes.len(), "k");
    let there = store.full("ann/Up/f.bin");
    super::tests::next_meanwhile(move || fs::write(there, b"back").unwrap());
    let v = json(put(&store, "ann", &id, 0, &bytes));
    assert_eq!(v["name"], "f (2).bin", "{v}");
    let ids = ids_after_restart(&store);
    assert_eq!((ids.len(), ids["earlier"].as_str()), (2, "ann/Up/f.bin"));
    let _ = fs::remove_dir_all(dir);
    // Without hard links: the part goes away before the rename.
    let (dir, store) = fresh();
    store.save_index(&earlier()).unwrap();
    NO_HARD_LINKS.with(|c| c.set(true));
    let (id, _) = started(&store, "ann", "f.bin", bytes.len(), "k");
    let part = store.full("ann/Up").join(format!(".{id}.part.tmp"));
    super::tests::next_meanwhile(move || super::tests::next_meanwhile(move || fs::remove_file(part).unwrap()));
    let r = put(&store, "ann", &id, 0, &bytes);
    NO_HARD_LINKS.with(|c| c.set(false));
    assert!(code(&r) >= 400, "{}", code(&r));
    assert_eq!(ids_after_restart(&store), earlier());
    assert!(visible(&store).is_empty(), "no empty file stays behind");
    let _ = fs::remove_dir_all(dir);
    // The disk did link or rename it, but says it failed.
    for links in [true, false] {
        let (dir, store) = fresh();
        store.save_index(&earlier()).unwrap();
        NO_HARD_LINKS.with(|c| c.set(!links));
        let (id, _) = started(&store, "ann", "f.bin", bytes.len(), "k");
        let (part, there) = (store.full("ann/Up").join(format!(".{id}.part.tmp")), store.full("ann/Up/f.bin"));
        if links {
            super::tests::next_meanwhile(move || fs::hard_link(part, there).unwrap());
        } else {
            super::tests::next_meanwhile(move || super::tests::next_meanwhile(move || fs::rename(part, there).unwrap()));
        }
        let mut r = put(&store, "ann", &id, 0, &bytes);
        if !links {
            assert!(code(&r) >= 400, "control: the disk said no: {}", code(&r));
            r = put(&store, "ann", &id, 0, &bytes);
        }
        NO_HARD_LINKS.with(|c| c.set(false));
        assert_eq!(code(&r), 201, "links {links}");
        assert_eq!(visible(&store), ["f.bin"], "links {links}");
        let ids = ids_after_restart(&store);
        assert!(ids.len() == 1 && !ids.contains_key("earlier"), "links {links}: {ids:?}");
        let _ = fs::remove_dir_all(dir);
    }
}
