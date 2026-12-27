//! Card 667: a .csv or .tsv holds one sheet. A workbook with more is never written into it: the file stays as it
//! is and everything goes, once, into an .xlsx copy beside it. Every test reads the bytes on disk.
use super::*;

pub(crate) fn text_of(dir: &std::path::Path, name: &str) -> String {
    std::fs::read_to_string(dir.join(name)).unwrap()
}

/// The .xlsx copies in the folder.
pub(crate) fn copies(dir: &std::path::Path) -> Vec<String> {
    let names = std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned());
    names.filter(|n| n.ends_with(".xlsx") && std::fs::metadata(dir.join(n)).unwrap().len() > 0).collect()
}

/// Every sheet's name and what its first ten rows hold.
pub(crate) fn sheets(dir: &std::path::Path, name: &str) -> Vec<(String, String)> {
    let (wb, _) = gridcraft_engine::io::open_bytes(name, &std::fs::read(dir.join(name)).unwrap()).unwrap();
    let cell = |s: &gridcraft_engine::model::Sheet, at: &str| s.value(gridcraft_engine::core::CellRef::parse(at).unwrap()).to_text().unwrap();
    let text =
        |s| ["A", "B", "C"].iter().flat_map(|c| (1..=10).map(move |r| format!("{c}{r}"))).map(move |at| cell(s, &at)).filter(|t| !t.is_empty());
    wb.sheets.iter().map(|s| (s.name.clone(), text(s).collect::<Vec<_>>().join(" "))).collect()
}

/// Everything the room says until `done` is said (the tab takes in what changes its copy).
fn hear_until(t: &mut Tab, done: impl Fn(&ToClient) -> bool) -> Vec<ToClient> {
    let mut all = Vec::new();
    loop {
        let m = next(t);
        if let ToClient::Reset { workbook, .. } = &m {
            sync::set_workbook(&mut t.session, sync::workbook_from_json(workbook, None).unwrap());
            t.session.sync_log = Some(Vec::new());
        }
        let last = done(&m);
        all.push(m);
        if last {
            return all;
        }
    }
}

fn kept_message(m: &ToClient) -> bool {
    matches!(m, ToClient::Message { text } if text.contains("holds one sheet"))
}

#[test]
fn a_second_sheet_goes_into_one_copy_and_the_file_stays() {
    for name in ["t.csv", "t.CSV", "t.tsv"] {
        for typed in [false, true] {
            let at = format!("{name}, typed: {typed}");
            let (app, file, dir) = app_named(false, name);
            let mut a = join(&app, &file, "a");
            let mut b = join(&app, &file, "b");
            edit(&app, &file, &mut a, "cell.set", json!({"cell": "A3", "input": "first"}));
            wait_until(|| text_of(&dir, name).contains("first"));
            let was = text_of(&dir, name);
            // Within one pause: a word on the first sheet, the new sheet, and perhaps a word there.
            edit(&app, &file, &mut a, "cell.set", json!({"cell": "A4", "input": "late"}));
            edit(&app, &file, &mut a, "home.insertSheet", json!({"name": "Two"}));
            if typed {
                edit(&app, &file, &mut a, "cell.set", json!({"cell": "A1", "input": "second"}));
            }
            let inserted = a.cseq;
            let heard = hear_until(&mut a, kept_message);
            // "Saved" (of the first word) came before these changes, and then only of the file read again.
            let applied = heard.iter().rposition(|m| matches!(m, ToClient::Applied { cseq, .. } if *cseq == inserted)).unwrap();
            let reset = heard.iter().position(|m| matches!(m, ToClient::Reset { .. })).unwrap();
            assert!(!heard[applied..reset].iter().any(|m| matches!(m, ToClient::Saved { .. })), "{at}: {heard:?}");
            let Some(ToClient::Message { text }) = heard.last() else { panic!() };
            assert!(text.contains(".xlsx") && text.contains("in the same folder"), "{at}: {text}");
            hear_until(&mut b, kept_message);
            assert_eq!(text_of(&dir, name), was, "{at}: the file is as it was");
            let copy = copies(&dir);
            assert_eq!(copy.len(), 1, "{at}: {copy:?}");
            assert!(text.contains(&copy[0]), "{at}: {text}");
            let held = sheets(&dir, &copy[0]);
            assert_eq!(held.len(), 2, "{at}: {held:?}");
            assert!(held[0].1.contains("first late") && held[1].0 == "Two", "{at}: {held:?}");
            assert_eq!(held[1].1, if typed { "second" } else { "" }, "{at}");
            // The page shows the file again: what is typed now goes into it, and there is no second copy.
            assert_eq!(a.session.active().unwrap().wb.sheets.len(), 1, "{at}");
            edit(&app, &file, &mut a, "cell.set", json!({"cell": "A5", "input": "after"}));
            wait_until(|| text_of(&dir, name).contains("after"));
            assert!(text_of(&dir, name).contains("first"), "{at}");
            assert_eq!(copies(&dir), copy, "{at}: one copy, not one for each save");
            let _ = std::fs::remove_dir_all(dir);
        }
    }
}

/// The control: where sheets fit, they are saved, and there is no copy.
#[test]
fn an_xlsx_still_gets_its_second_sheet() {
    let (app, dir, file) = {
        let dir = crate::testapp::temp_folder("starsheets-live");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("t.xlsx"), gridcraft_engine::io::save_bytes(&Workbook::new(), "t.xlsx").unwrap()).unwrap();
        let store = Store { root: dir.clone(), keep: 3, spaces: false };
        let file = store.synced_index().unwrap().keys().next().unwrap().clone();
        (Arc::new(App::for_test(store).base(dir.clone()).location(String::new()).auth(false).build()), dir, file)
    };
    let mut a = join(&app, &file, "a");
    let had = a.session.active().unwrap().wb.sheets.len();
    edit(&app, &file, &mut a, "home.insertSheet", json!({"name": "Two"}));
    edit(&app, &file, &mut a, "cell.set", json!({"cell": "A1", "input": "second"}));
    wait_until(|| sheets(&dir, "t.xlsx").iter().any(|(_, t)| t == "second"));
    assert_eq!(sheets(&dir, "t.xlsx").len(), had + 1);
    assert_eq!(copies(&dir), ["t.xlsx"]);
    let _ = std::fs::remove_dir_all(dir);
}

/// A blank sheet that took the first one's place before any save is not a person emptying the file.
#[test]
fn a_blank_sheet_in_the_first_ones_place_never_empties_the_file() {
    let (app, file, dir) = app_named(false, "t.csv");
    let was = text_of(&dir, "t.csv");
    let mut a = join(&app, &file, "a");
    edit(&app, &file, &mut a, "home.insertSheet", json!({"name": "Two"}));
    edit(&app, &file, &mut a, "home.deleteSheet", json!({"sheet": 0}));
    assert_eq!(a.session.active().unwrap().wb.sheets.len(), 1);
    hear_until(&mut a, |m| kept_message(m) || matches!(m, ToClient::Saved { .. }));
    assert_eq!(text_of(&dir, "t.csv"), was);
    let _ = std::fs::remove_dir_all(dir);
}

/// Somebody who really empties the sheet gets an empty file, as always.
#[test]
fn a_person_can_empty_a_csv() {
    let (app, file, dir) = app_named(false, "t.csv");
    let mut a = join(&app, &file, "a");
    edit(&app, &file, &mut a, "edit.clearContents", json!({"range": "A1:B2"}));
    wait_until(|| text_of(&dir, "t.csv").trim_matches([',', '\r', '\n']).is_empty());
    assert!(copies(&dir).is_empty());
    let _ = std::fs::remove_dir_all(dir);
}

/// No room for the copy: the file stays, everybody hears why, nothing typed is dropped, and it is tried again.
#[test]
fn sheets_wait_in_the_room_while_no_copy_can_be_made() {
    let (app, file, dir) = app_named(false, "t.csv");
    let was = text_of(&dir, "t.csv");
    COPY_FAILS.lock().unwrap().push(dir.clone());
    let mut a = join(&app, &file, "a");
    edit(&app, &file, &mut a, "home.insertSheet", json!({"name": "Two"}));
    edit(&app, &file, &mut a, "cell.set", json!({"cell": "A1", "input": "second"}));
    hear_until(&mut a, |m| matches!(m, ToClient::NotSaved { .. }));
    assert_eq!(text_of(&dir, "t.csv"), was);
    assert!(copies(&dir).is_empty());
    assert_eq!(app.rooms.live_workbook(&file).unwrap().sheets.len(), 2, "still open, with everything");
    COPY_FAILS.lock().unwrap().retain(|d| *d != dir);
    hear_until(&mut a, kept_message);
    assert_eq!(sheets(&dir, &copies(&dir)[0])[1], ("Two".into(), "second".into()));
    assert_eq!(text_of(&dir, "t.csv"), was);
    let _ = std::fs::remove_dir_all(dir);
}

/// A .csv that is really a workbook with these sheets (name, A1), as an older Starbase could leave one.
fn old_workbook(held: &[(&str, &str)]) -> (Shared, String, std::path::PathBuf, Vec<u8>) {
    let (app, file, dir) = app_named(false, "t.csv");
    let mut s = Session::new();
    s.execute("file.new", json!({})).unwrap();
    for (name, text) in held {
        s.execute("home.insertSheet", json!({"name": name})).unwrap();
        s.execute("cell.set", json!({"cell": "A1", "input": text})).unwrap();
    }
    let mut wb = (*s.active().unwrap().wb).clone();
    wb.sheets.retain(|sh| held.iter().any(|(name, _)| *name == sh.name));
    wb.sheets.sort_by_key(|sh| held.iter().position(|(name, _)| *name == sh.name));
    wb.set_active_sheet(0);
    let was = gridcraft_engine::io::save_bytes(&wb, "t.xlsx").unwrap();
    std::fs::write(dir.join("t.csv"), &was).unwrap();
    (app, file, dir, was)
}

fn bytes_of(dir: &std::path::Path, name: &str) -> Vec<u8> {
    std::fs::read(dir.join(name)).unwrap()
}

fn not_saved_message(m: &ToClient) -> bool {
    matches!(m, ToClient::NotSaved { why } if why.contains("holds one sheet"))
}

/// Everything that is on its way to the tab now.
fn heard_so_far(t: &mut Tab) -> Vec<ToClient> {
    std::iter::from_fn(|| t.rx.try_recv().ok()).map(|m| serde_json::from_str(&m).unwrap()).collect()
}

/// The sheet with everything on it goes, a blank one is left: that empties nothing.
#[test]
fn a_blank_sheet_that_is_left_never_empties_an_old_workbook() {
    for typed_and_cleared in [false, true] {
        let (app, file, dir, was) = old_workbook(&[("Blank", ""), ("Data", "precious")]);
        let mut a = join(&app, &file, "a");
        assert_eq!(a.session.active().unwrap().wb.sheets.len(), 2);
        if typed_and_cleared {
            edit(&app, &file, &mut a, "cell.set", json!({"cell": "B2", "input": "x"}));
            edit(&app, &file, &mut a, "edit.clearContents", json!({"range": "B2"}));
        }
        edit(&app, &file, &mut a, "home.deleteSheet", json!({"sheet": 1}));
        hear_until(&mut a, |m| kept_message(m) || not_saved_message(m) || matches!(m, ToClient::Saved { .. }));
        assert_eq!(bytes_of(&dir, "t.csv"), was, "typed and cleared: {typed_and_cleared}");
        let _ = std::fs::remove_dir_all(dir);
    }
}

/// Typing in such a file: one copy, brought up to date at every pause; nothing on the page is reset.
#[test]
fn an_old_workbook_gets_one_copy_that_follows_the_typing() {
    let (app, file, dir, was) = old_workbook(&[("One", "rent"), ("Two", "food")]);
    let mut a = join(&app, &file, "a");
    let mut heard = Vec::new();
    for (row, word) in [(2, "first"), (3, "second"), (4, "third")] {
        edit(&app, &file, &mut a, "cell.set", json!({"cell": format!("A{row}"), "input": word}));
        wait_until(|| copies(&dir).iter().any(|c| sheets(&dir, c)[0].1.contains(word)));
        heard.extend(heard_so_far(&mut a));
    }
    let copy = copies(&dir);
    assert_eq!(copy.len(), 1, "{copy:?}");
    assert_eq!(sheets(&dir, &copy[0]), [("One".into(), "rent first second third".into()), ("Two".into(), "food".into())]);
    assert_eq!(bytes_of(&dir, "t.csv"), was, "the file is as it was");
    assert!(!heard.iter().any(|m| matches!(m, ToClient::Reset { .. } | ToClient::Saved { .. })), "{heard:?}");
    let told: Vec<_> = heard.iter().filter(|m| not_saved_message(m)).collect();
    assert_eq!(told.len(), 1, "said once: {told:?}");
    assert!(matches!(told[0], ToClient::NotSaved { why } if why.contains(&copy[0])), "{told:?}");
    // Who comes later hears it too.
    let b = join(&app, &file, "b");
    assert!(b.dirty.0 && b.dirty.1.as_ref().is_some_and(|why| why.contains(&copy[0])), "{:?}", b.dirty);
    assert_eq!(b.session.active().unwrap().wb.sheets[0].name, "One");

    // Somebody goes on in the copy: that stays, and what is typed here goes into another one.
    let theirs = gridcraft_engine::io::save_bytes(&Workbook::new(), "x.xlsx").unwrap();
    std::fs::write(dir.join(&copy[0]), &theirs).unwrap();
    edit(&app, &file, &mut a, "cell.set", json!({"cell": "A5", "input": "fourth"}));
    wait_until(|| copies(&dir).len() == 2);
    assert_eq!(bytes_of(&dir, &copy[0]), theirs);
    let other = copies(&dir).into_iter().find(|c| *c != copy[0]).unwrap();
    assert_eq!(sheets(&dir, &other)[0].1, "rent first second third fourth");
    hear_until(&mut a, |m| matches!(m, ToClient::NotSaved { why } if why.contains(&other)));
    assert_eq!(bytes_of(&dir, "t.csv"), was);
    // Everything is kept: the stop makes no third one.
    assert_eq!(app.rooms.stop(&app, Duration::from_secs(60)), super::super::stop::Stopped { clean: 1, ..Default::default() });
    assert_eq!(copies(&dir).len(), 2);
    let _ = std::fs::remove_dir_all(dir);
}

/// Once the file holds one sheet it is a .csv like any other: it is saved, and a person can empty it.
#[test]
fn an_old_workbook_with_one_sheet_left_is_saved_and_can_be_emptied() {
    let (app, file, dir, _) = old_workbook(&[("One", "rent"), ("Two", "food")]);
    let mut a = join(&app, &file, "a");
    edit(&app, &file, &mut a, "home.deleteSheet", json!({"sheet": 1}));
    hear_until(&mut a, |m| matches!(m, ToClient::Saved { .. }));
    assert_eq!(text_of(&dir, "t.csv").trim_end(), "rent");
    edit(&app, &file, &mut a, "edit.clearContents", json!({"range": "A1"}));
    hear_until(&mut a, |m| kept_message(m) || not_saved_message(m) || matches!(m, ToClient::Saved { .. }));
    assert_eq!(text_of(&dir, "t.csv").trim(), "", "emptied by a person");
    assert!(copies(&dir).is_empty());
    let _ = std::fs::remove_dir_all(dir);
}

/// Delete a sheet and take it back, before or after the save in between: both sheets are somewhere, always.
#[test]
fn a_deleted_sheet_that_is_taken_back_is_kept() {
    for saved_between in [false, true] {
        let (app, file, dir, was) = old_workbook(&[("One", "rent"), ("Two", "food")]);
        let mut a = join(&app, &file, "a");
        edit(&app, &file, &mut a, "cell.set", json!({"cell": "A3", "input": "typed"}));
        edit(&app, &file, &mut a, "home.deleteSheet", json!({"sheet": 1}));
        if saved_between {
            hear_until(&mut a, |m| matches!(m, ToClient::Saved { .. }));
        }
        ask_undo(&app, &file, &mut a);
        hear_until(&mut a, |m| kept_message(m) || not_saved_message(m));
        let copy = copies(&dir);
        assert_eq!(copy.len(), 1, "{copy:?}");
        assert_eq!(sheets(&dir, &copy[0]), [("One".into(), "rent typed".into()), ("Two".into(), "food".into())], "saved: {saved_between}");
        if saved_between {
            assert!(text_of(&dir, "t.csv").contains("typed"));
        } else {
            assert_eq!(bytes_of(&dir, "t.csv"), was);
        }
        let _ = std::fs::remove_dir_all(dir);
    }
}

/// The same for a .csv that had a second sheet for a moment: after the save it is like any other.
#[test]
fn a_csv_that_had_a_second_sheet_for_a_moment_can_be_emptied() {
    let (app, file, dir) = app_named(false, "t.csv");
    let mut a = join(&app, &file, "a");
    edit(&app, &file, &mut a, "cell.set", json!({"cell": "A3", "input": "typed"}));
    edit(&app, &file, &mut a, "home.insertSheet", json!({"name": "Two"}));
    edit(&app, &file, &mut a, "home.deleteSheet", json!({"sheet": 1}));
    hear_until(&mut a, |m| matches!(m, ToClient::Saved { .. }));
    assert!(text_of(&dir, "t.csv").contains("typed"));
    edit(&app, &file, &mut a, "edit.clearContents", json!({"range": "A1:B3"}));
    hear_until(&mut a, |m| kept_message(m) || matches!(m, ToClient::Saved { .. }));
    assert!(text_of(&dir, "t.csv").trim_matches([',', '\r', '\n']).is_empty(), "emptied by a person");
    assert!(copies(&dir).is_empty());
    let _ = std::fs::remove_dir_all(dir);
}
