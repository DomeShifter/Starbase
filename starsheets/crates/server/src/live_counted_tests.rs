//! Card 364: an open spreadsheet looks at its file all the time. Only what it changes, or finds changed, drops
//! the kept lists of Drive (listcache.rs). The count is one per process, so each test runs in one of its own.
use super::*;
use crate::listcache;
use crate::live_drives_tests::{open, upload};
use crate::testapp::alone;
use crate::tests::{owned, post, send};

struct Desk {
    app: Shared,
    ip: String,
    boss: String,
    file: String,
    full: std::path::PathBuf,
}

impl Desk {
    async fn new() -> Desk {
        let (app, ip, boss) = owned().await;
        let file = upload(&app, &ip, &boss, "boss", "Plan.csv").await;
        let full = app.store.full("boss/Plan.csv");
        Desk { app, ip, boss, file, full }
    }

    fn open(&self) -> Tab {
        open(&self.app, "boss", &self.file, "t1")
    }

    /// Name and size of every file in the list of Drive, as the next request for it gets them.
    async fn list(&self) -> Vec<(String, u64)> {
        let g = send(&self.app, &self.ip, "GET", "/api/files", &self.boss, &[], vec![]).await;
        assert_eq!(g.status, 200, "{}", g.json);
        g.json["files"].as_array().unwrap().iter().map(|f| (f["name"].as_str().unwrap().to_string(), f["size"].as_u64().unwrap())).collect()
    }

    fn list_is_kept(&self) -> bool {
        let key = listcache::key(&self.app.store.root, "boss", "GET", &["files".to_string()], &HashMap::new()).unwrap();
        listcache::get(&key).is_some()
    }

    fn size(&self) -> u64 {
        std::fs::metadata(&self.full).unwrap().len()
    }

    /// The room looks for its file, at its contents and at who may have it, a few times each.
    fn rounds(&self) {
        let checks = || PLACE_TEST.lock().unwrap().get(&self.file).map_or(0, |t| t.0);
        let until = checks() + 3;
        wait_until(|| checks() >= until);
        assert!(checks() >= until, "the room looks no more");
    }
}

fn types(d: &Desk, t: &mut Tab, words: &str) {
    edit(&d.app, &d.file, t, "cell.set", json!({"cell": "C1", "input": words}));
    take_applied(t);
}

/// Waits for a message of the room that `is` one of these.
fn hears(t: &mut Tab, is: impl Fn(&ToClient) -> bool) {
    while !is(&next(t)) {}
}

/// From another thread, over and over: the count first, then whether it is `done`. Gives the last count at which it
/// was not: a list begun then may lack it, so by the end the count must be a later one.
fn last_count_without(done: impl Fn() -> bool + Send + 'static) -> std::thread::JoinHandle<u64> {
    let (up, ready) = std::sync::mpsc::channel();
    let watch = std::thread::spawn(move || {
        let end = Instant::now() + Duration::from_secs(120);
        let mut last = listcache::start();
        up.send(()).unwrap();
        while Instant::now() < end {
            let count = listcache::start();
            if done() {
                return last;
            }
            last = count;
        }
        panic!("it was never done");
    });
    ready.recv().unwrap();
    watch
}

#[tokio::test]
async fn an_open_file_nobody_changes_keeps_the_lists() {
    if !alone(module_path!(), "an_open_file_nobody_changes_keeps_the_lists") {
        return;
    }
    let d = Desk::new().await;
    let mut t = d.open();
    d.rounds();
    let count = listcache::start();
    d.rounds();
    assert_eq!(listcache::start(), count, "only looked at");
    // Nor after a save of its own, which it has counted.
    types(&d, &mut t, "typed");
    hears(&mut t, |m| matches!(m, ToClient::Saved { .. }));
    // A list is kept for seconds only: on a slow machine once more.
    for _ in 0..20 {
        let (began, count) = (Instant::now(), listcache::start());
        d.list().await;
        d.rounds();
        let kept = d.list_is_kept();
        assert_eq!(listcache::start(), count, "only looked at, after a save");
        if began.elapsed() < Duration::from_secs(4) {
            assert!(kept, "the list was thrown away");
            return;
        }
    }
    panic!("three looks never took less than 4 s");
}

#[tokio::test]
async fn a_save_of_the_room_is_in_the_very_next_list() {
    if !alone(module_path!(), "a_save_of_the_room_is_in_the_very_next_list") {
        return;
    }
    let d = Desk::new().await;
    let mut t = d.open();
    d.rounds();
    let before = d.size();
    types(&d, &mut t, "typed in the room");
    assert!(d.list().await.contains(&("Plan.csv".into(), before)));
    let full = d.full.clone();
    let without = last_count_without(move || std::fs::read_to_string(&full).is_ok_and(|s| s.contains("typed in the room")));
    hears(&mut t, |m| matches!(m, ToClient::Saved { .. }));
    let now = listcache::start();
    assert!(now > without.join().unwrap(), "a list begun just before the write would stay");
    assert_ne!(d.size(), before);
    assert!(d.list().await.contains(&("Plan.csv".into(), d.size())));
}

#[tokio::test]
async fn a_change_from_outside_is_in_the_next_list_once_the_room_shows_it() {
    if !alone(module_path!(), "a_change_from_outside_is_in_the_next_list_once_the_room_shows_it") {
        return;
    }
    let d = Desk::new().await;
    let mut t = d.open();
    // The third is as the first was: also then it is news.
    for text in ["a,1\nfrom outside,2\n", "a,1\nfrom outside,2\nand more,3\n", "a,1\nfrom outside,2\n"] {
        d.rounds();
        d.list().await;
        std::fs::write(&d.full, text).unwrap();
        hears(&mut t, |m| matches!(m, ToClient::Reset { .. }));
        assert!(d.list().await.contains(&("Plan.csv".into(), text.len() as u64)), "{text}");
    }
    // Moved away by hand.
    d.list().await;
    std::fs::rename(&d.full, d.app.store.full("boss/Other.csv")).unwrap();
    hears(&mut t, |m| matches!(m, ToClient::Moved { .. }));
    let names: Vec<String> = d.list().await.into_iter().map(|(name, _)| name).collect();
    assert_eq!(names, ["Other.csv"]);
}

/// While a folder can't be read no id is dropped, so nothing is saved when a file is gone, or there again.
#[tokio::test]
async fn a_file_gone_and_back_is_news_also_while_a_folder_cannot_be_read() {
    if !alone(module_path!(), "a_file_gone_and_back_is_news_also_while_a_folder_cannot_be_read") {
        return;
    }
    let d = Desk::new().await;
    // Folders in folders until their place is longer than the system takes (4096), put together from two halves.
    let (name, top) = ("d".repeat(200), d.app.store.full("boss"));
    let half = |first: &str| (0..11).fold(top.join(first), |p, _| p.join(&name));
    std::fs::create_dir_all(half("Deep")).unwrap();
    std::fs::create_dir_all(half("Low")).unwrap();
    std::fs::rename(top.join("Low"), half("Deep").join("Low")).unwrap();
    assert!(!d.app.store.walk_checked().2, "every folder could be read");
    let mut t = d.open();
    d.rounds();
    for (from, to, gone) in [("Plan.csv", ".away", true), (".away", "Plan.csv", false)] {
        d.list().await;
        let (count, ids) = (listcache::start(), d.app.store.ids_gen());
        std::fs::rename(top.join(from), top.join(to)).unwrap();
        hears(&mut t, |m| matches!(m, ToClient::Moved { binned, .. } if *binned == gone));
        assert_eq!(d.app.store.ids_gen(), ids, "no id was saved");
        assert!(listcache::start() > count, "gone: {gone}");
        assert_eq!(d.list().await.iter().any(|(name, _)| name == "Plan.csv"), !gone);
    }
}

#[tokio::test]
async fn a_copy_the_room_makes_is_in_the_very_next_list() {
    if !alone(module_path!(), "a_copy_the_room_makes_is_in_the_very_next_list") {
        return;
    }
    const COPY: &str = "Starbase Sheets copy";
    let d = Desk::new().await;
    let mut t = d.open();
    // What is typed stays unsaved until somebody else's version is there.
    set_on_save(&d.app.store.root, || Err("not now".into()));
    types(&d, &mut t, "unsaved");
    d.list().await;
    let folder = d.app.store.full("boss");
    let copied = move || {
        let mut all = std::fs::read_dir(&folder).unwrap().flatten();
        all.any(|e| e.file_name().to_string_lossy().contains(COPY) && e.metadata().is_ok_and(|m| m.len() > 0))
    };
    let without = last_count_without(copied);
    std::fs::write(&d.full, "a,1\nfrom outside,2\n").unwrap();
    hears(&mut t, |m| matches!(m, ToClient::Message { .. }));
    let now = listcache::start();
    assert!(now > without.join().unwrap(), "a list begun just before the copy would stay");
    let all = d.list().await;
    assert!(all.iter().any(|(name, size)| name.contains(COPY) && *size > 0), "{all:?}");
}

/// Through Drive, while the room has it open.
#[tokio::test]
async fn a_rename_and_a_save_from_elsewhere_are_in_the_very_next_list() {
    if !alone(module_path!(), "a_rename_and_a_save_from_elsewhere_are_in_the_very_next_list") {
        return;
    }
    let d = Desk::new().await;
    let _t = d.open();
    d.rounds();
    d.list().await;
    let new = b"a,1\nuploaded over it,2\n";
    let g = send(&d.app, &d.ip, "PUT", &format!("/api/files/{}", d.file), &d.boss, &[("if-match", "*")], new.to_vec()).await;
    assert_eq!(g.status, 200, "{}", g.json);
    assert_eq!(d.list().await, [("Plan.csv".to_string(), new.len() as u64)]);
    let g = post(&d.app, &d.ip, &format!("/api/files/{}/rename?name=Renamed.csv", d.file), &d.boss, json!({})).await;
    assert_eq!(g.status, 200, "{}", g.json);
    assert_eq!(d.list().await, [("Renamed.csv".to_string(), new.len() as u64)]);
}
