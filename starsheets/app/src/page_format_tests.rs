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

/// Card 668: the page's own save writes back every cell nobody changed letter for letter.
#[test]
fn the_pages_own_save_keeps_the_text_of_every_other_cell() {
    let text = "Day,Due,Code,Price,Account,Note\r\n31/05/2026,03/04/2026,007,1.50,12345678901234567890,\"Smith, \"\"Jo\"\"\"\r\n\
                01/06/2026,05/04/2026,0800,2.00,00012345678901234567,\"plain\"\r\n";
    let s = changed("Budget.csv", text);
    let sent = page_bytes(&s.active().unwrap().wb, Some("Budget.csv")).unwrap();
    assert_eq!(String::from_utf8_lossy(&sent), text.replacen("03/04/2026", "850", 1));
}
