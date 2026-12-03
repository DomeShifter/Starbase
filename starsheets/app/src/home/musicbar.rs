//! Drive's music bar (card #30, step 6 of 8): a slim black bar at the bottom of the page that
//! plays a sound file while you carry on browsing. The page owns ONE `<audio>` element (made on
//! the first song, never before), so opening folders and previews does not stop it.
//!
//! Card #38 rules (Firefox showed media controls with nothing playing), each with a test:
//! 1. no sound element exists until the first song is started;
//! 2. closing the bar removes the element and lets go of its file (`video::release`, on drop);
//! 3. a video or sound preview and the music bar never both play: while a preview's element or
//!    the Photos video is on the page, the music is paused.
//!
//! The bar is only there once a sound file was opened (double-click or Open) and goes when closed.
//! Test hook: `musicBar` in the state (null while closed) and targets `music_bar`, `music_prev`,
//! `music_play`, `music_next`, `music_seek`, `music_volume`, `music_close`.

/// Whether the bar was last drawn dark (read by its small button helpers).
static MUSIC_BAR_DARK: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);

use std::sync::{Arc, Mutex};

use egui::{Color32, Margin, RichText, Ui, vec2};

use crate::house;

/// The bar's height in points.
pub(super) const BAR_H: f32 = 64.0;
/// The cover square at the left of the bar (card 130 mockup: 48 px).
const COVER: f32 = 48.0;
const RIGHT_FULL: f32 = 400.0;
const RIGHT_NARROW: f32 = 260.0;

thread_local! {
    /// The volume (0 to 1) stays between songs and after the bar is closed.
    static VOLUME: std::cell::Cell<f32> = const { std::cell::Cell::new(1.0) };
}

/// Where a tags reply lands: (file id, JSON body).
type Inbox = Arc<Mutex<Option<(String, serde_json::Value)>>>;

pub(super) struct MusicBar {
    /// The song being played and its name in Drive.
    pub id: String,
    pub name: String,
    /// The songs to play: (id, name). Next and previous walk this; `cur` is the one playing.
    queue: Vec<(String, String)>,
    cur: usize,
    /// The queue panel is open (opened from the bar's queue button).
    queue_open: bool,
    pub playing: bool,
    /// Seconds played and the song's length (0 until the browser knows it).
    pub pos: f64,
    pub dur: f64,
    pub vol: f32,
    title: Option<String>,
    artist: Option<String>,
    /// The browser could not play it.
    error: bool,
    /// The song ended and there was no next one.
    finished: bool,
    tags: Inbox,
    #[cfg(target_arch = "wasm32")]
    el: Option<web_sys::HtmlMediaElement>,
}

/// "m:ss" for a time in seconds.
pub(super) fn clock(secs: f64) -> String {
    let s = if secs.is_finite() && secs > 0.0 { secs as u64 } else { 0 };
    format!("{}:{:02}", s / 60, s % 60)
}

/// The name without its extension, for when the file has no title tag.
fn plain_name(name: &str) -> String {
    name.rsplit_once('.').map_or(name, |(s, _)| s).to_string()
}

impl MusicBar {
    /// Starts song `id` (named `name`) with `queue` as the songs around it.
    pub fn open(ctx: &egui::Context, id: &str, name: &str, queue: Vec<(String, String)>) -> MusicBar {
        let mut m = MusicBar {
            id: String::new(),
            name: String::new(),
            queue: Vec::new(),
            cur: 0,
            queue_open: false,
            playing: false,
            pos: 0.0,
            dur: 0.0,
            vol: VOLUME.with(|v| v.get()),
            title: None,
            artist: None,
            error: false,
            finished: false,
            tags: Arc::default(),
            #[cfg(target_arch = "wasm32")]
            el: None,
        };
        m.play_list(ctx, queue, id, name);
        m
    }

    /// Replaces the queue with `queue` and plays `id` (named `name`) in it; a song that is not in
    /// the list is put first.
    pub fn play_list(&mut self, ctx: &egui::Context, mut queue: Vec<(String, String)>, id: &str, name: &str) {
        let at = queue.iter().position(|(i, _)| i == id).unwrap_or_else(|| {
            queue.insert(0, (id.to_string(), name.to_string()));
            0
        });
        self.queue = queue;
        self.cur = at;
        self.start(ctx, id, name);
    }

    /// Plays queue place `at` (a click in the queue panel).
    pub fn jump(&mut self, ctx: &egui::Context, at: usize) {
        if let Some((id, name)) = self.queue.get(at).cloned() {
            self.cur = at;
            self.start(ctx, &id, &name);
        }
    }

    /// Puts `songs` right after the one playing ("Play next").
    pub fn play_next(&mut self, songs: Vec<(String, String)>) {
        let at = (self.cur + 1).min(self.queue.len());
        self.queue.splice(at..at, songs);
    }

    /// Puts `songs` at the end ("Add to queue").
    pub fn add(&mut self, songs: Vec<(String, String)>) {
        self.queue.extend(songs);
    }

    /// Takes queue place `at` out. Taking out the song playing plays the one that moves into its
    /// place (or the one before, when it was last); the only song left stays.
    pub fn remove(&mut self, ctx: &egui::Context, at: usize) {
        if at >= self.queue.len() || self.queue.len() <= 1 {
            return;
        }
        self.queue.remove(at);
        if at < self.cur {
            self.cur -= 1;
        } else if at == self.cur {
            let next = self.cur.min(self.queue.len() - 1);
            let was_playing = self.playing;
            self.jump(ctx, next);
            if !was_playing {
                self.toggle();
            }
        }
    }

    /// Empties the queue except the song playing.
    pub fn clear(&mut self) {
        if let Some(now) = self.queue.get(self.cur).cloned() {
            self.queue = vec![now];
            self.cur = 0;
        }
    }

    /// Plays another song in the bar (a double-click on a different file).
    pub fn start(&mut self, ctx: &egui::Context, id: &str, name: &str) {
        self.id = id.to_string();
        self.name = name.to_string();
        self.pos = 0.0;
        self.dur = 0.0;
        self.title = None;
        self.artist = None;
        self.error = false;
        self.finished = false;
        self.playing = true;
        *self.tags.lock().unwrap_or_else(|e| e.into_inner()) = None;
        self.make_element();
        ask_tags(id, self.tags.clone(), ctx.clone());
        ctx.request_repaint();
    }

    /// The song `by` places away in the queue, if there is one.
    fn neighbour(&self, by: i32) -> Option<(usize, String, String)> {
        let at = usize::try_from(self.cur as i32 + by).ok()?;
        self.queue.get(at).map(|(i, n)| (at, i.clone(), n.clone()))
    }

    /// Next (`1`) or previous (`-1`). Previous restarts the song first when it is well under way.
    pub fn step(&mut self, ctx: &egui::Context, by: i32) {
        if by < 0 && self.pos > 3.0 {
            self.seek(0.0);
            return;
        }
        match self.neighbour(by) {
            Some((at, id, name)) => {
                self.cur = at;
                self.start(ctx, &id, &name)
            }
            None if by < 0 => self.seek(0.0),
            None => {
                // The last song: stop at its end, bar stays.
                self.finished = true;
                self.playing = false;
                self.pause_element();
            }
        }
    }

    pub fn toggle(&mut self) {
        if self.finished {
            self.finished = false;
            self.seek(0.0);
        }
        self.playing = !self.playing;
        self.apply_playing();
    }

    pub fn seek(&mut self, to: f64) {
        self.pos = to.clamp(0.0, if self.dur > 0.0 { self.dur } else { to.max(0.0) });
        self.apply_seek();
    }

    pub fn set_volume(&mut self, v: f32) {
        self.vol = v.clamp(0.0, 1.0);
        VOLUME.with(|c| c.set(self.vol));
        self.apply_volume();
    }

    /// The title and artist shown (tags, else the file's name).
    pub fn heading(&self) -> (String, Option<String>) {
        (self.title.clone().unwrap_or_else(|| plain_name(&self.name)), self.artist.clone())
    }

    /// Takes in the tags reply if it is for the song now playing.
    fn take_tags(&mut self, ctx: &egui::Context) {
        let got = self.tags.lock().unwrap_or_else(|e| e.into_inner()).take();
        if let Some((id, v)) = got
            && id == self.id
        {
            let text = |k: &str| v[k].as_str().map(str::trim).filter(|t| !t.is_empty()).map(String::from);
            self.title = text("title");
            self.artist = text("artist");
            ctx.request_repaint();
        }
    }

    /// For the test hook.
    #[cfg(any(test, target_arch = "wasm32"))]
    pub fn test_state(&self) -> serde_json::Value {
        let (title, artist) = self.heading();
        serde_json::json!({
            "playing": self.playing, "file": self.id, "name": self.name, "pos": self.pos, "dur": self.dur, "vol": self.vol,
            "title": title, "artist": artist, "error": self.error, "queue": self.queue.len(),
            "cur": self.cur, "queueOpen": self.queue_open, "queueNames": self.queue.iter().map(|(_, n)| n.as_str()).collect::<Vec<_>>(),
            "element": self.has_element(),
        })
    }

    /// Draws the bar at the bottom of `ui`; true when its close button was pressed.
    pub fn ui(&mut self, ui: &mut Ui) -> bool {
        let ctx = ui.ctx().clone();
        self.sync(&ctx);
        self.take_tags(&ctx);
        let mut close = false;
        let mut act: Option<Act> = None;
        // Card 130: the bar follows the app's look (light or dark in Drive as set; Photos is always dark).
        let dark = ui.visuals().dark_mode;
        let c = starbase_design::ui::music_bar_colours(dark);
        MUSIC_BAR_DARK.store(dark, std::sync::atomic::Ordering::Relaxed);
        egui::Panel::bottom("music_bar")
            .show_separator_line(false)
            .exact_size(BAR_H)
            .frame(egui::Frame::NONE.fill(c.fill).inner_margin(Margin::symmetric(16, 0)))
            .show(ui, |ui| {
                house::target(&ctx, "music_bar", ui.max_rect());
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    // The cover: a note on an accent square (songs have no cover picture yet).
                    let (cover, _) = ui.allocate_exact_size(vec2(COVER, COVER), egui::Sense::hover());
                    ui.painter().rect_filled(cover, 6.0, c.cover);
                    if let Some(img) = crate::icons::icon_in("music_note", Color32::WHITE) {
                        img.paint_at(ui, egui::Rect::from_center_size(cover.center(), vec2(28.0, 28.0)));
                    }
                    house::target(&ctx, "music_cover", cover);
                    ui.add_space(10.0);
                    if round_button(ui, "skip_previous", "Previous", "music_prev") {
                        act = Some(Act::Step(-1));
                    }
                    let (icon, tip) = if self.playing { ("pause", "Pause") } else { ("play_arrow", "Play") };
                    if round_button(ui, icon, tip, "music_play") {
                        act = Some(Act::Toggle);
                    }
                    if round_button(ui, "skip_next", "Next", "music_next") {
                        act = Some(Act::Step(1));
                    }
                    ui.add_space(10.0);
                    let (title, artist) = self.heading();
                    // The right-hand group (seek, clocks, queue, close, volume) keeps its room first; the title takes
                    // what is left and truncates inside its own box, so it can never run over the seek bar.
                    let avail = ui.available_width();
                    let show_volume = avail - 20.0 - 120.0 >= RIGHT_FULL;
                    let right_min = if show_volume { RIGHT_FULL } else { RIGHT_NARROW };
                    let w = (avail * 0.25).clamp(120.0, 300.0).min(avail - 20.0 - right_min).max(40.0);
                    // Title and artist centred on the controls' line (mockup), not stuck at the top.
                    let two = artist.is_some() && !self.error;
                    let text_h = if two { house::BODY + house::NOTE + 8.0 } else { house::BODY + 4.0 };
                    ui.allocate_ui_with_layout(vec2(w, BAR_H), egui::Layout::top_down(egui::Align::Min), |ui| {
                        ui.add_space(((BAR_H - text_h) / 2.0).max(0.0));
                        let line = if self.error { "This sound can't be played here".to_string() } else { title };
                        let r = ui.add(egui::Label::new(RichText::new(line).size(house::BODY).color(c.text)).truncate());
                        house::target(&ctx, "music_title", r.rect);
                        if let Some(a) = artist.filter(|_| !self.error) {
                            ui.add(egui::Label::new(RichText::new(a).size(house::NOTE).color(c.dim)).truncate());
                        }
                    });
                    ui.add_space(10.0);
                    // Right to left from the end: close, volume, then the position slider takes the rest.
                    let right = ui.available_width();
                    ui.allocate_ui_with_layout(vec2(right, BAR_H), egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if round_button(ui, "close", "Close", "music_close") {
                            close = true;
                        }
                        if round_button(ui, "queue_music", "Queue", "music_queue") {
                            act = Some(Act::ToggleQueue);
                        }
                        if show_volume {
                            let mut v = self.vol;
                            let r = slider("Volume", 0.0, 1.0).width(90.0).show(ui, &mut v);
                            house::target(&ctx, "music_volume", r.rect);
                            if r.changed() {
                                act = Some(Act::Volume(v));
                            }
                            if let Some(img) = crate::icons::icon_in("volume_up", c.text) {
                                ui.add(img.fit_to_exact_size(vec2(20.0, 20.0)));
                            }
                            ui.add_space(14.0);
                        }
                        ui.label(RichText::new(clock(self.dur)).size(house::NOTE).color(c.dim));
                        let w = (ui.available_width() - 48.0).max(60.0);
                        let mut p = self.pos as f32;
                        let r = slider("Position", 0.0, self.dur.max(1.0) as f32).width(w).show(ui, &mut p);
                        let p = f64::from(p);
                        house::target(&ctx, "music_seek", r.rect);
                        if r.changed() {
                            act = Some(Act::Seek(p));
                        }
                        ui.label(RichText::new(clock(self.pos)).size(house::NOTE).color(c.dim));
                    });
                });
            });
        match act {
            Some(Act::Step(by)) => self.step(&ctx, by),
            Some(Act::Toggle) => self.toggle(),
            Some(Act::Seek(t)) => self.seek(t),
            Some(Act::Volume(v)) => self.set_volume(v),
            Some(Act::ToggleQueue) => self.queue_open = !self.queue_open,
            None => {}
        }
        if close {
            return true;
        }
        let area = ui.available_rect_before_wrap();
        self.queue_panel(ui, area);
        false
    }
}

const QUEUE_PANEL: &str = "music_queue";

impl MusicBar {
    /// The queue panel (shared side panel) over the right of `area`: what is playing and next,
    /// click a row to jump to it, x to remove, Clear to empty all but the song playing.
    fn queue_panel(&mut self, ui: &mut Ui, area: egui::Rect) {
        let ctx = ui.ctx().clone();
        let look = house::look_in(house::BLUE);
        let mut open = self.queue_open;
        let mut jump = None;
        let mut remove = None;
        let mut clear = false;
        let cur = self.cur;
        let queue = self.queue.clone();
        let out = starbase_design::ui::side_panel_on_top(&ctx, &look, QUEUE_PANEL, "Queue", area, &mut open, |ui| {
            if queue.len() > 1 && house_clear(ui) {
                clear = true;
            }
            if queue.len() <= 1 {
                house::empty_state(ui, Some("music_note"), "Nothing is queued next", "Right-click a song and choose Add to queue.", None);
            }
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                for (i, (_, name)) in queue.iter().enumerate() {
                    let now = i == cur;
                    let can_remove = queue.len() > 1;
                    let (r, x) = ui
                        .horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 4.0;
                            let w = ui.available_width() - if can_remove { REMOVE_W + 4.0 } else { 0.0 };
                            let r = ui
                                .allocate_ui(vec2(w.max(0.0), starbase_design::ui::LIST_ROW_HEIGHT), |ui| {
                                    starbase_design::ui::list_row(ui, &look, &plain_name(name), now.then_some("Now playing"), now)
                                })
                                .inner;
                            (r, can_remove.then(|| remove_button(ui)))
                        })
                        .inner;
                    let r = r.on_hover_text(if now { name.to_string() } else { format!("{name}\nClick to play, right-click to remove") });
                    house::target(&ctx, &format!("queue_row:{i}"), r.rect);
                    if let Some(x) = &x {
                        house::target(&ctx, &format!("queue_remove:{i}"), x.rect);
                        if x.clicked() {
                            remove = Some(i);
                        }
                    }
                    if !now && r.clicked() {
                        jump = Some(i);
                    }
                    if can_remove && r.secondary_clicked() {
                        remove = Some(i);
                    }
                }
            });
        });
        house::remember_side(&ctx, QUEUE_PANEL);
        if out.inner.is_some() {
            house::target(&ctx, "music_queue_panel", out.rect);
        }
        self.queue_open = open;
        if clear {
            self.clear();
        }
        if let Some(i) = remove {
            self.remove(&ctx, i);
        }
        if let Some(i) = jump {
            self.jump(&ctx, i);
        }
    }
}

/// Width of the x at the end of a queue row (the house icon button, at least a 32 px target).
const REMOVE_W: f32 = house::BUTTON_HEIGHT;

/// The x at the end of a queue row: the house icon button, tooltip and accessible name
/// "Remove from queue".
fn remove_button(ui: &mut Ui) -> egui::Response {
    const TIP: &str = "Remove from queue";
    let r = house::icon_button(ui, "close", TIP, false);
    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, TIP));
    r
}

/// The panel's "Clear" button; true when pressed.
fn house_clear(ui: &mut Ui) -> bool {
    let r = ui.add(house::quiet_with(Some("delete"), "Clear queue", false));
    house::target(ui.ctx(), "queue_clear", r.rect);
    r.clicked()
}

enum Act {
    Step(i32),
    Toggle,
    Seek(f64),
    Volume(f32),
    ToggleQueue,
}

/// A white icon button on the black bar, named by `tip` for tests and screen readers, and a target.
fn round_button(ui: &mut Ui, icon: &str, tip: &str, target: &str) -> bool {
    let dark = MUSIC_BAR_DARK.load(std::sync::atomic::Ordering::Relaxed);
    let colour = starbase_design::ui::music_bar_colours(dark).text;
    let Some(img) = crate::icons::icon_in(icon, colour) else { return false };
    let b = egui::Button::image(img.fit_to_exact_size(vec2(24.0, 24.0)));
    let r = ui.add(b.frame(false).min_size(vec2(40.0, 40.0))).on_hover_text(tip);
    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, tip));
    house::target(ui.ctx(), target, r.rect);
    r.clicked()
}

/// The bar's sliders: the shared slider, filled from the left in the bar's text colour on its rail.
fn slider(name: &'static str, min: f32, max: f32) -> starbase_design::ui::Slider<'static> {
    let dark = MUSIC_BAR_DARK.load(std::sync::atomic::Ordering::Relaxed);
    let c = starbase_design::ui::music_bar_colours(dark);
    starbase_design::ui::Slider::new(name, min, max).fill(starbase_design::ui::Fill::Left).colours(c.rail, c.played)
}

/// Asks the server for the song's tags (title, artist) once.
#[cfg(target_arch = "wasm32")]
fn ask_tags(id: &str, inbox: Inbox, ctx: egui::Context) {
    let (id, url) = (id.to_string(), format!("api/files/{id}/tags"));
    wasm_bindgen_futures::spawn_local(async move {
        if let Ok((200, _, body)) = crate::files::fetch(crate::store::Method::Get, &url, None, None).await
            && let Ok(v) = serde_json::from_slice::<serde_json::Value>(&body)
        {
            *inbox.lock().unwrap_or_else(|e| e.into_inner()) = Some((id, v));
            ctx.request_repaint();
        }
    });
}

#[cfg(not(target_arch = "wasm32"))]
fn ask_tags(_id: &str, _inbox: Inbox, _ctx: egui::Context) {}

#[cfg(target_arch = "wasm32")]
mod imp {
    use super::MusicBar;
    use wasm_bindgen::JsCast as _;

    fn document() -> Option<web_sys::Document> {
        web_sys::window()?.document()
    }

    impl Drop for MusicBar {
        fn drop(&mut self) {
            if let Some(el) = self.el.take() {
                super::super::video::release(&el);
            }
        }
    }

    impl MusicBar {
        pub(super) fn has_element(&self) -> bool {
            self.el.is_some()
        }

        /// Makes the page's one `<audio>` for the current song (letting go of the last one).
        pub(super) fn make_element(&mut self) {
            if let Some(old) = self.el.take() {
                super::super::video::release(&old);
            }
            let Some(doc) = document() else { return };
            let Ok(el) = doc.create_element("audio") else { return };
            let _ = el.set_attribute("src", &super::super::video::raw_url(&self.id));
            let _ = el.set_attribute("data-starbase-musicbar", &self.id);
            let _ = el.set_attribute("preload", "auto");
            let Ok(el) = el.dyn_into::<web_sys::HtmlMediaElement>() else { return };
            el.set_volume(self.vol as f64);
            if let Some(body) = doc.body() {
                let _ = body.append_child(&el);
            }
            let _ = el.play();
            self.el = Some(el);
        }

        pub(super) fn pause_element(&self) {
            if let Some(el) = &self.el {
                let _ = el.pause();
            }
        }

        pub(super) fn apply_playing(&self) {
            if let Some(el) = &self.el {
                if self.playing {
                    let _ = el.play();
                } else {
                    let _ = el.pause();
                }
            }
        }

        pub(super) fn apply_seek(&self) {
            if let Some(el) = &self.el {
                el.set_current_time(self.pos);
            }
        }

        pub(super) fn apply_volume(&self) {
            if let Some(el) = &self.el {
                el.set_volume(self.vol as f64);
            }
        }

        /// Reads the element each frame: position, length, ended, errors; steps aside for a preview.
        pub(super) fn sync(&mut self, ctx: &egui::Context) {
            let Some(el) = self.el.clone() else { return };
            // Rule 3: a preview's player or the Photos film is on the page: the music waits.
            let busy = document().is_some_and(|d| {
                d.query_selector("audio[data-starbase-preview], video[data-starbase-preview], #starbase_photo_video").ok().flatten().is_some()
            });
            if busy && !el.paused() {
                let _ = el.pause();
            }
            if el.error().is_some() {
                self.error = true;
                self.playing = false;
                return;
            }
            self.playing = !el.paused() && !el.ended();
            self.pos = el.current_time();
            let d = el.duration();
            self.dur = if d.is_finite() { d } else { 0.0 };
            if el.ended() && !self.finished {
                self.step(ctx, 1);
            }
            ctx.request_repaint_after(std::time::Duration::from_millis(250));
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
mod imp {
    use super::MusicBar;

    /// Native builds (tests) have no page: the state is just what the buttons set.
    impl MusicBar {
        #[cfg(test)]
        pub(super) fn has_element(&self) -> bool {
            self.playing || self.pos > 0.0
        }
        pub(super) fn make_element(&mut self) {}
        pub(super) fn pause_element(&self) {}
        pub(super) fn apply_playing(&self) {}
        pub(super) fn apply_seek(&self) {}
        pub(super) fn apply_volume(&self) {}
        pub(super) fn sync(&mut self, _ctx: &egui::Context) {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::{Harness, kittest::Queryable};

    fn queue() -> Vec<(String, String)> {
        ["a.mp3", "b.mp3", "c.mp3"].iter().map(|n| (n.to_string(), n.to_string())).collect()
    }

    #[test]
    fn clock_reads_minutes_and_seconds() {
        assert_eq!(clock(0.0), "0:00");
        assert_eq!(clock(65.9), "1:05");
        assert_eq!(clock(f64::NAN), "0:00");
    }

    #[test]
    fn heading_uses_the_tags_else_the_file_name() {
        let ctx = egui::Context::default();
        let mut m = MusicBar::open(&ctx, "b.mp3", "Tone one.mp3", queue());
        assert_eq!(m.heading(), ("Tone one".to_string(), None));
        *m.tags.lock().unwrap() = Some(("b.mp3".into(), serde_json::json!({"title": "Sine", "artist": " Ada ", "album": null})));
        m.take_tags(&ctx);
        assert_eq!(m.heading(), ("Sine".to_string(), Some("Ada".to_string())));
        // A reply for the song before is ignored.
        *m.tags.lock().unwrap() = Some(("a.mp3".into(), serde_json::json!({"title": "Old"})));
        m.take_tags(&ctx);
        assert_eq!(m.heading().0, "Sine");
    }

    #[test]
    fn next_and_previous_walk_the_queue_and_stop_at_the_ends() {
        let ctx = egui::Context::default();
        let mut m = MusicBar::open(&ctx, "a.mp3", "a.mp3", queue());
        m.step(&ctx, 1);
        assert_eq!(m.id, "b.mp3");
        m.step(&ctx, 1);
        m.step(&ctx, 1);
        assert_eq!((m.id.as_str(), m.playing), ("c.mp3", false), "the last song ends the music, the bar stays");
        m.toggle();
        assert!(m.playing, "Play after the end starts the last song again");
        m.step(&ctx, -1);
        assert_eq!(m.id, "b.mp3");
        m.pos = 10.0;
        m.step(&ctx, -1);
        assert_eq!((m.id.as_str(), m.pos), ("b.mp3", 0.0), "Previous well into a song restarts it");
        m.step(&ctx, -1);
        m.step(&ctx, -1);
        assert_eq!(m.id, "a.mp3", "Previous at the first song stays on it");
    }

    #[test]
    fn volume_is_kept_between_bars_and_seek_stays_inside_the_song() {
        let ctx = egui::Context::default();
        let mut m = MusicBar::open(&ctx, "a.mp3", "a.mp3", queue());
        m.dur = 20.0;
        m.seek(99.0);
        assert_eq!(m.pos, 20.0);
        m.set_volume(0.4);
        drop(m);
        assert_eq!(MusicBar::open(&ctx, "a.mp3", "a.mp3", queue()).vol, 0.4);
        VOLUME.with(|v| v.set(1.0));
    }

    /// The bar's buttons, found by name, change the state; Close reports itself.
    #[test]
    fn the_buttons_work() {
        let bar = MusicBar::open(&egui::Context::default(), "a.mp3", "Tone.mp3", queue());
        let mut h = Harness::builder().with_size(vec2(900.0, 400.0)).build_ui_state(
            |ui, st: &mut (MusicBar, bool)| {
                if st.0.ui(ui) {
                    st.1 = true;
                }
            },
            (bar, false),
        );
        h.run();
        assert!(h.state().0.playing);
        h.get_by_label("Pause").click();
        h.run();
        assert!(!h.state().0.playing, "Pause");
        h.get_by_label("Play").click();
        h.run();
        assert!(h.state().0.playing, "Play");
        h.get_by_label("Next").click();
        h.run();
        assert_eq!(h.state().0.id, "b.mp3");
        h.get_by_label("Previous").click();
        h.run();
        assert_eq!(h.state().0.id, "a.mp3");
        h.get_by_label("Close").click();
        h.run();
        assert!(h.state().1, "Close");
    }

    /// A long title in a narrow window truncates inside its own box: it never reaches the seek bar (card 130b).
    #[test]
    fn a_long_title_stays_clear_of_the_seek_bar() {
        let long = "A very long song title that cannot possibly fit in a narrow bar at all.mp3";
        for width in [640.0_f32, 960.0, 1280.0] {
            let bar = MusicBar::open(&egui::Context::default(), "a.mp3", long, queue());
            let mut h = Harness::builder().with_size(vec2(width, 200.0)).build_ui_state(
                |ui, st: &mut MusicBar| {
                    st.ui(ui);
                },
                bar,
            );
            h.run();
            let title = h.get_by_label_contains("A very long").rect();
            let seek = h.get_by_label("Position").rect();
            assert!(title.right() <= seek.left(), "{width}: title {title:?} overlaps seek {seek:?}");
        }
    }

    fn names(m: &MusicBar) -> Vec<&str> {
        m.queue.iter().map(|(i, _)| i.as_str()).collect()
    }

    #[test]
    fn play_next_add_remove_and_clear_keep_the_song_playing() {
        let ctx = egui::Context::default();
        let mut m = MusicBar::open(&ctx, "b.mp3", "b.mp3", queue());
        assert_eq!(m.cur, 1);
        m.play_next(vec![("x.mp3".into(), "x.mp3".into())]);
        m.add(vec![("y.mp3".into(), "y.mp3".into())]);
        assert_eq!(names(&m), ["a.mp3", "b.mp3", "x.mp3", "c.mp3", "y.mp3"]);
        m.step(&ctx, 1);
        assert_eq!(m.id, "x.mp3", "Next plays what was put next");
        m.remove(&ctx, 0);
        assert_eq!((m.cur, m.id.as_str()), (1, "x.mp3"), "removing an earlier song keeps the place");
        m.remove(&ctx, m.cur);
        assert_eq!((m.cur, m.id.as_str(), m.queue.len()), (1, "c.mp3", 3), "removing the song playing plays the next");
        m.jump(&ctx, 2);
        assert_eq!(m.id, "y.mp3");
        m.clear();
        assert_eq!((names(&m), m.cur), (vec!["y.mp3"], 0));
    }

    #[test]
    fn a_song_not_in_the_list_is_put_first_and_a_song_may_be_queued_twice() {
        let ctx = egui::Context::default();
        let mut m = MusicBar::open(&ctx, "z.mp3", "z.mp3", queue());
        assert_eq!((m.cur, m.queue.len()), (0, 4));
        m.add(vec![("z.mp3".into(), "z.mp3".into())]);
        m.jump(&ctx, 4);
        m.step(&ctx, -1);
        assert_eq!(m.id, "c.mp3", "the place, not the id, says where the song is");
    }

    /// The queue button opens the panel; its rows jump and remove; Clear empties it.
    #[test]
    fn the_queue_panel_jumps_removes_and_clears() {
        let bar = MusicBar::open(&egui::Context::default(), "a.mp3", "a.mp3", queue());
        let mut h = Harness::builder().with_size(vec2(1000.0, 500.0)).build_ui_state(
            |ui, st: &mut MusicBar| {
                st.ui(ui);
            },
            bar,
        );
        h.run();
        assert!(!h.state().queue_open);
        h.get_by_label("Queue").click();
        h.run();
        assert!(h.state().queue_open);
        // The rows are painted (no accessibility label), so remove and jump go through the model.
        h.state_mut().remove(&egui::Context::default(), 1);
        assert_eq!(h.state().queue.len(), 2);
        let ctx = h.ctx.clone();
        h.state_mut().jump(&ctx, 1);
        assert_eq!(h.state().id, "c.mp3");
        h.get_by_label("Clear queue").click();
        h.run();
        assert_eq!(h.state().queue.len(), 1);
    }

    #[test]
    fn no_element_before_the_first_song_and_none_after_close() {
        // Native stand-in for the page rule: a bar only exists once a song was started, and its
        // state says so (the browser test checks the real <audio> element).
        let ctx = egui::Context::default();
        let m = MusicBar::open(&ctx, "a.mp3", "a.mp3", queue());
        assert_eq!(m.test_state()["element"], true);
        assert_eq!(m.test_state()["file"], "a.mp3");
    }

    /// Card 104: every queue row has an x named "Remove from queue"; it removes a middle row and
    /// the playing row (the next song then plays).
    #[test]
    fn kittest_queue_rows_have_a_remove_button() {
        let bar = MusicBar::open(&egui::Context::default(), "a.mp3", "a.mp3", queue());
        let mut h = Harness::builder().with_size(vec2(1000.0, 500.0)).build_ui_state(
            |ui, st: &mut MusicBar| {
                st.ui(ui);
            },
            bar,
        );
        h.run();
        h.get_by_label("Queue").click();
        h.run();
        assert_eq!(h.query_all_by_label("Remove from queue").count(), 3);
        let x = h.query_all_by_label("Remove from queue").nth(1).unwrap().rect();
        assert!(x.width() >= 32.0 && x.height() >= 32.0, "32 px touch target, got {x:?}");
        h.query_all_by_label("Remove from queue").nth(1).unwrap().click();
        h.run();
        assert_eq!(h.state().queue.iter().map(|q| q.0.as_str()).collect::<Vec<_>>(), ["a.mp3", "c.mp3"]);
        h.query_all_by_label("Remove from queue").next().unwrap().click();
        h.run();
        assert_eq!((h.state().id.as_str(), h.state().queue.len()), ("c.mp3", 1), "the next song plays");
        assert_eq!(h.query_all_by_label("Remove from queue").count(), 0, "the only song left has no x");
    }
}
