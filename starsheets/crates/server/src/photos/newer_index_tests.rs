//! Card 331 B3: an index made by a newer Starbase (after a rollback) is never deleted or
//! rewritten; Photos says so and stays off, and the rest of the server keeps working.

use super::*;
use super::{http::get, tmp};
use crate::{Shared, auth};

const NEWER: i32 = 99;

/// A database at schema `NEWER` holding a named person, as a newer build would have left it.
fn newer_file(path: &Path) {
    let c = rusqlite::Connection::open(path).unwrap();
    c.execute_batch(&format!(
        "CREATE TABLE people(id INTEGER PRIMARY KEY, name TEXT, created INTEGER);
         INSERT INTO people VALUES (7, 'Mae', 1);
         CREATE TABLE photos(id INTEGER PRIMARY KEY, path TEXT);
         INSERT INTO photos VALUES (1, 'ann/a.jpg');
         PRAGMA user_version = {NEWER};"
    ))
    .unwrap();
    c.close().map_err(|e| e.1).unwrap();
}

/// Files as a newer build killed mid-run leaves them (main file + `-wal`, no `-shm`), made in
/// `dst`: with `main_version` in the main file and `NEWER` only in the log (`wal_only`), or in both.
fn killed_newer_build(dst: &Path, wal_only: bool) {
    let src = dst.join("src");
    std::fs::create_dir_all(&src).unwrap();
    let from = src.join("index.sqlite");
    let c = rusqlite::Connection::open(&from).unwrap();
    c.pragma_update(None, "journal_mode", "WAL").unwrap();
    c.pragma_update(None, "wal_autocheckpoint", 0).unwrap();
    c.execute_batch("CREATE TABLE people(id INTEGER PRIMARY KEY, name TEXT, created INTEGER); PRAGMA user_version = 15;").unwrap();
    if !wal_only {
        c.execute_batch(&format!("PRAGMA user_version = {NEWER};")).unwrap();
    }
    c.execute_batch("PRAGMA wal_checkpoint(TRUNCATE);").unwrap();
    c.execute_batch(&format!("INSERT INTO people VALUES (7, 'Mae', 1); PRAGMA user_version = {NEWER};")).unwrap();
    let to = dst.join("index.sqlite");
    std::fs::copy(&from, &to).unwrap();
    let mut wal = from.as_os_str().to_owned();
    wal.push("-wal");
    let mut wal_to = to.as_os_str().to_owned();
    wal_to.push("-wal");
    std::fs::copy(std::path::PathBuf::from(wal), std::path::PathBuf::from(wal_to)).unwrap();
    drop(c);
    let _ = std::fs::remove_dir_all(src);
}

fn bytes_of(dir: &Path) -> Vec<(String, Vec<u8>)> {
    names_in(dir).into_iter().map(|n| (n.clone(), std::fs::read(dir.join(n)).unwrap())).collect()
}

#[test]
fn a_newer_index_in_its_wal_is_left_byte_identical_main_and_wal() {
    for wal_only in [true, false] {
        let d = tmp(if wal_only { "newer-wal-only" } else { "newer-wal-both" });
        killed_newer_build(&d, wal_only);
        assert!(d.join("index.sqlite-wal").metadata().unwrap().len() > 0, "the test needs a live -wal");
        let before = bytes_of(&d);
        let e = Index::open_or_rebuild(&d.join("index.sqlite"), &[]).err().expect("must refuse");
        assert!(index::is_newer(&e), "wal_only={wal_only}: {e}");
        assert!(bytes_of(&d) == before, "wal_only={wal_only}: the main file or its -wal changed");
        let _ = std::fs::remove_dir_all(d);
    }
}

fn names_in(dir: &Path) -> Vec<String> {
    let mut v: Vec<String> = std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
    v.sort();
    v
}

#[test]
fn a_newer_index_is_left_byte_identical_by_open_and_rebuild() {
    let d = tmp("newer-open");
    let path = d.join("index.sqlite");
    newer_file(&path);
    let before = std::fs::read(&path).unwrap();
    let names = names_in(&d);
    let e = Index::open(&path).err().expect("a newer index must not open");
    assert!(index::is_newer(&e), "{e}");
    let e = Index::open_or_rebuild(&path, &[]).err().expect("nor be rebuilt");
    assert!(index::is_newer(&e), "{e}");
    assert_eq!(e.to_string(), index::NEWER_INDEX);
    assert_eq!(std::fs::read(&path).unwrap(), before, "the file was changed");
    assert_eq!(names_in(&d), names, "files appeared or went (a -wal, or a .broken copy)");
    let _ = std::fs::remove_dir_all(d);
}

#[test]
fn photos_reports_a_newer_index_and_drive_keeps_working() {
    let d = tmp("newer-http");
    let s = Store { root: d.clone(), keep: 3, spaces: true };
    let boss = auth::add(&s, "boss", "Boss", "bosspassword").unwrap();
    let _ = boss;
    let cache = cache_root(&s);
    std::fs::create_dir_all(&cache).unwrap();
    let path = cache.join("index.sqlite");
    newer_file(&path);
    let before = std::fs::read(&path).unwrap();
    let app: Shared = Arc::new(crate::App {
        store: s,
        base: d.clone(),
        lock: &crate::store::LOCK,
        location: "here".into(),
        auth: true,
        site: None,
        rooms: crate::live::Rooms::default(),
        imports: Default::default(),
        oidc: None,
    });
    let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
    rt.block_on(async {
        let g = get(&app, "/api/photos/status", Some("boss"), &[]).await;
        assert_eq!(g.status, 503, "{}", g.json);
        assert!(String::from_utf8_lossy(&g.bytes).contains(index::NEWER_INDEX), "{}", String::from_utf8_lossy(&g.bytes));
        let g = get(&app, "/api/files", Some("boss"), &[]).await;
        assert_ne!(g.status, 503, "Drive must keep working: {}", String::from_utf8_lossy(&g.bytes));
        assert!(g.status < 500, "Drive: {}", String::from_utf8_lossy(&g.bytes));
    });
    assert_eq!(std::fs::read(&path).unwrap(), before, "the file was changed");
    let _ = std::fs::remove_dir_all(d);
}

#[test]
fn an_older_index_still_migrates() {
    let d = tmp("older");
    let path = d.join("index.sqlite");
    Index::open(&path).unwrap().conn().execute_batch("PRAGMA user_version = 15;").unwrap();
    let ix = Index::open(&path).unwrap();
    let v: i32 = ix.conn().query_row("PRAGMA user_version", [], |r| r.get(0)).unwrap();
    assert_eq!(v, index::SCHEMA);
    let _ = std::fs::remove_dir_all(d);
}
