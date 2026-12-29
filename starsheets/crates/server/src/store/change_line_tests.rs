//! Card 693: a save doesn't wait for "Edited 14 cells", and what is worked out afterwards never
//! touches anything but that line.

use super::*;
use crate::tests::{owned, send};
use std::io::Write;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::SeqCst};
use std::sync::{Arc, Mutex, mpsc};
use std::time::Duration;

type Hook = Arc<dyn Fn() + Send + Sync>;

/// What runs just before two versions are compared, by the exact bytes of the newer one (tests run at once).
static BEFORE: Mutex<Vec<(Vec<u8>, Hook)>> = Mutex::new(Vec::new());

pub(super) fn comparing(new: &[u8]) {
    let hook = BEFORE.lock().unwrap_or_else(|e| e.into_inner()).iter().find(|(b, _)| b == new).map(|(_, h)| h.clone());
    if let Some(hook) = hook {
        hook();
    }
}

fn before_comparing(new: &[u8], hook: impl Fn() + Send + Sync + 'static) {
    BEFORE.lock().unwrap_or_else(|e| e.into_inner()).push((new.to_vec(), Arc::new(hook)));
}

/// A document with these paragraphs; `mark` makes its bytes this test's own.
fn doc(mark: &str, paragraphs: &[&str]) -> Vec<u8> {
    let mut w = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    w.start_file("word/document.xml", zip::write::SimpleFileOptions::default()).unwrap();
    let ps: String = [mark].iter().chain(paragraphs).map(|p| format!("<p><t>{p}</t></p>")).collect();
    w.write_all(format!("<document><body>{ps}</body></document>").as_bytes()).unwrap();
    // Written by our Docs: a file from outside gets a name at its first save, and is never thinned out.
    w.start_file("docProps/app.xml", zip::write::SimpleFileOptions::default()).unwrap();
    w.write_all(b"<Properties><Application>WordCraft</Application></Properties>").unwrap();
    w.finish().unwrap().into_inner()
}

struct Fixture {
    store: Arc<Store>,
    file: PathBuf,
    id: String,
    mark: String,
}

impl Fixture {
    fn new(mark: &str, keep: usize) -> Fixture {
        let dir = crate::testapp::temp_folder(&format!("starsheets-{mark}"));
        fs::create_dir_all(&dir).unwrap();
        let file = dir.join("Letter.docx");
        fs::write(&file, doc(mark, &[])).unwrap();
        let store = Arc::new(Store { root: dir, keep, spaces: false });
        let id = store.synced_index().unwrap().keys().next().unwrap().clone();
        Fixture { store, file, id, mark: mark.into() }
    }
    /// Keeps what is there and puts a document with these paragraphs in its place.
    fn save(&self, paragraphs: &[&str]) {
        self.store.keep_version(&self.id, &self.file).unwrap();
        fs::write(&self.file, doc(&self.mark, paragraphs)).unwrap();
    }
    fn folder(&self) -> PathBuf {
        self.store.versions().join(&self.id)
    }
    fn meta(&self) -> Map<String, Value> {
        self.store.load_json(&self.folder().join(VERSIONS_META))
    }
    /// The lines, newest version first.
    fn lines(&self) -> Vec<String> {
        self.store.version_list(&self.id).unwrap().iter().map(|v| v["summary"].as_str().unwrap().to_string()).collect()
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.store.root);
    }
}

/// Through the real route: while one file's versions are being compared, somebody saves another file.
#[tokio::test(flavor = "multi_thread")]
async fn another_file_is_saved_while_two_versions_are_compared() {
    let (app, ip, boss) = owned().await;
    let mut made = Vec::new();
    for name in ["Big.docx", "Small.docx"] {
        let g = send(&app, &ip, "POST", &format!("/api/files?name={name}"), &boss, &[], doc(name, &[])).await;
        assert_eq!(g.status, 201, "{:?}", g.json);
        made.push((g.json["id"].as_str().unwrap().to_string(), g.json["version"].as_str().unwrap().to_string()));
    }
    let put = |id: String, version: String, body: Vec<u8>| {
        let (app, ip, boss) = (app.clone(), ip.clone(), boss.clone());
        async move { send(&app, &ip, "PUT", &format!("/api/files/{id}"), &boss, &[("if-match", &version)], body).await }
    };
    let (big, v) = made[0].clone();
    let second = doc("Big.docx", &["two, only in a_save_does_not_wait"]);
    let g = put(big.clone(), v, second.clone()).await;
    assert_eq!(g.status, 200, "{:?}", g.json);
    let v = g.json["version"].as_str().unwrap().to_string();

    // The comparison of `second` with what was before it stands still until `go`.
    let (arrived, is_there) = mpsc::channel::<()>();
    let (go, wait) = mpsc::channel::<()>();
    let (arrived, wait) = (Mutex::new(arrived), Mutex::new(wait));
    before_comparing(&second, move || {
        let _ = arrived.lock().unwrap().send(());
        let _ = wait.lock().unwrap().recv_timeout(Duration::from_secs(60));
    });
    let stop = Arc::new(AtomicBool::new(false));
    let worker = std::thread::spawn({
        let (app, stop) = (app.clone(), stop.clone());
        move || {
            while !stop.load(SeqCst) {
                change_line::work_off(&app.store);
                std::thread::sleep(Duration::from_millis(5));
            }
        }
    });
    let saving = tokio::spawn(put(big.clone(), v, doc("Big.docx", &["three"])));
    tokio::task::spawn_blocking(move || is_there.recv_timeout(Duration::from_secs(30))).await.unwrap().expect("nothing was compared");
    let (small, v) = made[1].clone();
    let other = tokio::time::timeout(Duration::from_secs(20), put(small, v, doc("Small.docx", &["mine"]))).await;
    go.send(()).unwrap();
    let saved = saving.await.unwrap();
    stop.store(true, SeqCst);
    worker.join().unwrap();
    assert_eq!(other.expect("somebody else's save waited for the comparison").status, 200);
    assert_eq!(saved.status, 200, "{:?}", saved.json);
    let h = send(&app, &ip, "GET", &format!("/api/files/{big}/history"), &boss, &[], vec![]).await;
    assert_eq!(h.json["versions"][0]["summary"], "Changed 1 paragraph", "the line comes afterwards: {:?}", h.json);
}

/// A version thinned out, or a whole history deleted, while it is compared: nothing of it comes back.
#[test]
fn a_version_removed_meanwhile_is_skipped() {
    let f = Fixture::new("cl-removed", 3);
    f.save(&["one"]);
    f.save(&["one", "two"]);
    let newest = f.store.newest_kept(&f.id);
    let ran = Arc::new(AtomicUsize::new(0));
    before_comparing(&doc(&f.mark, &["one"]), {
        let (folder, newest, ran) = (f.folder(), newest.clone(), ran.clone());
        let store = f.store.clone();
        move || {
            ran.fetch_add(1, SeqCst);
            fs::remove_file(folder.join(&newest)).unwrap();
            let at = folder.join(VERSIONS_META);
            let mut meta = store.load_json(&at);
            meta.remove(&newest);
            store.save_json(&at, &Value::Object(meta)).unwrap();
        }
    });
    change_line::work_off(&f.store);
    assert_eq!(ran.load(SeqCst), 1, "it was removed during the comparison");
    assert!(!f.meta().contains_key(&newest), "{:?}", f.meta());
    assert_eq!(f.lines(), [""], "the version before it is untouched");

    f.save(&["one", "two", "three"]);
    before_comparing(&doc(&f.mark, &["one", "two"]), {
        let (folder, ran) = (f.folder(), ran.clone());
        move || {
            ran.fetch_add(1, SeqCst);
            fs::remove_dir_all(&folder).unwrap();
        }
    });
    change_line::work_off(&f.store);
    assert_eq!(ran.load(SeqCst), 2);
    assert!(!f.folder().exists(), "a deleted history came back");
}

/// What was waiting is gone after a restart: every version, its number and the next saves are as always.
#[test]
fn a_restart_loses_only_the_line() {
    let f = Fixture::new("cl-restart", 5);
    f.save(&["one"]);
    f.save(&["one", "two"]);
    change_line::forget(&f.store);
    let again = Store { root: f.store.root.clone(), keep: 5, spaces: false };
    change_line::work_off(&again);
    let list = again.version_list(&f.id).unwrap();
    assert_eq!(list.iter().map(|v| v["number"].as_u64()).collect::<Vec<_>>(), [Some(2), Some(1)], "{list:?}");
    assert_eq!(f.lines(), ["", ""], "only the line is missing");
    assert_eq!(fs::read(f.folder().join(list[0]["v"].as_str().unwrap())).unwrap(), doc(&f.mark, &["one"]));
    assert_eq!(fs::read(&f.file).unwrap(), doc(&f.mark, &["one", "two"]));
    f.save(&["one", "two", "three"]);
    change_line::work_off(&again);
    assert_eq!(f.lines(), ["Changed 1 paragraph", "", ""]);
}

/// A name given while the versions are compared stays, with the line beside it.
#[test]
fn a_name_given_meanwhile_is_kept() {
    let f = Fixture::new("cl-named", 5);
    f.save(&["one"]);
    f.save(&["one", "two"]);
    let newest = f.store.newest_kept(&f.id);
    before_comparing(&doc(&f.mark, &["one"]), {
        let (store, id, newest) = (f.store.clone(), f.id.clone(), newest.clone());
        move || store.name_version(&id, &newest, "For the bank").unwrap_or_else(|_| panic!("not named"))
    });
    change_line::work_off(&f.store);
    let e = f.meta()[&newest].clone();
    assert_eq!((&e["name"], &e["summary"]), (&json!("For the bank"), &json!("Changed 1 paragraph")), "{e}");
}

/// The save that thins out the very version it is compared with (two of one hour, days ago) has its line all the same.
#[test]
fn the_version_before_it_may_be_thinned_by_the_same_save() {
    let f = Fixture::new("cl-thinned", 5);
    let then = (now() as i64 - 3 * DAY).div_euclid(3600) * 3600;
    let aged = |secs: i64| {
        fs::File::options().write(true).open(&f.file).unwrap().set_modified(UNIX_EPOCH + Duration::from_secs((then + secs) as u64)).unwrap()
    };
    aged(60);
    f.save(&["one"]);
    aged(120);
    f.save(&["one", "two"]);
    change_line::work_off(&f.store);
    assert_eq!(f.lines(), ["Changed 1 paragraph"], "one version is left of that hour, with its line");
}

/// Names that can't be read are not written over: every version stays held by the next save, as without the line.
#[test]
fn damaged_names_are_left_as_they_are() {
    let f = Fixture::new("cl-damaged", 5);
    f.save(&["one"]);
    f.save(&["one", "two"]);
    let at = f.folder().join(VERSIONS_META);
    fs::write(&at, b"{\"next\": 3, ").unwrap();
    change_line::work_off(&f.store);
    assert_eq!(fs::read(&at).unwrap(), b"{\"next\": 3, ");
}

/// A file whose comparison goes wrong costs its own line, not those of the files after it.
#[test]
fn a_comparison_that_fails_stops_nobody() {
    let f = Fixture::new("cl-fails", 5);
    f.save(&["one"]);
    f.save(&["one", "two"]);
    f.save(&["one", "two", "three"]);
    before_comparing(&doc(&f.mark, &["one"]), || panic!("as a file nobody foresaw"));
    change_line::work_off(&f.store);
    assert_eq!(f.lines(), ["Changed 1 paragraph", "", ""]);
}
