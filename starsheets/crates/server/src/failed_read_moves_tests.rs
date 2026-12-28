//! Card 514, second round: a change of folders, the Bin or an account is refused BEFORE anything
//! on the disk has changed, or taken back whole. Every read of each records file fails once in
//! turn, and every records file in turn can't be written half way.

use serde_json::{Map, Value, json};
use std::collections::BTreeMap;
use std::path::Path;

use super::*;
use crate::tests::{Got, cookie_of, owned, post, send};

const RECORDS: [&str; 7] = ["index.json", "folders.json", "bin.json", "sharing.json", "publiclinks.json", "users.json", "devices.json"];

/// Each file and folder with its bytes, and each records file.
pub(crate) type Picture = (BTreeMap<String, Vec<u8>>, Vec<Map<String, Value>>);

pub(crate) struct W {
    pub(crate) app: Shared,
    pub(crate) ip: String,
    pub(crate) boss: String,
    ann: String,
    /// ann/Trip and ann/Trip/a.csv, both shared with bea.
    folder: String,
    pub(crate) file: String,
}

impl W {
    pub(crate) fn record(&self, name: &str) -> Map<String, Value> {
        crate::lockstat::as_request(|| self.app.store.load_json(&self.app.store.meta().join(name)))
    }
    /// The next reads come from the disk, not from the copy kept in memory.
    pub(crate) fn arm(&self, name: &str, n: usize) {
        let path = self.app.store.meta().join(name);
        crate::store::forget_kept(&path);
        crate::store::fail_read_anywhere(&path, n);
    }
    pub(crate) fn fired(&self, name: &str) -> bool {
        crate::store::end_fail_anywhere(&self.app.store.meta().join(name))
    }
    /// No write of this records file works until [`Self::unblock`].
    pub(crate) fn block(&self, name: &str) {
        std::fs::create_dir_all(self.app.store.meta().join(format!("{name}.tmp/x"))).unwrap();
    }
    pub(crate) fn unblock(&self, name: &str) {
        let _ = std::fs::remove_dir_all(self.app.store.meta().join(format!("{name}.tmp")));
    }
    /// Everything people have on the disk, and every record of it.
    pub(crate) fn picture(&self) -> Picture {
        fn walk(root: &Path, dir: &Path, meta: &Path, out: &mut BTreeMap<String, Vec<u8>>) {
            for e in std::fs::read_dir(dir).unwrap().flatten() {
                let p = e.path();
                if p == meta {
                    continue;
                }
                let name = p.strip_prefix(root).unwrap().to_string_lossy().into_owned();
                if p.is_dir() {
                    out.insert(name, b"folder".to_vec());
                    walk(root, &p, meta, out);
                } else {
                    out.insert(name, std::fs::read(&p).unwrap());
                }
            }
        }
        let (s, mut disk) = (&self.app.store, BTreeMap::new());
        walk(&s.root, &s.root, &s.meta(), &mut disk);
        (disk, RECORDS.iter().map(|r| self.record(r)).collect())
    }
    pub(crate) async fn call(&self, method: &str, path: &str, who: &str) -> Got {
        send(&self.app, &self.ip, method, path, who, &[], vec![]).await
    }
    fn at(&self) -> (String, String) {
        let of = |name: &str, id: &str| self.record(name).get(id).and_then(Value::as_str).unwrap_or("gone").to_string();
        (of("folders.json", &self.folder), of("index.json", &self.file))
    }
    /// The item is at `to` with its own ids and shares.
    pub(crate) fn landed(&self, to: &str) {
        let file = if to.ends_with(".csv") { to.to_string() } else { format!("{to}/a.csv") };
        assert_eq!(std::fs::read(self.app.store.full(&file)).unwrap_or_default(), b"a\n", "{file} is there");
        let (folder, at) = self.at();
        assert_eq!(at, file, "the file kept its id");
        assert!(to.ends_with(".csv") || folder == to, "the folder kept its id: {folder}, not {to}");
        let shares = self.record("sharing.json");
        assert!(shares["files"].get(&self.file).is_some() && shares["folders"].get(&self.folder).is_some(), "still shared: {shares:?}");
    }
}

pub(crate) fn enc(path: &str) -> String {
    path.replace('/', "%2F").replace('+', "%2B").replace(' ', "%20")
}

pub(crate) fn ok(g: &Got, what: &str) {
    assert!(g.status < 300, "{what}: {} {}", g.status, g.json);
}

pub(crate) async fn world() -> W {
    let (app, ip, boss) = owned().await;
    for who in ["ann", "bea"] {
        ok(&post(&app, &ip, "/api/users", &boss, json!({"username": who, "name": who, "password": "longpassword"})).await, "account");
    }
    let ann = cookie_of(&post(&app, &ip, "/api/login", "", json!({"username": "ann", "password": "longpassword"})).await);
    let mut w = W { app, ip, boss, ann, folder: String::new(), file: String::new() };
    for name in ["Trip", "A", "B"] {
        ok(&w.call("POST", &format!("/api/folders?path=ann&name={name}"), &w.ann).await, "folder");
    }
    let r = send(&w.app, &w.ip, "POST", "/api/files?name=a.csv&as_is=1&folder=ann%2FTrip", &w.ann, &[], b"a\n".to_vec()).await;
    w.file = r.json["id"].as_str().unwrap().to_string();
    w.folder = w.record("folders.json").iter().find(|(_, p)| *p == "ann/Trip").unwrap().0.clone();
    let bea = json!({"people": {"bea": "view"}});
    ok(&post(&w.app, &w.ip, &format!("/api/files/{}/sharing", w.file), &w.ann, bea.clone()).await, "share");
    ok(&post(&w.app, &w.ip, "/api/folders/sharing?path=ann%2FTrip", &w.ann, bea).await, "share");
    w
}

/// `plan(n)` makes the change ready and says (what to send, where it lands). With each read of
/// `reads` failing once, and with each file of `writes` not writable: refused = everything as it
/// was and the next try works; done = it landed with its ids and shares.
async fn all_or_nothing(w: &W, reads: &[&str], writes: &[&str], plan: impl AsyncFn(usize) -> (String, String)) {
    let mut round = 0;
    for name in reads {
        for n in 0.. {
            assert!(n < 60, "more than 60 reads of {name}");
            let (call, to) = plan(round).await;
            round += 1;
            let before = w.picture();
            w.arm(name, n);
            let got = w.call("POST", &call, &w.ann).await;
            let fired = w.fired(name);
            if got.status >= 300 {
                assert!(fired, "no read failed, yet {call}: {} {}", got.status, got.json);
                assert!(w.picture() == before, "{call}: read {n} of {name} failed, refused ({}), but something changed: {:?}", got.json, w.at());
                assert!(!got.json.to_string().contains(".json"), "plain words: {}", got.json);
                ok(&w.call("POST", &call, &w.ann).await, "the next try");
            }
            w.landed(&to);
            if !fired {
                assert!(n > 0, "{call} never reads {name}");
                break;
            }
        }
    }
    for name in writes {
        let (call, to) = plan(round).await;
        round += 1;
        let before = w.picture();
        w.block(name);
        let got = w.call("POST", &call, &w.ann).await;
        w.unblock(name);
        assert!(got.status >= 300, "{call}: {name} couldn't be written, yet {}", got.json);
        // The way back writes the ids again: that failed too, and the person is told.
        assert!(*name == "bin.json" || got.json.to_string().contains("Check who it is shared with"), "{name}: {}", got.json);
        assert!(w.picture() == before, "{call}: {name} not written, refused, but something changed: {:?}", w.at());
        ok(&w.call("POST", &call, &w.ann).await, "the next try");
        w.landed(&to);
    }
}

#[tokio::test]
async fn a_folder_rename_is_whole_or_refused() {
    let w = world().await;
    all_or_nothing(&w, &["folders.json", "index.json"], &["index.json", "folders.json"], async |n| {
        (format!("/api/folders/rename?path={}&name=T{n}", enc(&w.at().0)), format!("ann/T{n}"))
    })
    .await;
}

#[tokio::test]
async fn a_folder_move_is_whole_or_refused() {
    let w = world().await;
    let plan = async |_: usize| {
        let to = if w.at().0 == "ann/A/Trip" { "ann/B" } else { "ann/A" };
        (format!("/api/folders/move?path={}&to={}", enc(&w.at().0), enc(to)), format!("{to}/Trip"))
    };
    all_or_nothing(&w, &["folders.json", "index.json"], &["index.json", "folders.json"], &plan).await;
    // Every look reads the disk: the ids the move starts from are what the failed read gave.
    let _unkept = crate::failed_read_drive_tests::Unkept::new(&w);
    all_or_nothing(&w, &["folders.json", "index.json"], &[], &plan).await;
}

#[tokio::test]
async fn a_file_rename_or_move_is_whole_or_refused() {
    let w = world().await;
    all_or_nothing(&w, &["index.json"], &["index.json"], async |n| {
        let was = w.at().1;
        (format!("/api/files/{}/rename?name=f{n}.csv", w.file), format!("{}/f{n}.csv", was.rsplit_once('/').unwrap().0))
    })
    .await;
    all_or_nothing(&w, &["index.json"], &["index.json"], async |n| {
        let (to, was) = (["ann/A", "ann/B"][n % 2], w.at().1);
        (format!("/api/files/{}/move?folder={}", w.file, enc(to)), format!("{to}/{}", was.rsplit_once('/').unwrap().1))
    })
    .await;
}

/// Into a shared drive the shares and links end: all of that, or none of it.
#[tokio::test]
async fn a_move_into_a_shared_drive_is_whole_or_refused() {
    let w = world().await;
    let made = post(&w.app, &w.ip, "/api/drives", &w.ann, json!({"name": "Team"})).await;
    ok(&made, "drive");
    let drive = format!("+{}", made.json["id"].as_str().unwrap());
    let link = json!({"public": {"on": true}});
    ok(&post(&w.app, &w.ip, &format!("/api/files/{}/sharing", w.file), &w.ann, link).await, "public link");
    let folder = format!("/api/folders/move?path=ann%2FTrip&to={}", enc(&drive));
    let file = format!("/api/files/{}/move?folder={}", w.file, enc(&drive));
    for call in [&file, &folder] {
        // The list gives the new drive's own folder its id (any walk does).
        ok(&w.call("GET", "/api/files", &w.ann).await, "list");
        let before = w.picture();
        for name in ["index.json", "sharing.json", "publiclinks.json"] {
            w.block(name);
            let got = w.call("POST", call, &w.ann).await;
            w.unblock(name);
            assert!(got.status >= 300, "{name} can't be written: {}", got.json);
            assert!(w.picture() == before, "{call}: {name} not written, refused ({}): {:?} -> {:?}", got.json, before.1, w.picture().1);
        }
    }
    ok(&w.call("POST", &folder, &w.ann).await, "the next try");
    assert_eq!(w.at().1, format!("{drive}/Trip/a.csv"));
    assert!(w.record("sharing.json")["files"].get(&w.file).is_none() && w.record("publiclinks.json").is_empty(), "the shares ended");
}

/// The one name in ann's Bin.
fn binned(w: &W) -> String {
    w.record("bin.json").keys().next().unwrap().split_once('/').unwrap().1.to_string()
}

#[tokio::test]
async fn putting_back_from_the_bin_is_whole_or_refused() {
    let w = world().await;
    let files = ["bin.json", "index.json", "folders.json"];
    all_or_nothing(&w, &files, &["index.json", "folders.json", "bin.json"], async |_| {
        ok(&w.call("DELETE", "/api/folders?path=ann%2FTrip", &w.ann).await, "to the Bin");
        (format!("/api/bin/restore?name={}", enc(&binned(&w))), "ann/Trip".into())
    })
    .await;
    // A single picture with its edits beside it.
    let full = |p: &str| w.app.store.full(p);
    std::fs::write(full("ann/Trip/a.csv.xmp"), b"edits").unwrap();
    all_or_nothing(&w, &[], &["index.json", "bin.json"], async |_| {
        ok(&w.call("DELETE", &format!("/api/files/{}", w.file), &w.ann).await, "to the Bin");
        assert!(!full("ann/Trip/a.csv.xmp").exists(), "set-up: the edits went along");
        (format!("/api/bin/restore?name={}", enc(&binned(&w))), "ann/Trip/a.csv".into())
    })
    .await;
    assert_eq!(std::fs::read(full("ann/Trip/a.csv.xmp")).unwrap(), b"edits");
    // Two at once: one whose save failed keeps its Bin record when the next one is saved.
    let bin = async |name: String| {
        let r = send(&w.app, &w.ip, "POST", &format!("/api/files?name={name}&as_is=1&folder=ann"), &w.ann, &[], b"b\n".to_vec()).await;
        ok(&w.call("DELETE", &format!("/api/files/{}", r.json["id"].as_str().unwrap()), &w.ann).await, "to the Bin");
        name
    };
    for k in 0..4 {
        bin(format!("stays{k}.csv")).await;
    }
    let mut only_second = 0;
    for n in 0.. {
        assert!(n < 60, "more than 60 reads of bin.json");
        let names = [bin(format!("x{n}.csv")).await, bin(format!("y{n}.csv")).await];
        let before = w.record("bin.json");
        // A look that failed earlier: the next save reads the file first, and that read can fail.
        w.arm("bin.json", 0);
        w.call("GET", "/api/bin", &w.ann).await;
        assert!(w.fired("bin.json"), "set-up");
        w.arm("bin.json", n);
        let got = post(&w.app, &w.ip, "/api/bin/batch", &w.ann, json!({"op": "restore", "names": names})).await;
        let fired = w.fired("bin.json");
        let after = w.record("bin.json");
        let done = [0, 1].map(|k| got.status < 300 && got.json["results"][k]["ok"] == true);
        for (name, done) in names.iter().zip(done) {
            let key = format!("ann/{name}");
            assert!(before.contains_key(&key), "set-up: {before:?}");
            assert_eq!(after.get(&key), before.get(&key).filter(|_| !done), "read {n}: {name} back: {done}, {}", got.json);
            assert_eq!(full(&key).is_file(), done, "read {n}: {name}");
        }
        only_second += usize::from(done == [false, true]);
        if !fired {
            assert!(done == [true, true] && only_second > 0, "{}", got.json);
            break;
        }
    }
}

/// A move of many files runs as a job after the answer: it ends, and no file loses its id.
#[tokio::test]
async fn a_batch_move_never_stays_running_or_loses_ids() {
    let w = world().await;
    let mut round = 0;
    for name in ["index.json", "batches.json"] {
        for n in 0..60 {
            let to = ["ann/A", "ann/B"][round % 2];
            round += 1;
            w.arm(name, n);
            let got = post(&w.app, &w.ip, "/api/files/batch", &w.ann, json!({"op": "move", "folder": to, "ids": [w.file]})).await;
            if got.status < 300 {
                let job = got.json["job"].as_str().unwrap().to_string();
                let mut state = json!("running");
                for _ in 0..400 {
                    let s = w.call("GET", &format!("/api/files/batch/{job}"), &w.ann).await;
                    state = s.json["state"].clone();
                    if s.status == 200 && state != "running" {
                        break;
                    }
                    tokio::time::sleep(std::time::Duration::from_millis(25)).await;
                }
                assert_ne!(state, "running", "read {n} of {name} failed: the job never ends");
            }
            let fired = w.fired(name);
            let at = w.at().1;
            assert!(w.app.store.full(&at).is_file(), "read {n} of {name} failed: the id points at {at}, where no file is");
            if !fired {
                assert_eq!(at, format!("{to}/a.csv"));
                break;
            }
        }
    }
}

/// An account with a file, a share given and one got, and something in the Bin.
pub(crate) async fn person(w: &W, name: &str) -> String {
    ok(&post(&w.app, &w.ip, "/api/users", &w.boss, json!({"username": name, "name": name, "password": "longpassword"})).await, "account");
    let me = format!("starsheets_session={}", auth::new_session(&w.app.store, name).unwrap());
    let mut ids = Vec::new();
    for f in ["keep.csv", "gone.csv"] {
        let r = send(&w.app, &w.ip, "POST", &format!("/api/files?name={f}&as_is=1&folder={name}"), &me, &[], b"p\n".to_vec()).await;
        ok(&r, &format!("{name} uploads"));
        ids.push(r.json["id"].as_str().unwrap().to_string());
    }
    ok(&w.call("DELETE", &format!("/api/files/{}", ids[1]), &me).await, "to the Bin");
    ok(&post(&w.app, &w.ip, &format!("/api/files/{}/sharing", ids[0]), &me, json!({"people": {"bea": "view"}})).await, "share");
    ok(&post(&w.app, &w.ip, &format!("/api/files/{}/sharing", w.file), &w.ann, json!({"people": {(name): "view"}})).await, "share");
    ids.remove(0)
}

pub(crate) fn has_account(w: &W, name: &str) -> bool {
    w.record("users.json")["users"].as_array().unwrap().iter().any(|u| u["username"] == name)
}

/// The removal is finished: their file went to the owner with its id, and no share names them.
pub(crate) fn removed(w: &W, name: &str, file: &str) {
    assert!(!has_account(w, name));
    assert!(!w.app.store.full(name).join("keep.csv").exists(), "{name}'s folder went");
    let index = w.record("index.json");
    let at = index[file].as_str().unwrap();
    assert!(at.starts_with("boss/Removed") && w.app.store.full(at).is_file(), "{at}");
    let shares = w.record("sharing.json");
    assert!(shares["files"].get(file).is_some(), "what they shared stays shared");
    assert!(!Value::Object(shares).to_string().contains(&format!("\"{name}\"")), "{name} is still named in the shares");
    assert!(!w.record("bin.json").keys().any(|k| k.starts_with(&format!("{name}/"))), "their Bin records went");
}

/// Unreadable before the first change = refused, nothing changed. A read that fails later (the
/// account is gone then) is said, and nobody else's records go.
#[tokio::test]
async fn removing_an_account_is_refused_before_anything_changes() {
    let w = world().await;
    let anns = |w: &W| w.record("sharing.json")["folders"][&w.folder].clone();
    for (f, name) in
        ["sharing.json", "index.json", "folders.json", "bin.json", "publiclinks.json", "sessions.json", "devices.json"].iter().enumerate()
    {
        let mut refused = 0;
        for n in 0.. {
            assert!(n < 60, "more than 60 reads of {name}");
            let who = format!("p{f}-{n}");
            let file = person(&w, &who).await;
            let before = w.picture();
            let call = format!("/api/users?username={who}");
            w.arm(name, n);
            let got = w.call("DELETE", &call, &w.boss).await;
            let fired = w.fired(name);
            if got.status < 300 {
                removed(&w, &who, &file);
            } else if has_account(&w, &who) {
                refused += 1;
                assert!(w.picture() == before, "read {n} of {name}: refused, but something changed");
                ok(&w.call("DELETE", &call, &w.boss).await, "the next try");
                removed(&w, &who, &file);
            } else {
                assert!(got.json.to_string().contains("The account is removed, but"), "{}", got.json);
            }
            assert!(anns(&w) == before.1[3]["folders"][&w.folder] && w.app.store.full(&w.at().1).is_file(), "ann keeps hers");
            if !fired {
                assert!(refused > 0, "{name} is read");
                break;
            }
        }
    }
}

#[tokio::test]
async fn a_new_password_says_so_when_desktop_apps_stay_signed_in() {
    let w = world().await;
    let anns = || w.record("devices.json")["devices"].as_object().unwrap().values().filter(|d| d["user"] == "ann").count();
    let set = async || post(&w.app, &w.ip, "/api/users/password", &w.boss, json!({"username": "ann", "password": "longpassword"})).await;
    let mut told = 0;
    for n in 0..60 {
        crate::devices::new_token(&w.app.store, "ann", "Laptop", false).unwrap();
        w.arm("devices.json", n);
        let got = set().await;
        let fired = w.fired("devices.json");
        if got.status < 300 {
            assert_eq!(anns(), 0, "read {n} failed: said done with a desktop app still signed in");
        } else {
            assert!(fired && got.json.to_string().contains("signed out"), "{}", got.json);
            told += 1;
            ok(&set().await, "once more");
            assert_eq!(anns(), 0);
        }
        if !fired {
            assert!(told > 0);
            break;
        }
    }
    crate::devices::new_token(&w.app.store, "ann", "Laptop", false).unwrap();
    w.block("devices.json");
    let got = set().await;
    w.unblock("devices.json");
    assert!(got.status >= 300 && anns() == 1, "{}", got.json);
}
