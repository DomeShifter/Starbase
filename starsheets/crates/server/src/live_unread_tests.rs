//! Card 682, step 2: the file of an open spreadsheet is replaced by one Starbase can't open. What is on the disk stays
//! as it is, whatever is typed or arrives, until a version that opens is there. Every test reads the bytes on the disk.
use super::*;
use crate::live::disk::READ_FAILS;

pub(super) const DAMAGED: &str = "but Starbase can't open it: it may have a password or be damaged. You're seeing the file as it was before, to view only, until a version that opens is restored or uploaded";
const OUTSIDE: &str = "This file was changed outside Starbase (for example in Excel)";

/// A workbook with a password (no zip), `n` bytes longer than the shortest.
fn locked(n: usize) -> Vec<u8> {
    [b"\xD0\xCF\x11\xE0\xA1\xB1\x1A\xE1".as_slice(), &vec![7; 600 + n]].concat()
}

fn sheet(words: &str) -> Vec<u8> {
    let mut s = Session::new();
    s.execute("file.new", json!({})).unwrap();
    s.execute("cell.set", json!({"cell": "A1", "input": words})).unwrap();
    gridcraft_engine::io::save_bytes(&s.active().unwrap().wb, "t.xlsx").unwrap()
}

async fn xlsx() -> Desk {
    Desk::new("Plan.xlsx", &sheet("first"), &sheet("second")).await
}

/// Types once more: why it was refused, or None when it was taken.
fn refused(d: &Desk, tab: &mut Tab, cell: &str) -> Option<String> {
    d.typed(tab, cell, "typed after");
    loop {
        match next(tab) {
            ToClient::Rejected { cseq, why } if cseq == tab.cseq => return Some(why),
            ToClient::Applied { cseq, .. } if cseq == tab.cseq => return None,
            _ => {}
        }
    }
}

/// Longer than a room waits before it saves.
fn past_a_save() {
    std::thread::sleep(SAVE_IDLE + DISK_CHECK * 5);
}

#[tokio::test]
async fn typing_after_an_upload_that_does_not_open_never_replaces_it() {
    let ods = ods_file();
    for (name, first, second) in [("Plan.xlsx", sheet("first"), sheet("second")), ("Plan.ods", ods.clone(), ods)] {
        let d = Desk::new(name, &first, &second).await;
        let (mut boss, mut ed) = (d.open("boss"), d.open("ed"));
        let bad = locked(0);
        assert_eq!(d.upload("boss", &bad).await.status, 200);
        told(&mut boss);
        told(&mut ed);
        let why = refused(&d, &mut ed, "C1");
        d.typed(&mut boss, "C2", "typed as well");
        past_a_save();
        assert!(d.on_disk() == bad, "{name}: the upload was written over");
        assert_eq!(why.as_deref(), Some("The file on the server can't be opened now, so nothing can be changed here."), "{name}");
        assert_eq!(d.copies(), [], "{name}: nothing was unsaved");
        leave(&d.app, &d.file, "boss");
        leave(&d.app, &d.file, "ed");
        wait_until(|| !is_open(&d.app, &d.file));
        assert!(!is_open(&d.app, &d.file) && d.on_disk() == bad, "{name}");
    }
}

#[tokio::test]
async fn with_nothing_unsaved_it_says_so_once_and_speaks_of_no_copy() {
    let d = xlsx().await;
    let (mut boss, mut vic) = (d.open("boss"), d.open("vic"));
    assert_eq!(d.upload("boss", &locked(0)).await.status, 200);
    assert_eq!(told(&mut boss), (false, format!("{UPLOADED}, {DAMAGED}.")));
    assert_eq!(told(&mut vic).1, format!("{UPLOADED}, {DAMAGED}."));
    std::thread::sleep(DISK_CHECK * 5);
    assert_eq!(messages(&mut boss), Vec::<String>::new(), "said once");
    // Another one that doesn't open: whoever uploads it hears of it.
    assert_eq!(d.upload("boss", &locked(9)).await.status, 200);
    assert_eq!(told(&mut boss), (false, format!("{UPLOADED}, {DAMAGED}.")));
    assert!(d.shown().contains("second"));
}

#[tokio::test]
async fn broken_bytes_from_outside_stay_and_a_whole_file_brings_typing_back() {
    let d = xlsx().await;
    let mut boss = d.open("boss");
    d.typed(&mut boss, "C1", "from boss");
    wait_until(|| d.shown().contains("from boss"));
    std::fs::write(&d.full, locked(0)).unwrap();
    let (reset, words) = told(&mut boss);
    let (name, cells) = d.copy();
    assert!(!reset && cells.contains("from boss"), "{cells}");
    let copy = format!("the changes made here that weren't saved yet are kept in \u{201c}{name}\u{201d} in the same folder.");
    assert_eq!(words, format!("{OUTSIDE}, {DAMAGED}; {copy}"));
    assert!(refused(&d, &mut boss, "C2").is_some());
    past_a_save();
    assert!(d.on_disk() == locked(0));
    std::fs::write(&d.full, sheet("whole again")).unwrap();
    assert_eq!(told(&mut boss), (true, format!("{OUTSIDE}, so it was opened again.")));
    wait_until(|| refused(&d, &mut boss, "C3").is_none());
    wait_until(|| d.on_disk() != sheet("whole again"));
    let wb = gridcraft_engine::io::open_bytes("Plan.xlsx", &d.on_disk()).unwrap().0;
    assert_eq!(text_of(&wb), "whole again|typed after");
    assert_eq!(d.copies().len(), 1);
}

#[tokio::test]
async fn restoring_or_uploading_one_that_opens_brings_typing_back() {
    for restore in [true, false] {
        let d = xlsx().await;
        let mut boss = d.open("boss");
        assert_eq!(d.upload("boss", &locked(0)).await.status, 200);
        assert!(!told(&mut boss).0);
        let how = if restore {
            let good = d.versions().await.remove(0);
            assert_eq!(d.restore("boss", &good).await.status, 200);
            RESTORED
        } else {
            assert_eq!(d.upload("boss", &sheet("third")).await.status, 200);
            UPLOADED
        };
        assert_eq!(told(&mut boss), (true, format!("{how}, so it was opened again.")));
        let mut taken = false;
        wait_until(|| {
            taken = refused(&d, &mut boss, "C3").is_none();
            taken
        });
        assert!(taken);
        assert!(d.shown().contains(if restore { "second" } else { "third" }), "{}", d.shown());
        assert_eq!(d.copies(), []);
    }
}

#[tokio::test]
async fn who_opens_it_meanwhile_sees_the_old_one_to_view_only_and_reads_why() {
    let d = xlsx().await;
    let mut boss = d.open("boss");
    assert_eq!(d.upload("boss", &locked(0)).await.status, 200);
    told(&mut boss);
    let mut ed = d.open("ed");
    assert_eq!(told(&mut ed), (false, format!("{UPLOADED}, {DAMAGED}.")));
    assert!(refused(&d, &mut ed, "C1").is_some());
    leave(&d.app, &d.file, "boss");
    leave(&d.app, &d.file, "ed");
    wait_until(|| !is_open(&d.app, &d.file));
    // Nobody has it open: there is no older one to show.
    let user = crate::auth::users(&d.app.store).into_iter().find(|u| u.username == "ed");
    let mut heard = d.app.rooms.join_for_tests(&d.app, &d.file, "fresh", user, None);
    let first: ToClient = serde_json::from_str(&heard.recv().await.unwrap()).unwrap();
    let ToClient::Message { text } = first else { panic!("{first:?}") };
    assert!(text.starts_with("Can't open the file: "), "{text}");
    assert!(d.on_disk() == locked(0));
}

#[tokio::test]
async fn a_closing_room_puts_its_typing_beside_a_file_that_does_not_open() {
    let d = xlsx().await;
    let mut boss = d.open("boss");
    let (begun, go) = d.saves_wait();
    d.typed(&mut boss, "C1", "from boss");
    leave(&d.app, &d.file, "boss");
    wait_until(|| begun.load(SeqCst));
    std::fs::write(&d.full, locked(0)).unwrap();
    go.store(true, SeqCst);
    wait_until(|| !is_open(&d.app, &d.file));
    assert!(!is_open(&d.app, &d.file));
    assert!(d.copy().1.contains("from boss"));
    assert!(d.on_disk() == locked(0));
}

/// A page whose live line is gone saves the file as a whole, over the version it had opened.
#[tokio::test]
async fn a_whole_save_from_before_the_upload_is_refused() {
    let d = xlsx().await;
    let _boss = d.open("boss");
    let before = d.app.store.version_of(&d.full).unwrap();
    assert_eq!(d.upload("boss", &locked(0)).await.status, 200);
    assert_eq!(d.put("ed", &before, &sheet("whole")).await.status, 409);
    assert!(d.on_disk() == locked(0));
}

/// Nobody types: values for an import and sheets copied from another file change the room as well.
#[tokio::test]
async fn what_the_server_adds_by_itself_does_not_replace_it() {
    let d = xlsx().await;
    let mut boss = d.open("boss");
    let source = "0123456789abcdef".to_string();
    d.typed(&mut boss, "B1", &format!("=IMPORTRANGE(\"{source}\",\"A1\")"));
    let imported = |d: &Desk| d.app.rooms.live_workbook(&d.file).unwrap().imports.len();
    wait_until(|| imported(&d) == 1);
    let was = d.on_disk();
    wait_until(|| d.on_disk() != was);
    std::thread::sleep(DISK_CHECK * 3);
    assert_eq!(d.upload("boss", &locked(0)).await.status, 200);
    told(&mut boss);
    let circular = crate::imports::Fail::Circular.name().to_string();
    d.app.rooms.deliver_imports(&d.file, vec![(source, "A1".into(), Err(circular))], u64::MAX, Vec::new());
    past_a_save();
    assert!(d.on_disk() == locked(0), "an import wrote over the upload");
    let added = d.app.rooms.add_sheets(&d.app, &d.file, "more.xlsx".into(), sheet("more"), "boss".into());
    past_a_save();
    assert!(d.on_disk() == locked(0), "added sheets wrote over the upload");
    assert_eq!(added, Err("The file of that spreadsheet can't be opened now, so nothing can be added to it.".into()));
    assert_eq!(d.copies(), []);
}

#[tokio::test]
async fn typing_waits_while_neither_the_file_nor_a_copy_can_be_written() {
    let d = xlsx().await;
    let mut boss = d.open("boss");
    d.typed(&mut boss, "C1", "from boss");
    wait_until(|| d.shown().contains("from boss"));
    COPY_FAILS.lock().unwrap().push(d.folder.clone());
    assert_eq!(d.upload("boss", &locked(0)).await.status, 200);
    let (_, words) = told(&mut boss);
    assert!(words.starts_with(&format!("{UPLOADED}. Your changes couldn't be saved as a copy: ")), "{words}");
    past_a_save();
    assert!(d.on_disk() == locked(0) && d.shown().contains("from boss"));
    assert_eq!(messages(&mut boss), Vec::<String>::new());
    COPY_FAILS.lock().unwrap().retain(|f| f != &d.folder);
    let (reset, words) = told(&mut boss);
    assert!(!reset && words.starts_with(&format!("{UPLOADED}, {DAMAGED}; the changes made here")), "{words}");
    assert!(d.copy().1.contains("from boss"));
    assert!(d.on_disk() == locked(0));
}

/// A .csv with a second sheet is being saved, which it can't be, when an earlier version is restored.
#[tokio::test]
async fn a_second_sheet_and_a_restored_version_are_both_told() {
    let d = Desk::csv().await;
    let version = d.versions().await.remove(0);
    let mut boss = d.open("boss");
    let (begun, go) = d.saves_wait();
    edit(&d.app, &d.file, &mut boss, "home.insertSheet", json!({"name": "Two"}));
    wait_until(|| begun.load(SeqCst));
    assert_eq!(d.restore("boss", &version).await.status, 200);
    go.store(true, SeqCst);
    let (reset, words) = told(&mut boss);
    let (name, cells) = d.copy();
    assert!(reset && cells.contains("second version"), "{cells}");
    let copy = format!("All sheets that were here, with everything typed, are kept in \u{201c}{name}\u{201d} in the same folder");
    assert_eq!(words, format!("{RESTORED}. You're now seeing that version. {copy}: this kind of file holds one sheet, so go on in the copy."));
    assert_eq!(d.on_disk(), FIRST);
}

/// The share drops for a moment while the file there is another one: nobody is told it can't be opened, and what is
/// typed meanwhile is not lost.
#[tokio::test]
async fn a_read_that_fails_for_a_moment_is_not_a_file_that_does_not_open() {
    let d = xlsx().await;
    let mut boss = d.open("boss");
    d.typed(&mut boss, "C1", "from boss");
    wait_until(|| d.shown().contains("from boss"));
    READ_FAILS.lock().unwrap().push(d.full.clone());
    std::fs::write(&d.full, sheet("from Excel")).unwrap();
    std::thread::sleep(DISK_CHECK * 3);
    assert_eq!(messages(&mut boss), Vec::<String>::new());
    assert!(d.on_disk() == sheet("from Excel") && d.shown().contains("from boss"));
    READ_FAILS.lock().unwrap().retain(|f| f != &d.full);
    let (reset, words) = told(&mut boss);
    let (name, cells) = d.copy();
    assert!(reset && cells.contains("from boss"), "{cells}");
    assert_eq!(words, kept_words(OUTSIDE, &name));
    assert_eq!(d.shown(), "from Excel");
}

#[tokio::test]
async fn a_file_that_stays_unreadable_is_told_once_in_its_own_words_and_comes_back_by_itself() {
    let d = xlsx().await;
    let mut boss = d.open("boss");
    READ_FAILS.lock().unwrap().push(d.full.clone());
    assert_eq!(d.upload("boss", &sheet("third")).await.status, 200);
    let (reset, words) = told(&mut boss);
    assert!(!reset);
    let away = "but it can't be read right now. You're seeing the file as it was before, to view only, until it can be read again.";
    assert_eq!(words, format!("{UPLOADED}, {away}"));
    assert!(refused(&d, &mut boss, "C1").is_some());
    past_a_save();
    assert_eq!(messages(&mut boss), Vec::<String>::new(), "said once, not at every look");
    assert!(d.on_disk() == sheet("third"));
    READ_FAILS.lock().unwrap().retain(|f| f != &d.full);
    assert_eq!(told(&mut boss), (true, format!("{UPLOADED}, so it was opened again.")));
    assert_eq!((d.shown().as_str(), d.copies().len()), ("third", 0));
}

#[path = "live_not_text_tests.rs"]
mod not_text;

#[path = "live_owed_tests.rs"]
mod owed;
