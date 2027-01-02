//! The parts of the Account windows (sign-in, Settings) that only turn data into words or choices.
//! `account/mod.rs` is built for the browser only, so nothing in it can be tested on the build box;
//! this file is built there too (declared in main.rs, card 348 slice A1), and its tests run.

use serde_json::{Value as Json, json};

/// "Stored on the server in <data folder name>/<user>": only the last part of the data folder.
pub(crate) fn stored_line(location: &str, username: &str) -> String {
    let folder = location.trim_end_matches('/').rsplit('/').next().filter(|f| !f.is_empty()).unwrap_or("the data folder");
    if username.is_empty() { format!("Stored on the server in {folder}") } else { format!("Stored on the server in {folder}/{username}") }
}

/// The server's dry-run answer for a pending folder.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum PathAnswer {
    Fine,
    Refused(String),
    /// The warning text and how many folders come off.
    Warn(String, usize),
}

impl PathAnswer {
    /// Reads a dry-run reply: 2xx fine, 409 `would_remove` a warning, anything else refused.
    pub(crate) fn from_reply(status: u16, v: &Json, into: &str) -> PathAnswer {
        match v["would_remove"].as_array() {
            Some(list) if status == 409 => {
                let names: Vec<String> = list.iter().map(entry_name).collect();
                PathAnswer::Warn(removal_warning(&names, into), names.len())
            }
            _ if (200..300).contains(&status) => PathAnswer::Fine,
            _ => PathAnswer::Refused(v["error"].as_str().unwrap_or("This folder can't be added.").to_string()),
        }
    }
}

/// The list's key in `GET api/library-paths` for a list name in the URL ("photos-only" → "photos_only").
pub(crate) fn list_key(kind: &str) -> &'static str {
    match kind {
        "photos" => "photos",
        "photos-only" => "photos_only",
        _ => "drive",
    }
}

/// A list entry's name: its label, else its last folder.
fn entry_name(e: &Json) -> String {
    match e["label"].as_str().filter(|l| !l.is_empty()) {
        Some(label) => label.to_string(),
        None => crate::folderpick::short_name(e["path"].as_str().unwrap_or_default()).to_string(),
    }
}

/// Card 170 warning before Save: "Saving will remove “Music” from the list, because it's inside “media”."
/// Names up to 3 folders, then "and N more".
pub(crate) fn removal_warning(names: &[String], into: &str) -> String {
    let q = |n: &String| format!("\u{201c}{n}\u{201d}");
    let shown: Vec<String> = names.iter().take(3).map(q).collect();
    let list = match (shown.len(), names.len().saturating_sub(3)) {
        (_, more) if more > 0 => format!("{} and {more} more", shown.join(", ")),
        (1, _) => shown[0].clone(),
        _ => format!("{} and {}", shown[..shown.len() - 1].join(", "), shown[shown.len() - 1]),
    };
    let (verb, it) = if names.len() == 1 { ("it's", "Its") } else { ("they're", "Their") };
    format!("Saving will remove {list} from the list, because {verb} inside \u{201c}{into}\u{201d}. {it} files stay where they are.")
}

/// The line over the list when backups miss pieces: deleted, or there and damaged.
pub(crate) fn backups_damaged_line(n: usize) -> Option<String> {
    let what = match n {
        0 => return None,
        1 => "1 backup can't".to_string(),
        n => format!("{n} backups can't"),
    };
    Some(format!(
        "Some files in the backup folder are missing or damaged. {what} be fully restored (marked below). Your files in Drive are not touched by this. To be safe, choose a new, empty folder for backups, click Back up now, and keep the old one."
    ))
}

/// Under a damaged backup: what isn't in it, as far as the server names it to this person.
pub(crate) fn backup_lacks_line(damaged: &Json) -> Option<String> {
    let shown: Vec<&str> = damaged["files"].as_array()?.iter().filter_map(Json::as_str).take(3).collect();
    let more = (damaged["count"].as_u64().unwrap_or(0) as usize).saturating_sub(shown.len());
    // Starbase's own folder has names that say nothing to anyone.
    let own = |n: &&str| n.split('/').next() == Some(".starsheets");
    let mut names: Vec<String> = shown.iter().filter(|n| !own(n)).map(|n| format!("\u{201c}{n}\u{201d}")).collect();
    if shown.iter().any(own) {
        names.push("part of what Starbase keeps for itself (accounts, older versions of files, settings)".into());
    }
    match (names.is_empty(), more) {
        (true, _) => None,
        (_, 0) => Some(format!("Not in it: {}", names.join(", "))),
        _ => Some(format!("Not in it: {} and {more} more", names.join(", "))),
    }
}

/// What the backups list shows (card 211): `off` (backups off and none to list, or still asking),
/// `off-list` (off, but backups are there to restore), `loading`, `none` or `list`.
pub(crate) fn backup_list_shown(enabled: bool, list: Option<&[Json]>) -> &'static str {
    match (enabled, list) {
        (false, Some([_, ..])) => "off-list",
        (false, _) => "off",
        (true, None) => "loading",
        (true, Some([])) => "none",
        (true, Some(_)) => "list",
    }
}

/// A list that couldn't be read: the server's (plain) message while backups are on; while they
/// are off, no backups and no error at all (card 211).
pub(crate) fn backup_list_failed(enabled: bool, e: String) -> Result<Vec<Json>, String> {
    if enabled { Err(e) } else { Ok(Vec::new()) }
}

/// How long ago, in words ("just now", "5 minutes ago", "3 days ago").
pub(crate) fn ago(secs: f64) -> String {
    let s = secs.max(0.0);
    let (n, unit) = if s < 120.0 {
        return "just now".into();
    } else if s < 7200.0 {
        ((s / 60.0) as u64, "minute")
    } else if s < 172_800.0 {
        ((s / 3600.0) as u64, "hour")
    } else {
        ((s / 86_400.0) as u64, "day")
    };
    format!("{n} {unit}s ago")
}

/// A Settings tab's one scroll area (card 205): the shared dialog scroll bar, its rect for the test hook.
pub(crate) fn settings_scroll<R>(
    ui: &mut egui::Ui,
    area: egui::ScrollArea,
    body: impl FnOnce(&mut egui::Ui) -> R,
) -> egui::scroll_area::ScrollAreaOutput<R> {
    let out = starbase_design::ui::dialog_scroll(ui, area, body);
    crate::house::target(ui.ctx(), "settings:scroll", out.inner_rect);
    out
}

/// Choices made in the Settings window that wait for its Save (card 130). Each keeps what to put back on Cancel.
#[derive(Default)]
pub(crate) struct SettingsDraft {
    /// The colour scheme before the first pick (the pick shows at once as a preview).
    pub(crate) scheme: Option<starbase_design::scheme::Scheme>,
    /// "Only on this computer" before the first change (card 142 slice 3b).
    pub(crate) only_here: Option<bool>,
    /// What Save sends to the account: only a scheme picked while the switch is off (review r1 S2).
    pub(crate) scheme_send: starbase_design::scheme::SchemeDraft,
    /// Sign-up switch and code before the first change.
    pub(crate) signup: Option<(bool, String)>,
    /// Link previews switch before the first change.
    pub(crate) preview: Option<bool>,
    /// Face recognition as picked (only while it differs from the server).
    pub(crate) faces: Option<bool>,
    /// AI tags fields picked: "on", "model", "describe".
    pub(crate) tags: serde_json::Map<String, Json>,
}

impl SettingsDraft {
    /// Names of what waits for Save, in tab order (test hook).
    pub(crate) fn waiting(&self) -> Vec<&'static str> {
        let mut w = Vec::new();
        if self.scheme.is_some() {
            w.push("appearance");
        }
        if self.faces.is_some() {
            w.push("faces");
        }
        for k in ["on", "model", "describe"] {
            if self.tags.contains_key(k) {
                w.push(match k {
                    "on" => "tags",
                    "model" => "tags-model",
                    _ => "tags-describe",
                });
            }
        }
        if self.signup.is_some() {
            w.push("signup");
        }
        if self.preview.is_some() {
            w.push("link-preview");
        }
        w
    }
}

/// The AI tags state as shown: the server's, with the choices waiting for Save laid over it.
pub(crate) fn overlay_tags(state: &Json, draft: &serde_json::Map<String, Json>) -> Json {
    let mut v = state.clone();
    if let Some(on) = draft.get("on") {
        v["on"] = on.clone();
    }
    if let Some(m) = draft.get("model") {
        v["model"] = m.clone();
        v["model_chosen"] = json!(true);
    }
    if let Some(d) = draft.get("describe") {
        v["describe"]["on"] = d.clone();
    }
    v
}

pub(crate) fn settings_labels(owner: bool) -> &'static [&'static str] {
    if owner { &["Appearance", "Photos", "Folders", "Backups"] } else { &["Appearance", "Photos", "Folders"] }
}

/// What a Settings > Folders row shows (card 139): the name (its label, else the folder's own
/// name) and the grey second line (where it is, or why it can't be reached).
#[derive(Debug, PartialEq)]
pub(crate) struct FolderRow {
    pub(crate) name: String,
    pub(crate) detail: String,
}

impl FolderRow {
    pub(crate) fn new(username: &str, path: &str, label: &str, available: bool) -> Self {
        let place = crate::folderlist::show_path(username, path);
        let name = if !label.is_empty() { label.to_string() } else { place.rsplit(" \u{203a} ").next().unwrap_or(&place).to_string() };
        let detail = if !available {
            "Can't use this folder: it was moved, its drive is not connected, or it is not one of your folders".to_string()
        } else if place == name {
            String::new()
        } else {
            place
        };
        FolderRow { name, detail }
    }
}

/// A list of folder paths from the server's api/storage reply (`key`: "folders" or "has_files").
pub(crate) fn storage_folders(v: &Json, key: &str) -> Vec<String> {
    v[key].as_array().into_iter().flatten().filter_map(|f| f.as_str().map(str::to_string)).collect()
}

/// Whether folder `f` ("" = the top) already holds Starbase files.
pub(crate) fn storage_has_files(v: &Json, f: &str) -> bool {
    if f.is_empty() { v["top_has_files"].as_bool().unwrap_or(false) } else { storage_folders(v, "has_files").iter().any(|h| h == f) }
}

/// The folders inside `at` for the storage picker, with "in use" / "has Starbase files" as dim
/// notes. The server's list is flat (every folder it can reach), so it is answered here.
pub(crate) fn storage_children(v: &Json, at: &str) -> (Vec<crate::folderpick::Folder>, Option<String>) {
    let all = storage_folders(v, "folders");
    let current = v["current"].as_str().unwrap_or("");
    let parent = |f: &str| f.rsplit_once('/').map_or("", |(p, _)| p).to_string();
    let note = |f: &str| {
        if f == current {
            "in use".to_string()
        } else if storage_has_files(v, f) {
            "has Starbase files".to_string()
        } else {
            String::new()
        }
    };
    let mut kids: Vec<crate::folderpick::Folder> = all
        .iter()
        .filter(|f| parent(f) == at)
        .map(|f| crate::folderpick::Folder {
            name: f.rsplit('/').next().unwrap_or(f).to_string(),
            note: note(f),
            inside: all.iter().any(|g| parent(g) == *f),
            blocked: None,
        })
        .collect();
    kids.sort_by_key(|f| f.name.to_lowercase());
    (kids, None)
}

#[cfg(test)]
#[path = "pure_tests.rs"]
mod tests;
