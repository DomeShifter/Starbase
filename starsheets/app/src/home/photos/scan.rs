//! "Scan now" (POST/GET /api/photos/scan): look for new pictures straight away, then new faces.
//! The button is "Scan for new photos now" in Settings > Photos (card 127; it was in the Photos
//! toolbar). Settings owns the [`ScanNow`] and calls the server itself, so it works whether or
//! not Photos is open in that tab; [`ScanNow::tick`] leaves its words in [`SCAN_SAID`] and, when
//! a scan finishes, sets [`SCAN_DONE`] so an open Photos lists the folder and People again.

use std::sync::{Arc, Mutex};

use serde_json::{Value as Json, json};

use crate::store::{Backend, Method};

/// egui memory key: a scan just finished (a `bool`, taken by Photos to list again).
pub(crate) use crate::house::PHOTOS_SCAN_DONE as SCAN_DONE;
/// egui memory key: what the scan says now, `(words, running, Some(face progress 0..1))`.
pub(crate) use crate::house::PHOTOS_SCAN_SAID as SCAN_SAID;

// Only Settings (web) runs a scan; the desktop build has no Settings > Photos.
#[derive(Default)]
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub(crate) struct ScanNow {
    /// `{"last": GET reply, "error": text}`, filled by the server's answers.
    st: Arc<Mutex<Json>>,
    /// Started and not yet finished.
    running: bool,
    /// When the state was last asked for (egui time).
    poll: f64,
    /// The words shown last (also for the test hook).
    said: String,
}

/// The words for a finished scan from the server's GET reply, or None while it still runs
/// (photos being read, or faces still being found: then the caller shows the face count).
pub(crate) fn done_words(last: &Json) -> Option<String> {
    let (done, all) = (last["faces"]["done"].as_u64().unwrap_or(0), last["faces"]["all"].as_u64().unwrap_or(0));
    let faces_busy = last["faces_on"] == true && (last["thumbs_waiting"].as_u64().unwrap_or(0) > 0 || done < all);
    if last.is_null() || last["busy"] != false || faces_busy {
        return None;
    }
    let (n, f) = (last["photos_new"].as_u64().unwrap_or(0), last["faces_new"].as_u64().unwrap_or(0));
    Some(match (n, last["faces_on"] == true) {
        (0, _) => "No new photos".into(),
        (1, true) => format!("Up to date — 1 new photo, {f} new faces"),
        (n, true) => format!("Up to date — {n} new photos, {f} new faces"),
        (1, false) => "Up to date — 1 new photo".into(),
        (n, false) => format!("Up to date — {n} new photos"),
    })
}

#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
impl ScanNow {
    fn ask(&self, ctx: &egui::Context, store: &Backend, m: Method, key: &'static str) {
        let (st, ctx2) = (self.st.clone(), ctx.clone());
        let body = matches!(m, Method::Post).then(|| b"{}".to_vec());
        store.call(
            ctx,
            m,
            "api/photos/scan",
            body,
            Box::new(move |a| {
                let mut s = st.lock().unwrap_or_else(|e| e.into_inner());
                if !s.is_object() {
                    *s = json!({});
                }
                match a {
                    Ok((200, b)) => s[key] = serde_json::from_slice(&b).unwrap_or_default(),
                    Ok((code, b)) => {
                        let v: Json = serde_json::from_slice(&b).unwrap_or_default();
                        s["error"] = json!(v["error"].as_str().map_or(format!("The server said {code}."), str::to_string));
                    }
                    Err(e) => s["error"] = json!(e),
                }
                ctx2.request_repaint();
            }),
        );
    }

    /// Each frame: follows a running scan and leaves its words in [`SCAN_SAID`]. True once, when
    /// a scan has just finished (it also sets [`SCAN_DONE`] for Photos).
    pub fn tick(&mut self, ctx: &egui::Context, store: &Backend) -> bool {
        let st = self.st.lock().unwrap_or_else(|e| e.into_inner()).clone();
        let mut finished = false;
        if let Some(e) = st["error"].as_str() {
            self.running = false;
            self.said = e.to_string();
        } else if self.running {
            let last = &st["last"];
            let (done, all) = (last["faces"]["done"].as_u64().unwrap_or(0), last["faces"]["all"].as_u64().unwrap_or(0));
            if st["started"].is_null() || last.is_null() || last["busy"] != false {
                self.said = "Looking for new photos…".into();
            } else if let Some(words) = done_words(last) {
                self.running = false;
                finished = true;
                self.said = words;
                ctx.data_mut(|d| d.insert_temp(egui::Id::unique(SCAN_DONE), true));
            } else {
                self.said = format!("Finding faces: {done} of {all}");
            }
            let now = ctx.input(|i| i.time);
            if !st["started"].is_null() && now - self.poll > 1.5 {
                self.poll = now;
                self.ask(ctx, store, Method::Get, "last");
            }
            ctx.request_repaint_after(std::time::Duration::from_millis(500));
        }
        let progress = (self.running && self.said.starts_with("Finding faces")).then(|| {
            let last = &st["last"]["faces"];
            last["done"].as_u64().unwrap_or(0) as f32 / last["all"].as_u64().unwrap_or(1).max(1) as f32
        });
        ctx.data_mut(|d| d.insert_temp(egui::Id::unique(SCAN_SAID), (self.said.clone(), self.running, progress)));
        finished
    }

    /// Starts a scan now.
    pub fn start(&mut self, ctx: &egui::Context, store: &Backend) {
        *self.st.lock().unwrap_or_else(|e| e.into_inner()) = json!({});
        self.running = true;
        self.poll = ctx.input(|i| i.time);
        self.said = "Looking for new photos…".into();
        self.ask(ctx, store, Method::Post, "started");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn done_words_waits_for_photos_and_faces() {
        assert_eq!(done_words(&Json::Null), None);
        assert_eq!(done_words(&json!({"busy": true})), None);
        let faces = json!({"busy": false, "faces_on": true, "faces": {"done": 1, "all": 3}, "photos_new": 2});
        assert_eq!(done_words(&faces), None);
        let thumbs = json!({"busy": false, "faces_on": true, "thumbs_waiting": 1, "faces": {"done": 3, "all": 3}});
        assert_eq!(done_words(&thumbs), None);
    }

    #[test]
    fn done_words_says_what_was_found() {
        assert_eq!(done_words(&json!({"busy": false})).as_deref(), Some("No new photos"));
        assert_eq!(done_words(&json!({"busy": false, "photos_new": 1})).as_deref(), Some("Up to date — 1 new photo"));
        let faces = json!({"busy": false, "faces_on": true, "faces": {"done": 3, "all": 3}, "photos_new": 4, "faces_new": 2});
        assert_eq!(done_words(&faces).as_deref(), Some("Up to date — 4 new photos, 2 new faces"));
    }
}
