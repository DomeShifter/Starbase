//! Card 702: making the first account with a second disk connected inside the files folder.

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use super::*;
use crate::auth;
use crate::mounts::{fake_mount, fake_unmount};
use crate::tests::{address, post};

/// What can't be renamed, as on a real server a mount point or somebody else's folder can't.
static REFUSED: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());

pub(super) fn refuses(from: &Path) -> bool {
    REFUSED.lock().unwrap().iter().any(|p| p == from)
}

fn refuse(path: &Path) {
    REFUSED.lock().unwrap().push(path.to_path_buf());
}

fn allow(path: &Path) {
    REFUSED.lock().unwrap().retain(|p| p != path);
}

fn write(s: &Store, rel: &str) {
    let full = s.full(rel);
    fs::create_dir_all(full.parent().unwrap()).unwrap();
    fs::write(full, rel).unwrap();
}

/// A mount point as the disk has it: it can't be renamed.
fn mount(s: &Store, rel: &str) {
    fs::create_dir_all(s.full(rel)).unwrap();
    fake_mount(s, rel);
    refuse(&s.full(rel));
}

fn unmount(s: &Store, rel: &str) {
    fake_unmount(s, rel);
    allow(&s.full(rel));
}

/// Every file with what is in it, records left out.
fn files(s: &Store) -> Vec<(String, String)> {
    fn go(s: &Store, at: &Path, out: &mut Vec<(String, String)>) {
        for e in fs::read_dir(at).unwrap() {
            let p = e.unwrap().path();
            let rel = p.strip_prefix(&s.root).unwrap().to_string_lossy().into_owned();
            if rel == ".starsheets" {
            } else if p.is_dir() {
                go(s, &p, out);
            } else {
                out.push((rel, fs::read_to_string(&p).unwrap()));
            }
        }
    }
    let mut out = Vec::new();
    go(s, &s.root, &mut out);
    out.sort();
    out
}

fn waiting(s: &Store) -> usize {
    fs::read_dir(&s.root).unwrap().filter(|e| e.as_ref().unwrap().file_name().to_string_lossy().starts_with(".moving-")).count()
}

fn paths(s: &Store) -> Vec<String> {
    files(s).into_iter().map(|(p, _)| p).collect()
}

async fn setup(app: &crate::Shared) -> (u16, String) {
    let code = auth::setup_code(&app.store);
    let g = post(app, &address(), "/api/setup", "", json!({"username": "boss", "name": "Boss", "password": "bosspassword", "code": code})).await;
    (g.status, String::from_utf8_lossy(&g.bytes).into_owned())
}

#[tokio::test]
async fn an_empty_disk_stays_and_the_account_is_made() {
    let app = crate::tests::app(true);
    let s = &app.store;
    write(s, "Budget.txt");
    mount(s, "films");
    fs::create_dir_all(s.full("films/lost+found")).unwrap();
    write(s, "films/.Trash-1000/old.txt");
    // Another Starbase's folder, and a person's connected folder (that one is in its right place).
    mount(s, "copy");
    write(s, "copy/.starsheets/users.json");
    write(s, "copy/ann/Letter.txt");
    mount(s, "ann/starbase-mounts/Library");
    refuse(&s.full("ann"));
    write(s, "ann/starbase-mounts/Library/Photo.txt");
    let (status, body) = setup(&app).await;
    assert_eq!(status, 200, "{body}");
    let now = paths(s);
    for p in ["boss/Budget.txt", "films/.Trash-1000/old.txt", "copy/ann/Letter.txt", "ann/starbase-mounts/Library/Photo.txt"] {
        assert!(now.contains(&p.to_string()), "{p}: {now:?}");
    }
    assert_eq!(waiting(s), 0);
    assert_eq!(migrate(s).unwrap(), 0, "the next start has nothing to do");
}

#[tokio::test]
async fn a_disk_with_files_is_named_and_nothing_changes() {
    for at in ["films", "Media/films"] {
        let app = crate::tests::app(true);
        let s = &app.store;
        write(s, "Budget.txt");
        mount(s, at);
        write(s, &format!("{at}/2024/Film.txt"));
        let before = files(s);
        let code = auth::setup_code(s);
        let (status, body) = setup(&app).await;
        assert_eq!(status, 400, "{body}");
        for said in [s.full(at).to_str().unwrap(), "Nothing was changed", "-v or volumes", "Separate Starbase Drive and Photos locations"] {
            assert!(body.contains(said), "{said}: {body}");
        }
        assert!(!auth::any_users(s), "no account");
        assert_eq!((files(s), waiting(s)), (before, 0));
        assert_eq!(auth::setup_code(s), code, "the code still works");
        // As the message says: disconnect it (Docker leaves the empty folder), and try again.
        unmount(s, at);
        fs::remove_dir_all(s.full(at).join("2024")).unwrap();
        let (status, body) = setup(&app).await;
        assert_eq!(status, 200, "{body}");
        assert!(s.full("boss/Budget.txt").is_file());
    }
}

/// The last thing to move fails: everything goes back, and it can be done again.
#[tokio::test]
async fn a_move_that_fails_late_is_taken_back() {
    let app = crate::tests::app(true);
    let s = &app.store;
    write(s, "Budget.txt");
    write(s, "Work/Deep/Plan.txt");
    write(s, "boss/Named like them.txt");
    write(s, ".bin/Old.txt");
    s.save_json(&s.meta().join("bin.json"), &json!({"Old.txt": {"original": "Old.txt", "deleted": now() as i64}})).unwrap();
    let index = s.synced_index().unwrap();
    let folders = s.synced_folders().unwrap();
    let before = files(s);
    refuse(&s.full(".bin/Old.txt"));
    let (status, body) = setup(&app).await;
    assert_eq!(status, 400, "{body}");
    assert!(body.contains("Old.txt") && body.contains("Nothing was changed") && body.contains("chown -R"), "{body}");
    assert_eq!((files(s), waiting(s)), (before, 0));
    assert!(!auth::any_users(s));
    assert_eq!(s.synced_index().unwrap(), index, "ids");
    assert_eq!(s.synced_folders().unwrap(), folders, "folder ids");
    assert!(s.load_json(&s.meta().join("bin.json")).contains_key("Old.txt"));
    allow(&s.full(".bin/Old.txt"));
    let (status, body) = setup(&app).await;
    assert_eq!(status, 200, "{body}");
    let after = s.synced_index().unwrap();
    for (id, path) in &index {
        assert_eq!(after[id], format!("boss/{path}"), "the same ids");
    }
    assert!(s.full("boss/.bin/Old.txt").is_file());
}

/// Docker made it, as root: it can't be moved, and nobody's files are in it.
#[test]
fn an_empty_folder_that_cant_be_moved_stays() {
    let s = store();
    auth::add(&s, "boss", "Boss", "bosspassword").unwrap();
    write(&s, "Budget.txt");
    fs::create_dir_all(s.full("films/lost+found")).unwrap();
    refuse(&s.full("films"));
    assert_eq!(migrate(&s).unwrap(), 1);
    assert_eq!(paths(&s), ["boss/Budget.txt"]);
    assert!(s.full("films").is_dir());
}

/// Everyone has a folder already, and the file that says so can't be read.
#[test]
fn an_unreadable_layout_never_moves_people_a_second_time() {
    let s = store();
    auth::add(&s, "boss", "Boss", "bosspassword").unwrap();
    auth::add(&s, "ann", "Ann", "annpassword").unwrap();
    assert_eq!(migrate(&s).unwrap(), 0);
    write(&s, "ann/Letter.txt");
    fs::write(layout_path(&s), "{\"layout\": \"spa").unwrap();
    let e = migrate(&s).unwrap_err().to_string();
    assert!(e.contains("layout.json") && e.contains("backup"), "{e}");
    assert_eq!(paths(&s), ["ann/Letter.txt"]);
}

/// Unusual, and healthy: these go on as they did.
#[test]
fn servers_that_work_go_on() {
    // Done already: files on a disk at the top are no reason to stop.
    let s = store();
    auth::add(&s, "boss", "Boss", "bosspassword").unwrap();
    migrate(&s).unwrap();
    mount(&s, "films");
    write(&s, "films/Film.txt");
    assert_eq!(migrate(&s).unwrap(), 0);
    // Sign-in off: everything stays at the top.
    let off = Store { spaces: false, ..store() };
    mount(&off, "films");
    write(&off, "films/Film.txt");
    assert_eq!(migrate(&off).unwrap(), 0);
    assert_eq!(paths(&off), ["films/Film.txt"]);
    // An empty folder, and a name that isn't proper text.
    use std::os::unix::ffi::OsStrExt as _;
    let odd = store();
    auth::add(&odd, "boss", "Boss", "bosspassword").unwrap();
    let name = std::ffi::OsStr::from_bytes(b"caf\xe9.txt");
    fs::write(odd.root.join(name), "c").unwrap();
    assert_eq!(migrate(&odd).unwrap(), 1);
    assert_eq!(fs::read(odd.full("boss").join(name)).unwrap(), b"c");
}

fn store() -> Store {
    let root = crate::testapp::temp_folder("turn-on");
    fs::create_dir_all(&root).unwrap();
    Store { root, keep: 2, spaces: true }
}
