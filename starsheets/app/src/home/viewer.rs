//! The full-screen photo viewer and slideshow (Photos job 2), over the grid in photos.rs.
//!
//! - Arrows (keys, buttons, or a swipe/drag sideways) go to the next or previous picture; Esc
//!   closes; Space plays or pauses the slideshow; + and − (or the wheel, or a pinch) zoom; 0 fits;
//!   a double click zooms in or back.
//! - The top bar keeps only Share, Edit, Info, Download and Favourite (Bin is in ⋮); the ⋮ menu holds the rest
//!   (slideshow, zoom, rotate, albums, Open with). A small zoom % shows only while zoomed in.
//!   The slideshow's speed and shuffle sit on its own strip at the bottom while it runs.
//! - Shown at 1024 px first (the 256 px one while that comes). The original is asked for only
//!   when zoomed in past what 1024 px can show, no bigger than the GPU's largest texture.
//! - The next and previous pictures are asked for ahead of time.
//! - Slideshow: every 3, 5 or 10 seconds, in order or shuffled.
//!
//! - Edit (or E) opens the editor (photo_edit.rs) over the viewer; it takes every key while open.
//!
//! Black in light and dark mode alike, like other photo viewers: the picture is what matters.

use egui::{Color32, Key, Modifiers, Order, Rect, RichText, Sense, Vec2, pos2, vec2};

use super::photos::{LARGE, ORIGINAL, PhotoMode, SCREEN, SMALL, date_label};
use crate::house;
use crate::store::Backend;
use serde_json::{Value as Json, json};
use starbase_design::ui as sui;

/// Slideshow intervals offered (seconds).
pub(super) const EVERY: [f64; 3] = [3.0, 5.0, 10.0];
const MAX_ZOOM: f32 = 8.0;
/// A sideways drag at least this long (points) goes to the next or previous picture.
const SWIPE: f32 = 60.0;

pub(super) struct Viewer {
    /// Where in [`Self::order`] we are.
    pub pos: usize,
    /// The order pictures are shown in: the grid's, or shuffled.
    pub order: Vec<usize>,
    /// 1 = the whole picture fits the screen.
    pub zoom: f32,
    /// Shown size over the picture's own size (1.0 = one image pixel per CSS pixel); for the test hook.
    pub scale: f32,
    pub pan: Vec2,
    pub playing: bool,
    pub shuffle: bool,
    /// The Info panel (ⓘ, or I) is open.
    pub info: bool,
    /// [`Self::info`] was put back from the shared side panel's memory (first frame).
    info_restored: bool,
    /// The Info panel's width and whether it pushed the picture aside (false: it lay over it), for tests.
    pub info_width: f32,
    pub info_pushed: bool,
    /// Showing the stacked RAW file instead of the JPEG.
    pub raw: bool,
    /// The ⋮ menu is showing.
    pub menu: bool,
    /// The ⋮ menu shows its "Open with" list.
    pub with: bool,
    /// The slideshow is on (its strip shows at the bottom), playing or paused.
    pub show: bool,
    pub every: f64,
    pub next_at: f64,
    /// A sideways drag so far (not zoomed in).
    drag: f32,
    /// Which texture was shown last frame ("256", "1024", "original" or "none"), for tests.
    pub showing: &'static str,
    /// The video of this file id couldn't be played by the browser: a message with Download shows.
    pub cant_play: Option<String>,
    /// Getting a playable copy of that video from the server (`video::Preparer`).
    pub prep: Option<super::video::Preparer>,
}

/// A fresh order: 0..n, or shuffled from `seed` with `first` first.
pub(super) fn order(n: usize, shuffle: bool, first: usize, seed: u64) -> Vec<usize> {
    let mut o: Vec<usize> = (0..n).collect();
    if shuffle && n > 1 {
        let mut s = seed | 1;
        for i in (1..n).rev() {
            s ^= s << 13;
            s ^= s >> 7;
            s ^= s << 17;
            o.swap(i, (s % (i as u64 + 1)) as usize);
        }
        if let Some(k) = o.iter().position(|&x| x == first) {
            o.swap(0, k);
        }
    }
    o
}

/// What a finished sideways drag of `dx` points does: -1 back, 1 on, 0 nothing.
pub(super) fn swipe(dx: f32) -> i32 {
    if dx <= -SWIPE {
        1
    } else if dx >= SWIPE {
        -1
    } else {
        0
    }
}

impl Viewer {
    pub fn new(index: usize, n: usize) -> Viewer {
        Viewer {
            pos: index.min(n.saturating_sub(1)),
            order: (0..n).collect(),
            zoom: 1.0,
            scale: 1.0,
            pan: Vec2::ZERO,
            playing: false,
            shuffle: false,
            info: false,
            info_restored: false,
            info_width: 0.0,
            info_pushed: false,
            raw: false,
            menu: false,
            with: false,
            show: false,
            every: EVERY[1],
            next_at: 0.0,
            drag: 0.0,
            showing: "none",
            cant_play: None,
            prep: None,
        }
    }

    /// The picture shown (its place in the grid).
    pub fn index(&self) -> usize {
        self.order.get(self.pos).copied().unwrap_or(0)
    }

    /// The listing changed size: keep within it.
    pub fn fit_list(&mut self, n: usize) {
        if self.order.len() != n {
            let at = self.index().min(n.saturating_sub(1));
            self.order = order(n, false, at, 0);
            self.pos = at;
            self.shuffle = false;
        }
    }

    /// `by` pictures on (or back), going round at the ends.
    pub fn step(&mut self, by: i32) {
        let n = self.order.len() as i64;
        if n == 0 {
            return;
        }
        self.pos = (self.pos as i64 + by as i64).rem_euclid(n) as usize;
        self.zoom = 1.0;
        self.pan = Vec2::ZERO;
        self.raw = false;
    }

    pub fn play(&mut self, now: f64) {
        self.playing = true;
        self.next_at = now + self.every;
    }

    pub fn set_shuffle(&mut self, on: bool, seed: u64) {
        let at = self.index();
        self.shuffle = on;
        self.order = order(self.order.len(), on, at, seed);
        self.pos = self.order.iter().position(|&x| x == at).unwrap_or(0);
    }

    /// The slideshow's clock: true when it moved on.
    pub fn tick(&mut self, now: f64) -> bool {
        if self.playing && now >= self.next_at {
            self.step(1);
            self.next_at = now + self.every;
            return true;
        }
        false
    }

    /// Ends the slideshow: it stops and its strip goes.
    pub fn stop_show(&mut self) {
        self.show = false;
        self.playing = false;
    }

    /// Space: play the slideshow (showing its strip), or pause it.
    pub fn play_pause(&mut self, now: f64) {
        if self.playing {
            self.playing = false;
        } else {
            self.show = true;
            self.play(now);
        }
    }

    /// Escape peels one layer, like Google Photos: the ⋮ menu, then the slideshow,
    /// then the Info panel, and only then the viewer itself. Returns false when the
    /// viewer should close.
    pub fn escape(&mut self) -> bool {
        if self.menu {
            self.menu = false;
            self.with = false;
        } else if self.show {
            self.stop_show();
        } else if self.info {
            self.info = false;
        } else {
            return false;
        }
        true
    }

    pub(super) fn zoom_by(&mut self, f: f32) {
        self.zoom = (self.zoom * f).clamp(1.0, MAX_ZOOM);
        if self.zoom == 1.0 {
            self.pan = Vec2::ZERO;
        }
    }
}

/// What the ⋮ menu offers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum More {
    Slideshow,
    RotateLeft,
    RotateRight,
    AddTo,
    Remove,
    OpenWith,
    /// The photo's folder, with the photo selected (card 127 step 3).
    ShowInFolder,
    /// Move to bin (card 127 step 3: off the bar, into ⋮ as in Google Photos).
    Bin,
}

impl More {
    /// Rows of one group sit together, with a line between groups.
    fn group(self) -> u8 {
        match self {
            More::Slideshow => 0,
            More::RotateLeft | More::RotateRight => 2,
            More::AddTo | More::Remove | More::OpenWith | More::ShowInFolder => 3,
            More::Bin => 4,
        }
    }

    /// The row's test-hook name: `viewer:more:<key>`.
    pub(super) fn key(self) -> &'static str {
        match self {
            More::Slideshow => "slideshow",
            More::RotateLeft => "rotate-left",
            More::RotateRight => "rotate-right",
            More::AddTo => "add-to-album",
            More::Remove => "remove-from-album",
            More::OpenWith => "open-with",
            More::ShowInFolder => "show-in-folder",
            More::Bin => "bin",
        }
    }
}

/// The ⋮ menu's rows (command, icon, label, shortcut). `guest`: in an album shared with me
/// (Some(true) = may edit it), where only looking and Remove from album are allowed.
pub(super) fn more_rows(guest: Option<bool>, in_library: bool, in_album: bool) -> Vec<(More, &'static str, &'static str, &'static str)> {
    // Zoom has its own round buttons at the bottom right (card 127 step 3).
    let mut v = vec![(More::Slideshow, "slideshow", "Slideshow", "Space")];
    let mine = guest.is_none();
    if mine {
        v.push((More::RotateLeft, "rotate_left", "Rotate left", "Shift+R"));
        v.push((More::RotateRight, "rotate_right", "Rotate right", "R"));
    }
    if in_library && mine {
        v.push((More::AddTo, "photo_library", "Add to album\u{2026}", "L"));
        v.push((More::ShowInFolder, "folder_open", "Show in folder", ""));
    }
    if in_library && in_album && guest.is_none_or(|edit| edit) {
        v.push((More::Remove, "remove", "Remove from album", "Shift+L"));
    }
    if mine {
        v.push((More::OpenWith, "open_in_new", "Open with\u{2026}", ""));
        v.push((More::Bin, "delete", "Move to bin", "Delete"));
    }
    v
}

/// The ⋮ menu's width (rows with icons and shortcuts).
const MENU_W: f32 = 260.0;

/// The rect of the menu row just added, which started at `top`.
fn row_rect(ui: &egui::Ui, top: f32) -> Rect {
    Rect::from_x_y_ranges(ui.max_rect().x_range(), top..=ui.cursor().top())
}

/// Keys, buttons, drags and drawing; false when the viewer was closed.
/// The Info panel's width: the picture shrinks to the left of it.
/// The Info panel's id in the shared side panel's memory (card #54).
const INFO_PANEL: &str = "photos-info";

/// True while the viewer's keys belong to a text box (an album picker, an Info field).
/// `editing`: an Info field had the keys last frame. egui lets go of focus on Escape (and
/// moves it on Tab) before any widget runs, so `focused()` alone is already empty in the
/// very frame that Escape/Tab arrives: the viewer then took Escape and closed Info.
pub(super) fn typing(ctx: &egui::Context, busy: bool, editing: bool) -> bool {
    busy || editing || ctx.memory(|m| m.focused().is_some())
}

pub(super) fn ui(pm: &mut PhotoMode, ctx: &egui::Context, store: &Backend) -> bool {
    if pm.viewer.is_none() || pm.pics.is_empty() {
        pm.viewer = None;
        pm.editor = None;
        super::video::hide();
        return false;
    }
    if pm.editor.is_some() {
        super::video::hide();
        super::photo_edit::ui(pm, ctx, store);
        return true;
    }
    let Some(mut v) = pm.viewer.take() else { return false };
    v.fit_list(pm.pics.len());
    if !v.info_restored {
        v.info_restored = true;
        v.info = house::side_state(ctx, INFO_PANEL).open;
    }
    let now = ctx.input(|i| i.time);
    let mut open = true;
    let mut edit = false;
    let mut menu_at: Option<Rect> = None;
    // The open album's Share dialog, asked for from the bar.
    // An album clicked in the Info panel: opened once the viewer is closed.
    let mut goto: Option<super::photos::albums::Card> = None;
    // A person clicked in the Info panel (Some(None): "unnamed faces", the People page).
    let mut person: Option<Option<super::photos::albums::Card>> = None;
    // What the person asked for on this picture (keys or buttons): L add to album, Shift-L out of
    // the open album, F favourite, Delete move to bin. Run after drawing, on the picture shown.
    let mut acts: Vec<super::photos::Act> = Vec::new();
    // The Info panel's small map clicked: the Places map at that spot.
    let mut place: Option<(f64, f64)> = None;
    let mut toggle_raw = false;
    // Not while an album picker or a text box has the keys (typing "l" in its search box).
    let typing = typing(ctx, pm.pick_busy(), v.info && pm.info_edit.is_some());
    // Keys first, so nothing behind the viewer gets them.
    if !typing {
        ctx.input_mut(|i| {
            use super::photos::Act;
            if pm.in_library() && i.consume_key(Modifiers::SHIFT, Key::L) {
                acts.push(Act::Remove);
            }
            if pm.in_library() && i.consume_key(Modifiers::NONE, Key::L) {
                acts.push(Act::AddTo);
            }
            if i.consume_key(Modifiers::NONE, Key::F) {
                acts.push(Act::Favourite);
            }
            if i.consume_key(Modifiers::ALT, Key::R) {
                toggle_raw = true;
            }
            if i.consume_key(Modifiers::SHIFT, Key::R) {
                acts.push(Act::RotateLeft);
            }
            if i.consume_key(Modifiers::NONE, Key::R) {
                acts.push(Act::RotateRight);
            }
            if i.consume_key(Modifiers::NONE, Key::Delete) || i.consume_key(Modifiers::SHIFT, Key::Delete) {
                acts.push(Act::Delete);
            }
            if i.consume_key(Modifiers::COMMAND, Key::Z) {
                pm.out.push(super::photos::Out::Undo);
            }
        });
    }
    ctx.input_mut(|i| {
        if typing {
            return;
        }
        if i.consume_key(Modifiers::NONE, Key::Escape) {
            open = v.escape();
        }
        if i.consume_key(Modifiers::NONE, Key::ArrowRight) || i.consume_key(Modifiers::NONE, Key::PageDown) {
            v.step(1);
            v.next_at = now + v.every;
        }
        if i.consume_key(Modifiers::NONE, Key::ArrowLeft) || i.consume_key(Modifiers::NONE, Key::PageUp) {
            v.step(-1);
            v.next_at = now + v.every;
        }
        if i.consume_key(Modifiers::NONE, Key::Space) {
            v.play_pause(now);
        }
        if i.consume_key(Modifiers::NONE, Key::Plus) || i.consume_key(Modifiers::NONE, Key::Equals) {
            v.zoom_by(1.5);
        }
        if i.consume_key(Modifiers::NONE, Key::Minus) {
            v.zoom_by(1.0 / 1.5);
        }
        if i.consume_key(Modifiers::NONE, Key::Num0) {
            v.zoom = 1.0;
            v.pan = Vec2::ZERO;
        }
        if i.consume_key(Modifiers::NONE, Key::I) {
            v.info = !v.info;
        }
        if i.consume_key(Modifiers::NONE, Key::E) && pm.guest().is_none() {
            edit = true;
        }
        if i.consume_key(Modifiers::NONE, Key::Home) {
            v.pos = 0;
        }
        if i.consume_key(Modifiers::NONE, Key::End) {
            v.pos = v.order.len() - 1;
        }
    });
    if v.tick(now) {
        ctx.request_repaint();
    }
    if v.playing {
        ctx.request_repaint_after(std::time::Duration::from_secs_f64((v.next_at - now).max(0.05)));
    }
    let screen = ctx.content_rect();
    let i = v.index();
    if toggle_raw && pm.pics.get(i).is_some_and(|p| !p.stack.is_empty()) {
        v.raw = !v.raw;
    }
    // Ask for this picture, then its neighbours (the slideshow's next first).
    pm.want(ctx, store, i, LARGE);
    let raw_file = pm.pics.get(i).and_then(|p| p.stack.first().cloned());
    if raw_file.is_none() {
        v.raw = false;
    }
    if let (true, Some(f)) = (v.raw, &raw_file) {
        pm.want_id(ctx, store, &f.id, f.v.as_deref(), LARGE);
    }
    let n = v.order.len();
    for d in [1, n.saturating_sub(1)] {
        if n > 1 {
            pm.want(ctx, store, v.order[(v.pos + d) % n], LARGE);
        }
    }
    egui::Area::new(egui::Id::unique("photo_viewer")).order(Order::Foreground).fixed_pos(screen.min).show(ctx, |ui| {
        let (rect, resp) = ui.allocate_exact_size(screen.size(), Sense::click_and_drag());
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 0, Color32::BLACK);
        // Zoom: wheel or pinch, around the middle.
        if resp.hovered() {
            let (scroll, pinch) = ctx.input(|i| (i.smooth_scroll_delta.y, i.zoom_delta()));
            if pinch != 1.0 {
                v.zoom_by(pinch);
            } else if scroll != 0.0 {
                v.zoom_by((scroll / 200.0).exp());
            }
        }
        if resp.double_clicked() {
            if v.zoom > 1.0 {
                v.zoom = 1.0;
                v.pan = Vec2::ZERO;
            } else {
                v.zoom = 2.5;
            }
        }
        if resp.dragged() {
            if v.zoom > 1.0 {
                v.pan += resp.drag_delta();
            } else {
                v.drag += resp.drag_delta().x;
            }
        }
        if resp.drag_stopped() {
            let s = swipe(v.drag);
            v.drag = 0.0;
            if s != 0 {
                v.step(s);
                v.next_at = now + v.every;
            }
        }
        // The picture: its own size, fitted, then zoomed and moved.
        let p = &pm.pics[v.index()];
        let (pw, ph) = (p.width.max(1) as f32, p.height.max(1) as f32);
        let (name, date) = (p.name.clone(), date_label(p.taken.as_deref(), p.modified));
        let id = p.id.clone();
        // An open Info panel pushes the picture aside on a wide window, lies over it on a narrow one.
        let side = starbase_design::ui::side_room(ctx, INFO_PANEL, rect.width(), v.info);
        let beside = if v.info { starbase_design::ui::side_width(ctx, INFO_PANEL, rect.width()) } else { 0.0 };
        let mut area = rect.shrink2(vec2(0.0, 56.0));
        area.max.x -= side;
        let is_video = p.is_video();
        // Bigger on screen than the 1024 copy: the 2560 screen copy (never the original).
        let want_screen = pm.in_library() && !is_video && !v.raw && {
            let fit = super::filepreview::fit_scale(area.size(), vec2(pw, ph));
            pw * fit * v.zoom * ctx.pixels_per_point() > LARGE as f32 + 1.0 && pw.max(ph) > LARGE as f32
        };
        if want_screen {
            pm.want(ctx, store, v.index(), SCREEN);
        }
        let want = if want_screen { SCREEN } else { LARGE };
        let best = match (&raw_file, v.raw) {
            (Some(f), true) => pm.best_id(&f.id, LARGE),
            _ if is_video => None,
            _ => pm.best(v.index(), want),
        };
        if is_video {
            // The browser's own player over the picture area; a slideshow would step away from it.
            v.playing = false;
            if v.cant_play.as_deref() == Some(id.as_str()) {
                // The browser can't play it as it is: ask the server for a copy it can play.
                if v.prep.as_ref().is_none_or(|p| p.id != id) {
                    v.prep = Some(super::video::Preparer::new(&id));
                }
                let prep = v.prep.as_mut().expect("just set");
                prep.tick(ctx);
                match prep.state {
                    super::video::Prep::Ready => {
                        super::video::show(&super::video::playable_url(&id), area, ctx.pixels_per_point());
                        if super::video::failed(ctx) {
                            prep.give_up();
                            ctx.request_repaint();
                        }
                    }
                    super::video::Prep::Working(p) => {
                        super::video::hide();
                        super::video::preparing_card(ui, area, p);
                    }
                    super::video::Prep::TooBig => {
                        super::video::hide();
                        if super::video::too_big_card(ui, area) {
                            download(&id);
                        }
                    }
                    super::video::Prep::Failed => {
                        super::video::hide();
                        if super::video::cant_play_card(ui, area, false) {
                            download(&id);
                        }
                    }
                }
            } else {
                super::video::show(&super::video::src_for(&id), area, ctx.pixels_per_point());
                if super::video::failed(ctx) {
                    // A remembered copy that won't play (the file changed since): ask again.
                    super::video::forget_ready(&id);
                    super::video::hide();
                    v.cant_play = Some(id.clone());
                    ctx.request_repaint();
                }
            }
        } else {
            super::video::hide();
        }
        v.showing = match best.as_ref().map(|b| b.1) {
            Some(ORIGINAL) => "original",
            Some(SCREEN) => "2560",
            Some(LARGE) => "1024",
            Some(SMALL) => "256",
            _ => "none",
        };
        match best {
            Some((t, _)) => {
                let [tw, th] = t.size();
                // The texture's own shape when the listing had no size (not read yet).
                let (w, h) = if p_has_size(pw, ph) { (pw, ph) } else { (tw as f32, th as f32) };
                let fit = super::filepreview::fit_scale(area.size(), vec2(w, h));
                v.scale = fit * v.zoom;
                let size = vec2(w, h) * fit * v.zoom;
                // Keep the picture over the middle: no panning past its edges.
                let room = ((size - area.size()) / 2.0).max(Vec2::ZERO);
                v.pan = v.pan.clamp(-room, room);
                let r = Rect::from_center_size(area.center() + v.pan, size);
                painter.image(t.id(), r, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
            }
            None if is_video => {}
            None => {
                painter.text(area.center(), egui::Align2::CENTER_CENTER, "Loading…", egui::FontId::proportional(house::BODY), house::VIEW_BAR_DIM);
            }
        }
        // The bar at the top: close, name and date, where we are; zoom, slideshow, download.
        let bar = Rect::from_min_size(rect.min, vec2(rect.width(), house::VIEW_BAR_HEIGHT));
        painter.rect_filled(bar, 0, house::VIEW_BAR);
        house::target(ctx, "viewer:bar", bar);
        let mut bar_ui =
            ui.new_child(egui::UiBuilder::new().max_rect(bar.shrink2(vec2(house::L, 0.0))).layout(egui::Layout::left_to_right(egui::Align::Center)));
        house::view_bar_style(&mut bar_ui);
        bar_ui.spacing_mut().item_spacing.x = house::XS;
        if button(&mut bar_ui, "white_close", "Close (Esc)") {
            open = false;
        }
        bar_ui.add_space(house::S);
        bar_ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            ui.add_space(house::M); // two text lines (about 32 px) centred in the 56 px bar
            let shown = match (&raw_file, v.raw) {
                (Some(f), true) => f.name.clone(),
                _ => name.clone(),
            };
            ui.add(egui::Label::new(RichText::new(&shown).size(house::BODY).color(house::VIEW_BAR_TEXT)).truncate());
            ui.label(RichText::new(format!("{date} · {} of {}", v.pos + 1, n)).size(house::NOTE).color(house::VIEW_BAR_DIM));
        });
        // Google Photos / Apple Photos: only the everyday actions stay on the bar (Edit, Info,
        // Favourite, Download); the rest (slideshow, zoom, rotate, albums, Open with) sit in
        // the ⋮ menu, and the slideshow's speed and shuffle live on its own strip at the bottom.
        let guest = pm.guest();
        let rows = more_rows(guest, pm.in_library(), pm.open_album().is_some());
        let words = bar_ui.max_rect().width() >= BAR_WORDS_MIN;
        bar_ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = starbase_design::current::size::VIEW_BAR_GAP;
            if !rows.is_empty() {
                let r = house::icon_button(ui, "white_more_vert", "More options", v.menu);
                house::target(ui.ctx(), "viewer:more", r.rect);
                if r.clicked() {
                    v.menu = !v.menu;
                    v.with = false;
                }
                menu_at = Some(r.rect);
            }
            let starred = pm.pics.get(v.index()).is_some_and(|p| p.starred);
            if guest.is_none() && toggle(ui, if starred { "white_star_fill" } else { "white_star" }, "Favourite (F)", starred) {
                acts.push(super::photos::Act::Favourite);
            }
            if guest.is_none() && button(ui, "white_download", "Download original") {
                if let Some(f) = &raw_file {
                    download(&f.id);
                }
                download(&id);
                crate::house::toast(ctx, "Downloading the original");
            }
            // The Share dialog lives in the web app only (the desktop app has no server sharing).
            #[cfg(target_arch = "wasm32")]
            if guest.is_none() && bar_pill(ui, "share", "Share", 100.0, "Share", false, words, "viewer:share") {
                let name = pm.pics.get(v.index()).map(|p| p.name.clone()).unwrap_or_default();
                crate::share::share_item(ctx, false, &id, &name);
            }
            if bar_round(ui, "info", "Info (I)", v.info) {
                v.info = !v.info;
            }
            if guest.is_none() && bar_pill(ui, "edit", "Edit", 88.0, "Edit (E)", true, words, "viewer:edit") {
                edit = true;
            }
            if raw_file.is_some() {
                let label = if v.raw { "JPEG" } else { "RAW" };
                let tip = if v.raw { "Show the JPEG (Alt-R)" } else { "Show the RAW file (Alt-R)" };
                if bar_text(ui, None, label, tip, v.raw, "viewer:raw").clicked() {
                    v.raw = !v.raw;
                }
            }
        });
        // Zoom at the bottom right, as round buttons: − / how big / + (Google Photos). The
        // percentage is one picture pixel per screen pixel; a click on it fits the picture again.
        if !v.show && !is_video {
            zoom_buttons(ctx, &mut v, pos2(rect.right() - side - house::L, rect.bottom() - house::L));
        }
        if v.menu
            && let Some(at) = menu_at
        {
            let mut chosen: Option<More> = None;
            let mut with_pick = None;
            let with_rows: &[&str] =
                if cfg!(target_arch = "wasm32") { &["Download original", "Edit in Starbase editor"] } else { &["Edit in Starbase editor"] };
            let r = egui::Area::new(egui::Id::unique("photo_more"))
                .order(Order::Tooltip)
                .fixed_pos(pos2(at.right() - MENU_W, at.bottom() + house::XS))
                .show(ctx, |ui| {
                    egui::Frame::popup(ui.style()).show(ui, |ui| {
                        house::menu(ui, MENU_W);
                        if v.with {
                            for (k, e) in with_rows.iter().enumerate() {
                                let top = ui.cursor().top();
                                let hit = house::menu_row(ui, None, e, "", true);
                                house::target(ctx, &format!("viewer:open-with:{e}"), row_rect(ui, top));
                                if hit {
                                    with_pick = Some(k);
                                }
                            }
                            return;
                        }
                        let mut group = rows.first().map(|r| r.0.group());
                        for (m, icon, label, keys) in &rows {
                            if group != Some(m.group()) {
                                house::menu_sep(ui);
                                group = Some(m.group());
                            }
                            let top = ui.cursor().top();
                            let label = if *m == More::Slideshow && v.show { "End slideshow" } else { label };
                            let hit = house::menu_row(ui, Some(icon), label, keys, true);
                            house::target(ctx, &format!("viewer:more:{}", m.key()), row_rect(ui, top));
                            if hit {
                                chosen = Some(*m);
                            }
                        }
                    });
                });
            if let Some(k) = with_pick {
                v.menu = false;
                v.with = false;
                match with_rows[k] {
                    "Download original" => {
                        download(&id);
                        crate::house::toast(ctx, "Downloading the original");
                    }
                    _ => edit = true,
                }
            } else if let Some(m) = chosen {
                v.menu = m == More::OpenWith;
                v.with = m == More::OpenWith;
                use super::photos::Act;
                match m {
                    More::Slideshow if v.show => v.stop_show(),
                    More::Slideshow => {
                        v.show = true;
                        v.play(now);
                    }
                    More::RotateLeft => acts.push(Act::RotateLeft),
                    More::RotateRight => acts.push(Act::RotateRight),
                    More::AddTo => acts.push(Act::AddTo),
                    More::Remove => acts.push(Act::Remove),
                    More::OpenWith => {}
                    More::ShowInFolder => acts.push(Act::ShowInFolder),
                    More::Bin => acts.push(Act::Delete),
                }
            } else if ctx.input(|i| i.pointer.any_pressed())
                && !r.response.contains_pointer()
                && !menu_at.is_some_and(|b| ctx.input(|i| i.pointer.interact_pos().is_some_and(|p| b.contains(p))))
            {
                v.menu = false;
                v.with = false;
            }
        }
        // The slideshow's own controls, at the bottom while it runs (paused too): play or pause,
        // the speed, shuffle, and end.
        if v.show {
            let w = 4.0 * house::BUTTON_HEIGHT + 3.0 * house::XS + 2.0 * house::S + 24.0;
            let strip = Rect::from_center_size(
                pos2(rect.left() + (rect.width() - side) / 2.0, rect.bottom() - house::L - house::BUTTON_HEIGHT / 2.0 - house::S),
                vec2(w, house::BUTTON_HEIGHT + 2.0 * house::S),
            );
            painter.rect_filled(strip, egui::CornerRadius::same(255), house::VIEW_BAR);
            house::target(ctx, "viewer:slideshow", strip);
            let mut s = ui.new_child(
                egui::UiBuilder::new().max_rect(strip.shrink2(vec2(house::S, 0.0))).layout(egui::Layout::left_to_right(egui::Align::Center)),
            );
            house::view_bar_style(&mut s);
            s.spacing_mut().item_spacing.x = house::XS;
            let (icon, tip) = if v.playing { ("white_pause", "Pause (Space)") } else { ("white_play_arrow", "Play (Space)") };
            if button(&mut s, icon, tip) {
                if v.playing {
                    v.playing = false;
                } else {
                    v.play(now);
                }
            }
            let every = format!("{} s", v.every);
            if bar_text(&mut s, None, &every, "Time per picture: 3, 5 or 10 seconds", false, "viewer:speed").clicked() {
                let k = EVERY.iter().position(|&e| e == v.every).unwrap_or(1);
                v.every = EVERY[(k + 1) % EVERY.len()];
                v.next_at = now + v.every;
            }
            if toggle(&mut s, "white_shuffle", if v.shuffle { "Shuffle: on" } else { "Shuffle: off" }, v.shuffle) {
                let seed = (now * 1000.0) as u64;
                v.set_shuffle(!v.shuffle, seed);
            }
            let r = house::icon_button(&mut s, "white_close", "End slideshow (Esc)", false);
            house::target(ctx, "viewer:slideshow:end", r.rect);
            if r.clicked() {
                v.stop_show();
            }
        }
        let info_area = Rect::from_min_max(pos2(rect.left(), rect.top() + house::VIEW_BAR_HEIGHT), rect.max);
        if !v.info {
            // Closed by I, Esc or the bar's ⓘ: keep the shared panel's memory in step.
            let sp = starbase_design::ui::side_panel(ui, &starbase_design::ui::Look::DARK, INFO_PANEL, "Info", info_area, &mut v.info, |_| ());
            info_seen(ctx, &mut v, &sp);
        } else if let Some(p) = pm.pics.get(v.index()) {
            let in_locked = pm.locked_tab();
            let p = p.clone();
            let people = if !pm.in_library() { InfoPeople::OutsideLibrary } else { info_people(pm, ctx, store, &p.id) };
            pm.ask_info(ctx, store, &p.id);
            let d = pm.info_detail.as_ref().filter(|f| f.0 == p.id && !f.1.is_null()).map_or(json!({}), |f| f.1.clone());
            let names: Vec<String> = match &people {
                InfoPeople::Found(v, _) => v.iter().map(|(c, _)| c.name.clone()).collect(),
                _ => vec![],
            };
            let albums = if !pm.in_library() { Vec::new() } else { pm.alb.albums_of(&p.id) };
            let edit = &mut pm.info_edit;
            let sp = starbase_design::ui::side_panel(ui, &starbase_design::ui::Look::DARK, INFO_PANEL, "Info", info_area, &mut v.info, |c| {
                house::view_bar_style(c);
                c.spacing_mut().item_spacing = vec2(house::S, 0.0);
                info_panel(c, &p, &albums, in_locked, &people, &d, &names, edit)
            });
            drop(albums);
            info_seen(ctx, &mut v, &sp);
            let Some(o) = sp.inner else { unreachable!("the panel was open") };
            let (g, lock, who) = (o.go, o.lock, o.who);
            if let Some((r, lat, lon)) = o.map {
                let r = r.intersect(sp.rect);
                if r.height() > 4.0 && pm.mini_map(ui, store, r, lat, lon) {
                    place = Some((lat, lon));
                }
            }
            if let Some((f, t)) = o.save {
                pm.save_info(ctx, store, &p.id, info_with(&d, &f, &t));
                // This frame drew the old value; draw again now so the saved text shows at once
                // (on the web nothing else would repaint until the next mouse move).
                ctx.request_repaint();
            }
            if let Some(f) = o.folder {
                pm.out.push(super::photos::Out::Folder(f, false));
                open = false;
            }
            if let Some((word, keep)) = o.ai {
                pm.ai_tag(ctx, store, &p.id, &word, keep);
            }
            goto = g;
            if who.is_some() {
                person = who;
            }
            if lock {
                if in_locked {
                    pm.lk.out_req.push(p.id.clone());
                } else {
                    pm.lk.ask = Some(vec![p.id.clone()]);
                }
            }
        }
        // Arrows at the sides (the right one beside the Info panel).
        if n > 1 {
            for (icon, by, x) in [("white_chevron_left", -1, rect.left() + 36.0), ("white_chevron_right", 1, rect.right() - 36.0 - beside)] {
                let r = Rect::from_center_size(pos2(x, rect.center().y), vec2(48.0, 48.0));
                let hit = ui.interact(r, egui::Id::unique(("photo_arrow", by)), Sense::click());
                painter.circle_filled(r.center(), 24.0, Color32::from_black_alpha(if hit.hovered() { 180 } else { 110 }));
                if let Some(img) = crate::icons::icon(icon) {
                    img.paint_at(ui, Rect::from_center_size(r.center(), vec2(32.0, 32.0)));
                }
                if hit.clicked() {
                    v.step(by);
                    v.next_at = now + v.every;
                }
            }
        }
    });
    crate::house::show_toast(ctx);
    if open && let Some(id) = pm.pics.get(v.index()).map(|p| p.id.clone()) {
        for act in acts {
            pm.act(ctx, store, act, vec![id.clone()], None);
        }
        // A picture binned or taken out of the album: the next one takes its place.
        v.fit_list(pm.pics.len());
    }
    if open {
        pm.viewer = Some(v);
        if edit {
            v_edit(pm, ctx, store);
        }
    } else {
        super::video::hide();
    }
    if let Some(c) = person {
        pm.viewer = None;
        pm.info_faces = None;
        pm.go(super::photos::albums::Tab::People);
        if let Some(c) = c {
            pm.people_open(ctx, store, c);
        }
        return false;
    }
    if let Some((lat, lon)) = place {
        pm.viewer = None;
        super::video::hide();
        pm.go(super::photos::albums::Tab::Places);
        pm.places_at(lat, lon);
        return false;
    }
    if let Some(c) = goto {
        pm.viewer = None;
        pm.go(super::photos::albums::Tab::Albums);
        pm.open_card(ctx, store, c);
        return false;
    }
    open
}

fn v_edit(pm: &mut PhotoMode, ctx: &egui::Context, store: &Backend) {
    if let Some(v) = pm.viewer.as_mut() {
        v.playing = false;
    }
    super::photo_edit::open(pm, ctx, store);
}

fn p_has_size(w: f32, h: f32) -> bool {
    w > 1.0 && h > 1.0
}

/// The Info panel's sections, top to bottom.
#[derive(Debug, PartialEq)]
pub(super) enum Sec {
    /// Read-only facts: heading, icon, rows (label, value).
    Facts(&'static str, &'static str, Vec<(&'static str, String)>),
    /// A typed field (server name, label, icon, value, placeholder shown when empty).
    Edit(&'static str, &'static str, &'static str, String, String),
    /// The small map at (lat, lon).
    Map(f64, f64),
    People,
    Albums,
    /// The AI's suggested tags (word, how sure 0..1): only when AI tags are on and the picture has some.
    AiTags(Vec<(String, f64)>),
}

/// Day of the week of a date (Sakamoto's method), "Sunday".
fn weekday(y: i32, m: u32, d: u32) -> &'static str {
    const T: [i32; 12] = [0, 3, 2, 5, 0, 3, 5, 1, 4, 6, 2, 4];
    let y = if m < 3 { y - 1 } else { y };
    let n = (y + y / 4 - y / 100 + y / 400 + T[(m.clamp(1, 12) - 1) as usize] + d as i32).rem_euclid(7);
    ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"][n as usize]
}

fn num(v: &Json) -> Option<f64> {
    v.as_f64().filter(|f| f.is_finite())
}

/// "1/12 s", "2 s".
fn shutter(t: f64) -> String {
    if t >= 0.5 { format!("{} s", (t * 10.0).round() / 10.0) } else { format!("1/{} s", (1.0 / t).round()) }
}

/// The Info panel's sections for picture `p` with the server's details `d` (`{}` while asking)
/// and the named people in it (for the default title). Empty fact rows are left out; the typed
/// fields always show (their placeholder when empty).
pub(super) fn info_sections(p: &super::photos::Pic, albums: &[&super::photos::albums::Card], d: &Json, people: &[String]) -> Vec<Sec> {
    let (x, i) = (&d["exif"], &d["info"]);
    let text = |v: &Json| v.as_str().unwrap_or("").to_string();
    let year = p.taken.as_deref().filter(|t| t.len() >= 4).map(|t| t[..4].to_string());
    let default_title = match (people.is_empty(), &year) {
        (false, Some(y)) => format!("{} / {y}", people.join(", ")),
        (false, None) => people.join(", "),
        _ => "Add a title".into(),
    };
    // Facts first (when, where, who, camera, file), then what people type (card-info, option A).
    // "Description" is the word Google Photos and Immich use; the stored field stays `caption`.
    let words = [
        Sec::Edit("title", "Title", "format_size", text(&i["title"]), default_title),
        Sec::Edit(
            "caption",
            "Description",
            "description",
            text(&i["caption"]),
            x["description"].as_str().map_or("Add a description".into(), str::to_string),
        ),
    ];
    let mut out = vec![];
    let format = p.name.rsplit_once('.').map(|(_, e)| e.to_uppercase()).unwrap_or_default();
    let mut file = vec![("Name", p.name.clone())];
    if let Some(f) = d["folder"].as_str().filter(|f| !f.is_empty()) {
        file.push(("Folder", f.to_string()));
    }
    if p.width > 0 {
        file.push(("Size", format!("{format}{}{} × {} px, {}", if format.is_empty() { "" } else { ", " }, p.width, p.height, human(p.size))));
    }
    if !p.stack.is_empty() {
        let mut files = vec![format!("{}, {}", p.name, human(p.size))];
        files.extend(p.stack.iter().map(|f| format!("{}, {}", f.name, human(f.size))));
        file.push(("Files", files.join("\n")));
    }
    let file_sec = Sec::Facts("File", "image", file);
    let mut date = vec![];
    if let Some(t) = p.taken.as_deref().filter(|t| t.len() >= 10)
        && let (Ok(y), Ok(m), Ok(dd)) = (t[..4].parse::<i32>(), t[5..7].parse::<u32>(), t[8..10].parse::<u32>())
    {
        date.push(("Day", weekday(y, m, dd).to_string()));
    }
    date.push(("Taken", date_label(p.taken.as_deref(), p.modified)));
    if let Some(z) = x["zone"].as_str() {
        date.push(("Time zone", format!("UTC{z}")));
    }
    out.push(Sec::Facts("Date", "event", date));
    if let Some((lat, lon)) = p.gps {
        let mut place = vec![];
        if let Some(pl) = &p.place {
            place.push(("Place", pl.clone()));
        }
        place.push(("Position", format!("{lat:.4}, {lon:.4}")));
        if let Some(a) = num(&x["alt"]) {
            place.push(("Altitude", format!("{a:.0} m")));
        }
        out.push(Sec::Facts("Place", "location_on", place));
        out.push(Sec::Map(lat, lon));
    }
    out.push(Sec::People);
    let mut cam = vec![];
    let camera = [x["make"].as_str(), x["model"].as_str()].into_iter().flatten().collect::<Vec<_>>().join(" ");
    if !camera.is_empty() {
        cam.push(("Camera", camera));
    } else if let Some(c) = &p.camera {
        cam.push(("Camera", c.clone()));
    }
    let exp = [x["iso"].as_u64().map(|n| format!("ISO {n}")), num(&x["exposure"]).map(shutter)].into_iter().flatten().collect::<Vec<_>>();
    if !exp.is_empty() {
        cam.push(("Exposure", exp.join(", ")));
    }
    out.push(Sec::Facts("Camera", "photo_mode", cam));
    let mut lens = vec![];
    if let Some(l) = x["lens"].as_str() {
        lens.push(("Lens", l.to_string()));
    }
    let optics = [
        num(&x["focal"]).map(|f| format!("{} mm", (f * 10.0).round() / 10.0)),
        num(&x["aperture"]).map(|a| format!("ƒ/{}", (a * 10.0).round() / 10.0)),
        x["focal35"].as_u64().map(|f| format!("{f} mm (35 mm equiv.)")),
    ]
    .into_iter()
    .flatten()
    .collect::<Vec<_>>();
    if !optics.is_empty() {
        lens.push(("Optics", optics.join(", ")));
    }
    out.push(Sec::Facts("Lens", "zoom_in", lens));
    out.push(file_sec);
    if !albums.is_empty() {
        out.push(Sec::Albums);
    }
    let labels = i["labels"].as_array().map(|a| a.iter().filter_map(|l| l.as_str()).collect::<Vec<_>>().join(", ")).unwrap_or_default();
    out.push(Sec::Edit("labels", "Tags", "label", labels, "Add tags, separated by commas".into()));
    let ai = ai_tags(d);
    if !ai.is_empty() {
        out.push(Sec::AiTags(ai));
    }
    out.extend(words);
    for (k, label, icon, exif) in [
        ("subject", "Subject", "sticky_note_2", None),
        ("copyright", "Copyright", "copyright", x["copyright"].as_str()),
        ("artist", "Artist", "palette", x["artist"].as_str()),
        ("licence", "Licence", "language", None),
    ] {
        out.push(Sec::Edit(k, label, icon, text(&i[k]), exif.map_or_else(|| format!("Add {}", label.to_lowercase()), str::to_string)));
    }
    let mut keys: Vec<String> = p.place.iter().flat_map(|pl| pl.split(',').map(|s| s.trim().to_string())).collect();
    for k in d["keywords"].as_array().into_iter().flatten().filter_map(|k| k.as_str()) {
        if !keys.iter().any(|q| q.eq_ignore_ascii_case(k)) {
            keys.push(k.to_string());
        }
    }
    keys.retain(|k| !k.is_empty());
    if !keys.is_empty() {
        out.push(Sec::Facts("Keywords", "search", vec![("Keywords", keys.join(" · "))]));
    }
    if let Some(u) = x["unique_id"].as_str() {
        out.push(Sec::Facts("Photo ID", "numbers_123", vec![("Camera ID", u.to_string())]));
    }
    out.retain(|s| !matches!(s, Sec::Facts(_, _, rows) if rows.is_empty()));
    out
}

/// The same facts as one list (the test hook's `info_rows`): fact rows, then typed fields that are set.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub(super) fn info_lines(p: &super::photos::Pic, albums: &[&super::photos::albums::Card], d: &Json) -> Vec<(&'static str, String)> {
    info_sections(p, albums, d, &[])
        .into_iter()
        .flat_map(|s| match s {
            Sec::Facts(_, _, rows) => rows,
            Sec::Edit(_, label, _, v, _) if !v.is_empty() => vec![(label, v)],
            Sec::AiTags(t) => vec![("AI tags", t.into_iter().map(|(w, _)| w).collect::<Vec<_>>().join(", "))],
            _ => vec![],
        })
        .collect()
}

/// The AI tags of the Info answer (`ai_tags`: `[{"word", "score"}]`, empty when AI tags are off or
/// the picture isn't scanned yet), best first, without repeats or words that are already one of the
/// picture's own tags.
pub(super) fn ai_tags(d: &Json) -> Vec<(String, f64)> {
    let own: Vec<String> = d["info"]["labels"].as_array().into_iter().flatten().filter_map(|l| l.as_str()).map(str::to_lowercase).collect();
    let mut out: Vec<(String, f64)> = Vec::new();
    for t in d["ai_tags"].as_array().into_iter().flatten() {
        let (w, score) = match t {
            Json::String(w) => (w.as_str(), 0.0),
            _ => (t["word"].as_str().unwrap_or(""), t["score"].as_f64().unwrap_or(0.0)),
        };
        let w = w.trim();
        if w.is_empty() || own.contains(&w.to_lowercase()) || out.iter().any(|(x, _)| x.eq_ignore_ascii_case(w)) {
            continue;
        }
        out.push((w.to_string(), score));
    }
    out.sort_by(|a, b| b.1.total_cmp(&a.1));
    out
}

/// The Info answer `d` after "keep" (`keep`: the word joins the picture's tags) or "remove" of the
/// AI tag `word`: shown at once, before the server answers.
pub(super) fn ai_tag_applied(d: &Json, word: &str, keep: bool) -> Json {
    let mut d = d.clone();
    if let Some(a) = d["ai_tags"].as_array_mut() {
        a.retain(|t| t.as_str().or_else(|| t["word"].as_str()) != Some(word));
    }
    if keep {
        if !d["info"].is_object() {
            d["info"] = json!({});
        }
        let mut l: Vec<Json> = d["info"]["labels"].as_array().cloned().unwrap_or_default();
        if !l.iter().any(|x| x.as_str().is_some_and(|x| x.eq_ignore_ascii_case(word))) {
            l.push(json!(word));
        }
        d["info"]["labels"] = Json::Array(l);
    }
    d
}

/// The typed fields with `field` set to `text` (labels split at commas), as the server takes them.
fn info_with(d: &Json, field: &str, text: &str) -> Json {
    let mut i = if d["info"].is_object() { d["info"].clone() } else { json!({}) };
    i[field] =
        if field == "labels" { json!(text.split(',').map(str::trim).filter(|l| !l.is_empty()).collect::<Vec<_>>()) } else { json!(text.trim()) };
    i
}

fn human(b: u64) -> String {
    match b {
        0..1_000 => format!("{b} B"),
        1_000..1_000_000 => format!("{:.0} KB", b as f64 / 1e3),
        _ => format!("{:.1} MB", b as f64 / 1e6),
    }
}

/// The Info panel's "People" section, asked of the server once per picture shown.
enum InfoPeople {
    OutsideLibrary,
    Asking,
    Off,
    /// Named people (card for their page, their face picture if here yet) and how many unnamed.
    Found(Vec<(super::photos::albums::Card, Option<egui::TextureHandle>)>, u64),
}

/// The faces in picture `id` for the Info panel: asks the server (once), then the face pictures.
fn info_people(pm: &mut PhotoMode, ctx: &egui::Context, store: &Backend, id: &str) -> InfoPeople {
    pm.ask_faces_in(ctx, store, id);
    let v = pm.info_faces.as_ref().map_or(Json::Null, |f| f.1.clone());
    if v.is_null() {
        return InfoPeople::Asking;
    }
    let people: Vec<(super::photos::albums::Card, Option<egui::TextureHandle>)> = v["people"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|j| {
            let key = format!("face/{}/{}", j["face"], j["pic"].as_str().unwrap_or(""));
            pm.want_id(ctx, store, &key, j["v"].as_str(), SMALL);
            let t = pm.tex.get(&(key, SMALL), pm.frame);
            let c = super::photos::albums::Card {
                id: j["id"].as_str().unwrap_or("").to_string(),
                name: j["name"].as_str().unwrap_or("").to_string(),
                ..Default::default()
            };
            (c, t)
        })
        .collect();
    let unnamed = v["unnamed"].as_u64().unwrap_or(0);
    if v["on"] == json!(false) && people.is_empty() && unnamed == 0 {
        return InfoPeople::Off;
    }
    InfoPeople::Found(people, unnamed)
}

/// The quiet line under "People" when there is nothing to link to.
fn people_note(p: &InfoPeople) -> Option<&'static str> {
    match p {
        InfoPeople::OutsideLibrary => None,
        InfoPeople::Asking => Some("Looking for faces…"),
        InfoPeople::Off => Some("Face recognition is off."),
        InfoPeople::Found(v, 0) if v.is_empty() => Some("No faces found"),
        InfoPeople::Found(..) => None,
    }
}

/// "1 unnamed face", "3 unnamed faces".
fn unnamed_label(n: u64) -> String {
    format!("{n} unnamed face{}", if n == 1 { "" } else { "s" })
}

/// The faces' size in the Info panel's People section.
const FACE_D: f32 = 28.0;

/// Below this bar width the Edit and Share pills show their icon only.
const BAR_WORDS_MIN: f32 = 960.0;

/// One fact row in the Info panel: dim label, then the value (album names as links).
fn info_row(
    c: &mut egui::Ui,
    ctx: &egui::Context,
    k: &str,
    v: &str,
    albums: &[&super::photos::albums::Card],
    go: &mut Option<super::photos::albums::Card>,
    folder: &mut Option<String>,
) {
    sui::info_row(c, k, |val| {
        if k == "Albums" {
            for (n, a) in albums.iter().enumerate() {
                let r = sui::info_link(val, &a.name);
                house::target(ctx, &format!("viewer:info:album:{n}"), r.rect);
                if r.clicked() {
                    *go = Some((*a).clone());
                }
            }
        } else if k == "Folder" {
            // The folder's own name as a link (opens it in Photos' folder view), the server
            // folders above it on a grey line so two folders of the same name differ.
            let (name, above) = folder_label(v);
            let r = val.horizontal(|h| {
                h.spacing_mut().item_spacing.x = house::XS;
                if let Some(img) = crate::icons::icon_in("folder", house::VIEW_BAR_LINK) {
                    h.add(img.fit_to_exact_size(vec2(house::BODY + 2.0, house::BODY + 2.0)));
                }
                h.add(egui::Label::new(RichText::new(name).size(house::BODY).color(house::VIEW_BAR_LINK)).sense(Sense::click()))
            });
            let r = sui::link_hover(val, r.inner.on_hover_text("Open this folder in Photos"));
            house::target(ctx, "viewer:info:folder", r.rect);
            if r.clicked() {
                *folder = Some(v.to_string());
            }
            if !above.is_empty() {
                sui::info_note(val, &above);
            }
        } else {
            sui::info_text(val, v);
        }
    });
}

/// What was asked for in the Info panel this frame.
struct InfoOut {
    /// An album clicked.
    go: Option<super::photos::albums::Card>,
    /// "Move to Locked folder" (inside Locked, "Move out").
    lock: bool,
    /// A person clicked (Some(None): the unnamed faces).
    who: Option<Option<super::photos::albums::Card>>,
    /// A typed field finished: (field, text).
    save: Option<(String, String)>,
    /// Where the small map goes: (screen rect, lat, lon).
    map: Option<(Rect, f64, f64)>,
    /// An AI tag's button pressed: (word, true = Keep, false = Remove).
    ai: Option<(String, bool)>,
    /// The folder link clicked: its server path (opens in Photos' folder view).
    folder: Option<String>,
}

/// A folder path as the Info panel shows it: (the folder's own name, the folders above it joined
/// with " › "). `ann/Trip/Day 1` → ("Day 1", "ann › Trip").
pub(super) fn folder_label(path: &str) -> (String, String) {
    let parts: Vec<&str> = path.split('/').filter(|s| !s.is_empty()).collect();
    match parts.split_last() {
        Some((last, above)) => (last.to_string(), above.join(" › ")),
        None => (String::new(), String::new()),
    }
}

/// A section heading in the Info panel: its icon, then the name in capitals.
/// The "AI tags" row: each tag a chip with a dashed-looking outline (so it reads apart from the
/// people's own tags); for someone who may edit the picture, Keep (it becomes one of the picture's
/// tags) and Remove (wrong: gone for everyone). Targets: `viewer:info:ai-tags` (the row),
/// `viewer:info:ai-tag:N`, `viewer:info:ai-keep:N`, `viewer:info:ai-remove:N`.
fn ai_tags_row(c: &mut egui::Ui, ctx: &egui::Context, tags: &[(String, f64)], writable: bool, out: &mut Option<(String, bool)>) {
    info_heading(c, "AI tags", "photo_filter");
    let top = c.cursor().top();
    let chip = |ui: &mut egui::Ui, n: usize, word: &str, score: f64| {
        let r = egui::Frame::new()
            .stroke(egui::Stroke::new(1.0, house::VIEW_BAR_DIM))
            .corner_radius(egui::CornerRadius::same(house::BUTTON_RADIUS))
            .inner_margin(egui::Margin::symmetric(house::S as i8, house::XS as i8))
            .show(ui, |ui| ui.label(RichText::new(word).size(house::BODY).italics().color(house::VIEW_BAR_TEXT)))
            .response;
        let tip = if score > 0.0 { format!("Suggested by AI ({:.0}% sure)", score * 100.0) } else { "Suggested by AI".to_string() };
        let r = r.on_hover_text(tip);
        house::target(ctx, &format!("viewer:info:ai-tag:{n}"), r.rect);
    };
    if writable {
        c.spacing_mut().item_spacing.y = house::XS;
        for (n, (word, score)) in tags.iter().enumerate() {
            c.horizontal(|row| {
                row.spacing_mut().item_spacing.x = house::XS;
                chip(row, n, word, *score);
                row.with_layout(egui::Layout::right_to_left(egui::Align::Center), |row| {
                    let r = house::icon_button(row, "white_close", &format!("Remove \"{word}\": it's wrong (for everyone)"), false);
                    house::target(ctx, &format!("viewer:info:ai-remove:{n}"), r.rect);
                    if r.clicked() {
                        *out = Some((word.clone(), false));
                    }
                    let r = row.add(house::quiet_in("Keep", house::VIEW_BAR_LINK)).on_hover_text(format!("Add \"{word}\" to this picture's tags"));
                    house::target(ctx, &format!("viewer:info:ai-keep:{n}"), r.rect);
                    if r.clicked() {
                        *out = Some((word.clone(), true));
                    }
                });
            });
        }
        c.spacing_mut().item_spacing.y = 0.0;
    } else {
        c.horizontal_wrapped(|row| {
            row.spacing_mut().item_spacing = vec2(house::XS, house::XS);
            for (n, (word, score)) in tags.iter().enumerate() {
                chip(row, n, word, *score);
            }
        });
    }
    house::target(ctx, "viewer:info:ai-tags", Rect::from_min_max(pos2(c.max_rect().left(), top), pos2(c.max_rect().right(), c.cursor().top())));
}

fn info_heading(c: &mut egui::Ui, heading: &str, icon: &str) {
    sui::info_heading(c, heading, &painter_for(icon));
}

/// After the shared side panel ran: test-hook state, test targets, and saving its state when it changed.
fn info_seen<R>(ctx: &egui::Context, v: &mut Viewer, sp: &starbase_design::ui::SideOut<R>) {
    v.info_width = if v.info { sp.width } else { 0.0 };
    v.info_pushed = v.info && sp.pushed;
    if v.info {
        house::target(ctx, "viewer:info-panel", sp.rect);
        if let Some(c) = &sp.close {
            house::target(ctx, "viewer:info:close", c.rect);
        }
        if let Some(g) = sp.grip {
            house::target(ctx, "viewer:info:resize", g);
        }
    }
    if sp.changed {
        house::remember_side(ctx, INFO_PANEL);
    }
}

/// The Info panel's body inside the shared side panel (its title row and close button come from
/// there): the groups of [`info_groups`] as two-column rows (dim label, value), then the Locked
/// folder button. Returns the album whose name was clicked and whether "Move to Locked folder"
/// (inside Locked, "Move out") was clicked.
#[allow(clippy::too_many_arguments)]
fn info_panel(
    c: &mut egui::Ui,
    p: &super::photos::Pic,
    albums: &[&super::photos::albums::Card],
    in_locked: bool,
    people: &InfoPeople,
    d: &Json,
    names: &[String],
    edit: &mut Option<(String, String)>,
) -> InfoOut {
    let writable = d["writable"].as_bool() == Some(true);
    let mut save = None;
    let mut map = None;
    let ctx = c.ctx().clone();
    let mut go = None;
    let mut who = None;
    let mut ai = None;
    let mut folder = None;
    let mut lock = false;
    let secs = info_sections(p, albums, d, names);
    // Each Info field's saved value: a click on another field can take the edit before the field
    // being left sees its lost focus (the browser order), so it is saved from here.
    let saved: Vec<(&str, String)> = secs
        .iter()
        .filter_map(|s| match s {
            Sec::Edit(f, _, _, v, _) => Some((*f, v.clone())),
            _ => None,
        })
        .collect();
    egui::ScrollArea::vertical().auto_shrink([false, true]).show(c, |c| {
        for sec in secs {
            let (heading, icon, rows) = match sec {
                Sec::Facts(h, i, rows) => (h, i, rows),
                Sec::Albums => ("Albums", "photo_library", vec![("Albums", String::new())]),
                Sec::Map(lat, lon) => {
                    c.add_space(house::M);
                    let (r, _) = c.allocate_exact_size(vec2(c.available_width(), 120.0), Sense::hover());
                    map = Some((r, lat, lon));
                    continue;
                }
                Sec::Edit(field, label, icon, value, ph) => {
                    info_heading(c, label, icon);
                    if writable {
                        // Always the shared boxed field (dark colours), so leaving it does not
                        // change the panel's height: the click that ends typing lands where it
                        // was aimed (a shorter panel used to slide the folder link under it).
                        let look = sui::Look::DARK;
                        let editing = edit.as_ref().is_some_and(|e| e.0 == field);
                        let mut shown = value.clone();
                        let buf = match edit.as_mut().filter(|e| e.0 == field) {
                            Some(e) => &mut e.1,
                            None => &mut shown,
                        };
                        let salt = format!("info_field:{field}");
                        let r =
                            if field == "caption" { sui::text_area(c, &look, &salt, buf, &ph) } else { sui::text_field(c, &look, &salt, buf, &ph) };
                        house::target(&ctx, &format!("viewer:info:field:{field}"), r.rect);
                        house::target(&ctx, &format!("viewer:info:edit:{field}"), r.rect);
                        if editing && r.lost_focus() {
                            let typed = edit.take().map(|e| e.1).unwrap_or_default();
                            if !ctx.input(|i| i.key_pressed(egui::Key::Escape)) && typed.trim() != value.trim() {
                                save = Some((field.to_string(), typed));
                            }
                        } else if !editing && (r.has_focus() || r.changed()) {
                            // Another field still holds typed text: keep it (clicking away saves, like Tab).
                            if let Some((f, typed)) = edit.take()
                                && let Some((_, was)) = saved.iter().find(|s| s.0 == f)
                                && typed.trim() != was.trim()
                            {
                                save = Some((f, typed));
                            }
                            *edit = Some((field.to_string(), shown));
                        }
                    } else {
                        let (shown, colour) = if value.is_empty() { (ph, house::VIEW_BAR_DIM) } else { (value.clone(), house::VIEW_BAR_TEXT) };
                        let r = c.add(egui::Label::new(RichText::new(shown).size(house::BODY).color(colour)).wrap());
                        house::target(&ctx, &format!("viewer:info:edit:{field}"), r.rect);
                    }
                    continue;
                }
                Sec::AiTags(tags) => {
                    ai_tags_row(c, &ctx, &tags, writable, &mut ai);
                    continue;
                }
                Sec::People => {
                    if matches!(people, InfoPeople::OutsideLibrary) {
                        continue;
                    }
                    // PEOPLE: each named person (round face + name, opens their page), then the unnamed faces.
                    c.add_space(house::L);
                    let top = c.cursor().top();
                    c.label(RichText::new("PEOPLE").size(house::CAPS).strong().color(house::VIEW_BAR_DIM));
                    c.add_space(house::M);
                    c.spacing_mut().item_spacing.y = house::XS;
                    if let Some(note) = people_note(people) {
                        c.label(RichText::new(note).size(house::NOTE).color(house::VIEW_BAR_DIM));
                    }
                    if let InfoPeople::Found(named, unnamed) = people {
                        for (n, (card, tex)) in named.iter().enumerate() {
                            let r = c.horizontal(|row| {
                                row.spacing_mut().item_spacing.x = house::S;
                                let (face, _) = row.allocate_exact_size(vec2(FACE_D, FACE_D), Sense::hover());
                                match tex {
                                    Some(t) => {
                                        egui::Image::new((t.id(), face.size())).corner_radius(FACE_D / 2.0).paint_at(row, face);
                                    }
                                    None => {
                                        row.painter().circle_filled(face.center(), FACE_D / 2.0, house::VIEW_BAR_FIELD);
                                    }
                                }
                                row.label(RichText::new(&card.name).size(house::BODY).color(house::VIEW_BAR_LINK));
                            });
                            let r = c
                                .interact(r.response.rect, egui::Id::unique(("info_person", n)), Sense::click())
                                .on_hover_cursor(egui::CursorIcon::PointingHand);
                            house::target(&ctx, &format!("photos:info-person:{n}"), r.rect);
                            if r.hovered() {
                                c.painter().hline(r.rect.x_range(), r.rect.bottom(), egui::Stroke::new(1.0, house::VIEW_BAR_LINK));
                            }
                            if r.clicked() {
                                who = Some(Some(card.clone()));
                            }
                        }
                        if *unnamed > 0 {
                            let r = c
                                .add(
                                    egui::Label::new(RichText::new(unnamed_label(*unnamed)).size(house::BODY).color(house::VIEW_BAR_LINK))
                                        .sense(Sense::click()),
                                )
                                .on_hover_cursor(egui::CursorIcon::PointingHand);
                            house::target(&ctx, "photos:info-people-unnamed", r.rect);
                            if r.clicked() {
                                who = Some(None);
                            }
                        }
                    }
                    house::target(
                        &ctx,
                        "photos:info-people",
                        Rect::from_min_max(pos2(c.max_rect().left(), top), pos2(c.max_rect().right(), c.cursor().top())),
                    );
                    c.spacing_mut().item_spacing.y = 0.0;
                    continue;
                }
            };
            info_heading(c, heading, icon);
            for (i, (k, v)) in rows.iter().enumerate() {
                if i > 0 {
                    c.add_space(house::S);
                }
                info_row(c, &ctx, k, v, albums, &mut go, &mut folder);
            }
        }
        if crate::home::LOCKED_PHOTOS_VISIBLE {
            c.add_space(house::L);
            c.painter().hline(c.max_rect().x_range(), c.cursor().top(), egui::Stroke::new(1.0, house::VIEW_BAR_FIELD));
            c.add_space(house::L);
            let label = if in_locked { "Move out of Locked folder" } else { "Move to Locked folder" };
            let r = c.add(house::secondary_dark(label));
            house::target(&ctx, "viewer:info:lock", r.rect);
            lock = r.clicked();
        }
    });
    InfoOut { go, lock, who, save, map, ai, folder }
}

/// A white icon button on the dark bar (its hook target is `viewer:<icon>`).
/// The zoom level as the round label shows it: one picture pixel per screen pixel is 100 %.
pub(super) fn zoom_label(scale: f32) -> String {
    format!("{} %", (scale * 100.0).round())
}

/// Zoom − / how big / + as round buttons whose bottom right corner is at `corner`
/// (`viewer:zoom-out`, `viewer:zoom-level`, `viewer:zoom-in`). A click on the level fits.
/// One id for the whole run: a fresh id every frame would lose a click between press and release.
static ZOOM_AREA: std::sync::OnceLock<egui::Id> = std::sync::OnceLock::new();

fn zoom_buttons(ctx: &egui::Context, v: &mut Viewer, corner: egui::Pos2) {
    let d = house::BUTTON_HEIGHT;
    let w = 3.0 * d + 24.0 + 2.0 * house::XS;
    let at = Rect::from_min_max(corner - vec2(w, d), corner);
    egui::Area::new(*ZOOM_AREA.get_or_init(|| egui::Id::unique("photo_viewer_zoom"))).order(Order::Tooltip).fixed_pos(at.min).show(ctx, |ui| {
        house::view_bar_style(ui);
        ui.spacing_mut().item_spacing.x = house::XS;
        ui.horizontal(|ui| {
            let round = |ui: &mut egui::Ui, r: Rect| ui.painter().circle_filled(r.center(), d / 2.0, house::VIEW_BAR);
            let (out_r, _) = ui.allocate_exact_size(vec2(d, d), egui::Sense::hover());
            round(ui, out_r);
            let r = ui.put(out_r, egui::Button::image(icon_or_blank("white_zoom_out")).frame(false)).on_hover_text("Zoom out (\u{2212})");
            house::target(ctx, "viewer:zoom-out", out_r);
            if r.clicked() {
                v.zoom_by(1.0 / 1.5);
            }
            let (mid, _) = ui.allocate_exact_size(vec2(d + 24.0, d), egui::Sense::hover());
            ui.painter().rect_filled(mid, egui::CornerRadius::same((d / 2.0) as u8), house::VIEW_BAR);
            let text = RichText::new(zoom_label(v.scale)).size(house::NOTE).color(house::VIEW_BAR_TEXT);
            let r = ui.put(mid, egui::Button::selectable(false, text).frame(false)).on_hover_text("Fit to screen (0)");
            house::target(ctx, "viewer:zoom-level", mid);
            if r.clicked() {
                v.zoom = 1.0;
                v.pan = Vec2::ZERO;
            }
            let (in_r, _) = ui.allocate_exact_size(vec2(d, d), egui::Sense::hover());
            round(ui, in_r);
            let r = ui.put(in_r, egui::Button::image(icon_or_blank("white_zoom_in")).frame(false)).on_hover_text("Zoom in (+)");
            house::target(ctx, "viewer:zoom-in", in_r);
            if r.clicked() {
                v.zoom_by(1.5);
            }
        });
    });
}

fn icon_or_blank(name: &str) -> egui::Image<'static> {
    crate::icons::icon_in(name, house::VIEW_BAR_TEXT).expect("a built-in icon").fit_to_exact_size(vec2(house::ICON, house::ICON))
}

fn button(ui: &mut egui::Ui, icon: &str, tip: &str) -> bool {
    toggle(ui, icon, tip, false)
}

/// A white icon button on the dark bar, lit when `on`.
fn toggle(ui: &mut egui::Ui, icon: &str, tip: &str, on: bool) -> bool {
    bar_round(ui, icon, tip, on)
}

/// Paints one of the app's icons (or the shared Share nodes) for the shared viewer bar pieces.
fn painter_for(icon: &str) -> impl Fn(&egui::Ui, Rect, Color32) + '_ {
    move |ui: &egui::Ui, r: Rect, c: Color32| {
        if icon == "share" {
            sui::share_icon(ui, r, c);
        } else if let Some(img) = crate::icons::icon_in(icon, c) {
            img.paint_at(ui, r);
        }
    }
}

/// A 40 px round toggle on the viewer bar (Info), from the shared block. Target `viewer:<icon>`.
fn bar_round(ui: &mut egui::Ui, icon: &str, tip: &str, on: bool) -> bool {
    let r = sui::view_bar_round(ui, &painter_for(icon), tip, on);
    house::target(ui.ctx(), &format!("viewer:{}", icon.trim_start_matches("white_")), r.rect);
    r.clicked()
}

/// A 40 px pill on the viewer bar (Share, Edit), from the shared block.
#[allow(clippy::too_many_arguments)] // mirrors the shared block's options plus the test target
fn bar_pill(ui: &mut egui::Ui, icon: &str, label: &str, width: f32, tip: &str, outline: bool, words: bool, target: &str) -> bool {
    let r = sui::view_bar_pill(ui, &painter_for(icon), label, width, tip, outline, words);
    house::target(ui.ctx(), target, r.rect);
    r.clicked()
}

/// A text button on the dark bar (Open with…, the slideshow speed, RAW / JPEG, Edit), with an icon
/// in front when one is named; lit when `on`.
fn bar_text(ui: &mut egui::Ui, icon: Option<&str>, label: &str, tip: &str, on: bool, target: &str) -> egui::Response {
    let text = RichText::new(label.to_string()).size(house::BODY).color(house::VIEW_BAR_TEXT);
    let b = match icon.and_then(|i| crate::icons::icon_in(i, house::VIEW_BAR_TEXT)) {
        Some(img) => egui::Button::image_and_text(img.fit_to_exact_size(vec2(house::ICON - house::XS, house::ICON - house::XS)), text),
        None => egui::Button::new(text),
    };
    let b = b.selected(on).frame_when_inactive(on).corner_radius(egui::CornerRadius::same(house::BUTTON_RADIUS));
    let r = ui.add(b.min_size(vec2(house::BUTTON_HEIGHT, house::BUTTON_HEIGHT))).on_hover_text(tip);
    house::target(ui.ctx(), target, r.rect);
    r
}

/// Downloads the original (the server sends it as an attachment).
fn download(id: &str) {
    #[cfg(target_arch = "wasm32")]
    if let Some(w) = web_sys::window() {
        let _ = w.location().set_href(&format!("api/files/{id}"));
    }
    #[cfg(not(target_arch = "wasm32"))]
    let _ = id;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn info_sections_in_order_with_exif_and_typed_fields() {
        let mut p = super::super::photos::Pic { name: "IMG_2041.jpg".into(), ..Default::default() };
        let heads = |s: &[Sec]| {
            s.iter()
                .map(|x| match x {
                    Sec::Facts(h, ..) => *h,
                    Sec::Edit(_, l, ..) => *l,
                    Sec::Map(..) => "map",
                    Sec::People => "People",
                    Sec::Albums => "Albums",
                    Sec::AiTags(..) => "AI tags",
                })
                .collect::<Vec<_>>()
        };
        assert_eq!(
            heads(&info_sections(&p, &[], &json!({}), &[])),
            ["Date", "People", "File", "Tags", "Title", "Description", "Subject", "Copyright", "Artist", "Licence"]
        );
        p.width = 4032;
        p.height = 3024;
        p.size = 3_100_000;
        p.taken = Some("2024-07-14T19:05:33".into());
        p.gps = Some((38.72, -9.14));
        p.place = Some("Lisbon, Portugal".into());
        let d = json!({"folder": "ann/Trip", "exif": {"make": "Google", "model": "Pixel 8", "iso": 640, "exposure": 0.0833, "lens": "Main", "focal": 6.9, "aperture": 1.8, "focal35": 26, "zone": "+01:00", "alt": 12.4, "unique_id": "U1"}, "info": {"title": "Bay", "labels": ["sea"]}, "keywords": ["Trip", "sea"]});
        let s = info_sections(&p, &[], &d, &["Ann".into()]);
        assert_eq!(
            heads(&s),
            [
                "Date",
                "Place",
                "map",
                "People",
                "Camera",
                "Lens",
                "File",
                "Tags",
                "Title",
                "Description",
                "Subject",
                "Copyright",
                "Artist",
                "Licence",
                "Keywords",
                "Photo ID"
            ]
        );
        let rows = info_lines(&p, &[], &d);
        let get = |k: &str| rows.iter().find(|r| r.0 == k).map(|r| r.1.clone()).unwrap_or_default();
        assert_eq!((get("Title"), get("Day"), get("Time zone")), ("Bay".into(), "Sunday".into(), "UTC+01:00".into()));
        assert_eq!((get("Exposure"), get("Optics")), ("ISO 640, 1/12 s".into(), "6.9 mm, ƒ/1.8, 26 mm (35 mm equiv.)".into()));
        assert_eq!((get("Position"), get("Altitude"), get("Size")), ("38.7200, -9.1400".into(), "12 m".into(), "JPG, 4032 × 3024 px, 3.1 MB".into()));
        assert_eq!(get("Keywords"), "Lisbon · Portugal · Trip · sea");
        assert!(s.iter().any(|x| matches!(x, Sec::Edit("title", _, _, v, _) if v == "Bay")));
        // No year in the empty title's hint (it read like part of the instruction).
        assert!(info_sections(&p, &[], &json!({}), &[]).iter().any(|x| matches!(x, Sec::Edit("title", _, _, _, h) if h == "Add a title")));
        assert!(
            info_sections(&p, &[], &json!({}), &[])
                .iter()
                .any(|x| matches!(x, Sec::Edit("caption", "Description", _, _, h) if h == "Add a description"))
        );
        assert_eq!(info_with(&d, "labels", "sea, , boats ")["labels"], json!(["sea", "boats"]));
    }

    #[test]
    fn the_folder_shows_its_own_name_and_the_folders_above() {
        for (path, name, above) in [("ann/Trip/Day 1", "Day 1", "ann › Trip"), ("Trip", "Trip", ""), ("/a//b/", "b", "a"), ("", "", "")] {
            assert_eq!(folder_label(path), (name.to_string(), above.to_string()), "{path}");
        }
    }

    #[test]
    fn every_info_heading_has_its_own_icon() {
        let mut p = super::super::photos::Pic { width: 10, height: 10, ..Default::default() };
        p.gps = Some((1.0, 2.0));
        let d = json!({"exif": {"model": "X", "lens": "L"}, "ai_tags": [{"word": "sky", "score": 0.9}]});
        let mut seen: Vec<&str> = vec![];
        for x in info_sections(&p, &[], &d, &[]) {
            let icon = match x {
                Sec::Facts(_, i, _) | Sec::Edit(_, _, i, ..) => i,
                Sec::AiTags(..) => "photo_filter",
                _ => continue,
            };
            assert!(!seen.contains(&icon), "{icon} used twice");
            assert!(crate::icons::icon(icon).is_some(), "{icon} missing");
            seen.push(icon);
        }
    }

    #[test]
    fn ai_tags_row_shows_only_real_suggestions() {
        let p = super::super::photos::Pic::default();
        let heads = |d: &Json| info_sections(&p, &[], d, &[]).iter().filter(|s| matches!(s, Sec::AiTags(_))).count();
        // AI tags off, or the picture not scanned yet: the Info answer has none, so no row at all.
        assert_eq!(heads(&json!({})), 0);
        assert_eq!(heads(&json!({"ai_tags": []})), 0);
        let d = json!({"info": {"labels": ["Dog"]}, "ai_tags": [{"word": "beach", "score": 0.4}, {"word": "dog", "score": 0.9}, {"word": "sky", "score": 0.7}, {"word": "Sky", "score": 0.2}, {"word": " "}]});
        // Best first; a word that is already one of the picture's tags, repeats and blanks left out.
        assert_eq!(ai_tags(&d).iter().map(|t| t.0.as_str()).collect::<Vec<_>>(), ["sky", "beach"]);
        let s = info_sections(&p, &[], &d, &[]);
        let at = |h: &str| s.iter().position(|x| matches!((x, h), (Sec::Edit("labels", ..), "Tags") | (Sec::AiTags(_), "AI tags")));
        assert_eq!(at("AI tags"), at("Tags").map(|i| i + 1), "the AI row sits right under the people's own tags");
        assert!(info_lines(&p, &[], &d).contains(&("AI tags", "sky, beach".to_string())));
        // Plain words (the picture lists' "ai" form) work too.
        assert_eq!(ai_tags(&json!({"ai_tags": ["cat"]})), vec![("cat".to_string(), 0.0)]);
    }

    #[test]
    fn ai_tag_keep_and_remove_show_at_once() {
        let d = json!({"info": {"title": "Bay", "labels": ["sea"]}, "ai_tags": [{"word": "boat", "score": 0.8}, {"word": "sky", "score": 0.6}]});
        let kept = ai_tag_applied(&d, "boat", true);
        assert_eq!(kept["info"]["labels"], json!(["sea", "boat"]));
        assert_eq!(kept["info"]["title"], "Bay");
        assert_eq!(ai_tags(&kept), vec![("sky".to_string(), 0.6)]);
        let gone = ai_tag_applied(&d, "sky", false);
        assert_eq!(gone["info"]["labels"], json!(["sea"]));
        assert_eq!(ai_tags(&gone), vec![("boat".to_string(), 0.8)]);
        // Keeping into a picture with no tags yet; keeping a word twice adds it once.
        let k = ai_tag_applied(&json!({"ai_tags": ["cat"]}), "cat", true);
        assert_eq!(k["info"]["labels"], json!(["cat"]));
        assert_eq!(ai_tag_applied(&k, "cat", true)["info"]["labels"], json!(["cat"]));
        assert!(ai_tags(&k).is_empty());
    }

    #[test]
    fn info_people_says_what_it_found() {
        assert_eq!(people_note(&InfoPeople::Asking), Some("Looking for faces…"));
        assert_eq!(people_note(&InfoPeople::Off), Some("Face recognition is off."));
        assert_eq!(people_note(&InfoPeople::Found(Vec::new(), 0)), Some("No faces found"));
        assert_eq!(people_note(&InfoPeople::Found(Vec::new(), 2)), None);
        assert_eq!(unnamed_label(1), "1 unnamed face");
        assert_eq!(unnamed_label(3), "3 unnamed faces");
    }

    #[test]
    fn steps_go_round() {
        let mut v = Viewer::new(0, 3);
        v.step(-1);
        assert_eq!(v.index(), 2);
        v.step(1);
        assert_eq!(v.index(), 0);
        v.zoom = 3.0;
        v.step(1);
        assert_eq!((v.index(), v.zoom), (1, 1.0), "a new picture starts fitted");
        let mut one = Viewer::new(5, 1);
        one.step(1);
        assert_eq!(one.index(), 0);
    }

    #[test]
    fn the_slideshow_keeps_time_and_shuffles() {
        let mut v = Viewer::new(2, 10);
        v.every = 5.0;
        v.play(100.0);
        assert!(!v.tick(104.0));
        assert!(v.tick(105.0));
        assert_eq!(v.index(), 3);
        v.set_shuffle(true, 42);
        assert_eq!(v.index(), 3, "shuffling keeps the picture shown");
        let mut seen: Vec<usize> = v.order.clone();
        seen.sort();
        assert_eq!(seen, (0..10).collect::<Vec<_>>(), "every picture once");
        assert_ne!(v.order, (0..10).collect::<Vec<_>>());
        assert_eq!(order(5, false, 3, 9), vec![0, 1, 2, 3, 4]);
        v.set_shuffle(false, 0);
        assert_eq!(v.index(), 3);
    }

    #[test]
    fn escape_peels_one_layer_at_a_time() {
        // (menu, info) before → (menu, info) after, still open?
        let table = [
            ((false, false), (false, false), false),
            ((false, true), (false, false), true),
            ((true, false), (false, false), true),
            ((true, true), (false, true), true),
        ];
        for ((menu, info), after, open) in table {
            let mut v = Viewer::new(0, 3);
            v.menu = menu;
            v.info = info;
            assert_eq!(v.escape(), open, "menu={menu} info={info}");
            assert_eq!((v.menu, v.info), after, "menu={menu} info={info}");
        }
        // Info open: the first Escape closes only Info, the second closes the viewer.
        let mut v = Viewer::new(0, 3);
        v.info = true;
        assert!(v.escape());
        assert!(!v.escape());
    }

    #[test]
    fn escape_ends_the_slideshow_before_info_and_the_viewer() {
        let mut v = Viewer::new(0, 3);
        v.info = true;
        v.menu = true;
        v.with = true;
        v.play_pause(0.0);
        assert!(v.show && v.playing, "Space starts the slideshow and shows its strip");
        assert!(v.escape());
        assert!(!v.menu && !v.with && v.show, "the menu goes first");
        assert!(v.escape());
        assert!(!v.show && !v.playing && v.info, "then the slideshow");
        assert!(v.escape());
        assert!(!v.escape(), "then Info, then the viewer");
        // Space pauses but keeps the strip, so speed and shuffle stay to hand.
        let mut v = Viewer::new(0, 3);
        v.play_pause(0.0);
        v.play_pause(1.0);
        assert!(v.show && !v.playing);
    }

    #[test]
    fn the_more_menu_keeps_every_action_the_bar_lost() {
        let keys = |rows: Vec<(More, &str, &str, &str)>| rows.iter().map(|r| r.0.key()).collect::<Vec<_>>().join(" ");
        assert_eq!(
            keys(more_rows(None, true, true)),
            "slideshow rotate-left rotate-right add-to-album show-in-folder remove-from-album open-with bin"
        );
        assert_eq!(keys(more_rows(None, false, false)), "slideshow rotate-left rotate-right open-with bin", "Drive: no albums");
        assert_eq!(keys(more_rows(None, true, false)), "slideshow rotate-left rotate-right add-to-album show-in-folder open-with bin");
        // A shared album: looking only, and Remove for Editors; never the bin.
        assert_eq!(keys(more_rows(Some(false), true, true)), "slideshow");
        assert_eq!(keys(more_rows(Some(true), true, true)), "slideshow remove-from-album");
        // Every row with a key says which.
        for (m, _, label, keys) in more_rows(None, true, true) {
            assert!(matches!(m, More::OpenWith | More::ShowInFolder) || !keys.is_empty(), "{label} has no shortcut");
        }
        // Move to bin sits last, after a line, as in Google Photos.
        assert_eq!(more_rows(None, true, true).last().map(|r| r.0), Some(More::Bin));
    }

    #[test]
    fn the_zoom_level_reads_in_whole_percent() {
        assert_eq!(zoom_label(1.0), "100 %");
        assert_eq!(zoom_label(0.4567), "46 %");
        assert_eq!(zoom_label(2.5), "250 %");
    }

    #[test]
    fn swipes_need_some_distance() {
        assert_eq!(swipe(-100.0), 1, "to the left: the next one");
        assert_eq!(swipe(100.0), -1);
        assert_eq!(swipe(20.0), 0);
    }

    #[test]
    fn a_shorter_list_keeps_the_viewer_inside_it() {
        let mut v = Viewer::new(9, 10);
        v.fit_list(4);
        assert_eq!((v.index(), v.order.len()), (3, 4));
    }

    /// The Info panel alone in a dark kittest: what it asked for, and where its fields were.
    struct InfoSt {
        edit: Option<(String, String)>,
        saves: Vec<(String, String)>,
        folders: Vec<String>,
        closed: bool,
        title: String,
        rects: std::collections::HashMap<String, Rect>,
    }

    fn info_harness(width: f32) -> egui_kittest::Harness<'static, InfoSt> {
        let st = InfoSt { edit: None, saves: vec![], folders: vec![], rects: Default::default(), closed: false, title: String::new() };
        let mut h = egui_kittest::Harness::builder().with_size(vec2(width, 420.0)).build_ui_state(
            |ui, st: &mut InfoSt| {
                ui.ctx().set_visuals(egui::Visuals::dark());
                // The viewer's own key handling runs before the panel, as in `ui`.
                if !typing(ui.ctx(), false, st.edit.is_some()) && ui.ctx().input_mut(|i| i.consume_key(Modifiers::NONE, egui::Key::Escape)) {
                    st.closed = true;
                }
                let p = super::super::photos::Pic { id: "p1".into(), name: "IMG_1.jpg".into(), ..Default::default() };
                let d = json!({"writable": true, "folder": "ann/Trip", "info": {"title": st.title.clone(), "caption": ""}});
                let col = Rect::from_min_size(ui.max_rect().min, vec2(360.0_f32.min(ui.available_width()), ui.available_height()));
                let o = ui
                    .scope_builder(egui::UiBuilder::new().max_rect(col), |c| {
                        house::view_bar_style(c);
                        c.spacing_mut().item_spacing = vec2(house::S, 0.0);
                        info_panel(c, &p, &[], false, &InfoPeople::OutsideLibrary, &d, &[], &mut st.edit)
                    })
                    .inner;
                for f in ["title", "caption"] {
                    if let Some(r) = house::target_rect(ui.ctx(), &format!("viewer:info:field:{f}")) {
                        st.rects.insert(f.into(), r);
                    }
                }
                if let Some((f, t)) = &o.save {
                    if f == "title" {
                        st.title = t.clone(); // what save_info does to the shown details
                        ui.ctx().request_repaint();
                    }
                }
                st.saves.extend(o.save);
                st.folders.extend(o.folder);
            },
            st,
        );
        h.run();
        h
    }

    fn click_at(h: &mut egui_kittest::Harness<'static, InfoSt>, at: egui::Pos2) {
        h.event(egui::Event::PointerMoved(at));
        h.run();
        for pressed in [true, false] {
            h.event(egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Modifiers::NONE });
            h.run();
        }
    }

    fn type_title(h: &mut egui_kittest::Harness<'static, InfoSt>) {
        let r = h.state().rects["title"];
        click_at(h, r.center());
        h.event(egui::Event::Text("Bay".into()));
        h.run();
        assert_eq!(h.state().edit, Some(("title".into(), "Bay".into())), "typing goes into the Title box");
    }

    #[test]
    fn info_fields_leave_by_click_tab_and_escape_without_closing() {
        for width in [1280.0, 640.0] {
            // A click on the Description heading (between the two boxes) ends typing: saved,
            // and nothing else under the pointer (the folder link) fires.
            let mut h = info_harness(width);
            let before = h.state().rects["caption"];
            type_title(&mut h);
            let (t, d) = (h.state().rects["title"], h.state().rects["caption"]);
            assert_eq!(d, before, "{width}: the boxes keep their place while typing");
            click_at(&mut h, egui::pos2(d.center().x, (t.bottom() + d.top()) / 2.0));
            assert_eq!(h.state().saves, vec![("title".to_string(), "Bay".to_string())], "{width}");
            assert!(h.state().folders.is_empty(), "{width}: the click must not open the folder (closing the viewer)");
            assert_eq!(h.state().edit, None, "{width}");
            assert_eq!(h.state().rects["caption"], d, "{width}: leaving the box does not move the panel");
            // A click straight into the Description box (what a person does): the box takes the
            // keys in the same frame the Title lets go, and the typed Title is still saved.
            let mut h = info_harness(width);
            type_title(&mut h);
            let d = h.state().rects["caption"];
            click_at(&mut h, d.center());
            h.run();
            assert_eq!(h.state().saves, vec![("title".to_string(), "Bay".to_string())], "{width}: clicking Description saves the Title");
            assert!(!h.state().closed && h.state().folders.is_empty(), "{width}");
            // Tab: saved, and the Description box takes over.
            let mut h = info_harness(width);
            type_title(&mut h);
            h.key_press(egui::Key::Tab);
            h.run();
            assert_eq!(h.state().saves, vec![("title".to_string(), "Bay".to_string())], "{width}: Tab saves");
            assert_eq!(h.state().edit.as_ref().map(|e| e.0.as_str()), Some("caption"), "{width}: Tab moves on");
            assert!(!h.state().closed, "{width}: Tab does not close anything");
            assert!(h.state().title == "Bay", "{width}: the saved Title is what the panel now shows");
            assert!(h.state().folders.is_empty());
            // Escape: nothing saved, the box let go.
            let mut h = info_harness(width);
            type_title(&mut h);
            h.key_press(egui::Key::Escape);
            h.run();
            assert!(h.state().saves.is_empty(), "{width}: Escape keeps the old text");
            assert_eq!(h.state().edit, None, "{width}");
            assert!(!h.state().closed, "{width}: the first Escape only cancels the edit, Info stays open");
            h.key_press(egui::Key::Escape);
            h.run();
            assert!(h.state().closed, "{width}: the second Escape closes Info");
        }
    }
}
