//! Details › Versions: Drive's "Manage versions" for any file, drawn with the same rows as the
//! editors' Version history panel (`starbase_design::ui::version_history`, card 151): rail marks,
//! day headings, grouped saves, "◆ Named versions", ⋮ with Name this version / Restore. The
//! server keeps the earlier versions of every file (`api/files/<id>/history`); people who can view
//! the file see the list too, only people who can change it restore or name (`can_restore` comes
//! from the server, never guessed). Drive extras: "Upload new version…" and "Download" for the
//! picked version. A restore is a new version; the server keeps a "Before restore" one first.

use eframe::egui::{self, RichText};
use serde_json::Value as Json;
use starbase_design::ui::version_history::{self as vh, Action, HistoryState, Mark, VersionRow, Ymd};

use crate::{house, theme};

/// What a click in Details › Versions asks for (`v` is the server's version id).
#[derive(Debug, PartialEq)]
pub(super) enum Act {
    Download(String),
    Restore(String),
    Name(String, String),
    Upload,
    LoadMore(String),
    Retry,
}

fn who(e: &Json) -> String {
    match e["author"].as_str().unwrap_or("") {
        "" => "someone".to_string(),
        a => a.to_string(),
    }
}

/// The browser's offset from UTC in seconds (0 off the web).
fn tz_offset() -> i64 {
    #[cfg(target_arch = "wasm32")]
    {
        (-js_sys::Date::new_0().get_timezone_offset() * 60.0) as i64
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        0
    }
}

/// Local day and "HH:MM" for a unix time shifted by `offset` seconds.
pub(super) fn local(unix: i64, offset: i64) -> (Ymd, String) {
    let t = unix + offset;
    let (days, secs) = (t.div_euclid(86_400), t.rem_euclid(86_400));
    // Civil date from days since 1970-01-01 (Howard Hinnant's algorithm).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u8;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u8;
    let y = (yoe + era * 400 + i64::from(m <= 2)) as i32;
    (Ymd::new(y, m, d), format!("{:02}:{:02}", secs / 3600, secs % 3600 / 60))
}

fn now() -> i64 {
    #[cfg(target_arch = "wasm32")]
    {
        (js_sys::Date::now() / 1000.0) as i64
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
    }
}

/// A fresh panel state for today's date (local).
pub(super) fn new_state() -> HistoryState {
    let mut st = HistoryState::new(local(now(), tz_offset()).0);
    st.open = true;
    // Drive has no side-by-side view of a version, and a copy is a Download here.
    st.can_compare = false;
    st.can_copy = false;
    st.can_download = true;
    st
}

/// The server's list as panel rows (current first, then newest first) and each row's version id
/// ("" for the current file).
pub(super) fn version_rows(list: &Json, offset: i64) -> (Vec<VersionRow>, Vec<String>) {
    let mut rows = Vec::new();
    let mut ids = Vec::new();
    let mut push = |e: &Json, mark: Mark, id: String| {
        let (date, time) = local(e["saved"].as_i64().or_else(|| e["modified"].as_i64()).unwrap_or(0), offset);
        let name = e["name"].as_str().filter(|s| !s.is_empty()).map(str::to_string);
        let summary = e["summary"].as_str().filter(|s| !s.is_empty()).map(str::to_string);
        let size = super::size_text(e["size"].as_u64().unwrap_or(0));
        // Drive shows how big each version is where the editors show what changed.
        let summary = Some(summary.map_or(size.clone(), |s| format!("{s} · {size}")));
        rows.push(VersionRow { v: ids.len() as u64, date, time, who: who(e), name, summary, mark });
        ids.push(id);
    };
    if list["current"].is_object() {
        push(&list["current"], Mark::Current, String::new());
    }
    for e in list["versions"].as_array().map(Vec::as_slice).unwrap_or_default() {
        let mark = if e["auto"].as_str() == Some("before-restore") { Mark::BeforeRestore } else { Mark::Saved };
        push(e, mark, e["v"].as_str().unwrap_or("").to_string());
    }
    (rows, ids)
}

/// The rows as shown ("16:40 · ann · Current version"), for the test hook.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub(super) fn rows(list: &Json) -> Vec<String> {
    version_rows(list, tz_offset()).0.iter().map(|r| format!("{} · {}", r.first_line(), r.second_line())).collect()
}

/// Details › Versions. `list` is the server's answer (None while loading; `{"error": …}` when it
/// failed); `st` the panel state, refreshed from the answer each frame.
pub(super) fn ui(ui: &mut egui::Ui, list: Option<&Json>, st: &mut HistoryState) -> Option<Act> {
    let mut act = None;
    let Some(list) = list else {
        ui.label(RichText::new("Loading…").size(house::BODY).color(theme::TEXT_DIM));
        return None;
    };
    st.error = list.get("error").is_some();
    st.can_restore = list["can_restore"].as_bool().unwrap_or(false);
    st.has_more = list["more"].as_bool().unwrap_or(false);
    st.restoring = false;
    if st.can_restore {
        let up = ui.add(house::secondary("Upload new version…"));
        house::target(ui.ctx(), "versions upload", up.rect);
        if up.clicked() {
            act = Some(Act::Upload);
        }
    } else {
        ui.label(RichText::new(vh::VIEWER_NOTE).size(house::BODY).color(theme::TEXT_DIM));
    }
    let (rows, ids) = version_rows(list, tz_offset());
    let id_of = |v: u64| ids.get(v as usize).cloned().unwrap_or_default();
    // Download the picked earlier version (the current file downloads from its own menu).
    let picked = st.selected.map(id_of).filter(|v| !v.is_empty());
    ui.add_space(house::XS);
    let d = ui.add_enabled(picked.is_some(), house::secondary("Download"));
    house::target(ui.ctx(), "versions download", d.rect);
    if d.clicked()
        && let Some(v) = picked
    {
        act = Some(Act::Download(v));
    }
    ui.add_space(house::S);
    let look = theme::look();
    let out = ui.allocate_ui(egui::vec2(ui.available_width(), 340.0), |ui| vh::version_list(ui, look, &rows, st)).inner;
    for (name, r) in &out.targets {
        house::target(ui.ctx(), name, *r);
    }
    for a in out.actions {
        act = match a {
            Action::Restore(v) if st.can_restore && !id_of(v).is_empty() => Some(Act::Restore(id_of(v))),
            // The current file is named as "current" (the next save carries the name on).
            Action::Name(v, n) if st.can_restore => Some(Act::Name(if v == 0 && ids[0].is_empty() { "current".into() } else { id_of(v) }, n)),
            Action::LoadMore => ids.last().cloned().map(Act::LoadMore),
            Action::Download(v) if !id_of(v).is_empty() => Some(Act::Download(id_of(v))),
            Action::Retry => Some(Act::Retry),
            _ => act,
        };
    }
    act
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn sample(can_restore: bool) -> Json {
        // 2026-11-30 16:40 UTC, then two earlier versions.
        json!({
            "can_restore": can_restore, "more": false,
            "current": { "author": "ann", "saved": 1_796_056_800, "size": 3 },
            "versions": [
                { "v": "20261130T0640", "author": "boss", "saved": 1_796_020_800, "size": 3, "name": "Final draft", "auto": "" },
                { "v": "20261129T1200", "author": "", "saved": 1_795_953_600, "size": 2048, "name": "", "auto": "before-restore" },
            ]
        })
    }

    #[test]
    fn local_dates_and_times() {
        assert_eq!(local(0, 0), (Ymd::new(1970, 1, 1), "00:00".into()));
        assert_eq!(local(1_796_056_800, 0), (Ymd::new(2026, 11, 30), "16:40".into()));
        // An hour east of UTC moves 23:30 to the next day.
        assert_eq!(local(1_796_081_400, 3600).0, Ymd::new(2026, 12, 1));
    }

    #[test]
    fn rows_from_the_server_list() {
        let (rows, ids) = version_rows(&sample(true), 0);
        assert_eq!(ids, vec!["", "20261130T0640", "20261129T1200"]);
        assert_eq!(rows.iter().map(|r| r.mark).collect::<Vec<_>>(), vec![Mark::Current, Mark::Saved, Mark::BeforeRestore]);
        assert_eq!(rows[1].second_line(), "Final draft");
        assert_eq!(rows[2].who, "someone");
        assert_eq!(rows[0].first_line(), "16:40 · ann");
        assert_eq!(rows[0].second_line(), "Current version");
    }

    #[test]
    fn drive_menu_has_no_compare_or_copy() {
        let st = new_state();
        assert!(st.open && !st.can_compare && !st.can_copy);
        assert_eq!(vh::menu_items(&st, false), vec!["Name this version", "Download", "Restore"]);
        assert_eq!(vh::menu_items(&st, true), vec!["Name this version"]);
    }

    fn draw(list: &Json, st: &mut HistoryState) {
        let ctx = egui::Context::default();
        ctx.run_ui(egui::RawInput::default(), |u| {
            super::ui(u, Some(list), st);
        })
        .textures_delta
        .clear();
    }

    #[test]
    fn viewers_see_the_list_but_cannot_restore() {
        let mut st = new_state();
        draw(&sample(false), &mut st);
        assert!(!st.can_restore);
        assert_eq!(vh::menu_items(&st, false), vec!["Download"], "viewer ⋮ offers Download on an older version");
        assert!(vh::menu_items(&st, true).is_empty(), "no ⋮ on the current version for a viewer");
        let mut st = new_state();
        draw(&sample(true), &mut st);
        assert!(st.can_restore);
    }

    #[test]
    fn error_answer_shows_the_error_state() {
        let mut st = new_state();
        draw(&json!({ "error": "offline" }), &mut st);
        assert!(st.error);
    }
}
