//! Version history for Slides (card 151): turns the server's `history` reply into the rows of the
//! shared panel (`starbase_design::ui::version_history`). Plain data, tested natively; the web side
//! (fetching, preview, restore) is in `history_web.rs`.

#![cfg_attr(not(target_arch = "wasm32"), allow(dead_code, reason = "used by the web-only history panel"))]
use serde_json::Value as Json;
use starbase_design::ui::version_history::{Mark, VersionRow, Ymd};

/// The panel's id for the file as it is now (the server calls it "current").
pub const CURRENT: u64 = u64::MAX;

/// What one `GET api/files/{id}/history` reply holds for the panel.
#[derive(Debug, Default, PartialEq)]
pub struct Listing {
    /// Newest first; the first is the current version.
    pub rows: Vec<VersionRow>,
    /// Panel id → the server's version id (`"current"` for [`CURRENT`]).
    pub ids: Vec<(u64, String)>,
    /// From the server, never guessed: viewers see the list but can't restore or name.
    pub can_restore: bool,
    /// Older versions wait behind "Load more" (`history?before=…`).
    pub more: bool,
}

impl Listing {
    /// The server's version id for a panel id.
    pub fn server_id(&self, v: u64) -> Option<&str> {
        self.ids.iter().find(|(k, _)| *k == v).map(|(_, s)| s.as_str())
    }

    /// The oldest version listed (for `history?before=`).
    pub fn oldest(&self) -> Option<&str> {
        self.ids.iter().rev().find(|(k, _)| *k != CURRENT).map(|(_, s)| s.as_str())
    }

    /// Adds the next page of older versions (from "Load more").
    pub fn append(&mut self, older: Listing) {
        for (row, id) in older.rows.into_iter().zip(older.ids) {
            if row.mark != Mark::Current && !self.ids.iter().any(|(k, _)| *k == id.0) {
                self.rows.push(row);
                self.ids.push(id);
            }
        }
        self.more = older.more;
    }
}

/// Reads the reply. `local` turns Unix seconds into the browser's local date and "HH:MM".
pub fn listing(j: &Json, local: &dyn Fn(i64) -> (Ymd, String)) -> Listing {
    let mut out =
        Listing { can_restore: j["can_restore"].as_bool().unwrap_or(false), more: j["more"].as_bool().unwrap_or(false), ..Listing::default() };
    let mut add = |key: u64, id: String, e: &Json, mark: Mark| {
        let (date, time) = local(e["saved"].as_i64().unwrap_or(0));
        let text = |k: &str| e[k].as_str().map(str::trim).filter(|s| !s.is_empty()).map(str::to_string);
        let mark = match (mark, text("auto").as_deref(), text("name")) {
            (Mark::Current, ..) => Mark::Current,
            (_, Some("before-restore"), _) => Mark::BeforeRestore,
            (_, _, Some(_)) => Mark::Named,
            _ => Mark::Saved,
        };
        out.rows.push(VersionRow {
            v: key,
            date,
            time,
            who: text("author").unwrap_or_else(|| "Someone".into()),
            name: text("name"),
            summary: text("summary"),
            mark,
        });
        out.ids.push((key, id));
    };
    if j["current"].is_object() {
        add(CURRENT, "current".into(), &j["current"], Mark::Current);
    }
    for (i, e) in j["versions"].as_array().into_iter().flatten().enumerate() {
        let Some(id) = e["v"].as_str() else { continue };
        // The server's running number when it has one; otherwise a stable one from the list.
        let key = e["number"].as_u64().unwrap_or(1_000_000_000 - i as u64);
        add(key, id.to_string(), e, Mark::Saved);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn local(s: i64) -> (Ymd, String) {
        (Ymd::new(2026, 11, 30), format!("{:02}:{:02}", (s / 3600) % 24, (s / 60) % 60))
    }

    #[test]
    fn reads_current_named_before_restore_and_flags() {
        let j = json!({
            "can_restore": false, "more": true,
            "current": { "saved": 3600, "author": "ann" },
            "versions": [
                { "v": "v3.pptx", "number": 3, "saved": 120, "author": "bob", "name": "  Final  " },
                { "v": "v2.pptx", "number": 2, "saved": 60, "author": "", "auto": "before-restore" },
                { "v": "v1.pptx", "number": 1, "saved": 0, "author": "ann", "summary": "Changed 2 slides" },
                { "nov": true }
            ]
        });
        let l = listing(&j, &local);
        assert!(!l.can_restore && l.more);
        assert_eq!(l.rows.iter().map(|r| r.mark).collect::<Vec<_>>(), [Mark::Current, Mark::Named, Mark::BeforeRestore, Mark::Saved]);
        assert_eq!(l.rows[0].v, CURRENT);
        assert_eq!(l.rows[1].name.as_deref(), Some("Final"));
        assert_eq!(l.rows[2].who, "Someone");
        assert_eq!(l.rows[3].second_line(), "Changed 2 slides");
        assert_eq!(l.rows[1].time, "00:02");
        assert_eq!(l.server_id(3), Some("v3.pptx"));
        assert_eq!(l.server_id(CURRENT), Some("current"));
        assert_eq!(l.oldest(), Some("v1.pptx"));
    }

    #[test]
    fn load_more_appends_older_without_duplicates() {
        let first = json!({ "can_restore": true, "more": true, "current": { "saved": 9 }, "versions": [{ "v": "b", "number": 2, "saved": 5 }] });
        let next = json!({ "more": false, "current": { "saved": 9 }, "versions": [{ "v": "b", "number": 2 }, { "v": "a", "number": 1 }] });
        let mut l = listing(&first, &local);
        l.append(listing(&next, &local));
        assert_eq!(l.ids.iter().map(|i| i.1.as_str()).collect::<Vec<_>>(), ["current", "b", "a"]);
        assert!(!l.more && l.can_restore, "can_restore stays from the first page");
    }

    #[test]
    fn missing_or_broken_reply_is_empty_and_read_only() {
        let l = listing(&json!({}), &local);
        assert!(l.rows.is_empty() && !l.can_restore && !l.more);
    }
}
