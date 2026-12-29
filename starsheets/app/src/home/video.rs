//! The browser's own `<video>` (with its own controls) laid over the photo viewer's picture area
//! while a video is shown. egui draws no video, so this is a real page element placed over the
//! canvas each frame; the top bar and the Info panel stay egui's and stay clickable, because the
//! element covers only the picture area. It never keeps the keyboard: when it takes focus the
//! canvas gets it back, so the arrow keys, Esc and the viewer's other keys keep working.
//! Native builds (tests) have no page: both calls do nothing.

use egui::Rect;

/// The id of the element, for tests (`document.getElementById`).
#[cfg(target_arch = "wasm32")]
pub(super) const VIDEO_ID: &str = "starbase_photo_video";

/// What the "can't play" card says, shared by Drive's preview and Photos' viewer.
pub(super) fn cant_play_title(audio: bool) -> &'static str {
    if audio { "This sound can't be played here" } else { "This video can't be played here" }
}

/// The reason line: the browser plays only some formats, and the file itself is fine.
pub(super) fn cant_play_reason() -> &'static str {
    "Your browser can't play this file's format. Download it to play it on your computer."
}

/// The card shown instead of a black box when the browser's player reports an error: a message and
/// a Download button. Returns true when Download was clicked. Targets for the test hook:
/// `cant_play_card`, `cant_play_download`.
pub(super) fn cant_play_card(ui: &mut egui::Ui, area: Rect, audio: bool) -> bool {
    message_card(ui, area, "cant_play_card", cant_play_title(audio), cant_play_reason(), Below::Download)
}

/// Why a video I see only through a shared album isn't played: its file isn't mine to open.
pub(super) const ONLY_ALBUM: &str = "This video is from a shared album. Only the person it belongs to can let you play it.";
/// The reason where nothing is known but that it didn't play, and it may not be downloaded.
pub(super) const FROM_ALBUM: &str = "This video is from a shared album, and it can't be played from there.";

/// The card where the video may not be downloaded: only why.
pub(super) fn no_play_card(ui: &mut egui::Ui, area: Rect, reason: &str) {
    message_card(ui, area, "cant_play_card", cant_play_title(false), reason, Below::Nothing);
}

/// What the card says when the video is over the server's limits for preparing a copy.
pub(super) const TOO_BIG: &str = "This video is too long to prepare (over 3 hours or 4 GB).";

/// The card for a video too long or too big to prepare: the message and, where it may be downloaded, Download. Targets
/// `playable_too_big` (the card) and `cant_play_download`.
pub(super) fn too_big_card(ui: &mut egui::Ui, area: Rect, download: bool) -> bool {
    let (reason, below) = if download { (format!("{TOO_BIG} Download to watch."), Below::Download) } else { (TOO_BIG.into(), Below::Nothing) };
    message_card(ui, area, "playable_too_big", "This video can't be prepared", &reason, below)
}

/// The words on the "preparing" card for `progress` (0 to 1).
pub(super) fn preparing_title(progress: f32) -> String {
    format!("Preparing a playable copy… {}%", (progress.clamp(0.0, 1.0) * 100.0).floor() as u32)
}

/// While the server makes a copy the browser can play: the progress and how to stop waiting.
/// Target `playable_preparing`.
pub(super) fn preparing_card(ui: &mut egui::Ui, area: Rect, progress: f32) {
    let reason =
        "Your browser can't play this file's format, so Starbase is making a copy it can. Close to stop waiting: the copy is kept for next time.";
    message_card(ui, area, "playable_preparing", &preparing_title(progress), reason, Below::Progress(progress));
}

/// What a [`message_card`] has under its words.
enum Below {
    Progress(f32),
    Download,
    Nothing,
}

/// A dark card over `area`: a title, a line of text, and what is `below` them. True: Download was clicked.
fn message_card(ui: &mut egui::Ui, area: Rect, target: &str, title: &str, reason: &str, below: Below) -> bool {
    let card = Rect::from_center_size(area.center(), egui::vec2(420.0, 190.0).min(area.size()));
    ui.painter().rect_filled(card, 12, egui::Color32::from_gray(48));
    crate::house::target(ui.ctx(), target, card);
    let mut c = ui.new_child(egui::UiBuilder::new().max_rect(card.shrink(20.0)).layout(egui::Layout::top_down(egui::Align::Center)));
    c.label(egui::RichText::new(title).size(18.0).color(egui::Color32::WHITE));
    c.add_space(6.0);
    c.add(starbase_design::ui::copyable(egui::RichText::new(reason).size(13.0).color(egui::Color32::from_gray(210))));
    c.add_space(16.0);
    match below {
        Below::Progress(p) => {
            c.add(egui::ProgressBar::new(p.clamp(0.0, 1.0)).desired_width(300.0));
            return false;
        }
        Below::Nothing => return false,
        Below::Download => {}
    }
    let r = c.add(crate::house::primary("Download"));
    crate::house::target(ui.ctx(), "cant_play_download", r.rect);
    r.clicked()
}

/// The address of file `id` as it is, and of its prepared (browser-safe) copy.
pub(super) fn raw_url(id: &str) -> String {
    format!("api/files/{id}/raw")
}
pub(super) fn playable_url(id: &str) -> String {
    format!("api/files/{id}/playable/raw")
}

thread_local! {
    /// Files seen this visit to have a ready prepared copy: they play it straight away.
    static READY: std::cell::RefCell<std::collections::HashSet<String>> = std::cell::RefCell::default();
}

/// Where to play file `id` from: its prepared copy when one is known to be ready.
pub(super) fn src_for(id: &str) -> String {
    if known_ready(id) { playable_url(id) } else { raw_url(id) }
}
pub(super) fn known_ready(id: &str) -> bool {
    READY.with(|r| r.borrow().contains(id))
}
/// The prepared copy wouldn't play (the file changed since, say): ask again next time.
pub(super) fn forget_ready(id: &str) {
    READY.with(|r| r.borrow_mut().remove(id));
}

/// Where getting a playable copy has got to.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Prep {
    /// Asked the server; preparing (or waiting for another video's turn) at this progress.
    Working(f32),
    /// The copy is ready: play [`playable_url`].
    Ready,
    /// Over the limits: [`too_big_card`].
    TooBig,
    /// Couldn't be made (or wouldn't play): the plain can't-play card.
    Failed,
}

/// How often to ask how it's going.
const POLL_SECS: f64 = 1.0;
/// Network errors in a row before giving up.
const TRIES: u32 = 5;

/// Asks the server for a playable copy of file `id` and follows it until it is ready or refused.
/// Closing the viewer drops this, which stops the asking (cancel = close); the server finishes
/// the copy anyway and keeps it for next time.
pub(super) struct Preparer {
    pub id: String,
    pub state: Prep,
    /// Replies on their way back: (HTTP status, body), or Err for a network error.
    inbox: Inbox,
    in_flight: bool,
    /// When to ask next (egui time, seconds).
    next_at: f64,
    errors: u32,
}

impl Preparer {
    pub fn new(id: &str) -> Preparer {
        Preparer { id: id.to_string(), state: Prep::Working(0.0), inbox: Default::default(), in_flight: false, next_at: 0.0, errors: 0 }
    }

    /// For the test hook: `{state, progress}`.
    pub fn snapshot(&self) -> serde_json::Value {
        match self.state {
            Prep::Working(p) => serde_json::json!({"state": "preparing", "progress": p}),
            Prep::Ready => serde_json::json!({"state": "ready", "progress": 1.0}),
            Prep::TooBig => serde_json::json!({"state": "too_big"}),
            Prep::Failed => serde_json::json!({"state": "failed"}),
        }
    }

    /// The player couldn't play the prepared copy either: stop here with the can't-play card.
    pub fn give_up(&mut self) {
        self.state = Prep::Failed;
        forget_ready(&self.id);
    }

    /// Takes in a reply from `POST /api/files/ID/playable` (asking again starts the copy if
    /// needed and otherwise only reports). `now` = egui time.
    pub fn on_reply(&mut self, got: Result<(u16, serde_json::Value), String>, now: f64) {
        self.in_flight = false;
        self.next_at = now + POLL_SECS;
        let Prep::Working(_) = self.state else { return };
        let (code, v) = match got {
            Ok(r) => r,
            Err(_) => {
                self.errors += 1;
                if self.errors >= TRIES {
                    self.state = Prep::Failed;
                }
                return;
            }
        };
        self.errors = 0;
        if code != 200 {
            self.state = Prep::Failed;
            return;
        }
        let progress = v["progress"].as_f64().unwrap_or(0.0) as f32;
        self.state = match v["state"].as_str().unwrap_or("") {
            "ready" => {
                READY.with(|r| r.borrow_mut().insert(self.id.clone()));
                Prep::Ready
            }
            "too_big" => Prep::TooBig,
            "failed" => Prep::Failed,
            // "working", or "busy" / "none" (another video's turn): keep asking.
            "working" => Prep::Working(progress.clamp(0.0, 0.99)),
            "busy" | "none" => Prep::Working(match self.state {
                Prep::Working(p) => p,
                _ => 0.0,
            }),
            _ => Prep::Failed,
        };
    }

    /// Whether it's time to ask again.
    pub fn due(&self, now: f64) -> bool {
        matches!(self.state, Prep::Working(_)) && !self.in_flight && now >= self.next_at
    }

    /// Call every frame while the card shows: takes in replies and asks again when due.
    pub fn tick(&mut self, ctx: &egui::Context) {
        let now = ctx.input(|i| i.time);
        let got = self.inbox.lock().unwrap_or_else(|e| e.into_inner()).take();
        if let Some(got) = got {
            self.on_reply(got, now);
            ctx.request_repaint();
        }
        if self.due(now) {
            self.in_flight = true;
            ask(&self.id, self.inbox.clone(), ctx.clone());
        }
        if matches!(self.state, Prep::Working(_)) {
            ctx.request_repaint_after(std::time::Duration::from_millis(250));
        }
    }
}

type Inbox = std::sync::Arc<std::sync::Mutex<Option<Result<(u16, serde_json::Value), String>>>>;

#[cfg(target_arch = "wasm32")]
fn ask(id: &str, inbox: Inbox, ctx: egui::Context) {
    let url = format!("api/files/{id}/playable");
    wasm_bindgen_futures::spawn_local(async move {
        let got = crate::files::fetch(crate::files::Method::Post, &url, None, None)
            .await
            .map(|(code, _, body)| (code, serde_json::from_slice(&body).unwrap_or(serde_json::Value::Null)));
        *inbox.lock().unwrap_or_else(|e| e.into_inner()) = Some(got);
        ctx.request_repaint();
    });
}

/// Native builds (tests) have no server: the reply never comes.
#[cfg(not(target_arch = "wasm32"))]
fn ask(_id: &str, _inbox: Inbox, _ctx: egui::Context) {}

#[cfg(target_arch = "wasm32")]
mod imp {
    use super::{Rect, VIDEO_ID};
    use wasm_bindgen::JsCast as _;
    use wasm_bindgen::closure::Closure;

    fn document() -> Option<web_sys::Document> {
        web_sys::window()?.document()
    }

    /// Shows the video at `src` over `area` (egui points), creating the element if needed.
    pub fn show(src: &str, area: Rect, ppp: f32) {
        let (Some(win), Some(doc)) = (web_sys::window(), document()) else { return };
        let el = match doc.get_element_by_id(VIDEO_ID) {
            Some(e) => e,
            None => {
                let Ok(e) = doc.create_element("video") else { return };
                e.set_id(VIDEO_ID);
                let _ = e.set_attribute("controls", "");
                let _ = e.set_attribute("autoplay", "");
                let _ = e.set_attribute("playsinline", "");
                let _ = e.set_attribute("preload", "metadata");
                // Clicking the controls must not steal the keyboard from the viewer.
                let give_back = Closure::<dyn FnMut()>::new(|| {
                    if let Some(c) =
                        document().and_then(|d| d.get_element_by_id(crate::web::CANVAS_ID)).and_then(|c| c.dyn_into::<web_sys::HtmlElement>().ok())
                    {
                        let _ = c.focus();
                    }
                });
                for ev in ["focus", "pointerup"] {
                    let _ = e.add_event_listener_with_callback(ev, give_back.as_ref().unchecked_ref());
                }
                give_back.forget();
                if let Some(b) = doc.body() {
                    let _ = b.append_child(&e);
                }
                e
            }
        };
        if el.get_attribute("src").as_deref() != Some(src) {
            let _ = el.set_attribute("src", src);
        }
        let Some(html) = el.dyn_ref::<web_sys::HtmlElement>() else { return };
        // egui points to CSS pixels.
        let k = ppp as f64 / win.device_pixel_ratio().max(0.01);
        let origin =
            doc.get_element_by_id(crate::web::CANVAS_ID).map(|c| c.get_bounding_client_rect()).map(|r| (r.left(), r.top())).unwrap_or((0.0, 0.0));
        let st = html.style();
        for (k2, v) in [
            ("position", "fixed".to_string()),
            ("z-index", "5".to_string()),
            ("background", "#000".to_string()),
            ("left", format!("{}px", origin.0 + area.min.x as f64 * k)),
            ("top", format!("{}px", origin.1 + area.min.y as f64 * k)),
            ("width", format!("{}px", area.width() as f64 * k)),
            ("height", format!("{}px", area.height() as f64 * k)),
        ] {
            let _ = st.set_property(k2, &v);
        }
    }

    /// Whether the player `el` reports an error (a format or codec the browser can't play). Asks
    /// for another look soon while the player has no data yet, since the error arrives on its own.
    pub fn poll(el: &web_sys::Element, ctx: &egui::Context) -> bool {
        let Some(media) = el.dyn_ref::<web_sys::HtmlMediaElement>() else { return false };
        if media.error().is_some() {
            return true;
        }
        ctx.request_repaint_after(std::time::Duration::from_millis(400));
        false
    }

    /// The same for the Photos viewer's element.
    pub fn failed(ctx: &egui::Context) -> bool {
        document().and_then(|d| d.get_element_by_id(VIDEO_ID)).is_some_and(|e| poll(&e, ctx))
    }

    /// Space on the open film: plays it when paused, pauses it when playing.
    pub fn toggle_play() {
        let Some(media) = document().and_then(|d| d.get_element_by_id(VIDEO_ID)).and_then(|e| e.dyn_into::<web_sys::HtmlMediaElement>().ok()) else {
            return;
        };
        if media.paused() {
            let _ = media.play();
        } else {
            let _ = media.pause();
        }
    }

    /// Removes the element and lets go of its film.
    pub fn hide() {
        if let Some(e) = document().and_then(|d| d.get_element_by_id(VIDEO_ID)) {
            release(&e);
        }
    }

    /// Takes a `<video>`, `<audio>` (or any other element) off the page for good. A film or sound
    /// that was only removed stays loaded (paused) until the browser collects it, and Firefox goes
    /// on offering its media controls (toolbar, media keys, the desktop's player widget) for a
    /// page that shows nothing playing. So: pause it, drop its source and reload it empty, which
    /// ends the browser's media session for it, then remove it.
    pub fn release(el: &web_sys::Element) {
        if let Some(media) = el.dyn_ref::<web_sys::HtmlMediaElement>() {
            let _ = media.pause();
            let _ = el.remove_attribute("src");
            media.load();
        }
        el.remove();
    }
}

#[cfg(not(target_arch = "wasm32"))]
mod imp {
    use super::Rect;
    pub fn show(_src: &str, _area: Rect, _ppp: f32) {}
    pub fn hide() {}
    pub fn failed(_ctx: &egui::Context) -> bool {
        false
    }
    thread_local!(static TOGGLES: std::cell::Cell<u32> = const { std::cell::Cell::new(0) });
    /// Native builds have no player: count the asks so a test can see Space reached the film.
    pub fn toggle_play() {
        TOGGLES.with(|c| c.set(c.get() + 1));
    }
    #[cfg(test)]
    pub fn toggles() -> u32 {
        TOGGLES.with(|c| c.get())
    }
}

pub(super) use imp::hide as hide_video;
#[cfg(all(test, not(target_arch = "wasm32")))]
pub(super) use imp::toggles;
pub(super) use imp::{failed, show, toggle_play};

/// Takes the film and the moving picture (card 150) off the page.
pub(super) fn hide() {
    hide_video();
    super::animated::hide();
}
#[cfg(target_arch = "wasm32")]
pub(super) use imp::{poll, release};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_card_names_the_kind_and_offers_download() {
        assert!(cant_play_title(false).contains("video"));
        assert!(cant_play_title(true).contains("sound"));
        assert!(cant_play_reason().contains("Download"));
        // Drawn once: both test-hook targets exist, and nothing was clicked.
        let mut clicked = true;
        let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(800.0, 600.0)).build_ui(|ui| {
            clicked = cant_play_card(ui, Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(800.0, 600.0)), false);
        });
        h.run();
        let ctx = h.ctx.clone();
        drop(h);
        assert!(!clicked);
        let t = crate::house::targets(&ctx);
        assert!(t.get("cant_play_card").is_some() && t.get("cant_play_download").is_some(), "{t}");
    }

    fn reply(state: &str, progress: f64) -> Result<(u16, serde_json::Value), String> {
        Ok((200, serde_json::json!({"state": state, "progress": progress})))
    }

    #[test]
    fn preparing_follows_the_server_to_ready_and_remembers_it() {
        let mut p = Preparer::new("prep-a");
        assert!(p.due(0.0), "asks at once");
        assert!(!known_ready("prep-a"));
        p.on_reply(reply("working", 0.25), 0.0);
        assert_eq!(p.state, Prep::Working(0.25));
        assert!(!p.due(0.5) && p.due(1.0), "asks again after a second");
        // Another video's turn: keeps the progress it had and keeps asking.
        p.on_reply(Ok((200, serde_json::json!({"state": "busy", "message": "x"}))), 1.0);
        assert_eq!(p.state, Prep::Working(0.25));
        p.on_reply(reply("working", 1.5), 2.0);
        assert_eq!(p.state, Prep::Working(0.99), "never shows 100% before it is ready");
        p.on_reply(reply("ready", 1.0), 3.0);
        assert_eq!(p.state, Prep::Ready);
        assert!(!p.due(10.0), "stops asking");
        // Next time the copy plays straight away.
        assert!(known_ready("prep-a"));
        assert_eq!(src_for("prep-a"), "api/files/prep-a/playable/raw");
        // It wouldn't play: give up and forget it.
        p.give_up();
        assert_eq!(p.state, Prep::Failed);
        assert_eq!(src_for("prep-a"), "api/files/prep-a/raw");
        assert_eq!(p.snapshot()["state"], "failed");
    }

    #[test]
    fn too_big_failed_and_refusals_end_the_asking() {
        let mut p = Preparer::new("prep-b");
        p.on_reply(Ok((200, serde_json::json!({"state": "too_big", "message": "x"}))), 0.0);
        assert_eq!(p.state, Prep::TooBig);
        assert!(!p.due(9.0));
        assert_eq!(p.snapshot()["state"], "too_big");
        let mut p = Preparer::new("prep-c");
        p.on_reply(Ok((200, serde_json::json!({"state": "failed", "message": "x"}))), 0.0);
        assert_eq!(p.state, Prep::Failed);
        // No access, not a video, gone: the can't-play card.
        for code in [403, 404, 415, 500] {
            let mut p = Preparer::new("prep-d");
            p.on_reply(Ok((code, serde_json::json!({"error": "x"}))), 0.0);
            assert_eq!(p.state, Prep::Failed, "{code}");
        }
        // A later reply can't undo an ending.
        let mut p = Preparer::new("prep-e");
        p.on_reply(Ok((200, serde_json::json!({"state": "too_big"}))), 0.0);
        p.on_reply(reply("ready", 1.0), 1.0);
        assert_eq!(p.state, Prep::TooBig);
        assert!(!known_ready("prep-e"));
    }

    #[test]
    fn network_errors_retry_a_few_times_then_fail() {
        let mut p = Preparer::new("prep-f");
        for i in 0..TRIES - 1 {
            p.on_reply(Err("offline".into()), f64::from(i));
            assert!(matches!(p.state, Prep::Working(_)));
        }
        // A good reply in between resets the count.
        p.on_reply(reply("working", 0.5), 10.0);
        p.on_reply(Err("offline".into()), 11.0);
        assert_eq!(p.state, Prep::Working(0.5));
        for i in 0..TRIES {
            p.on_reply(Err("offline".into()), 12.0 + f64::from(i));
        }
        assert_eq!(p.state, Prep::Failed);
    }

    #[test]
    fn the_preparing_and_too_big_cards_have_their_targets() {
        assert_eq!(preparing_title(0.427), "Preparing a playable copy… 42%");
        assert!(TOO_BIG.contains("3 hours") && TOO_BIG.contains("4 GB"));
        let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(800.0, 600.0)).build_ui(|ui| {
            let full = Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(800.0, 300.0));
            preparing_card(ui, full, 0.5);
            assert!(!too_big_card(ui, full.translate(egui::vec2(0.0, 300.0)), true));
        });
        h.run();
        let ctx = h.ctx.clone();
        drop(h);
        let t = crate::house::targets(&ctx);
        for k in ["playable_preparing", "playable_too_big", "cant_play_download"] {
            assert!(t.get(k).is_some(), "{k}: {t}");
        }
    }
}
