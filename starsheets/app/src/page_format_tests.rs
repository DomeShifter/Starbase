//! Card 667: the page saves a file itself when live editing can't connect. It sends the file's own format.

use crate::store::page_bytes;
use gridcraft_engine::Session;
use serde_json::json;

/// `name` opened from `text`, with B2 changed.
fn changed(name: &str, text: &str) -> Session {
    let mut s = Session::new();
    s.execute("file.open", json!({"name": name, "base64": gridcraft_engine::io::base64_encode(text.as_bytes())})).unwrap();
    s.execute("cell.set", json!({"cell": "B2", "input": "850"})).unwrap();
    s
}

#[test]
fn the_page_sends_a_file_in_its_own_format() {
    for (name, text, want) in [
        ("Budget.csv", "Item,Cost\r\nRent,1\r\n", "Item,Cost\r\nRent,850\r\n"),
        ("Budget.CSV", "Item;Cost\r\nRent;1\r\n", "Item;Cost\r\nRent;850\r\n"),
        ("Budget.tsv", "Item\tCost\r\nRent\t1\r\n", "Item\tCost\r\nRent\t850\r\n"),
    ] {
        let s = changed(name, text);
        let sent = page_bytes(&s.active().unwrap().wb, Some(name)).unwrap();
        assert_eq!(String::from_utf8_lossy(&sent), want, "{name}");
    }
    let s = changed("Budget.csv", "Item,Cost\r\nRent,1\r\n");
    let wb = &s.active().unwrap().wb;
    for name in [Some("Budget.xlsx"), Some("Budget.xlsm"), None] {
        let sent = page_bytes(wb, name).unwrap();
        let (back, _) = gridcraft_engine::io::open_bytes("back.xlsx", &sent).unwrap();
        assert!(sent.starts_with(b"PK\x03\x04") && back.sheets.len() == 1, "{name:?}");
    }
}

/// These can only be read: nothing is sent, and the words are the ones the server's own save gives.
#[test]
fn the_page_sends_nothing_for_a_format_that_cannot_be_written() {
    let s = changed("Budget.csv", "Item,Cost\r\nRent,1\r\n");
    let wb = &s.active().unwrap().wb;
    for name in ["Budget.ods", "Budget.xls", "Budget.xlsb"] {
        let why = page_bytes(wb, Some(name)).expect_err(name);
        assert_eq!(why, gridcraft_engine::io::save_bytes(wb, name).unwrap_err().to_string(), "{name}");
        assert!(why.contains("Save as .xlsx"), "{name}: {why}");
    }
}

/// Card 668: the page's own save leaves every date as it was, whatever the region of whoever has it open.
#[test]
fn the_pages_own_save_keeps_every_date() {
    let text = "Day,No,Due,Sent\r\n31/05/2026,1,03/04/2026,31.5.26\r\n12/11/2026,2,05/04/2026,1.6.26\r\n";
    for (_, day_first, date, time, _) in starsheets_sync::region::LOCALES {
        let locale = starsheets_sync::InputLocale {
            day_first: *day_first,
            date: (*date).into(),
            time: (*time).into(),
            number: Some("#,##0.00".into()),
            decimal: Some(','),
            group: Some('.'),
        };
        let _turn = locale.enter();
        let s = changed("Budget.csv", text);
        let sent = page_bytes(&s.active().unwrap().wb, Some("Budget.csv")).unwrap();
        // What is typed as a plain number gets the person's own number format, as in any sheet.
        assert_eq!(String::from_utf8_lossy(&sent), text.replacen(",1,", ",850.00,", 1), "{date}");
    }
}

/// Card 668: a file that was cut on opening is not sent back.
#[test]
fn the_page_sends_nothing_for_a_file_that_was_cut_on_opening() {
    let wide = format!("a{}last\r\n1,2\r\n", ",".repeat(gridcraft_engine::core::MAX_COLS as usize));
    let s = changed("Budget.csv", &wide);
    assert_eq!(page_bytes(&s.active().unwrap().wb, Some("Budget.csv")).unwrap_err(), gridcraft_engine::io::CUT_FILE);
    let cut = crate::liveline::cut_on_opening;
    assert!(cut(&s, Some("Budget.csv")), "and it opens to read only");
    assert!(!cut(&changed("Budget.csv", "a,b\r\n"), Some("Budget.csv")));
    // Dropped into an empty tab it becomes an .xlsx, which is saved and can be changed.
    assert!(!cut(&s, None) && !cut(&s, Some("Budget.xlsx")));
    assert!(page_bytes(&s.active().unwrap().wb, None).is_ok());
}

/// Card 668: the columns of a .csv are as wide as its dates need. That comes with the file: nothing to save or to undo.
#[test]
fn a_csv_opens_with_room_for_its_dates_and_nothing_to_save() {
    let mut s = Session::new();
    let text = "Day,No\r\n31/05/2026,1\r\n";
    s.execute("file.open", json!({"name": "Budget.csv", "base64": gridcraft_engine::io::base64_encode(text.as_bytes())})).unwrap();
    let d = s.active().unwrap();
    let sheet = d.wb.sheet(0).unwrap();
    assert!(sheet.col_width(0) > 75.0 && sheet.col_width(1) == sheet.default_col_width, "{:?}", sheet.cols);
    assert!(!d.is_dirty() && d.undo.is_empty());
    assert_eq!(page_bytes(&d.wb, Some("Budget.csv")).unwrap(), text.as_bytes());
}

/// Card 668: neither does the page's own save change any other field.
#[test]
fn the_pages_own_save_keeps_the_text_of_every_other_field() {
    let text = "Code,Cost,Account,Share,Size,Note\r\n007,x,12345678901234567890,12.50%,5 13/32,\"Smith, \"\"Jo\"\"\"\r\n0800,\"1,200.00\",1e5,-0,true, spaced \r\n";
    let s = changed("Budget.csv", text);
    let sent = page_bytes(&s.active().unwrap().wb, Some("Budget.csv")).unwrap();
    assert_eq!(String::from_utf8_lossy(&sent), text.replacen(",x,", ",850,", 1));
}
