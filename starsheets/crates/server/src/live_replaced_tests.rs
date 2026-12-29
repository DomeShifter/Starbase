//! Card 682: somebody restores an earlier version of an open spreadsheet, or uploads a new one over it, while others
//! have typing in it that isn't saved yet. All through the HTTP route, as Drive and the version history ask for it.
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};

#[path = "live_unread_tests.rs"]
mod unread;

use super::*;
use crate::live::replaced as replaced_by;
use crate::tests::{Got, cookie_of, owned, post, send};

const RESTORED: &str = "An earlier version of this file was restored";
const UPLOADED: &str = "A new version of this file was uploaded";
const SAVED: &str = "This file was saved from another window or app";
const FIRST: &[u8] = b"a,b\nfirst,1\n";
const SECOND: &[u8] = b"a,b\nsecond version,2\n";

/// boss's spreadsheet with one earlier version, shared with ed (may edit) and vic (may view).
struct Desk {
    app: Shared,
    ip: String,
    cookies: HashMap<&'static str, String>,
    file: String,
    /// The file itself on the disk, and its folder.
    full: PathBuf,
    folder: PathBuf,
}

impl Desk {
    async fn new(name: &str, first: &[u8], second: &[u8]) -> Desk {
        let (app, ip, boss) = owned().await;
        let mut cookies = HashMap::from([("boss", boss.clone())]);
        for name in ["ed", "vic"] {
            let password = format!("{name}password");
            assert_eq!(post(&app, &ip, "/api/users", &boss, json!({"username": name, "name": name, "password": password})).await.status, 200);
            cookies.insert(name, cookie_of(&post(&app, &ip, "/api/login", "", json!({"username": name, "password": password})).await));
        }
        let up = send(&app, &ip, "POST", &format!("/api/files?name={name}&as_is=1&folder=boss"), &boss, &[], first.to_vec()).await;
        assert_eq!(up.status, 201, "{:?}", up.json);
        let file = up.json["id"].as_str().unwrap().to_string();
        let g = post(&app, &ip, &format!("/api/files/{file}/sharing"), &boss, json!({"people": {"ed": "edit", "vic": "view"}})).await;
        assert_eq!(g.status, 200, "{:?}", g.json);
        let full = app.store.full(&app.store.path_of(&file).unwrap().unwrap());
        let desk = Desk { app, ip, cookies, file, folder: full.parent().unwrap().to_path_buf(), full };
        // The versions' times differ also where the clock of the disk is coarse.
        std::thread::sleep(Duration::from_millis(20));
        assert_eq!(desk.upload("boss", second).await.status, 200);
        assert_eq!(desk.versions().await.len(), 1);
        desk
    }

    async fn csv() -> Desk {
        Desk::new("Plan.csv", FIRST, SECOND).await
    }

    async fn put(&self, who: &str, version: &str, bytes: &[u8]) -> Got {
        send(&self.app, &self.ip, "PUT", &format!("/api/files/{}", self.file), &self.cookies[who], &[("if-match", version)], bytes.to_vec()).await
    }

    /// "Upload new version" in Drive.
    async fn upload(&self, who: &str, bytes: &[u8]) -> Got {
        self.put(who, "*", bytes).await
    }

    /// The names of the earlier versions, newest first.
    async fn versions(&self) -> Vec<String> {
        let g = send(&self.app, &self.ip, "GET", &format!("/api/files/{}/history", self.file), &self.cookies["boss"], &[], vec![]).await;
        g.json["versions"].as_array().unwrap().iter().map(|v| v["v"].as_str().unwrap().to_string()).collect()
    }

    async fn restore(&self, who: &str, version: &str) -> Got {
        send(&self.app, &self.ip, "POST", &format!("/api/files/{}/versions/{version}/restore", self.file), &self.cookies[who], &[], vec![]).await
    }

    fn open(&self, who: &str) -> Tab {
        let user = crate::auth::users(&self.app.store).into_iter().find(|u| u.username == who);
        join_as(&self.app, &self.file, who, who, user, who != "vic")
    }

    fn typed(&self, tab: &mut Tab, cell: &str, words: &str) {
        edit(&self.app, &self.file, tab, "cell.set", json!({"cell": cell, "input": words}));
    }

    /// The copies in the file's folder that are written: name and what the cells of the first sheet say.
    fn copies(&self) -> Vec<(String, String)> {
        let mut all: Vec<_> = std::fs::read_dir(&self.folder)
            .unwrap()
            .flatten()
            .filter(|e| e.metadata().is_ok_and(|m| m.len() > 0))
            .map(|e| e.file_name().to_string_lossy().to_string())
            .filter(|n| n.contains("Starbase Sheets copy"))
            .collect();
        all.sort();
        let cells = |name: &String| {
            let wb = gridcraft_engine::io::open_bytes(name, &std::fs::read(self.folder.join(name)).unwrap()).unwrap().0;
            text_of(&wb)
        };
        all.into_iter().map(|n| (n.clone(), cells(&n))).collect()
    }

    /// The one copy there is.
    fn copy(&self) -> (String, String) {
        let all = self.copies();
        assert_eq!(all.len(), 1, "{all:?}");
        all.into_iter().next().unwrap()
    }

    /// What the room holds.
    fn shown(&self) -> String {
        text_of(&self.app.rooms.live_workbook(&self.file).unwrap())
    }

    fn on_disk(&self) -> Vec<u8> {
        std::fs::read(&self.full).unwrap()
    }

    /// A save that has begun waits until what comes back is set, then goes on (`Ok`).
    fn saves_wait(&self) -> (Arc<AtomicBool>, Arc<AtomicBool>) {
        let (begun, go) = (Arc::new(AtomicBool::new(false)), Arc::new(AtomicBool::new(false)));
        let (b, g) = (begun.clone(), go.clone());
        set_on_save(&self.app.store.root, move || {
            b.store(true, SeqCst);
            wait_until(|| g.load(SeqCst));
            Ok(())
        });
        (begun, go)
    }
}

fn text_of(wb: &Workbook) -> String {
    let sheet = wb.sheet(0).unwrap();
    let at = |cell: String| gridcraft_engine::display::value_text(wb, sheet, gridcraft_engine::core::CellRef::parse(&cell).unwrap());
    (1..=4).flat_map(|row| ["A", "B", "C", "D"].map(|c| format!("{c}{row}"))).map(at).filter(|t| !t.is_empty()).collect::<Vec<_>>().join("|")
}

/// The next message, and whether the file was handed out again before it.
#[track_caller]
fn told(tab: &mut Tab) -> (bool, String) {
    let mut reset = false;
    loop {
        match next(tab) {
            ToClient::Reset { .. } => reset = true,
            ToClient::Message { text } => return (reset, text),
            _ => {}
        }
    }
}

/// Everything that came until now.
fn heard(tab: &mut Tab) -> Vec<ToClient> {
    std::iter::from_fn(|| tab.rx.try_recv().ok()).map(|m| serde_json::from_str(&m).unwrap()).collect()
}

fn messages(tab: &mut Tab) -> Vec<String> {
    heard(tab).into_iter().filter_map(|m| if let ToClient::Message { text } = m { Some(text) } else { None }).collect()
}

fn kept_words(first: &str, copy: &str) -> String {
    format!(
        "{first}. You're now seeing that version; the changes made here that weren't saved yet are kept in \u{201c}{copy}\u{201d} in the same folder."
    )
}

#[tokio::test]
async fn what_two_people_typed_is_in_a_copy_when_a_version_is_restored() {
    let d = Desk::csv().await;
    let version = d.versions().await.remove(0);
    let (mut ed, mut boss, mut vic) = (d.open("ed"), d.open("boss"), d.open("vic"));
    d.typed(&mut ed, "C1", "from ed");
    d.typed(&mut boss, "C2", "from boss");
    wait_until(|| d.shown().contains("from ed") && d.shown().contains("from boss"));
    // Who may only view can't restore, and nothing moves.
    let no = d.restore("vic", &version).await;
    assert!(no.status == 403 || no.status == 404, "{}", no.status);
    assert!(d.shown().contains("from ed"));
    assert_eq!(d.restore("boss", &version).await.status, 200);
    let (reset, words) = told(&mut ed);
    let (name, cells) = d.copy();
    assert!(cells.contains("from ed") && cells.contains("from boss") && cells.contains("second version"), "{cells}");
    assert!(reset);
    assert_eq!(words, kept_words(RESTORED, &name));
    assert_eq!(told(&mut boss), (true, words.clone()));
    assert_eq!(told(&mut vic), (true, words), "who may only view sees another file too");
    assert_eq!(d.on_disk(), FIRST);
    assert_eq!(d.shown(), "a|b|first|1");
}

#[tokio::test]
async fn what_was_typed_is_in_a_copy_when_a_new_version_is_uploaded() {
    let d = Desk::csv().await;
    let (mut ed, mut boss) = (d.open("ed"), d.open("boss"));
    d.typed(&mut boss, "C1", "from boss");
    wait_until(|| d.shown().contains("from boss"));
    assert_eq!(d.upload("ed", b"uploaded,9\n").await.status, 200);
    let (reset, words) = told(&mut boss);
    let (name, cells) = d.copy();
    assert!(cells.contains("from boss"), "{cells}");
    assert_eq!((reset, words), (true, kept_words(UPLOADED, &name)));
    assert_eq!(told(&mut ed).1, kept_words(UPLOADED, &name));
    assert_eq!((d.on_disk().as_slice(), d.shown().as_str()), (b"uploaded,9\n".as_slice(), "uploaded|9"));
}

#[tokio::test]
async fn nothing_unsaved_makes_no_copy_and_says_what_happened() {
    let d = Desk::csv().await;
    let version = d.versions().await.remove(0);
    let mut ed = d.open("ed");
    assert_eq!(d.restore("boss", &version).await.status, 200);
    assert_eq!(told(&mut ed), (true, format!("{RESTORED}, so it was opened again.")));
    std::thread::sleep(Duration::from_millis(20));
    assert_eq!(d.upload("boss", b"uploaded,9\n").await.status, 200);
    assert_eq!(told(&mut ed), (true, format!("{UPLOADED}, so it was opened again.")));
    // Looked at again and again: said once.
    std::thread::sleep(DISK_CHECK * 4);
    assert_eq!(messages(&mut ed), Vec::<String>::new());
    assert_eq!(d.copies(), []);
}

/// The room may look at the file by itself before the route tells it: what it says is true then too, and only of that version.
#[tokio::test]
async fn a_room_that_finds_the_version_by_itself_says_how_it_came() {
    let d = Desk::csv().await;
    let mut ed = d.open("ed");
    {
        let _g = d.app.lock.lock().unwrap();
        std::fs::write(&d.full, FIRST).unwrap();
        d.app.rooms.replacements.note(&d.file, &d.app.store.version_of(&d.full).unwrap(), replaced_by::How::Restored);
    }
    assert_eq!(told(&mut ed), (true, format!("{RESTORED}, so it was opened again.")));
    std::thread::sleep(Duration::from_millis(20));
    std::fs::write(&d.full, b"from Excel,1\n").unwrap();
    assert_eq!(told(&mut ed).1, "This file was changed outside Starbase (for example in Excel), so it was opened again.");
}

/// A page without a live line saves the file as a whole: that is no upload and no restore.
#[tokio::test]
async fn an_ordinary_save_says_only_where_the_typing_is() {
    let d = Desk::csv().await;
    let mut ed = d.open("ed");
    let seen = || d.app.store.version_of(&d.full).unwrap();
    assert_eq!(d.put("boss", &seen(), b"saved,1\n").await.status, 200);
    assert!(matches!(next(&mut ed), ToClient::Reset { .. }));
    std::thread::sleep(DISK_CHECK * 4);
    assert_eq!(messages(&mut ed), Vec::<String>::new(), "nothing of theirs moved: no notice for each save");
    d.typed(&mut ed, "C1", "from ed");
    wait_until(|| d.shown().contains("from ed"));
    assert_eq!(d.put("boss", &seen(), b"saved again,1\n").await.status, 200);
    let (reset, words) = told(&mut ed);
    assert!(reset && words.starts_with(&format!("{SAVED}. You're now seeing that version; ")), "{words}");
    let all = d.copies();
    assert!(!all.is_empty() && all.iter().all(|(_, cells)| cells.contains("from ed")), "{all:?}");
    assert_eq!(d.on_disk(), b"saved again,1\n");
}

#[tokio::test]
async fn typing_stays_open_while_the_copy_cannot_be_written() {
    let d = Desk::csv().await;
    let version = d.versions().await.remove(0);
    let mut boss = d.open("boss");
    d.typed(&mut boss, "C1", "from boss");
    wait_until(|| d.shown().contains("from boss"));
    COPY_FAILS.lock().unwrap().push(d.folder.clone());
    assert_eq!(d.restore("boss", &version).await.status, 200);
    let (reset, words) = told(&mut boss);
    assert!(!reset, "nothing is opened over it");
    assert!(words.starts_with(&format!("{RESTORED}. Your changes couldn't be saved as a copy: ")), "{words}");
    assert!(words.ends_with(". They're still here; use File > Download to keep them."), "{words}");
    std::thread::sleep(DISK_CHECK * 4);
    let more = heard(&mut boss);
    assert!(!more.iter().any(|m| matches!(m, ToClient::Reset { .. } | ToClient::Message { .. })), "{more:?}");
    assert!(d.shown().contains("from boss"));
    assert_eq!((d.on_disk().as_slice(), d.copies().len()), (FIRST, 0));
    // It can be written again: tried by itself.
    COPY_FAILS.lock().unwrap().retain(|f| f != &d.folder);
    let (reset, words) = told(&mut boss);
    let (name, cells) = d.copy();
    assert!(reset && cells.contains("from boss"), "{cells}");
    assert_eq!(words, kept_words(RESTORED, &name));
    assert_eq!((d.on_disk().as_slice(), d.shown().as_str()), (FIRST, "a|b|first|1"));
}

/// The room is writing the file when it is restored; more is typed while that save still runs.
#[tokio::test]
async fn a_running_save_is_waited_for() {
    let d = Desk::csv().await;
    let version = d.versions().await.remove(0);
    let mut boss = d.open("boss");
    let (begun, go) = d.saves_wait();
    d.typed(&mut boss, "C1", "being saved");
    wait_until(|| begun.load(SeqCst));
    assert_eq!(d.restore("boss", &version).await.status, 200);
    d.typed(&mut boss, "C2", "typed since");
    wait_until(|| d.shown().contains("typed since"));
    std::thread::sleep(DISK_CHECK * 3);
    assert!(d.shown().contains("being saved") && d.shown().contains("typed since"), "{}", d.shown());
    go.store(true, SeqCst);
    let (reset, words) = told(&mut boss);
    let (name, cells) = d.copy();
    assert!(reset && cells.contains("being saved") && cells.contains("typed since"), "{cells}");
    assert_eq!(words, kept_words(RESTORED, &name));
    std::thread::sleep(DISK_CHECK * 4);
    assert_eq!(messages(&mut boss), Vec::<String>::new(), "said once");
    assert_eq!((d.on_disk().as_slice(), d.copies().len()), (FIRST, 1));
}

/// Starbase can't write an .ods, so what is typed in one is never saved: the copy is the only place for it.
#[tokio::test]
async fn a_file_that_never_saves_keeps_its_typing_in_a_copy() {
    let ods = ods_file();
    let d = Desk::new("Plan.ods", &ods, &ods).await;
    let version = d.versions().await.remove(0);
    let mut boss = d.open("boss");
    d.typed(&mut boss, "C1", "from boss");
    while !matches!(next(&mut boss), ToClient::NotSaved { .. }) {}
    assert_eq!(d.restore("boss", &version).await.status, 200);
    let (reset, words) = told(&mut boss);
    let (name, cells) = d.copy();
    assert!(reset && name.ends_with(".xlsx") && cells.contains("from boss"), "{name}: {cells}");
    assert_eq!(words, kept_words(RESTORED, &name));
    assert_eq!((d.on_disk(), d.shown()), (ods, "7".to_string()));
}

#[tokio::test]
async fn two_restores_right_after_each_other_make_one_copy() {
    let d = Desk::csv().await;
    let first = d.versions().await.remove(0);
    let mut boss = d.open("boss");
    d.typed(&mut boss, "C1", "from boss");
    wait_until(|| d.shown().contains("from boss"));
    assert_eq!(d.restore("boss", &first).await.status, 200);
    let second = d.versions().await.remove(0);
    assert_ne!(first, second);
    assert_eq!(d.restore("boss", &second).await.status, 200);
    wait_until(|| d.shown() == "a|b|second version|2");
    std::thread::sleep(DISK_CHECK * 4);
    assert_eq!((d.on_disk().as_slice(), d.shown().as_str()), (SECOND, "a|b|second version|2"));
    let (name, cells) = d.copy();
    assert!(cells.contains("from boss"), "{cells}");
    let said = messages(&mut boss);
    assert_eq!(said[0], kept_words(RESTORED, &name), "{said:?}");
    assert!(said.len() <= 2 && said.iter().all(|t| t.starts_with(RESTORED)), "{said:?}");
}

/// The last page is closed and the room is writing the file for the last time when it is restored.
#[tokio::test]
async fn a_closing_room_keeps_the_typing_too() {
    let d = Desk::csv().await;
    let version = d.versions().await.remove(0);
    let mut boss = d.open("boss");
    let (begun, go) = d.saves_wait();
    d.typed(&mut boss, "C1", "from boss");
    leave(&d.app, &d.file, "boss");
    wait_until(|| begun.load(SeqCst));
    assert_eq!(d.restore("boss", &version).await.status, 200);
    std::thread::sleep(DISK_CHECK * 2);
    go.store(true, SeqCst);
    wait_until(|| !d.copies().is_empty());
    assert!(d.copy().1.contains("from boss"));
    wait_until(|| !is_open(&d.app, &d.file));
    assert!(!is_open(&d.app, &d.file));
    assert_eq!((d.on_disk().as_slice(), d.copies().len()), (FIRST, 1));
}

/// Typed on a page that hasn't heard of the restored version yet: it doesn't go into that version, and the page is told.
#[tokio::test]
async fn typing_that_comes_after_the_restored_version_is_refused_and_told() {
    let d = Desk::csv().await;
    let version = d.versions().await.remove(0);
    let mut boss = d.open("boss");
    assert_eq!(d.restore("boss", &version).await.status, 200);
    wait_until(|| d.shown().contains("first"));
    d.typed(&mut boss, "C1", "too late");
    let refused = loop {
        match next(&mut boss) {
            ToClient::Rejected { cseq, why } => break (cseq, why),
            ToClient::Applied { .. } => panic!("taken"),
            _ => {}
        }
    };
    assert_eq!(refused.0, boss.cseq);
    assert!(!refused.1.is_empty());
    assert_eq!((d.on_disk().as_slice(), d.shown().as_str()), (FIRST, "a|b|first|1"));
    assert_eq!(d.copies(), []);
}

/// A workbook with a password: Starbase takes it as a new version and can't open it.
#[tokio::test]
async fn an_uploaded_file_that_cannot_be_opened_is_not_called_the_one_on_screen() {
    let sheet = |words: &str| {
        let mut s = Session::new();
        s.execute("file.new", json!({})).unwrap();
        s.execute("cell.set", json!({"cell": "A1", "input": words})).unwrap();
        gridcraft_engine::io::save_bytes(&s.active().unwrap().wb, "t.xlsx").unwrap()
    };
    let d = Desk::new("Plan.xlsx", &sheet("first"), &sheet("second")).await;
    let mut boss = d.open("boss");
    d.typed(&mut boss, "C1", "from boss");
    wait_until(|| d.shown().contains("from boss"));
    let locked = [b"\xD0\xCF\x11\xE0\xA1\xB1\x1A\xE1".as_slice(), &[7; 600]].concat();
    assert_eq!(d.upload("boss", &locked).await.status, 200);
    let (reset, words) = told(&mut boss);
    let (name, cells) = d.copy();
    assert!(!reset && cells.contains("from boss"), "{cells}");
    let copy = format!("the changes made here that weren't saved yet are kept in \u{201c}{name}\u{201d} in the same folder.");
    assert_eq!(words, format!("{UPLOADED}, {}; {copy}", unread::DAMAGED));
    assert!(d.shown().contains("second"));
}
