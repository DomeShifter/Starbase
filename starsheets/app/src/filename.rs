//! A spreadsheet's name in the app and on the server ("Budget" is "Budget.xlsx" there): when a
//! changed title renames the file (files.rs).

use gridcraft_engine::DocState;

/// A name without its spreadsheet extension (only known ones: "Budget v1.2" keeps its ".2").
pub(crate) fn stem(name: &str) -> String {
    match name.rsplit_once('.') {
        Some((s, ext)) if ["xlsx", "xlsm", "xls", "csv", "tsv", "ods", "txt"].contains(&ext.to_ascii_lowercase().as_str()) => s.to_string(),
        _ => name.to_string(),
    }
}

/// What the web app asks to call its version when someone else changed the file `name` (`None`: not on
/// the server yet). The server adds the ending.
#[cfg(any(target_arch = "wasm32", test))]
pub(crate) fn copy_name(name: Option<&str>) -> String {
    starbase_design::save_rules::conflicted_copy(&name.map_or("Untitled spreadsheet".into(), stem), "")
}

/// The name a workbook is saved under: an imported file's own name (renaming it in the title
/// changes that), else its title.
pub(crate) fn display_name(d: &DocState) -> String {
    match d.path.as_deref() {
        Some(p) => stem(p.rsplit(['/', '\\']).next().unwrap_or(p)),
        // An imported file's title can carry its extension ("Data.csv"): the server file is .xlsx.
        None => stem(&d.title),
    }
}

/// The name to give the server's file `server_name`, or `None` when the title still is that file's.
/// Opening "Report.xlsx.xlsx" titles it "Report.xlsx": that is its name, not one with an ending to
/// take off, so the title is compared as it is first.
pub(crate) fn rename_to(d: &DocState, server_name: &str) -> Option<String> {
    if d.path.is_none() && d.title == stem(server_name) {
        return None;
    }
    let want = display_name(d);
    (want != stem(server_name) && !want.trim().is_empty()).then_some(want)
}
