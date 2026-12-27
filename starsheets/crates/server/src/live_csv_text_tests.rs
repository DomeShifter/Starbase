//! Card 668: a .csv or .tsv keeps every cell nobody changed letter for letter when the room saves it. Every
//! test compares the bytes on disk before and after an edit somewhere else in the file.
use super::*;

/// Dates of the UK, a column of dates that can be read both ways, leading and closing zeros, a number of
/// 20 digits, quotes that were needed and quotes that weren't, a comma in a number, a word with spaces.
pub(crate) const FILE: &str = "Day,Due,Code,Price,Account,Note,Total\r\n\
31/05/2026,03/04/2026,007,1.50,12345678901234567890,\"Smith, \"\"Jo\"\"\",\"1,200.00\"\r\n\
01/06/2026,05/04/2026,0800,2.00,00012345678901234567,\"plain\", spaced \r\n\
5/6/2026,06/07/2026,1e5,10%,-0,TRUE,true\r\n";

fn open(name: &str, bytes: &[u8]) -> (Shared, String, std::path::PathBuf) {
    let (app, file, dir) = app_named(false, name);
    std::fs::write(dir.join(name), bytes).unwrap();
    (app, file, dir)
}

/// The file after `input` was typed in `cell` and the room saved it.
fn after(name: &str, bytes: &[u8], cell: &str, input: &str) -> Vec<u8> {
    let (app, file, dir) = open(name, bytes);
    let mut a = join(&app, &file, "a");
    edit(&app, &file, &mut a, "cell.set", json!({"cell": cell, "input": input}));
    wait_until(|| std::fs::read(dir.join(name)).unwrap() != bytes);
    let now = std::fs::read(dir.join(name)).unwrap();
    let _ = std::fs::remove_dir_all(dir);
    now
}

fn shown(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

#[test]
fn one_edit_leaves_every_other_cell_as_it_was() {
    let tabs = FILE.replace("\"Smith, \"\"Jo\"\"\"", "Smith").replace("\"1,200.00\"", "1,200.00").replace("spaced ", "word").replace(',', "\t");
    for (name, text) in [("t.csv", FILE.to_string()), ("t.tsv", tabs)] {
        let want = text.replacen("Day", "Date", 1);
        assert_eq!(shown(&after(name, text.as_bytes(), "A1", "Date")), want, "{name}");
    }
}
