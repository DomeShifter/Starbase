//! Card 668: a .csv or .tsv keeps its dates when the room saves it. Every test looks at the bytes on disk before and
//! after an edit somewhere else in the file.
use super::*;

/// Dates of the UK, in several forms, and a column of dates that can be read both ways.
const FILE: &str = "Day,Due,Seen,Sent,Made,Version\r\n\
31/05/2026,03/04/2026,2026-03-04,31.5.26,4 March 2026 09:30,1.2.3\r\n\
01/06/2026,05/04/2026,2026-12-14,1.6.26,14 May 2026 10:30,1.10.0\r\n\
12/11/2026,06/07/2026,2026-01-01,12.11.26,1 June 2026 23:59,2.0.1\r\n";

/// A server with sign-in where ada and bob have folders, and the file `name` with `bytes` in ada's. Ada's region is
/// `ada` (an index of Sheets' list), bob's the American one.
fn served(name: &str, bytes: &[u8], ada: Option<u64>) -> (Shared, String, std::path::PathBuf) {
    let app = crate::testapp::TestApp::new().named("csv-text").build();
    let users = ["ada", "bob"].map(|who| crate::auth::add(&app.store, who, who, "correct horse battery").unwrap());
    for (user, locale) in users.iter().zip([ada, Some(1)]) {
        if let Some(locale) = locale {
            let date = sync::region::LOCALES[locale as usize].2;
            let v = json!({"sheets.formats": {"v": {"locale": locale, "date": date}}});
            crate::spaces::change_settings(&app.store, user, &v, 1).unwrap();
        }
    }
    let path = format!("ada/{name}");
    let full = app.store.full(&path);
    std::fs::create_dir_all(full.parent().unwrap()).unwrap();
    std::fs::write(&full, bytes).unwrap();
    let id = app.store.synced_index().unwrap().iter().find(|(_, p)| **p == path).map(|(id, _)| id.clone()).unwrap();
    (app, id, full)
}

/// ada's tab.
fn adas(app: &Shared, file: &str) -> Tab {
    let ada = crate::auth::users(&app.store).into_iter().find(|u| u.username == "ada");
    join_as(app, file, "a", "a", ada, true)
}

/// Another tab of hers in the same file.
fn adas_second(app: &Shared, file: &str) -> Tab {
    let ada = crate::auth::users(&app.store).into_iter().find(|u| u.username == "ada");
    join_as(app, file, "b", "b", ada, true)
}

/// What the room holds in `cell`, as people see it.
fn shown(app: &Shared, file: &str, cell: &str) -> String {
    let wb = app.rooms.live_workbook(file).unwrap();
    gridcraft_engine::display::value_text(&wb, wb.sheet(0).unwrap(), gridcraft_engine::core::CellRef::parse(cell).unwrap())
}

/// The file after somebody whose region is `who` typed `input` in `cell`.
fn after(name: &str, text: &str, ada: Option<u64>, who: usize, (cell, input): (&str, &str)) -> String {
    let (app, file, full) = served(name, text.as_bytes(), ada);
    let mut a = adas(&app, &file);
    let (_, day_first, date, time, _) = sync::region::LOCALES[who];
    let _theirs = sync::InputLocale { day_first, date: date.into(), time: time.into(), ..Default::default() }.enter();
    edit(&app, &file, &mut a, "cell.set", json!({"cell": cell, "input": input}));
    wait_until(|| std::fs::read(&full).unwrap() != text.as_bytes());
    String::from_utf8(std::fs::read(&full).unwrap()).unwrap()
}

#[test]
fn one_edit_leaves_every_date_as_it_was() {
    for (name, text) in [("t.csv", FILE.to_string()), ("t.tsv", FILE.replace(',', "\t"))] {
        for (ada, who) in [(None, 0), (Some(1), 0), (Some(0), 1)] {
            assert_eq!(after(name, &text, ada, who, ("A1", "Date")), text.replacen("Day", "Date", 1), "{name}, {ada:?}, {who}");
        }
    }
}

#[test]
fn a_new_date_is_written_as_the_file_writes_them() {
    let (rows, end) = (FILE.trim_end_matches("\r\n"), "\r\n");
    // 4 March, typed by somebody in America.
    assert_eq!(after("t.csv", FILE, None, 1, ("A5", "3/4/2026")), format!("{rows}{end}04/03/2026,,,,,{end}"));
    assert_eq!(after("t.csv", "Day\r\n", None, 1, ("A2", "3/4/2026")), "Day\r\n04/03/2026\r\n");
    assert_eq!(after("t.csv", "Day\r\n", Some(1), 0, ("A2", "3/4/2026")), "Day\r\n4/3/2026\r\n");
}

/// The owner's region decides what 03/04/2026 is, whoever opens the file first.
#[test]
fn dates_that_read_both_ways_follow_the_owner() {
    for (ada, want) in [(None, "4"), (Some(0), "4"), (Some(1), "3")] {
        let (app, file, full) = served("t.csv", b"Due,Month\r\n03/04/2026,\r\n", ada);
        let mut a = adas(&app, &file);
        assert_eq!(shown(&app, &file, "A2"), "03/04/2026");
        edit(&app, &file, &mut a, "cell.set", json!({"cell": "B2", "input": "=MONTH(A2)"}));
        wait_until(|| std::fs::read_to_string(&full).unwrap().contains(&format!(",{want}")));
        assert_eq!(std::fs::read_to_string(&full).unwrap(), format!("Due,Month\r\n03/04/2026,{want}\r\n"), "{ada:?}");
        // The same for a file that imports it, and for the preview.
        assert_eq!(crate::text_region::of_file(&app.store, &file, "ada/t.csv").unwrap().day_first, want == "4");
    }
    let (app, ..) = served("t.csv", b"", Some(1));
    assert!(crate::text_region::of_file(&app.store, "none", "nobody/t.csv").unwrap().day_first, "no owner: day first");
}

/// A sheet can't hold all of it: it opens to read only, and nothing is ever written over it.
#[test]
fn a_file_cut_on_opening_can_only_be_read() {
    let wide = format!("a{}last\r\n1\r\n", ",".repeat(gridcraft_engine::core::MAX_COLS as usize));
    let (app, file, full) = served("t.csv", wide.as_bytes(), None);
    let mut a = adas(&app, &file);
    assert!(app.rooms.live_workbook(&file).unwrap().csv_cut);
    edit(&app, &file, &mut a, "cell.set", json!({"cell": "A1", "input": "typed"}));
    loop {
        match next_but_saved(&mut a) {
            ToClient::Rejected { why, .. } => break assert_eq!(why, gridcraft_engine::VIEW_ONLY),
            m => assert!(!matches!(m, ToClient::Applied { .. }), "taken"),
        }
    }
    assert_eq!(std::fs::read(&full).unwrap(), wide.as_bytes());
    // Made shorter outside Starbase: it can be changed again.
    std::fs::write(&full, "a\r\n1\r\n").unwrap();
    app.rooms.replaced(&file);
    loop {
        if let ToClient::Welcome { can_edit, .. } = next_but_saved(&mut a) {
            break assert!(can_edit);
        }
    }
}

/// Card 661: the others are told that its owner can only look at it, too.
#[test]
fn a_file_cut_on_opening_is_told_as_viewed() {
    let wide = format!("a{}last\r\n1\r\n", ",".repeat(gridcraft_engine::core::MAX_COLS as usize));
    for (bytes, want) in [(wide.as_str(), "view"), ("a\r\n1\r\n", "edit")] {
        let (app, file, _) = served("t.csv", bytes.as_bytes(), None);
        let mut a = adas(&app, &file);
        let _second = adas_second(&app, &file);
        let mut told = Vec::new();
        wait_until(|| {
            while let Ok(m) = a.rx.try_recv() {
                if let ToClient::People { people, .. } = serde_json::from_str(&m).unwrap() {
                    told = people.into_iter().map(|p| p.can).collect();
                }
            }
            told.len() == 2
        });
        assert_eq!(told, [want, want]);
    }
}

/// Card 668: the columns are as wide as their dates need, and that is no change to the file: opening writes nothing, and
/// neither does the next save write anything but the cell.
#[test]
fn opening_makes_room_for_the_dates_and_changes_nothing() {
    let (app, file, full) = served("t.csv", FILE.as_bytes(), None);
    let mut a = adas(&app, &file);
    let wb = app.rooms.live_workbook(&file).unwrap();
    let sheet = wb.sheet(0).unwrap();
    assert!((0..6).all(|c| sheet.col_width(c) >= sheet.default_col_width) && sheet.col_width(0) > 75.0 && sheet.col_width(4) > 100.0);
    let here = gridcraft_engine::io::open_bytes("t.csv", FILE.as_bytes()).unwrap().0;
    assert_eq!(sheet.cols, here.sheet(0).unwrap().cols, "a page that reads the file itself has the same");
    assert_eq!(a.dirty, (false, None), "opening is no change");
    edit(&app, &file, &mut a, "cell.set", json!({"cell": "A1", "input": "Date"}));
    wait_until(|| std::fs::read(&full).unwrap() != FILE.as_bytes());
    assert_eq!(std::fs::read_to_string(&full).unwrap(), FILE.replacen("Day", "Date", 1));
}

/// Numbers, codes and words in the forms people write them, in a file that the room saves after one edit.
#[test]
fn one_edit_leaves_every_field_as_it_was() {
    let text = "Code,Price,Account,Share,Size,Note,Total\r\n\
        007,1.50,12345678901234567890,10%,5 13/32,\"Smith, \"\"Jo\"\"\",\"1,200.00\"\r\n\
        0800,$2.00,00012345678901234567,7.50%,3 7/16,#N/A, spaced \r\n\
        1e5,.5,-0,+44 20 7946 0000,TRUE,true,'=1+1\r\n";
    for (cell, input, old, new) in [("A1", "Codes", "Code", "Codes"), ("B2", "2.555", "1.50", "2.555"), ("B2", "2", "1.50", "2.00")] {
        assert_eq!(after("t.csv", text, None, 0, (cell, input)), text.replacen(old, new, 1), "{input}");
    }
    let tabs = "Code\tPrice\tTotal\r\n007\t1.50\t1,200.00\r\n1e5\t.5\t$2.00\r\n";
    assert_eq!(after("t.tsv", tabs, None, 0, ("A1", "Codes")), tabs.replacen("Code", "Codes", 1));
}

/// What somebody else pastes as a value, or types as a date, over a price: the room holds it and saves it whole.
#[test]
fn a_value_written_over_a_price_by_somebody_else_is_saved_whole() {
    let text = "Item,Price,New\r\nA,1.50,2.555\r\nB,5 13/32,\r\n";
    for (id, p, old, new, held) in [
        ("edit.pasteSpecial", json!({"at": "B2", "what": "values"}), "1.50", "2.555", ("B2", "2.555")),
        ("edit.pasteSpecial", json!({"at": "B3", "what": "values"}), "5 13/32", "2.555", ("B3", "2.555")),
        ("edit.autoFill", json!({"source": "C2", "target": "B2:C2", "mode": "values"}), "1.50", "2.555", ("B2", "2.555")),
        ("cell.set", json!({"cell": "B2", "input": "10:30"}), "1.50", "10:30", ("B2", "10:30")),
        ("cell.set", json!({"cell": "B3", "input": "5 1/2"}), "5 13/32", "5 1/2", ("B3", "5 1/2")),
    ] {
        let (app, file, full) = served("t.csv", text.as_bytes(), None);
        let mut a = adas(&app, &file);
        a.session.execute("edit.copy", json!({"range": "C2"})).unwrap();
        edit(&app, &file, &mut a, id, p);
        wait_until(|| std::fs::read(&full).unwrap() != text.as_bytes());
        assert_eq!(std::fs::read_to_string(&full).unwrap(), text.replacen(old, new, 1), "{id} {new}");
        assert_eq!(shown(&app, &file, held.0), held.1, "{id} {new}");
    }
}

/// Numbers in forms that no number format gives, with two people in the file: each has them as the file writes them, and a
/// change by one is the only thing that changes for either.
#[test]
fn numbers_in_odd_forms_stay_for_everybody_who_is_there() {
    let text = "Item,Size,Part\r\nA,+1.5,1 10/16\r\nB,- 5,0 1/2\r\nC,\t2.5,12.5e-05\r\nD,5.0 %,$-5.00\r\n";
    let (app, file, full) = served("t.csv", text.as_bytes(), None);
    let (mut a, mut b) = (adas(&app, &file), adas_second(&app, &file));
    let held = |t: &Tab| String::from_utf8(gridcraft_engine::io::save_bytes(&t.session.active().unwrap().wb, "t.csv").unwrap()).unwrap();
    assert_eq!((held(&a), held(&b)), (text.into(), text.into()));
    edit(&app, &file, &mut b, "cell.set", json!({"cell": "B3", "input": "7"}));
    take_applied(&mut a);
    take_applied(&mut b);
    edit(&app, &file, &mut a, "cell.set", json!({"cell": "D2", "input": "=SUM(B2:B5)"}));
    take_applied(&mut a);
    take_applied(&mut b);
    let want = "Item,Size,Part,\r\nA,+1.5,1 10/16,11.05\r\nB,7,0 1/2,\r\nC,\t2.5,12.5e-05,\r\nD,5.0 %,$-5.00,\r\n";
    assert_eq!((held(&a), held(&b)), (want.into(), want.into()));
    wait_until(|| std::fs::read_to_string(&full).unwrap() == want);
}
