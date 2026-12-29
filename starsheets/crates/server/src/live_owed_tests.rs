//! Card 682: who typed something that went into a copy hears that there is one, and where: also who was away just then, and
//! also when nothing else is said about it any more.
use super::*;

const MINE: &str = "The changes you made here that weren't saved yet are kept in";

fn in_the_folder(what: &str, copy: &str) -> String {
    format!("{what}. {MINE} \u{201c}{copy}\u{201d} in the same folder.")
}

/// `tab` typed `words` and the server has it.
fn has_typed(d: &Desk, tab: &mut Tab, cell: &str, words: &str) {
    d.typed(tab, cell, words);
    loop {
        if let ToClient::Applied { cseq, .. } = next(tab)
            && cseq == tab.cseq
        {
            return;
        }
    }
}

fn quiet(tab: &mut Tab) -> Vec<String> {
    std::thread::sleep(DISK_CHECK * 5);
    messages(tab)
}

#[tokio::test]
async fn who_was_away_hears_of_the_copy_on_coming_back() {
    for opens in [true, false] {
        let d = xlsx().await;
        let (mut boss, mut ed) = (d.open("boss"), d.open("ed"));
        has_typed(&d, &mut boss, "C1", "from boss");
        leave(&d.app, &d.file, "boss");
        let new = if opens { sheet("third") } else { locked(0) };
        assert_eq!(d.upload("ed", &new).await.status, 200);
        told(&mut ed);
        let (name, cells) = d.copy();
        assert!(cells.contains("from boss"), "{cells}");
        let mut boss = d.open("boss");
        if !opens {
            assert_eq!(told(&mut boss).1, format!("{UPLOADED}, {DAMAGED}."));
        }
        assert_eq!(told(&mut boss).1, in_the_folder(UPLOADED, &name), "opens: {opens}");
        // Once, and not to who typed nothing or read it at the time.
        leave(&d.app, &d.file, "boss");
        assert!(quiet(&mut d.open("boss")).iter().all(|m| !m.contains("kept in")), "told twice");
        d.app.rooms.send(&d.app, &d.file, RoomMsg::From { client: "ed".into(), msg: ToServer::Resync });
        leave(&d.app, &d.file, "ed");
        assert!(quiet(&mut d.open("ed")).iter().all(|m| !m.contains("kept in")), "ed typed nothing");
        assert!(quiet(&mut d.open("vic")).iter().all(|m| !m.contains("kept in")), "vic typed nothing");
    }
}

#[tokio::test]
async fn who_typed_and_read_it_at_the_time_is_not_told_again() {
    let d = xlsx().await;
    let mut boss = d.open("boss");
    has_typed(&d, &mut boss, "C1", "from boss");
    assert_eq!(d.upload("ed", &sheet("third")).await.status, 200);
    assert!(told(&mut boss).1.contains("kept in"));
    d.app.rooms.send(&d.app, &d.file, RoomMsg::From { client: "boss".into(), msg: ToServer::Resync });
    leave(&d.app, &d.file, "boss");
    assert_eq!(quiet(&mut d.open("boss")), Vec::<String>::new());
}

/// The server still had the lost connection: what it said there never arrived.
#[tokio::test]
async fn who_comes_back_over_a_lost_connection_is_told() {
    let d = xlsx().await;
    let mut boss = d.open("boss");
    has_typed(&d, &mut boss, "C1", "from boss");
    assert_eq!(d.upload("ed", &sheet("third")).await.status, 200);
    told(&mut boss);
    let user = crate::auth::users(&d.app.store).into_iter().find(|u| u.username == "boss");
    let mut again = join_as(&d.app, &d.file, "boss again", "boss", user, true);
    assert_eq!(told(&mut again).1, in_the_folder(UPLOADED, &d.copy().0));
}

/// Nobody was left: the file was closed meanwhile.
#[tokio::test]
async fn who_was_the_only_one_is_told_as_well() {
    let d = xlsx().await;
    let mut boss = d.open("boss");
    let (begun, go) = d.saves_wait();
    d.typed(&mut boss, "C1", "from boss");
    leave(&d.app, &d.file, "boss");
    wait_until(|| begun.load(SeqCst));
    std::fs::write(&d.full, sheet("third")).unwrap();
    go.store(true, SeqCst);
    wait_until(|| !is_open(&d.app, &d.file));
    assert!(!is_open(&d.app, &d.file));
    assert_eq!(told(&mut d.open("boss")).1, in_the_folder(OUTSIDE.split(" (").next().unwrap(), &d.copy().0));
}

/// Somebody the folder isn't shared with has a copy of their own, and is told that one.
#[tokio::test]
async fn who_may_not_open_the_folder_is_told_their_own_copy() {
    let d = xlsx().await;
    let (mut boss, mut ed) = (d.open("boss"), d.open("ed"));
    has_typed(&d, &mut ed, "C1", "from ed");
    leave(&d.app, &d.file, "ed");
    assert_eq!(d.upload("boss", &sheet("third")).await.status, 200);
    told(&mut boss);
    let words = told(&mut d.open("ed")).1;
    assert!(words.starts_with(&format!("{UPLOADED}. {MINE} \u{201c}")) && words.ends_with("\u{201d} at the top of your own files."), "{words}");
}

/// Two sheets don't fit in a .csv: that copy is told as well.
#[tokio::test]
async fn who_added_a_sheet_to_a_csv_and_left_is_told() {
    let d = Desk::csv().await;
    let (mut boss, mut ed) = (d.open("boss"), d.open("ed"));
    let (begun, go) = d.saves_wait();
    edit(&d.app, &d.file, &mut boss, "home.insertSheet", json!({}));
    wait_until(|| begun.load(SeqCst));
    leave(&d.app, &d.file, "boss");
    go.store(true, SeqCst);
    assert!(told(&mut ed).1.contains("kept in"));
    let want = in_the_folder("This kind of file holds one sheet, so a second one can't be saved in it", &d.copy().0);
    assert_eq!(told(&mut d.open("boss")).1, want);
}

/// A workbook under a text file's name follows into its copy, and only a note says where. "Saved" takes that note away,
/// so what is said about the next version names the copy.
#[tokio::test]
async fn a_new_version_says_where_the_copy_that_followed_is() {
    for opens in [true, false] {
        let d = Desk::csv().await;
        let mut boss = d.open("boss");
        let mut two = Session::new();
        two.execute("file.new", json!({})).unwrap();
        two.execute("home.insertSheet", json!({"name": "Two"})).unwrap();
        two.execute("cell.set", json!({"cell": "A1", "input": "food"})).unwrap();
        std::fs::write(&d.full, gridcraft_engine::io::save_bytes(&two.active().unwrap().wb, "t.xlsx").unwrap()).unwrap();
        assert!(told(&mut boss).0, "it opens as the workbook it is");
        d.typed(&mut boss, "C1", "from boss");
        while !matches!(next(&mut boss), ToClient::NotSaved { why } if why.contains("kept in")) {}
        let name = d.copy().0;
        let new = if opens { THIRD.to_vec() } else { locked(0) };
        assert_eq!(d.upload("boss", &new).await.status, 200);
        let (reset, words) = told(&mut boss);
        assert!(reset == opens && words.contains(&format!("kept in \u{201c}{name}\u{201d} in the same folder")), "{words}");
        assert_eq!(d.copies().len(), 1);
    }
}

const THIRD: &[u8] = b"a,b\nthird,3\n";

/// The name decides how a file is opened: another name is a reason to try again, also when its bytes are the same.
#[tokio::test]
async fn a_new_name_is_a_reason_to_try_again() {
    let d = xlsx().await;
    let mut boss = d.open("boss");
    std::fs::write(&d.full, THIRD).unwrap();
    assert_eq!(told(&mut boss), (false, format!("{OUTSIDE}, {DAMAGED}.")));
    // Still not its real name: nothing new to say.
    rename(&d, "Plan 2.xlsx").await;
    assert_eq!(quiet(&mut boss), Vec::<String>::new(), "the same again");
    assert!(refused(&d, &mut boss, "C1").is_some());
    let real = d.folder.join("Plan 2.csv");
    std::fs::rename(d.folder.join("Plan 2.xlsx"), &real).unwrap();
    assert_eq!(told(&mut boss), (true, format!("{OUTSIDE}, so it was opened again.")));
    assert!(d.shown().contains("third"));
    let mut taken = false;
    wait_until(|| {
        taken = refused(&d, &mut boss, "C1").is_none();
        taken
    });
    assert!(taken);
}

async fn rename(d: &Desk, name: &str) {
    let to = format!("/api/files/{}/rename?name={}", d.file, name.replace(' ', "%20"));
    let g = send(&d.app, &d.ip, "POST", &to, &d.cookies["boss"], &[], vec![]).await;
    assert_eq!(g.status, 200, "{:?}", g.json);
}
