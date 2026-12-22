//! Card 411: opening a file never renames it on the server; a title the person changed does.

use crate::filename::{rename_to, stem};
use gridcraft_engine::Session;
use serde_json::json;

/// The server's file `name`, opened as files.rs opens it (`Reply::Opened`).
fn opened(name: &str) -> Session {
    let mut s = Session::new();
    s.execute("file.new", json!({})).unwrap();
    s.execute("cell.set", json!({"cell": "A1", "input": "x"})).unwrap();
    let format = if name.ends_with(".csv") { "csv" } else { "xlsx" };
    let file = s.execute("file.saveBytes", json!({"format": format})).unwrap()["base64"].clone();
    s.execute("file.open", json!({"name": name, "base64": file})).unwrap();
    let d = s.active_mut().unwrap();
    d.title = stem(name);
    d.path = None;
    s
}

#[test]
fn opening_a_file_never_renames_it() {
    for name in
        ["Report.xlsx", "Report.xlsx.xlsx", "Rows.csv.xlsx", "Report.xlsx.csv", "Budget 2.5.xlsx", "v1.2.final.xlsx", "a.b.csv", "Żółć 東京.xlsx"]
    {
        assert_eq!(rename_to(opened(name).active().unwrap(), name), None, "{name}");
    }
}

#[test]
fn a_changed_title_renames_the_file() {
    for (name, title, want) in [
        ("Report.xlsx.xlsx", "Report", Some("Report")),
        ("Report.xlsx", "Budget 2.5", Some("Budget 2.5")),
        ("Report.xlsx", "Budget.csv", Some("Budget")),
        // An imported file's title can carry its ending; the server's file has its own.
        ("Data.xlsx", "Data.csv", None),
        ("Report.xlsx", "  ", None),
        ("Report.xlsx", "", None),
    ] {
        let mut s = opened(name);
        s.active_mut().unwrap().title = title.into();
        assert_eq!(rename_to(s.active().unwrap(), name).as_deref(), want, "{name} titled {title:?}");
    }
}
