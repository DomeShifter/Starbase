//! Card 702: making the first account with a second disk connected inside the files folder.

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use super::turn_on::{Steps, move_in, what_moves};
use super::*;
use crate::auth;
use crate::mounts::{fake_mount, fake_unmount};
use crate::tests::{address, post};

/// What can't be renamed, as on a real server a mount point or somebody else's folder can't.
static REFUSED: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());

/// Folders that may not be read (the tests can run as root, who may read all).
static CLOSED: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());

/// Places on another disk without a mount to see (a btrfs subvolume), and ones that don't answer.
static ELSEWHERE: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());
static SILENT: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());

fn has(list: &Mutex<Vec<PathBuf>>, path: &Path) -> bool {
    list.lock().unwrap().iter().any(|p| p == path)
}

pub(super) fn closed(dir: &Path) -> Option<io::Error> {
    has(&CLOSED, dir).then(|| io::ErrorKind::PermissionDenied.into()).or_else(|| has(&SILENT, dir).then(|| io::ErrorKind::HostUnreachable.into()))
}

pub(super) fn refuses(from: &Path) -> Option<io::Error> {
    has(&REFUSED, from)
        .then(|| io::ErrorKind::PermissionDenied.into())
        .or_else(|| has(&ELSEWHERE, from).then(|| io::ErrorKind::CrossesDevices.into()))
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
        assert!(!auth::any_users(s).unwrap(), "no account");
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
    assert!(!auth::any_users(s).unwrap());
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
    assert_eq!(move_in(&s).unwrap(), 0);
    write(&s, "ann/Letter.txt");
    fs::write(layout_path(&s), "{\"layout\": \"spa").unwrap();
    let e = migrate(&s).unwrap_err().to_string();
    assert!(e.contains("layout.json") && e.contains("backup"), "{e}");
    assert_eq!(paths(&s), ["ann/Letter.txt"]);
    // The way out without a backup, exactly as it is said.
    let text = &e[e.find('{').unwrap()..=e.rfind('}').unwrap()];
    fs::write(layout_path(&s), text).unwrap();
    assert_eq!(migrate(&s).unwrap(), 0, "{text}");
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

/// No write of this records file works until [`unblock`].
fn block(s: &Store, name: &str) {
    fs::create_dir_all(s.meta().join(format!("{name}.tmp/x"))).unwrap();
}

fn unblock(s: &Store, name: &str) {
    fs::remove_dir_all(s.meta().join(format!("{name}.tmp"))).unwrap();
}

/// It may hold somebody's files: the account is made, and the files are named once they can be seen.
#[tokio::test]
async fn a_folder_that_cant_be_read_is_named_again_later() {
    let app = crate::tests::app(true);
    let s = &app.store;
    write(s, "Budget.txt");
    mount(s, "films");
    write(s, "films/Film.txt");
    write(s, "Old/deep/Plan.txt");
    refuse(&s.full("Old"));
    let shut = [s.full("films"), s.full("Old/deep")];
    CLOSED.lock().unwrap().extend(shut.clone());
    let (_, left) = what_moves(s, "boss").unwrap();
    assert_eq!(left.len(), 1, "{left:?}");
    for said in ["can't look into", shut[0].to_str().unwrap(), "chown -R"] {
        assert!(left[0].contains(said) && !left[0].contains("finds no files"), "{left:?}");
    }
    assert!(left_behind(s, &[]).is_empty(), "not before people have folders");
    let (status, body) = setup(&app).await;
    assert_eq!(status, 200, "{body}");
    let said = left_behind(s, &[]);
    assert_eq!(said.len(), 2, "{said:?}");
    for (line, at) in said.iter().zip([&shut[1], &shut[0]]) {
        assert!(line.contains("can't look into") && line.contains(at.to_str().unwrap()) && line.contains("chown -R"), "{line}");
    }
    CLOSED.lock().unwrap().retain(|p| !shut.contains(p));
    let said = left_behind(s, &[]);
    assert_eq!(said.len(), 1, "{said:?}");
    assert!(said[0].contains("Nobody sees") && said[0].contains("\"Old\", \"films\"."), "{said:?}");
    // What is in its right place, or nobody's, is not named.
    for p in ["Old", "films"] {
        fs::remove_dir_all(s.full(p)).unwrap();
    }
    for p in ["boss/A.txt", "+0a1b/B.txt", ".hidden/C.txt", "#recycle/D.txt", "cache/photos/E.txt", "ann/starbase-mounts/L/F.txt", "empty/.x"] {
        write(s, p);
    }
    write(s, "models/face.onnx");
    // The photo index, and models in a folder reached through a link.
    std::os::unix::fs::symlink(s.full("models"), s.full(".link")).unwrap();
    let own = [s.full("cache/photos"), s.full(".link")];
    assert_eq!(left_behind(s, &own), Vec::<String>::new());
    for n in 0..7 {
        write(s, &format!("n{n}.txt"));
    }
    let said = left_behind(s, &own);
    assert!(said.len() == 1 && said[0].contains("\"n4.txt\" and 2 more."), "{said:?}");
}

/// Whose folder it is can't be told while the accounts can't be read: none is named as nobody's.
#[tokio::test]
async fn no_folder_is_named_as_nobodys_while_the_accounts_cant_be_read() {
    let app = crate::tests::app(true);
    let s = &app.store;
    let (status, body) = setup(&app).await;
    assert_eq!(status, 200, "{body}");
    write(s, "boss/A.txt");
    write(s, "Old/B.txt");
    let named = left_behind(s, &[]);
    assert!(named.len() == 1 && named[0].contains(": \"Old\"."), "{named:?}");
    let users = auth::users_path(s);
    let good = fs::read(&users).unwrap();
    fs::write(&users, &good[..good.len() / 2]).unwrap();
    crate::store::as_after_a_restart(&users);
    assert_eq!(left_behind(s, &[]), Vec::<String>::new());
    // Their list is gone.
    fs::remove_file(&users).unwrap();
    crate::store::as_after_a_restart(&users);
    assert_eq!(left_behind(s, &[]), Vec::<String>::new());
    fs::write(&users, good).unwrap();
    assert_eq!(left_behind(s, &[]), named);
}

#[tokio::test]
async fn folders_of_the_nas_stay_and_never_refuse() {
    let app = crate::tests::app(true);
    let s = &app.store;
    write(s, "Budget.txt");
    let nas = ["@eaDir", "#recycle", "#snapshot", "@Recycle", "lost+found", "$RECYCLE.BIN", "System Volume Information"];
    for n in nas {
        write(s, &format!("{n}/x.txt"));
        refuse(&s.full(n));
        write(s, &format!("films/{n}/x.txt"));
    }
    mount(s, "#snapshot");
    mount(s, "films");
    let (status, body) = setup(&app).await;
    assert_eq!(status, 200, "{body}");
    assert!(s.full("boss/Budget.txt").is_file());
    for n in nas {
        assert!(s.full(&format!("{n}/x.txt")).is_file(), "{n}");
    }
}

/// Files in them showed in Drive before there were accounts: said once, when that ends.
#[test]
fn folders_of_the_nas_with_files_in_them_are_named() {
    let s = store();
    write(&s, "#recycle/deep/Old.txt");
    write(&s, "Budget.txt");
    fs::create_dir_all(s.full("@eaDir")).unwrap();
    let (_, left) = what_moves(&s, "boss").unwrap();
    assert_eq!(left.len(), 1, "{left:?}");
    for said in [s.root.to_str().unwrap(), "\"#recycle\"", "no longer shows"] {
        assert!(left[0].contains(said) && !left[0].contains("eaDir"), "{left:?}");
    }
    write(&s, "@eaDir/x");
    assert!(what_moves(&s, "boss").unwrap().1[0].contains("\"#recycle\", \"@eaDir\""));
}

/// A share that doesn't answer isn't empty, and one on another disk can't be renamed: both are
/// named, with what to do, and nothing changes.
#[tokio::test]
async fn what_cant_be_looked_at_or_is_elsewhere_is_named() {
    let app = crate::tests::app(true);
    let s = &app.store;
    write(s, "Budget.txt");
    write(s, "films/Film.txt");
    let (films, before) = (s.full("films"), files(s));
    fake_mount(s, "films");
    SILENT.lock().unwrap().push(films.clone());
    let (status, body) = setup(&app).await;
    assert_eq!((status, auth::any_users(s).unwrap()), (400, false), "{body}");
    for said in [films.to_str().unwrap(), "can't be looked at", "Nothing was changed", "Check that disk or connection"] {
        assert!(body.contains(said), "{said}: {body}");
    }
    SILENT.lock().unwrap().retain(|p| *p != films);
    fake_unmount(s, "films");
    ELSEWHERE.lock().unwrap().push(films.clone());
    let (status, body) = setup(&app).await;
    assert_eq!((status, auth::any_users(s).unwrap()), (400, false), "{body}");
    for said in [films.to_str().unwrap(), "can't be moved", "Nothing was changed", "on another disk", "copy it into the owner's folder"] {
        assert!(body.contains(said), "{said}: {body}");
    }
    assert_eq!((files(s), waiting(s)), (before, 0));
    // As it says.
    let out = crate::testapp::temp_folder("turn-on-out");
    fs::rename(&films, &out).unwrap();
    let (status, body) = setup(&app).await;
    assert_eq!(status, 200, "{body}");
    fs::rename(&out, s.full("boss/films")).unwrap();
    assert_eq!(paths(s), ["boss/Budget.txt", "boss/films/Film.txt"]);
}

/// A disk at the place the files have to go to: said before anything is done.
#[tokio::test]
async fn a_disk_where_the_owners_folder_goes_is_named_first() {
    for (at, file) in
        [("boss", "Budget.txt"), ("boss", ".bin/Old.txt"), (".bin", ".bin/Old.txt"), (".bin/x", ".bin/x/Old.txt"), ("boss/.bin", ".bin/Old.txt")]
    {
        let app = crate::tests::app(true);
        let s = &app.store;
        write(s, file);
        mount(s, at);
        let before = files(s);
        let made = std::cell::Cell::new(false);
        let make = || {
            made.set(true);
            Err::<User, String>("made".into())
        };
        let e = first_owner(s, "boss", make, |e| e).unwrap_err();
        assert!(!made.get(), "{at}: before the account is made: {e}");
        for said in [s.full(at).to_str().unwrap(), "Nothing was changed", "-v or volumes"] {
            assert!(e.contains(said), "{at}, {said}: {e}");
        }
        assert_eq!(e.contains("choose another username"), at == "boss", "{at}: {e}");
        let (status, body) = setup(&app).await;
        assert_eq!((status, auth::any_users(s).unwrap()), (400, false), "{body}");
        assert_eq!(files(s), before);
    }
    // The easy way out that is offered works; one who has an account already can't take it.
    let app = crate::tests::app(true);
    let s = &app.store;
    write(s, "Budget.txt");
    mount(s, "boss");
    first_owner(s, "ann", || auth::add(s, "ann", "Ann", "annpassword"), |e| e).unwrap();
    assert!(s.full("ann/Budget.txt").is_file());
    let s = store();
    auth::add(&s, "boss", "Boss", "bosspassword").unwrap();
    write(&s, "Budget.txt");
    mount(&s, "boss");
    let e = migrate(&s).unwrap_err().to_string();
    assert!(e.contains("-v or volumes") && !e.contains("another username"), "{e}");
    // Healthy: nothing has to go there.
    for at in ["boss", ".bin", "boss/.bin"] {
        let app = crate::tests::app(true);
        mount(&app.store, at);
        let (status, body) = setup(&app).await;
        assert_eq!(status, 200, "{at}: {body}");
    }
}

#[test]
fn the_folder_that_cant_be_written_is_named() {
    // Root may write everywhere: a place that isn't there is refused to everyone.
    let gone = store().root.join("data");
    let e = Steps::default().make(&gone.join("no/.moving-00000000")).unwrap_err().to_string();
    assert!(e.contains(&format!("can't write in {} ", gone.join("no").display())), "{e}");
}

/// The file that says it is done can't be written: it isn't done.
#[tokio::test]
async fn a_refused_layout_takes_everything_back() {
    let app = crate::tests::app(true);
    let s = &app.store;
    write(s, "Budget.txt");
    write(s, "Work/Plan.txt");
    write(s, ".bin/Old.txt");
    let (index, before) = (s.synced_index().unwrap(), files(s));
    block(s, "layout.json");
    let (status, body) = setup(&app).await;
    assert_eq!(status, 400, "{body}");
    assert!(body.contains("couldn't save its own lists") && body.contains("Nothing was changed"), "{body}");
    assert_eq!((files(s), waiting(s)), (before, 0));
    assert_eq!(s.synced_index().unwrap(), index);
    assert!(!auth::any_users(s).unwrap() && !s.full("boss").exists());
    unblock(s, "layout.json");
    let (status, body) = setup(&app).await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(paths(s), ["boss/.bin/Old.txt", "boss/Budget.txt", "boss/Work/Plan.txt"]);
}

/// The last list can't be saved: the ones saved before it say again what they said.
#[test]
fn lists_saved_before_the_refused_one_are_put_back() {
    let s = store();
    auth::add(&s, "boss", "Boss", "bosspassword").unwrap();
    auth::add(&s, "ann", "Ann", "annpassword").unwrap();
    write(&s, "Work/Plan.txt");
    write(&s, ".bin/Old.txt");
    let id = s.synced_index().unwrap().keys().next().unwrap().clone();
    s.synced_folders().unwrap();
    s.save_json(&s.meta().join("sharing.json"), &json!({"files": {&id: {"owner": "ann"}}})).unwrap();
    s.save_json(&s.meta().join("bin.json"), &json!({"Old.txt": {"original": "Old.txt", "deleted": now() as i64}})).unwrap();
    let lists = || ["index.json", "folders.json", "bin.json", "sharing.json"].map(|n| (n, s.load_json(&s.meta().join(n))));
    let (before, all) = (lists(), files(&s));
    block(&s, "layout.json");
    let e = move_in(&s).unwrap_err().to_string();
    assert!(e.contains("Nothing was changed"), "{e}");
    assert_eq!((lists(), files(&s)), (before.clone(), all));
    unblock(&s, "layout.json");
    move_in(&s).unwrap();
    for ((name, was), (_, is)) in before.iter().zip(lists()) {
        assert_ne!(*was, is, "control: {name} is changed by a move that goes through");
    }
}

/// Ann made a file inside the owner's folder: that she keeps editing it can't be saved.
#[test]
fn a_refused_share_takes_everything_back() {
    let s = store();
    auth::add(&s, "boss", "Boss", "bosspassword").unwrap();
    auth::add(&s, "ann", "Ann", "annpassword").unwrap();
    write(&s, "Work/Plan.txt");
    let index = s.synced_index().unwrap();
    let id = index.keys().next().unwrap().clone();
    s.save_json(&s.meta().join("sharing.json"), &json!({"files": {&id: {"owner": "ann"}}})).unwrap();
    let before = files(&s);
    block(&s, "sharing.json");
    move_in(&s).unwrap_err();
    assert_eq!((files(&s), waiting(&s)), (before, 0));
    assert_eq!(s.synced_index().unwrap(), index);
    assert!(!layout_path(&s).exists());
    unblock(&s, "sharing.json");
    assert_eq!(move_in(&s).unwrap(), 1);
    assert_eq!(paths(&s), ["boss/Work/Plan.txt"]);
    assert!(sharing::get(&s, Item::File(&id)).people.contains(&("ann".to_string(), Role::Edit)));
}

/// The account can't be taken back: that is said, and the next start does the rest.
#[test]
fn an_account_that_cant_be_taken_back_is_said() {
    let s = store();
    write(&s, "Budget.txt");
    write(&s, ".bin/Old.txt");
    refuse(&s.full(".bin/Old.txt"));
    let before = files(&s);
    let make = || {
        let made = auth::add(&s, "boss", "Boss", "bosspassword");
        block(&s, "users.json");
        made
    };
    let e = first_owner(&s, "boss", make, |e| e).unwrap_err();
    assert!(e.contains("Old.txt") && e.contains("The account is there all the same. Restart Starbase"), "{e}");
    assert_eq!((files(&s), auth::any_users(&s).unwrap()), (before, true));
    unblock(&s, "users.json");
    allow(&s.full(".bin/Old.txt"));
    assert_eq!(migrate(&s).unwrap(), 1);
    assert_eq!(paths(&s), ["boss/.bin/Old.txt", "boss/Budget.txt"]);
}

/// One file can't go back either: nothing is lost, the others are back, and it can be done again.
#[test]
fn a_file_that_cant_go_back_is_not_lost() {
    let s = store();
    for p in ["Budget.txt", "Work/Plan.txt", ".bin/Old.txt"] {
        write(&s, p);
    }
    refuse(&s.full(".bin/Old.txt"));
    refuse(&s.full("boss/Budget.txt"));
    let make = || auth::add(&s, "boss", "Boss", "bosspassword");
    let e = first_owner(&s, "boss", make, |e| e).unwrap_err();
    assert!(!e.contains("Nothing was changed"), "{e}");
    assert_eq!(paths(&s), [".bin/Old.txt", "Work/Plan.txt", "boss/Budget.txt"]);
    assert!(!auth::any_users(&s).unwrap() && !layout_path(&s).exists());
    allow(&s.full(".bin/Old.txt"));
    allow(&s.full("boss/Budget.txt"));
    first_owner(&s, "boss", make, |e| e).unwrap();
    assert_eq!(paths(&s), ["boss/.bin/Old.txt", "boss/Work/Plan.txt", "boss/boss/Budget.txt"]);
}

/// Power went while things were put into the owner's folder. Nothing is lost; what was placed
/// already ends one folder deeper.
#[test]
fn a_power_cut_half_way_loses_nothing() {
    let s = store();
    auth::add(&s, "boss", "Boss", "bosspassword").unwrap();
    write(&s, "boss/Budget.txt");
    write(&s, ".moving-0a1b2c3d/Work/Plan.txt");
    write(&s, ".moving-0a1b2c3d/Note.txt");
    refuse(&s.full(".moving-0a1b2c3d/Note.txt"));
    let said = put_back(&s).join("\n");
    assert!(said.contains("Note.txt is still hidden") && said.contains("chown -R") && said.contains("Put back 1 "), "{said}");
    allow(&s.full(".moving-0a1b2c3d/Note.txt"));
    put_back(&s);
    migrate(&s).unwrap();
    assert_eq!(paths(&s).len(), 3);
    for p in ["boss/boss/Budget.txt", "boss/Work/Plan.txt", "boss/Note.txt"] {
        assert!(s.full(p).is_file(), "{p}: {:?}", paths(&s));
    }
    assert_eq!(waiting(&s), 0);
}

/// Every folder something went out of or into is flushed before layout.json says it is done.
#[test]
fn the_moves_are_on_the_disk_before_layout_says_so() {
    let s = store();
    auth::add(&s, "boss", "Boss", "bosspassword").unwrap();
    write(&s, "Budget.txt");
    write(&s, ".bin/Old.txt");
    crate::store::take_events();
    migrate(&s).unwrap();
    let ev = crate::store::take_events();
    let renames: Vec<usize> = ev.iter().enumerate().filter(|(_, e)| **e == "rename").map(|(i, _)| i).collect();
    let [.., earlier, last] = renames[..] else { panic!("{ev:?}") };
    let flushed = ev[earlier..last].iter().filter(|e| **e == "sync dir").count();
    // The top, the waiting folder, the owner's and both bins, and one of the save before.
    assert_eq!(flushed, 5 + 1, "{ev:?}");
}

fn store() -> Store {
    let root = crate::testapp::temp_folder("turn-on");
    fs::create_dir_all(&root).unwrap();
    Store { root, keep: 2, spaces: true }
}

/// Card 518: accounts that can't be read are not "no accounts": the move waits for them.
#[test]
fn accounts_that_cant_be_read_hold_the_move() {
    let s = store();
    write(&s, "Budget.txt");
    auth::add(&s, "boss", "Boss", "bosspassword").unwrap();
    let users = s.meta().join("users.json");
    crate::store::UNKEPT.lock().unwrap().insert(users.clone());
    crate::store::fail_read_anywhere(&users, 0);
    assert!(migrate(&s).is_err());
    assert!(crate::store::end_fail_anywhere(&users));
    assert_eq!(paths(&s), ["Budget.txt"]);
    assert_eq!(migrate(&s).unwrap(), 1);
    assert_eq!(paths(&s), ["boss/Budget.txt"]);
}

/// The first account is made with the files in its folder, or not at all, whichever read fails.
#[tokio::test]
async fn the_first_account_gets_the_files_or_is_not_made() {
    for n in 0..40 {
        let app = crate::tests::app(true);
        let s = &app.store;
        write(s, "Budget.txt");
        let users = s.meta().join("users.json");
        crate::store::UNKEPT.lock().unwrap().insert(users.clone());
        crate::store::fail_read_anywhere(&users, n);
        let (status, body) = setup(&app).await;
        let failed = crate::store::end_fail_anywhere(&users);
        if status != 200 {
            assert!(failed, "{body}");
            assert!(!auth::any_users(s).unwrap(), "read {n}: {body}");
            assert_eq!(paths(s), ["Budget.txt"], "read {n}");
            assert_eq!(setup(&app).await.0, 200, "read {n}: it can be tried again");
        }
        assert_eq!(paths(s), ["boss/Budget.txt"], "read {n}");
        if !failed {
            return;
        }
    }
    panic!("the reads never ended");
}

/// A server with these accounts, the first one the owner's, and these files.
fn with(people: &[&str], files: &[&str]) -> Store {
    let s = store();
    for name in people {
        auth::add(&s, name, name, "somepassword").unwrap();
    }
    for p in files {
        write(&s, p);
    }
    s
}

/// It stops and names the file; nothing else happens.
fn stays(s: &Store, about: &str) -> String {
    let before = files(s);
    let e = migrate(s).unwrap_err().to_string();
    assert!(e.starts_with(OWN_FOLDERS) && e.contains(layout_path(s).to_str().unwrap()), "{about}: {e}");
    assert!(e.contains("good copy") && e.contains("from a backup"), "{about}: {e}");
    assert_eq!(files(s), before, "{about}");
    e
}

/// layout.json is missing, empty, cut off or says nothing: the log says which file to put back, and
/// the way on without a backup works as it is said.
#[test]
fn a_missing_layout_is_named() {
    for layout in [None, Some(""), Some("{}"), Some("{\"layout\": \"spa")] {
        let s = with(&["boss", "ann"], &["boss/Budget.txt", "boss/.bin/Old.txt", "ann/Letter.txt", "Dropped.txt", ".bin/Older.txt"]);
        if let Some(text) = layout {
            fs::write(layout_path(&s), text).unwrap();
        }
        let before = files(&s);
        for start in ["first", "second"] {
            assert_eq!(put_back(&s), Vec::<String>::new());
            let e = stays(&s, start);
            assert_eq!(e.contains("\"ann\", \"boss\""), matches!(layout, None | Some("{}")), "{layout:?}: {e}");
            assert_eq!(waiting(&s), 0);
            assert_eq!(fs::read_to_string(layout_path(&s)).ok().as_deref(), layout, "{start} start");
        }
        let e = stays(&s, "third");
        fs::write(layout_path(&s), &e[e.find('{').unwrap()..=e.rfind('}').unwrap()]).unwrap();
        assert_eq!(migrate(&s).unwrap(), 0, "{layout:?}");
        assert_eq!(files(&s), before, "{layout:?}");
    }
}

/// With more than one account layout.json was there once, whatever lies in the folder now.
#[test]
fn two_accounts_need_the_layout() {
    let cases: [&[&str]; 7] = [
        &[],
        &["Dropped.txt"],
        &["ann/Letter.txt"],
        &["ann/Letter.txt", ".bin/Old.txt"],
        &["ann/Letter.txt", "boss/Budget.txt", ".moving-0a1b2c3d/Work/Plan.txt"],
        &["ann/Letter.txt", ".moving-0a1b2c3d/.placing/x"],
        &["+0a1b2c3d/.drive.json"],
    ];
    for files in cases {
        let s = with(&["boss", "ann"], files);
        let e = stays(&s, &format!("{files:?}"));
        assert!(!e.contains("other names"), "{e}");
    }
}

/// The owner alone: their own folder or a shared drive is enough to wait.
#[test]
fn the_owner_alone_is_asked_too() {
    for (only, named) in [
        ("boss/Budget.txt", "\"boss\""),
        ("carol/.bin/Old.txt", "\"carol\""),
        ("+0a1b2c3d/.drive.json", "\"+0a1b2c3d\""),
        (".moving-0a1b2c3d/carol/.bin/Old.txt", "\"carol\""),
    ] {
        let s = with(&["boss"], &[only, "Dropped.txt"]);
        put_back(&s);
        let e = stays(&s, only);
        assert!(e.contains(named) && !layout_path(&s).exists(), "{only}: {e}");
    }
}

/// A new server, and one from before own folders, go on.
#[test]
fn servers_without_own_folders_go_on() {
    let new = with(&["boss"], &[]);
    assert_eq!(migrate(&new).unwrap(), 0);
    assert!(layout_path(&new).exists() && new.full("boss").is_dir());
    // Files at the top, an empty folder with the owner's name, a folder with a plus.
    let old = with(&["boss"], &["Budget.txt", "Work/Plan.txt", ".bin/Old.txt", "+more/List.txt"]);
    fs::create_dir(old.full("boss")).unwrap();
    assert_eq!(migrate(&old).unwrap(), 4);
    assert_eq!(paths(&old), ["boss/+more/List.txt", "boss/.bin/Old.txt", "boss/Budget.txt", "boss/Work/Plan.txt"]);
    // A folder with the owner's name, given another as the text says.
    let named = with(&["boss"], &["boss/Thing.txt", "Budget.txt"]);
    let e = stays(&named, "a folder from before");
    assert!(e.contains("give them other names"), "{e}");
    fs::rename(named.full("boss"), named.full("About boss")).unwrap();
    assert_eq!(migrate(&named).unwrap(), 2);
    assert_eq!(paths(&named), ["boss/About boss/Thing.txt", "boss/Budget.txt"]);
}

/// The first account on a folder that people had their own folders in: the same text, no account.
#[tokio::test]
async fn the_first_account_waits_for_the_layout() {
    for sign in ["ann/.bin/Old.txt", "+0a1b2c3d/.drive.json"] {
        let app = crate::tests::app(true);
        let s = &app.store;
        write(s, "ann/Letter.txt");
        write(s, sign);
        let before = files(s);
        let (status, body) = setup(&app).await;
        assert_eq!(status, 400, "{sign}: {body}");
        assert!(body.contains(OWN_FOLDERS) && body.contains("layout.json"), "{sign}: {body}");
        // Single sign-on makes its first account here too.
        let make = || -> Result<User, String> { panic!("{sign}: no account is made") };
        let e = first_owner(s, "boss", make, |e| e).unwrap_err();
        assert!(e.starts_with(OWN_FOLDERS), "{sign}: {e}");
        assert_eq!((files(s), waiting(s), auth::any_users(s).unwrap()), (before, 0, false), "{sign}");
        assert!(!layout_path(s).exists());
    }
    // Neither sign: as it was, also with folders and the one bin of all.
    let app = crate::tests::app(true);
    for p in ["ann/Letter.txt", ".bin/Old.txt", "+more/List.txt"] {
        write(&app.store, p);
    }
    let (status, body) = setup(&app).await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(paths(&app.store), ["boss/+more/List.txt", "boss/.bin/Old.txt", "boss/ann/Letter.txt"]);
}

/// The first account was saved and nothing moved yet when it was cut off, with a folder from before
/// that has the owner's name: the next start goes on.
#[test]
fn a_first_account_cut_off_before_the_move_goes_on() {
    let s = store();
    write(&s, "boss/Thing.txt");
    let make = || {
        assert_eq!(waiting(&s), 1, "there before the account is");
        Err::<User, String>("no".into())
    };
    first_owner(&s, "boss", make, |e| e).unwrap_err();
    assert_eq!(waiting(&s), 0, "no account, nothing waits");
    fs::create_dir(s.full(".moving-0a1b2c3d")).unwrap();
    auth::add(&s, "boss", "Boss", "bosspassword").unwrap();
    put_back(&s);
    assert_eq!(migrate(&s).unwrap(), 1);
    assert_eq!((paths(&s), waiting(&s)), (vec!["boss/boss/Thing.txt".to_string()], 0));
}

/// A move that was cut off is finished by the next start, also when that one is cut off before it
/// moves anything: what has its place keeps it.
#[test]
fn a_move_cut_off_anywhere_goes_on() {
    let cuts: [(&[&str], bool, &[&str]); 5] = [
        // Out of the way, in part; all.
        (
            &[".moving-0a1b2c3d/Budget.txt", "Letter.txt", "boss/Thing.txt", ".bin/Old.txt"],
            false,
            &["boss/.bin/Old.txt", "boss/Budget.txt", "boss/Letter.txt", "boss/boss/Thing.txt"],
        ),
        (
            &[".moving-0a1b2c3d/Budget.txt", ".moving-0a1b2c3d/boss/Thing.txt", ".bin/Old.txt"],
            false,
            &["boss/.bin/Old.txt", "boss/Budget.txt", "boss/boss/Thing.txt"],
        ),
        // In their places, in part; a folder with the owner's name still waits; all, and the bin.
        (
            &["boss/Budget.txt", ".moving-0a1b2c3d/Work/Plan.txt", ".bin/Old.txt"],
            true,
            &["boss/.bin/Old.txt", "boss/Budget.txt", "boss/Work/Plan.txt"],
        ),
        (
            &["boss/Budget.txt", ".moving-0a1b2c3d/boss/Thing.txt", ".bin/Old.txt"],
            true,
            &["boss/.bin/Old.txt", "boss/Budget.txt", "boss/boss (2)/Thing.txt"],
        ),
        (&["boss/Budget.txt", "boss/Work/Plan.txt", "boss/.bin/Old.txt"], true, &["boss/.bin/Old.txt", "boss/Budget.txt", "boss/Work/Plan.txt"]),
    ];
    for (cut, placing, after) in cuts {
        for more in [1, 2] {
            let s = with(&["boss"], cut);
            if placing {
                fs::create_dir_all(s.full(".moving-0a1b2c3d/.placing")).unwrap();
            }
            for _ in 0..more {
                put_back(&s);
            }
            migrate(&s).unwrap_or_else(|e| panic!("{cut:?}: {e}"));
            assert_eq!(paths(&s), after, "{cut:?}");
            assert_eq!((waiting(&s), migrate(&s).unwrap()), (0, 0), "{cut:?}");
            assert_eq!(paths(&s), after, "once");
        }
    }
}

/// Own folders that wait in `.moving-…` come back to the top, and the file is named.
#[test]
fn own_folders_that_wait_come_back() {
    let s = with(&["boss", "ann"], &[".moving-0a1b2c3d/boss/Budget.txt", ".moving-0a1b2c3d/ann/Letter.txt"]);
    for start in ["first", "second"] {
        put_back(&s);
        assert!(stays(&s, start).contains("\"ann\", \"boss\""));
        assert_eq!(paths(&s), ["ann/Letter.txt", "boss/Budget.txt"]);
    }
    fs::write(layout_path(&s), r#"{"layout": "spaces"}"#).unwrap();
    put_back(&s);
    assert_eq!((migrate(&s).unwrap(), waiting(&s)), (0, 0));
}
