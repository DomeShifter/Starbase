//! The "AI tags" part of Settings → Photos (card 31, step 5): on/off, the model table with what each
//! choice costs, the download button and its progress, and how far tagging has got.
//! Talks to `GET/POST /api/photos/tags` and `POST /api/photos/tags/models` (see `docs/photos-api.md`);
//! the account dialog sends the calls, this file only draws and says what was asked for.

use crate::house;
use egui::{RichText, Ui};
use serde_json::{Value as Json, json};
use std::cell::RefCell;

/// What the owner sees for each model. The numbers are the card 31 trial's (4 cores, modern CPU).
pub(crate) struct ModelCost {
    pub key: &'static str,
    pub name: &'static str,
    pub download: &'static str,
    pub memory: &'static str,
    pub time: &'static str,
}

pub(crate) const MODELS: [ModelCost; 2] = [
    ModelCost { key: "standard", name: "Standard (recommended)", download: "372 MB", memory: "about 0.8 GB", time: "~22 min" },
    ModelCost { key: "light", name: "Light (for small servers)", download: "95 MB", memory: "about 0.3 GB", time: "~17 min" },
];

/// "372 MB · about 0.8 GB memory · ~22 min per 10,000 photos", the grey line under a model.
pub(crate) fn model_help(m: &ModelCost) -> String {
    format!("{} · {} memory · {} per 10,000 photos", m.download, m.memory, m.time)
}

/// What the owner asked for this frame.
#[derive(Debug, PartialEq)]
pub(crate) enum Ask {
    On(bool),
    Model(&'static str),
    Download,
    /// Descriptive search on or off (card 144).
    Describe(bool),
}

/// The descriptive-search switch's explanation (card 144).
pub(crate) const DESCRIBE_HELP: &str = "Lets search understand any phrase, such as \"red car at night\" or \"kids on a sofa\", not only the fixed tag words. Needs AI tags. Turning it on downloads a 1.1 GB text model and uses about 1.2 GB more memory while searching (freed after 5 minutes idle); it runs on this server only and nothing leaves it.";

/// What the descriptive-search row shows under its switch, from the settings answer's `describe`.
pub(crate) fn describe_line(d: &Json, tags_on: bool, downloading: bool) -> Option<String> {
    if d["on"].as_bool() != Some(true) {
        return None;
    }
    Some(if !tags_on {
        "Turn AI tags on first: descriptive search uses the pictures they have read.".into()
    } else if d["have"].as_bool() != Some(true) {
        if downloading { "Downloading the text model…".into() } else { "The text model is not on this server yet.".into() }
    } else if let Some(n) = d["note"].as_str().filter(|n| !n.is_empty() && *n != "Ready.") {
        n.to_string()
    } else {
        "On: type a description in the Photos search box and pick \"Photos of …\".".into()
    })
}

thread_local! {
    /// What the AI tags part shows, for the test hook (`account.aiTags`).
    static STATE: RefCell<Json> = const { RefCell::new(Json::Null) };
}

pub(crate) fn test_state() -> Json {
    STATE.with(|s| s.borrow().clone())
}

/// Memory key: a model was just picked, scroll its download progress into view when it appears.
const SHOW_PROGRESS: &str = "aitags-show-progress";

/// The heading and line shown once AI tags are on and no model is picked yet (card 110).
pub(crate) const PICK_TITLE: &str = "Choose a model";
pub(crate) const PICK_HELP: &str = "Nothing has been downloaded yet. Pick the model that suits this server below; picking it starts the download.";

/// Whether the owner has picked a model (card 110). An older server that doesn't say counts as
/// picked, as before.
pub(crate) fn model_chosen(state: &Json) -> bool {
    state["model_chosen"].as_bool() != Some(false)
}

/// The model the server says is chosen ("standard" when it says nothing).
pub(crate) fn current_model(state: &Json) -> &str {
    state["model"].as_str().filter(|k| MODELS.iter().any(|m| m.key == *k)).unwrap_or("standard")
}

/// Whether the server already has the file for `key`.
pub(crate) fn have_model(state: &Json, key: &str) -> bool {
    state["models"].as_array().is_some_and(|ms| ms.iter().any(|m| m["key"] == key && m["have"].as_bool() == Some(true)))
}

/// Download progress as a fraction and a line of text, while a download runs.
pub(crate) fn download_progress(state: &Json) -> Option<(f32, String)> {
    let d = &state["download"];
    if d["busy"].as_bool() != Some(true) {
        return None;
    }
    let got = d["got"].as_u64().unwrap_or(0);
    let total = d["total"].as_u64().unwrap_or(0);
    let mb = |b: u64| b as f64 / 1_000_000.0;
    if total == 0 {
        return Some((0.0, "Starting the download…".into()));
    }
    let frac = (got as f64 / total as f64).clamp(0.0, 1.0) as f32;
    Some((frac, format!("Downloading: {:.0} of {:.0} MB", mb(got.min(total)), mb(total))))
}

/// "Tagged 120 of 4,000 pictures (310 tags)" once there is something to say.
pub(crate) fn tagging_progress(state: &Json) -> Option<String> {
    let p = &state["progress"];
    let all = p["all"].as_u64()?;
    if all == 0 {
        return None;
    }
    let done = p["done"].as_u64().unwrap_or(0).min(all);
    let tags = p["tags"].as_u64().unwrap_or(0);
    Some(format!("Tagged {} of {} pictures ({} {}).", group(done), group(all), group(tags), if tags == 1 { "tag" } else { "tags" }))
}

/// 12345 → "12,345".
fn group(n: u64) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// Draws the part. `blocked` = the dialog is waiting for an answer; `face_busy` = a face model
/// download is running (one download at a time on the server).
pub(crate) fn ui(ui: &mut Ui, ctx: &egui::Context, state: Option<&Json>, blocked: bool, face_busy: bool) -> Option<Ask> {
    let mut ask = None;
    let Some(state) = state else {
        house::note(ui, "Loading AI tag settings…");
        STATE.with(|s| *s.borrow_mut() = json!({"loaded": false}));
        return None;
    };
    let can_toggle = state["can_toggle"].as_bool() == Some(true);
    let downloading = download_progress(state);
    let free = !blocked && downloading.is_none() && !face_busy;
    let mut on = state["on"].as_bool().unwrap_or(false);
    let r = house::switch_row(
        ui,
        "settings:ai-tags",
        "AI tags",
        "Suggests words for what is in each picture (beach, dog, cake…), so the search box finds them. Runs on this server only. Kept apart from your own labels.",
        &mut on,
        can_toggle && free,
    );
    if r.changed() {
        ask = Some(Ask::On(on));
    }
    house::gap(ui);
    // Card 110: turning AI tags on downloads nothing; the owner first picks a model here, seeing
    // what each one costs, and picking it is what starts the download.
    let chosen = model_chosen(state);
    let current = if chosen { current_model(state) } else { "" };
    if on && !chosen && can_toggle {
        let r = house::section(ui, PICK_TITLE);
        house::target(ctx, "settings:ai-tags-pick", r.rect);
        house::note(ui, PICK_HELP);
        ui.add_space(house::S);
    }
    for m in &MODELS {
        let label = if have_model(state, m.key) { format!("{} ✔", m.name) } else { m.name.to_string() };
        let r = ui.add_enabled(can_toggle && free, egui::RadioButton::new(current == m.key, RichText::new(label).size(house::BODY)));
        house::target(ctx, &format!("settings:ai-tags-model-{}", m.key), r.rect);
        if r.clicked() && current != m.key {
            ask = Some(Ask::Model(m.key));
            // Picking starts the download (card 203): bring its progress bar into view once it shows.
            ctx.data_mut(|d| d.insert_temp(egui::Id::unique(SHOW_PROGRESS), true));
        }
        // The grey cost line sits right under its radio button (a horizontal row padded it to a
        // full button height, so it floated halfway to the next model).
        egui::Frame::NONE.inner_margin(egui::Margin { left: 26, ..Default::default() }).show(ui, |ui| {
            house::note(ui, &model_help(m));
        });
        ui.add_space(house::S);
    }
    house::note(ui, "Times are for a modern 4-core processor; an older server may take 2 to 4 times as long. ✔ = downloaded.");
    house::gap(ui);
    let can_download = state["can_download"].as_bool() == Some(true);
    let have = have_model(state, current);
    if chosen && can_download && !have && downloading.is_none() {
        let r = house::button_row(ui, "settings:ai-tags-download", "Model", "The chosen model is not on this server yet.", "Download model", free);
        if r.clicked() {
            ask = Some(Ask::Download);
        }
    }
    if let Some((frac, text)) = &downloading {
        let r = ui.add(egui::ProgressBar::new(*frac).desired_width(260.0).text(RichText::new(text).size(house::NOTE)));
        house::target(ctx, "settings:ai-tags-progress", r.rect);
        if ctx.data_mut(|d| d.remove_temp::<bool>(egui::Id::unique(SHOW_PROGRESS))).is_some() {
            r.scroll_to_me(None);
        }
    }
    if let Some(err) = state["download"]["error"].as_str().filter(|e| !e.is_empty()) {
        house::note(ui, &format!("The download failed: {err}"));
    }
    let tagged = if on { tagging_progress(state) } else { None };
    if let Some(t) = &tagged {
        house::note(ui, t);
    }
    if let Some(n) = state["note"].as_str().filter(|n| !n.is_empty() && *n != "Off.") {
        house::note(ui, n);
    } else if !on {
        house::note(ui, "Turning AI tags off hides the suggestions; your own labels stay.");
    }
    // Descriptive search (card 144): the owner's switch only; everyone else just uses it.
    let d = &state["describe"];
    let mut desc_on = d["on"].as_bool().unwrap_or(false);
    let desc_line = describe_line(d, on, downloading.is_some());
    if can_toggle {
        house::gap(ui);
        let r = house::switch_row(ui, "settings:ai-describe", "Search by description", DESCRIBE_HELP, &mut desc_on, free);
        if r.changed() {
            ask = Some(Ask::Describe(desc_on));
        }
        if let Some(l) = &desc_line {
            house::note(ui, l);
        }
        let need = desc_on && on && d["have"].as_bool() == Some(false) && downloading.is_none();
        if need && can_download {
            let r = house::button_row(
                ui,
                "settings:ai-describe-download",
                "Text model",
                "Needed for descriptive search (1.1 GB).",
                "Download model",
                free,
            );
            if r.clicked() {
                ask = Some(Ask::Download);
            }
        }
    }
    STATE.with(|s| {
        *s.borrow_mut() = json!({
            "describe": {
                "shown": can_toggle,
                "on": desc_on,
                "help": DESCRIBE_HELP,
                "have": d["have"].clone(),
                "loaded": d["loaded"].clone(),
                "line": desc_line,
            },
            "loaded": true,
            "on": on,
            "canToggle": can_toggle,
            "model": current,
            "models": MODELS.iter().map(|m| json!({"key": m.key, "name": m.name, "help": model_help(m), "chosen": current == m.key})).collect::<Vec<_>>(),
            "haveModel": have,
            "modelChosen": chosen,
            "askToPick": on && !chosen && can_toggle,
            "downloadButton": chosen && can_download && !have && downloading.is_none(),
            "downloading": downloading.as_ref().map(|(f, t)| json!({"fraction": f, "text": t})),
            "error": state["download"]["error"].clone(),
            "tagged": tagged,
        })
    });
    ask
}

#[cfg(test)]
mod describe_tests {
    use super::*;

    #[test]
    fn describe_line_for_each_state() {
        assert_eq!(describe_line(&json!({"on": false}), true, false), None, "off: nothing");
        assert_eq!(describe_line(&Json::Null, true, false), None, "old server: nothing");
        assert!(describe_line(&json!({"on": true}), false, false).unwrap().starts_with("Turn AI tags on"));
        assert!(describe_line(&json!({"on": true, "have": false}), true, true).unwrap().starts_with("Downloading"));
        assert!(describe_line(&json!({"on": true, "have": false}), true, false).unwrap().contains("not on this server"));
        assert!(describe_line(&json!({"on": true, "have": true, "note": "Ready."}), true, false).unwrap().starts_with("On:"));
        assert_eq!(describe_line(&json!({"on": true, "have": true, "note": "failed"}), true, false).unwrap(), "failed");
    }

    #[test]
    fn help_says_size_memory_and_privacy() {
        for w in ["1.1 GB", "memory", "this server only"] {
            assert!(DESCRIBE_HELP.contains(w), "{w}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_model_until_picked() {
        assert!(!model_chosen(&json!({"model_chosen": false})));
        assert!(model_chosen(&json!({"model_chosen": true})));
        assert!(model_chosen(&json!({})), "older servers: as before");
        assert!(PICK_HELP.contains("Nothing has been downloaded"));
    }

    #[test]
    fn model_defaults_to_standard() {
        assert_eq!(current_model(&json!({})), "standard");
        assert_eq!(current_model(&json!({"model": "light"})), "light");
        assert_eq!(current_model(&json!({"model": "huge"})), "standard");
        assert_eq!(MODELS[0].key, "standard");
    }

    #[test]
    fn model_help_line() {
        assert_eq!(model_help(&MODELS[0]), "372 MB · about 0.8 GB memory · ~22 min per 10,000 photos");
        assert_eq!(model_help(&MODELS[1]), "95 MB · about 0.3 GB memory · ~17 min per 10,000 photos");
    }

    #[test]
    fn have_model_reads_the_list() {
        let s = json!({"models": [{"key": "standard", "have": false}, {"key": "light", "have": true}]});
        assert!(!have_model(&s, "standard"));
        assert!(have_model(&s, "light"));
        assert!(!have_model(&json!({}), "light"));
    }

    #[test]
    fn download_progress_text() {
        assert_eq!(download_progress(&json!({"download": {"busy": false}})), None);
        assert_eq!(download_progress(&json!({"download": null})), None);
        let (f, t) = download_progress(&json!({"download": {"busy": true, "got": 0, "total": 0}})).unwrap();
        assert_eq!((f, t.as_str()), (0.0, "Starting the download…"));
        let (f, t) = download_progress(&json!({"download": {"busy": true, "got": 186_000_000u64, "total": 372_000_000u64}})).unwrap();
        assert!((f - 0.5).abs() < 1e-6);
        assert_eq!(t, "Downloading: 186 of 372 MB");
        let (f, _) = download_progress(&json!({"download": {"busy": true, "got": 9, "total": 5}})).unwrap();
        assert_eq!(f, 1.0);
    }

    #[test]
    fn tagging_progress_text() {
        assert_eq!(tagging_progress(&json!({})), None);
        assert_eq!(tagging_progress(&json!({"progress": {"done": 0, "all": 0, "tags": 0}})), None);
        assert_eq!(
            tagging_progress(&json!({"progress": {"done": 1200, "all": 12345, "tags": 1}})).as_deref(),
            Some("Tagged 1,200 of 12,345 pictures (1 tag).")
        );
        assert_eq!(group(999), "999");
        assert_eq!(group(1_000_000), "1,000,000");
    }
}
