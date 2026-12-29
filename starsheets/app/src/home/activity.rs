//! Details › Activity: what happened to a file, newest first, as Google Drive lists it
//! ("Ada edited · 2 h ago"). The list comes from the server (`api/files/<id>/activity`), which
//! only answers people who can see the file.

use eframe::egui::{self, RichText};
use serde_json::Value as Json;

use crate::{house, theme};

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

/// "just now", "5 min ago", "2 h ago", "3 days ago", then the date.
pub(super) fn relative(then: i64, now: i64) -> String {
    let s = (now - then).max(0);
    match s {
        0..=59 => "just now".into(),
        60..=3599 => format!("{} min ago", s / 60),
        3600..=86_399 => format!("{} h ago", s / 3600),
        86_400..=2_591_999 => {
            let d = s / 86_400;
            if d == 1 { "yesterday".into() } else { format!("{d} days ago") }
        }
        _ => super::ago(then),
    }
}

/// One entry as a sentence: "Ada renamed it to Budget".
pub(super) fn sentence(e: &Json) -> String {
    let who = e["name"].as_str().unwrap_or("Someone");
    let detail = e["detail"].as_str().unwrap_or("");
    let with = |what: &str| format!("{who} {what} {detail}");
    match e["kind"].as_str().unwrap_or("") {
        "created" if detail.is_empty() => format!("{who} created it"),
        "created" => format!("{who} created it as {detail}"),
        "edited" => format!("{who} edited"),
        "renamed" => with("renamed it to"),
        "moved" => with("moved it to"),
        "shared" => with("shared it with"),
        "unshared" => with("stopped sharing it with"),
        "link" => with("changed the link:"),
        "commented" => format!("{who} commented"),
        "restored" => format!("{who} restored an earlier version"),
        "trashed" => format!("{who} moved it to the bin"),
        "put_back" => format!("{who} put it back from the bin"),
        other => format!("{who} {other}"),
    }
}

/// A shared drive's Activity line (card 303 slice 7b-B, `api/drives/<id>/activity`) as parts of a
/// sentence, names bold: "Ada added Bob to Family". `me` reads as "You" / "you"; a line of a kind
/// this app doesn't know is None (left out, never guessed at).
pub(super) fn drive_parts(e: &Json, me: &str, drive: &str) -> Option<Vec<(String, bool)>> {
    let person = |user: &str, shown: &str, you: &str| {
        let u = e[user].as_str().unwrap_or("");
        if !me.is_empty() && u == me {
            you.to_string()
        } else {
            e[shown].as_str().filter(|s| !s.is_empty()).unwrap_or(if u.is_empty() { "Someone" } else { u }).to_string()
        }
    };
    let (by, who) = (person("by", "name", "You"), person("who", "who_name", "you"));
    let item = e["item"].as_str().filter(|s| !s.is_empty()).unwrap_or("an item").to_string();
    let item = match e["count"].as_u64() {
        Some(c) if c > 1 => format!("{item} and {} more", c - 1),
        _ => item,
    };
    let b = |s: &str| (s.to_string(), true);
    let t = |s: &str| (s.to_string(), false);
    let role = match e["role"].as_str().unwrap_or("") {
        "manager" | "owner" => Some("a Manager"),
        "editor" | "edit" => Some("an Editor"),
        "viewer" | "view" => Some("a Viewer"),
        _ => None,
    };
    let mut p = vec![b(&by)];
    match e["kind"].as_str()? {
        "created" => p.extend([t(" created "), b(drive)]),
        "added" => p.extend([t(" added "), b(&who), t(" to "), b(drive)]),
        "removed" => p.extend([t(" removed "), b(&who), t(" from "), b(drive)]),
        "role" => match role {
            Some(r) => p.extend([t(" made "), b(&who), t(&format!(" {r}"))]),
            None => p.extend([t(" changed the role of "), b(&who)]),
        },
        "left" if e["reason"] == "account" => p.push(t("'s account was removed")),
        "left" => p.push(t(" left")),
        "moved_in" => p.extend([t(" moved "), b(&item), t(" into "), b(drive)]),
        "moved_out" => p.extend([t(" moved "), b(&item), t(" out of "), b(drive)]),
        "renamed" => p.extend([t(" renamed "), b(&item), t(" to "), b(e["item2"].as_str().unwrap_or("a new name"))]),
        "binned" => p.extend([t(" moved "), b(&item), t(" to the Bin")]),
        "restored" => p.extend([t(" restored "), b(&item), t(" from the Bin")]),
        _ => return None,
    }
    Some(p)
}

/// A drive line's sentence and time as the test hook shows them ("Ada added Bob to Family · 2 h ago").
pub(super) fn drive_row(e: &Json, me: &str, drive: &str) -> Option<String> {
    let s: String = drive_parts(e, me, drive)?.into_iter().map(|(w, _)| w).collect();
    Some(format!("{s} · {}", drive_time(e)))
}

/// A drive line's time (the server gives milliseconds).
pub(super) fn drive_time(e: &Json) -> String {
    relative(e["at"].as_i64().unwrap_or(0) / 1000, now())
}

/// The rows as shown ("Ada edited · 2 h ago"), for the test hook.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub(super) fn rows(list: &Json) -> Vec<String> {
    let now = now();
    list["activity"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default()
        .iter()
        .map(|e| format!("{} · {}", sentence(e), relative(e["at"].as_i64().unwrap_or(0), now)))
        .collect()
}

/// The list, or a note while it loads.
pub(super) fn ui(ui: &mut egui::Ui, list: Option<&Json>) {
    let Some(list) = list else {
        ui.label(RichText::new("Loading…").size(house::BODY).color(theme::text_dim()));
        return;
    };
    let entries = list["activity"].as_array().map(Vec::as_slice).unwrap_or_default();
    if entries.is_empty() {
        ui.label(RichText::new("No activity yet.").size(house::BODY).color(theme::text_dim()));
        return;
    }
    let now = now();
    egui::ScrollArea::vertical().max_height(300.0).show(ui, |ui| {
        for (i, e) in entries.iter().enumerate() {
            let text = format!("{} · {}", sentence(e), relative(e["at"].as_i64().unwrap_or(0), now));
            let r = ui.label(RichText::new(text).size(house::BODY).color(theme::text()));
            house::target(ui.ctx(), &format!("activity row {i}"), r.rect);
            ui.add_space(house::XS);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn times_and_sentences_read_like_drive() {
        assert_eq!(relative(1000, 1030), "just now");
        assert_eq!(relative(1000, 1000 + 2 * 3600 + 5), "2 h ago");
        assert_eq!(relative(1000, 1000 + 5 * 60), "5 min ago");
        assert_eq!(relative(1000, 1000 + 86_400), "yesterday");
        let t = |kind: &str, detail: &str| sentence(&json!({"name": "Ada", "kind": kind, "detail": detail}));
        assert_eq!(t("edited", ""), "Ada edited");
        assert_eq!(t("renamed", "Budget"), "Ada renamed it to Budget");
        assert_eq!(t("shared", "ann (can edit)"), "Ada shared it with ann (can edit)");
        assert_eq!(t("restored", "v3"), "Ada restored an earlier version");
        assert_eq!(t("created", ""), "Ada created it");
        assert_eq!(t("put_back", ""), "Ada put it back from the bin");
    }
}
