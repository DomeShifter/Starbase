//! A big file's earlier content goes to the Bin before a new version takes its place. When that copy
//! stops (a full disk, a server that stops), no part of it may pass for the whole file, and the new
//! version takes nothing's place.

use super::*;
use std::sync::Mutex;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Stop {
    /// The disk is full with half of it written.
    Full,
    /// A share that says only at the flush that it is full.
    AtFlush,
    /// The copy is whole and recorded, but can't get its name.
    NoName,
    /// The server stops with half of it written ...
    Killed,
    /// ... or with the copy whole and recorded, before it has its name.
    KilledBeforeName,
}

/// What goes wrong, by the store's folder.
static STOPS: Mutex<Vec<(PathBuf, Stop)>> = Mutex::new(Vec::new());

fn now_wrong(at: &Path) -> Option<Stop> {
    STOPS.lock().unwrap_or_else(|e| e.into_inner()).iter().find(|(root, _)| at.starts_with(root)).map(|(_, s)| *s)
}

fn goes_wrong(root: &Path, stop: Stop) {
    STOPS.lock().unwrap_or_else(|e| e.into_inner()).push((root.to_path_buf(), stop));
}

fn all_well(root: &Path) {
    STOPS.lock().unwrap_or_else(|e| e.into_inner()).retain(|(r, _)| r != root);
}

fn full() -> io::Error {
    io::Error::from_raw_os_error(libc::ENOSPC)
}

pub(super) fn half_way(to: &fs::File, at: &Path) -> io::Result<()> {
    let stop = now_wrong(at).filter(|s| matches!(s, Stop::Full | Stop::Killed));
    let Some(stop) = stop else { return Ok(()) };
    to.set_len(to.metadata()?.len() / 2)?;
    assert!(stop != Stop::Killed, "the server stops here");
    Err(full())
}

pub(super) fn flushing(at: &Path) -> io::Result<()> {
    if now_wrong(at) == Some(Stop::AtFlush) { Err(full()) } else { Ok(()) }
}

pub(super) fn before_its_name(at: &Path) -> io::Result<()> {
    match now_wrong(at) {
        Some(Stop::NoName) => Err(io::Error::from_raw_os_error(libc::EIO)),
        Some(Stop::KilledBeforeName) => panic!("the server stops here"),
        _ => Ok(()),
    }
}

/// Nothing is cleared by a server that stops.
pub(super) fn stopped(at: &Path) -> bool {
    matches!(now_wrong(at), Some(Stop::Killed | Stop::KilledBeforeName))
}

const BIG: u64 = MAX_VERSIONED_OTHER + 1;

fn q(name: &str) -> HashMap<String, String> {
    [("space", "ann"), ("who", "ann"), ("name", name)].map(|(k, v)| (k.to_string(), v.to_string())).into()
}

struct Lib {
    store: Store,
    film: PathBuf,
    bin: PathBuf,
    id: String,
}

/// ann's big film, in her own folder or in an extra folder (with a Bin of its own).
fn lib(extra: bool) -> Lib {
    let root = crate::testapp::temp_folder("starsheets-bincopy");
    let share = format!("ann/{}/Library", crate::mounts::DIRECTORY);
    let (folder, bin) = if extra { (share.clone(), format!("{share}/{SHARE_BIN}/ann")) } else { ("ann".into(), "ann/.bin".into()) };
    fs::create_dir_all(root.join(&folder)).unwrap();
    let film = root.join(&folder).join("film.bin");
    fill(&film);
    let store = Store { root, keep: 3, spaces: true };
    let path = format!("{folder}/film.bin");
    let id = if extra {
        crate::mounts::fake_mount(&store, &folder);
        store.give_id(&path)
    } else {
        store.synced_index().unwrap().iter().find(|(_, p)| **p == path).map(|(id, _)| id.clone()).unwrap()
    };
    Lib { film, bin: store.full(&bin), store, id }
}

/// A film of [`BIG`] bytes that says "film" at its end, from long ago.
fn fill(film: &Path) {
    use std::os::unix::fs::FileExt;
    let f = fs::File::create(film).unwrap();
    f.set_len(BIG).unwrap();
    f.write_all_at(b"film", BIG - 4).unwrap();
    f.set_modified(UNIX_EPOCH + std::time::Duration::from_secs(1_600_000_000)).unwrap();
}

fn whole(film: &Path) -> bool {
    use std::os::unix::fs::FileExt;
    let mut end = [0; 4];
    let f = fs::File::open(film).unwrap();
    f.metadata().unwrap().len() == BIG && f.read_exact_at(&mut end, BIG - 4).is_ok() && &end == b"film"
}

impl Lib {
    fn put(&self) -> R<Reply> {
        self.store.route_said("PUT", &["files".to_string(), self.id.clone()], &q(""), Some("*"), b"newer")
    }

    /// The names the Bin page lists.
    fn listed(&self) -> Vec<String> {
        let r = self.store.route_bin_said("GET", &["bin".into()], &q(""), &mut self.store.load_index(), None).unwrap();
        let Reply::Json(list, 200) = r else { panic!("no list of the Bin") };
        list.as_array().unwrap().iter().map(|row| row["name"].as_str().unwrap().to_string()).collect()
    }

    /// Everything in the Bin's folder, hidden or not.
    fn on_disk(&self) -> Vec<String> {
        let mut names: Vec<String> =
            fs::read_dir(&self.bin).into_iter().flatten().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
        names.sort();
        names
    }

    fn records(&self) -> Map<String, Value> {
        self.store.try_load_json(&self.store.bin_index_path()).unwrap()
    }

    /// The server stops during the new version and starts again (what it left is of another run).
    fn stop_and_start(&self, stop: Stop) {
        goes_wrong(&self.store.root, stop);
        let cut = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| self.put().map(|_| ())));
        assert!(cut.is_err(), "the server stopped");
        all_well(&self.store.root);
        let left = self.on_disk();
        assert_eq!(left.len(), 1, "a real stop leaves its part: {left:?}");
        let earlier = left[0].replace(BOOT.as_str(), "0123456789abcdef");
        assert!(left[0].starts_with(".purging-") && left[0].ends_with(".tmp") && earlier != left[0], "{left:?}");
        fs::rename(self.bin.join(&left[0]), self.bin.join(earlier)).unwrap();
        purge::unmark_under(&self.store.root);
    }

    /// A look at the Bin clears what was left (on a thread of its own).
    fn cleared_by_a_look(&self) {
        assert!(self.listed().is_empty(), "nothing that isn't whole is listed");
        let until = std::time::Instant::now() + std::time::Duration::from_secs(20);
        while !self.on_disk().is_empty() {
            assert!(std::time::Instant::now() < until, "still there: {:?}", self.on_disk());
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        assert!(whole(&self.film), "the file stays as it was");
    }

    fn goes_with_room(&self) {
        assert!(self.put().is_ok(), "it goes the next time");
        assert_eq!(fs::read(&self.film).unwrap(), b"newer");
        assert_eq!(self.listed(), ["film.bin"]);
        assert_eq!(self.on_disk(), ["film.bin"], "no hidden file is left");
        let kept = self.bin.join("film.bin");
        assert!(whole(&kept), "the earlier content, whole");
        assert_eq!(mtime(&fs::metadata(&kept).unwrap()).0 as i64, 1_600_000_000, "with its date");
        assert_eq!(self.records().len(), 1);
    }
}

fn refused_without_a_trace(stop: Stop, code: u16) {
    for extra in [false, true] {
        let l = lib(extra);
        goes_wrong(&l.store.root, stop);
        let refused = l.put();
        all_well(&l.store.root);
        let Err(e) = refused else { panic!("{stop:?}: it was taken") };
        assert_eq!(e.code, code, "{}", e.msg);
        assert!(e.msg.ends_with("in the Bin, so nothing was replaced."), "{}", e.msg);
        assert!(whole(&l.film), "the file stays as it was");
        assert!(l.on_disk().is_empty(), "{stop:?}: its room is given back: {:?}", l.on_disk());
        assert!(l.records().is_empty(), "{stop:?}: {:?}", l.records());
        assert!(l.listed().is_empty());
        l.goes_with_room();
    }
}

#[test]
fn a_copy_to_the_bin_on_a_full_disk_leaves_no_half_file() {
    refused_without_a_trace(Stop::Full, 507);
}

#[test]
fn a_copy_to_the_bin_refused_only_at_the_flush_is_not_taken_for_whole() {
    refused_without_a_trace(Stop::AtFlush, 507);
}

#[test]
fn a_copy_to_the_bin_that_gets_no_name_leaves_no_record() {
    refused_without_a_trace(Stop::NoName, 500);
}

#[test]
fn a_copy_to_the_bin_whose_record_has_no_room_is_taken_away() {
    let l = lib(false);
    reserve_tests::fill_up(&l.store, libc::ENOSPC, false);
    let refused = l.put();
    reserve_tests::room_again();
    assert!(refused.is_err());
    assert!(whole(&l.film) && l.on_disk().is_empty() && l.records().is_empty(), "{:?} {:?}", l.on_disk(), l.records());
    l.goes_with_room();
}

#[test]
fn a_copy_to_the_bin_cut_off_by_a_stop_leaves_no_half_file() {
    for extra in [false, true] {
        let l = lib(extra);
        l.stop_and_start(Stop::Killed);
        assert!(l.records().is_empty(), "no record before it is whole");
        l.cleared_by_a_look();
        l.goes_with_room();
    }
}

#[test]
fn a_stop_before_the_copy_has_its_name_leaves_nothing_for_long() {
    for extra in [false, true] {
        let l = lib(extra);
        l.stop_and_start(Stop::KilledBeforeName);
        let mut bins = l.records();
        assert_eq!(bins.len(), 1, "the record was written first");
        l.cleared_by_a_look();
        // The record goes some minutes later.
        bins["ann/film.bin"]["deleted"] = json!(now() as i64 - 400);
        l.store.save_json(&l.store.bin_index_path(), &Value::Object(bins)).unwrap();
        assert!(l.listed().is_empty());
        assert!(l.records().is_empty(), "{:?}", l.records());
        l.goes_with_room();
    }
}

#[tokio::test]
async fn a_new_version_without_room_for_the_earlier_one_is_refused_in_words() {
    use crate::tests::{owned, send};
    let (app, ip, boss) = owned().await;
    let made = send(&app, &ip, "POST", "/api/files?as_is=1&name=film.bin", &boss, &[], b"first".to_vec()).await;
    let id = made.json["id"].as_str().unwrap().to_string();
    let film = app.store.full(&app.store.path_of(&id).unwrap().unwrap());
    fill(&film);
    let uri = format!("/api/files/{id}");
    let put = || send(&app, &ip, "PUT", &uri, &boss, &[("if-match", "*")], b"newer".to_vec());

    goes_wrong(&app.store.root, Stop::Full);
    let refused = put().await;
    all_well(&app.store.root);
    assert_eq!(refused.status, 507, "{:?}", refused.json);
    assert_eq!(refused.json["error"], "There isn't enough space on the server to keep the earlier version in the Bin, so nothing was replaced.");
    assert!(whole(&film));
    let bin = send(&app, &ip, "GET", "/api/bin", &boss, &[], vec![]).await;
    assert_eq!((bin.status, &bin.json), (200, &json!([])), "nothing in the Bin");

    assert_eq!(put().await.status, 200);
    assert_eq!(fs::read(&film).unwrap(), b"newer");
    let bin = send(&app, &ip, "GET", "/api/bin", &boss, &[], vec![]).await;
    assert_eq!(bin.json.as_array().unwrap().len(), 1, "{:?}", bin.json);
}
