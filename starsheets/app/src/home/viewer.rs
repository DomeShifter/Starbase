//! The full-screen photo viewer and slideshow (Photos job 2), over the grid in photos.rs.
//!
//! - Arrows (keys, buttons, or a swipe/drag sideways) go to the next or previous picture; Esc
//!   closes; Space plays or pauses the slideshow (or the open film); + and − (or the wheel, or a pinch) zoom; 0 fits;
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
use starbase_design::half_written::Draft;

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
    /// The Info panel opened below the picture as a sheet (a narrow window, card-info option A).
    pub info_sheet: bool,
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
    /// The id of the picture open now; None after a step, until [`Self::mark`] (card 561).
    here: Option<String>,
    /// The id of the picture drawn last (a film's player is on the page only from then on).
    drawn: Option<String>,
    /// What came after a click in the same frame: its turn is the next frame, after the click's.
    later: Vec<Input>,
    /// The open picture came by itself (the one before it left, the slideshow moved on, a copy was listed) and wasn't
    /// on the screen yet when this frame's keys and clicks were pressed: none is for it (card 570).
    unseen: bool,
    /// The same for what waits in [`Self::later`], pressed before the picture came on screen.
    later_unseen: bool,
    /// Where the mouse button went down: the picture open then (None inside: none a click may be for).
    pressed: Option<Option<String>>,
    /// Nothing of the open picture has been on the screen yet: it still loads. Only what takes the picture away waits
    /// for that ([`leaves`]); an arrow, the star or Close doesn't.
    blank: bool,
    /// The same when what waits in [`Self::later`] was pressed, and when the mouse button went down.
    later_blank: bool,
    pressed_blank: bool,
    /// The picture [`Self::blank`] was last decided for, and since when it is open.
    judged: Option<String>,
    since: f64,
    /// The picture of which the last drawn frame showed something: the picture, its player, or why there is none.
    showed: Option<String>,
    /// The pictures that left from under the viewer by its own keys and buttons.
    left: Vec<String>,
    /// Counts what the person did here other than Undo: an Undo asked for before that no longer moves the viewer.
    pub(super) turn: u64,
    /// The numbers (undo.rs) of the actions whose Undo was asked for here since then.
    undos: Vec<u64>,
    /// The pictures those Undos put back that aren't listed yet, the last one put back last.
    back: Vec<String>,
}

/// While the open picture loads the page says so; after this many seconds it says that it takes long, and Delete counts
/// again: a file that never answers can be put in the Bin too.
const LONG: f64 = 15.0;

/// Whether `act` takes the picture away from where it is shown.
fn leaves(act: super::photos::Act) -> bool {
    matches!(act, super::photos::Act::Delete | super::photos::Act::Remove)
}

/// What the viewer takes from a frame's events, in order.
#[derive(Clone, Copy)]
enum Input {
    Key(Modifiers, Key),
    /// The mouse button went down.
    Down,
}

/// What a key does in the viewer.
#[derive(Clone, Copy)]
enum Does {
    Act(super::photos::Act),
    Raw,
    Undo,
    Escape,
    Step(i32),
    Space,
    Zoom(f32),
    Fit,
    Info,
    Edit,
    First,
    Last,
}

/// What key `k` does; None: not one of the viewer's (the albums' keys only `in_library`).
fn key_does(m: Modifiers, k: Key, in_library: bool) -> Option<Does> {
    use super::photos::Act;
    if m.matches_logically(Modifiers::COMMAND) {
        return (k == Key::Z).then_some(Does::Undo);
    }
    if !m.matches_logically(Modifiers::NONE) {
        return None;
    }
    Some(match k {
        Key::L if !in_library => return None,
        Key::L if m.shift => Does::Act(Act::Remove),
        Key::L => Does::Act(Act::AddTo),
        Key::F => Does::Act(Act::Favourite),
        Key::R if m.alt => Does::Raw,
        Key::R if m.shift => Does::Act(Act::RotateLeft),
        Key::R => Does::Act(Act::RotateRight),
        Key::Delete => Does::Act(Act::Delete),
        Key::Escape => Does::Escape,
        Key::ArrowRight | Key::PageDown => Does::Step(1),
        Key::ArrowLeft | Key::PageUp => Does::Step(-1),
        Key::Space => Does::Space,
        Key::Plus | Key::Equals => Does::Zoom(1.5),
        Key::Minus => Does::Zoom(1.0 / 1.5),
        Key::Num0 => Does::Fit,
        Key::I => Does::Info,
        Key::E => Does::Edit,
        Key::Home => Does::First,
        Key::End => Does::Last,
        _ => return None,
    })
}

/// Takes the viewer's keys (`keys`: false while a text box has them) and the mouse button going down
/// out of `events`, in order: first what is left from the last frame (`later`; true beside it), then
/// this frame's. What comes after a click goes into `later`: a button acts while the viewer is drawn,
/// so it waits until that is done. A key held down counts once a frame; Delete and L once a press.
fn take_input(later: &mut Vec<Input>, events: &mut Vec<egui::Event>, keys: bool, in_library: bool) -> Vec<(Input, bool)> {
    let mut now: Vec<(Input, bool)> = std::mem::take(later).into_iter().filter(|x| keys || matches!(x, Input::Down)).map(|x| (x, true)).collect();
    let mut clicked = false;
    events.retain(|e| match e {
        egui::Event::PointerButton { button: egui::PointerButton::Primary, pressed, .. } => {
            if !pressed {
                clicked = true;
            } else if clicked {
                later.push(Input::Down);
            } else {
                now.push((Input::Down, false));
            }
            true
        }
        egui::Event::Key { key, modifiers, pressed: true, repeat, .. } if keys && key_does(*modifiers, *key, in_library).is_some() => {
            let same = |x: &Input| matches!(x, Input::Key(_, k) if k == key);
            let held = *repeat && (matches!(key, Key::Delete | Key::L) || now.iter().any(|x| same(&x.0)) || later.iter().any(same));
            if !held {
                let it = Input::Key(*modifiers, *key);
                if clicked { later.push(it) } else { now.push((it, false)) }
            }
            false
        }
        _ => true,
    });
    now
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

/// Scale that shows a picture whole: 1.0 (one image pixel per CSS pixel) unless it is too big for
/// the window, then scaled down to fit. Small pictures are never scaled up.
pub(super) fn fit_scale(area: Vec2, img: Vec2) -> f32 {
    (area.x / img.x).min(area.y / img.y).min(1.0)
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
            info_sheet: false,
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
            here: None,
            drawn: None,
            later: Vec::new(),
            unseen: false,
            later_unseen: false,
            pressed: None,
            blank: false,
            later_blank: false,
            pressed_blank: false,
            judged: None,
            since: 0.0,
            showed: None,
            left: Vec::new(),
            turn: 0,
            undos: Vec::new(),
            back: Vec::new(),
        }
    }

    /// A viewer that opens by itself at some moment (a copy, once it is listed): the keys and the mouse button of that
    /// moment were for what was on the screen until then.
    pub fn unasked(index: usize, n: usize) -> Viewer {
        Viewer { unseen: true, pressed: Some(None), ..Viewer::new(index, n) }
    }

    /// Another picture came by itself: it is shown first, and for its whole time in a slideshow.
    fn replaced(&mut self, now: f64) {
        self.unseen = true;
        self.next_at = now + self.every;
    }

    /// The person did something other than Undo: they have gone on, and no Undo from before brings them back.
    fn went_on(&mut self) {
        self.turn += 1;
        self.undos.clear();
        self.back.clear();
    }

    /// Undo of action `serial` was asked for here, at [`Self::turn`] `turn`.
    pub(super) fn undo_asked(&mut self, serial: u64, turn: u64) {
        if turn == self.turn {
            self.undos.push(serial);
        }
    }

    /// Action `serial` is undone, and `pics` are back where they were: one that left here is shown once it is listed.
    pub(super) fn undone(&mut self, serial: u64, pics: &[String]) {
        if self.undos.contains(&serial) {
            self.undos.retain(|s| *s != serial);
            self.back.extend(pics.iter().filter(|id| self.left.contains(id)).cloned());
        }
    }

    /// A picture an Undo put back is listed again: it is the open one, of several the one put back last.
    fn came_back(&mut self, pics: &[super::photos::Pic]) -> bool {
        let Some(k) = self.back.iter().rposition(|id| pics.iter().any(|p| p.id == *id)) else { return false };
        let id = self.back.drain(..=k).next_back();
        self.left.retain(|l| Some(l) != id.as_ref());
        self.here = id;
        self.fit();
        true
    }

    /// Another picture than at the last look: does it still load?
    fn judge(&mut self, pm: &PhotoMode, now: f64) {
        let id = pm.pics.get(self.index()).map(|p| &p.id);
        if self.judged.as_ref() != id {
            self.judged = id.cloned();
            self.since = now;
            self.blank = !pm.has_picture(self.index());
        }
    }

    /// The whole picture, not its RAW twin.
    fn fit(&mut self) {
        self.zoom = 1.0;
        self.pan = Vec2::ZERO;
        self.raw = false;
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

    /// Remembers which picture is open, for [`Self::follow`].
    fn mark(&mut self, pics: &[super::photos::Pic]) {
        let now = pics.get(self.index()).map(|p| &p.id);
        if self.here.as_ref() != now {
            self.here = now.cloned();
        }
    }

    /// The list may have changed since the last look: stay on the open picture, wherever it is now.
    /// True when it is no longer listed; the one in its place is open then (card 561).
    fn follow(&mut self, pics: &[super::photos::Pic]) -> bool {
        let mut gone = false;
        if let Some(id) = self.here.as_ref().filter(|id| pics.get(self.index()).is_none_or(|p| p.id != **id)) {
            match pics.iter().position(|p| p.id == *id) {
                Some(i) => {
                    if self.order.len() != pics.len() {
                        self.order = order(pics.len(), false, i, 0);
                        self.shuffle = false;
                    }
                    self.pos = self.order.iter().position(|&x| x == i).unwrap_or(0);
                }
                None => gone = true,
            }
        }
        self.fit_list(pics.len());
        self.mark(pics);
        gone
    }

    /// `by` pictures on (or back), going round at the ends.
    pub fn step(&mut self, by: i32) {
        let n = self.order.len() as i64;
        if n == 0 {
            return;
        }
        self.pos = (self.pos as i64 + by as i64).rem_euclid(n) as usize;
        self.here = None;
        (self.unseen, self.later_unseen) = (false, false);
        self.went_on();
        self.fit();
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
            self.start_show(now);
        }
    }

    /// Starts the slideshow: its strip shows and it plays (the header's Slideshow button, the
    /// ⋮ menu's row and Space all start it this one way).
    pub fn start_show(&mut self, now: f64) {
        self.show = true;
        self.play(now);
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
    /// Others' picture: a copy into my own files (card 586).
    CopyToMine,
    Remove,
    OpenWith,
    /// The photo's folder, with the photo selected (card 127 step 3).
    ShowInFolder,
}

impl More {
    /// Rows of one group sit together, with a line between groups.
    fn group(self) -> u8 {
        match self {
            More::Slideshow => 0,
            More::RotateLeft | More::RotateRight => 2,
            More::AddTo | More::CopyToMine | More::Remove | More::OpenWith | More::ShowInFolder => 3,
        }
    }

    /// What the row does to the picture; none: Slideshow. The menu of Open with is a download and the editor.
    fn act(self) -> Option<super::photos::Act> {
        use super::photos::Act;
        Some(match self {
            More::Slideshow => return None,
            More::RotateLeft => Act::RotateLeft,
            More::RotateRight => Act::RotateRight,
            More::AddTo => Act::AddTo,
            More::CopyToMine => Act::CopyToMine,
            More::Remove => Act::Remove,
            More::OpenWith => Act::Download,
            More::ShowInFolder => Act::ShowInFolder,
        })
    }

    /// The row's test-hook name: `viewer:more:<key>`.
    pub(super) fn key(self) -> &'static str {
        match self {
            More::Slideshow => "slideshow",
            More::RotateLeft => "rotate-left",
            More::RotateRight => "rotate-right",
            More::AddTo => "add-to-album",
            More::CopyToMine => "copy-to-my-files",
            More::Remove => "remove-from-album",
            More::OpenWith => "open-with",
            More::ShowInFolder => "show-in-folder",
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

/// The Info panel's first width (card-info option A: about 320 px at 1280); it can still be dragged.
const INFO_WIDTH: f32 = 320.0;

/// True while the viewer's keys belong to a text box (an album picker, an Info field).
/// `editing`: an Info field had the keys last frame. egui lets go of focus on Escape (and
/// moves it on Tab) before any widget runs, so `focused()` alone is already empty in the
/// very frame that Escape/Tab arrives: the viewer then took Escape and closed Info.
pub(super) fn typing(ctx: &egui::Context, busy: bool, editing: bool) -> bool {
    busy || editing || ctx.memory(|m| m.focused().is_some()) || starbase_design::typing::is_typing(ctx)
}

/// The open picture is an animated GIF or WebP: it plays in the browser over the picture; Edit would flatten it.
/// One I see only through an album stays still: its file isn't mine to open.
fn is_moving(pm: &PhotoMode, v: &Viewer, ctx: &egui::Context) -> bool {
    pm.pics.get(v.index()).is_some_and(|p| {
        p.album.is_none() && !p.is_video() && super::animated::may_move(&p.name, &p.media) && super::animated::moves(&p.id, ctx) == Some(true)
    })
}

pub(super) fn ui(pm: &mut PhotoMode, ctx: &egui::Context, store: &Backend) -> bool {
    if pm.viewer.is_none() || pm.pics.is_empty() {
        pm.viewer = None;
        pm.editor = None;
        // The words typed in Info went with the picture they were for.
        pm.info_edit = None;
        super::video::hide();
        return false;
    }
    if pm.editor.is_some() {
        if let Some(v) = &mut pm.viewer {
            v.later.clear();
            v.pressed = None;
        }
        super::video::hide();
        super::photo_edit::ui(pm, ctx, store);
        return true;
    }
    let Some(mut v) = pm.viewer.take() else { return false };
    let now = ctx.input(|i| i.time);
    // Words half typed in Info belong to the picture shown.
    if pm.info_edit.is_some() {
        v.went_on();
    }
    let back = v.came_back(&pm.pics);
    // The open picture has left the list.
    let gone = v.follow(&pm.pics) || back;
    if gone {
        v.replaced(now);
    }
    v.judge(pm, now);
    if !v.info_restored {
        v.info_restored = true;
        v.info = house::side_state(ctx, INFO_PANEL).open;
    }
    let mut open = true;
    let mut edit = false;
    let mut shown_moving = false;
    let mut menu_at: Option<Rect> = None;
    // The open album's Share dialog, asked for from the bar.
    // An album clicked in the Info panel: opened once the viewer is closed.
    let mut goto: Option<super::photos::albums::Card> = None;
    // A person clicked in the Info panel (Some(None): "unnamed faces", the People page).
    let mut person: Option<Option<super::photos::albums::Card>> = None;
    // What the person asked for with the buttons: run after drawing, on the picture shown.
    let mut acts: Vec<super::photos::Act> = Vec::new();
    // The Info panel's small map clicked: the Places map at that spot.
    let mut place: Option<(f64, f64)> = None;
    // Not while an album picker, a text box (typing "l" in its search box) or any window over the picture (card 612:
    // Share) has the keys.
    let typing = typing(ctx, pm.pick_busy() || ctx.memory(|m| m.top_modal_layer()).is_some(), v.info && pm.info_edit.is_some());
    // Keys first, so nothing behind the viewer gets them: one after the other, each on the picture
    // open at that moment (card 561: Delete and then Right in one frame binned the next one).
    // One that came by itself counts only once it has been on the screen or an arrow asked for it. What arrives now was
    // pressed since the last frame BEGAN, so it must have been drawn by the one before that (card 570).
    let in_library = pm.in_library();
    let mut inputs = ctx.input_mut(|i| take_input(&mut v.later, &mut i.events, !typing, in_library)).into_iter();
    while let Some((input, waited)) = inputs.next() {
        let lost = v.unseen || (waited && v.later_unseen);
        let Input::Key(m, k) = input else {
            v.pressed = Some(v.here.clone().filter(|_| !lost));
            v.pressed_blank = v.blank || (waited && v.later_blank);
            continue;
        };
        // Closed, in the editor or in an album picker: the rest was not for a picture in the viewer.
        if !open || edit || pm.pick_busy() || pm.pics.is_empty() {
            break;
        }
        match key_does(m, k, pm.in_library()) {
            Some(Does::Act(_) | Does::Raw | Does::Edit) if lost => {}
            Some(Does::Act(act)) if leaves(act) && (v.blank || (waited && v.later_blank)) => {}
            Some(Does::Act(act)) => {
                if let Some(id) = v.here.clone() {
                    pm.act(ctx, store, act, vec![id.clone()], None);
                    v.went_on();
                    // A picture binned or taken out of the album: the next one takes its place.
                    if v.follow(&pm.pics) {
                        v.left.push(id);
                        v.replaced(now);
                    }
                }
            }
            Some(Does::Raw) => {
                if pm.pics.get(v.index()).is_some_and(|p| !p.stack.is_empty()) {
                    v.raw = !v.raw;
                }
            }
            Some(Does::Undo) => {
                pm.out.push(super::photos::Out::ViewerUndo(v.turn));
            }
            Some(Does::Escape) => open = v.escape(),
            Some(Does::Step(by)) => {
                v.step(by);
                v.next_at = now + v.every;
            }
            Some(Does::Space) => {
                if !pm.pics.get(v.index()).is_some_and(|p| p.is_video()) {
                    v.play_pause(now);
                } else if v.here == v.drawn {
                    // A film: Space plays or pauses it, like on YouTube; no slideshow strip.
                    super::video::toggle_play();
                } else {
                    // Its player only comes with this frame: Space and the keys that follow wait for it. The mouse button
                    // doesn't: its click may come in this very frame, for the picture open now, or for none when a key
                    // pressed before it still waits.
                    let mut wait = vec![input];
                    for (x, waited) in inputs.by_ref() {
                        if matches!(x, Input::Down) {
                            let lost = v.unseen || (waited && v.later_unseen) || wait.len() > 1;
                            v.pressed = Some(v.here.clone().filter(|_| !lost));
                            v.pressed_blank = v.blank || (waited && v.later_blank);
                        } else {
                            wait.push(x);
                        }
                    }
                    wait.append(&mut v.later);
                    v.later = wait;
                }
            }
            Some(Does::Zoom(by)) => v.zoom_by(by),
            Some(Does::Fit) => {
                v.zoom = 1.0;
                v.pan = Vec2::ZERO;
            }
            Some(Does::Info) => v.info = !v.info,
            Some(Does::Edit) => {
                let may = v.here.as_deref().is_none_or(|id| pm.may_edit(id));
                edit = may && pm.guest().is_none() && !pm.drive_view_only() && !is_moving(pm, &v, ctx);
            }
            Some(k @ (Does::First | Does::Last)) => {
                v.pos = if matches!(k, Does::First) { 0 } else { v.order.len() - 1 };
                (v.unseen, v.later_unseen) = (false, false);
                v.went_on();
            }
            None => {}
        }
        v.mark(&pm.pics);
        v.judge(pm, now);
    }
    if pm.pics.is_empty() {
        // The only picture went to the bin.
        super::video::hide();
        return false;
    }
    if edit {
        v.later.clear();
    }
    // What waits was pressed in this frame too.
    v.later_unseen = !v.later.is_empty() && (v.unseen || v.later_unseen);
    v.later_blank = !v.later.is_empty() && (v.blank || v.later_blank);
    // Drawn by the last frame already: from the next one on its keys and clicks count.
    v.unseen &= v.here != v.drawn;
    v.blank &= v.here != v.showed;
    if v.unseen || !v.later.is_empty() {
        ctx.request_repaint();
    }
    let moving = is_moving(pm, &v, ctx);
    // Not while the mouse button is down, nor in a frame with a click, a waiting key or Edit: those
    // are for the picture shown until now.
    let (clicked, down) = ctx.input(|i| (i.pointer.primary_released(), i.pointer.primary_down()));
    if !clicked && !down && !edit && v.later.is_empty() && v.tick(now) {
        v.unseen = pm.pics.get(v.index()).map(|p| &p.id) != v.drawn.as_ref();
        ctx.request_repaint();
    }
    if v.playing {
        ctx.request_repaint_after(std::time::Duration::from_secs_f64((v.next_at - now).max(0.05)));
    }
    let screen = ctx.content_rect();
    let i = v.index();
    let shown = pm.pics.get(i).map(|p| p.id.clone());
    v.drawn.clone_from(&shown);
    v.showed = None;
    // The mouse button went down on another picture than the one open now, or after E: its click is for none.
    let dead = clicked && (v.pressed.take().is_some_and(|p| p != shown) || edit);
    if gone || dead {
        (v.menu, v.with, v.drag) = (false, false, 0.0);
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
        // The arrows at the sides ask for a picture, like the arrow keys: they are for whichever is open.
        let arrows = ui.new_child(egui::UiBuilder::new().max_rect(screen));
        if dead {
            // No other button takes it.
            ui.disable();
        }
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
            if s != 0 && !edit {
                v.step(s);
                v.next_at = now + v.every;
            }
        }
        // The slideshow or a swipe may have gone on since the keys.
        v.judge(pm, now);
        // The picture: its own size, fitted, then zoomed and moved.
        let p = &pm.pics[v.index()];
        let (pw, ph) = (p.width.max(1) as f32, p.height.max(1) as f32);
        let (name, date) = (p.name.clone(), date_label(p.taken.as_deref(), p.modified));
        let id = p.id.clone();
        // An open Info panel pushes the picture aside on a wide window, lies over it on a narrow one.
        // A narrow window: Info opens below the picture as a sheet the window's width.
        let sheet_top = info_sheet_top(rect);
        v.info_sheet = v.info && sheet_top.is_some();
        sui::set_side_fixed(ctx, INFO_PANEL, sheet_top.map(|_| rect.width()));
        sui::set_side_default(ctx, INFO_PANEL, INFO_WIDTH);
        let side = if sheet_top.is_some() { 0.0 } else { sui::side_room(ctx, INFO_PANEL, rect.width(), v.info) };
        let beside = if v.info && sheet_top.is_none() { sui::side_width(ctx, INFO_PANEL, rect.width()) } else { 0.0 };
        let mut area = rect.shrink2(vec2(0.0, 56.0));
        area.max.x -= side;
        if let Some(top) = sheet_top.filter(|_| v.info) {
            area.max.y = top - house::S;
        }
        let photo_bottom = area.max.y.max(area.min.y);
        let is_video = p.is_video();
        let only_album = p.album.is_some();
        // Bigger on screen than the 1024 copy: the 2560 screen copy (never the original).
        let want_screen = pm.in_library() && !is_video && !v.raw && {
            let fit = fit_scale(area.size(), vec2(pw, ph));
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
            let may_download = pm.may_download(&id);
            if only_album {
                super::video::hide();
                super::video::no_play_card(ui, area, super::video::ONLY_ALBUM);
            } else if v.cant_play.as_deref() == Some(id.as_str()) {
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
                        if super::video::too_big_card(ui, area, may_download) {
                            download(&id);
                        }
                    }
                    super::video::Prep::Failed => {
                        super::video::hide();
                        if !may_download {
                            super::video::no_play_card(ui, area, super::video::FROM_ALBUM);
                        } else if super::video::cant_play_card(ui, area, false) {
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
            super::video::hide_video();
        }
        v.showing = match best.as_ref().map(|b| b.1) {
            Some(ORIGINAL) => "original",
            Some(SCREEN) => "2560",
            Some(LARGE) => "1024",
            Some(SMALL) => "256",
            _ => "none",
        };
        let mut says = true;
        match best {
            Some((t, _)) => {
                let [tw, th] = t.size();
                // The texture's own shape when the listing had no size (not read yet).
                let (w, h) = if p_has_size(pw, ph) { (pw, ph) } else { (tw as f32, th as f32) };
                let fit = fit_scale(area.size(), vec2(w, h));
                v.scale = fit * v.zoom;
                let size = vec2(w, h) * fit * v.zoom;
                // Keep the picture over the middle: no panning past its edges.
                let room = ((size - area.size()) / 2.0).max(Vec2::ZERO);
                v.pan = v.pan.clamp(-room, room);
                let r = Rect::from_center_size(area.center() + v.pan, size);
                painter.image(t.id(), r, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
                if moving {
                    // The browser draws the moving picture over this still first frame.
                    let hidden = v.menu || egui::Popup::is_any_open(ctx);
                    super::animated::show(&super::video::raw_url(&id), r, area, ctx.pixels_per_point(), hidden);
                    shown_moving = true;
                }
            }
            None if is_video => {}
            None => {
                let raw = raw_file.as_ref().filter(|_| v.raw).map(|f| f.id.as_str());
                let long = v.since + LONG - now;
                let text = if pm.no_picture(v.index(), raw) {
                    "This picture couldn\u{2019}t be loaded."
                } else if long <= 0.0 {
                    "Still loading. This is taking longer than usual."
                } else {
                    ctx.request_repaint_after(std::time::Duration::from_secs_f64(long));
                    says = false;
                    "Loading\u{2026}"
                };
                painter.text(area.center(), egui::Align2::CENTER_CENTER, text, egui::FontId::proportional(house::BODY), house::VIEW_BAR_DIM);
            }
        }
        if says {
            v.showed = Some(id.clone());
            if v.blank {
                // Seen from the next frame on: that one ends the waiting.
                ctx.request_repaint();
            }
        }
        if !shown_moving {
            super::animated::hide();
        }
        // The bar at the top: close, name and date, where we are; zoom, slideshow, download.
        let bar = Rect::from_min_size(rect.min, vec2(rect.width(), house::VIEW_BAR_HEIGHT));
        painter.rect_filled(bar, 0, house::VIEW_BAR);
        house::target(ctx, "viewer:bar", bar);
        // Option A (card-info): back arrow on the left, then the name and date; on the right, at a
        // fixed pitch (40 px buttons, 8 px gaps), Edit | Info | Share | download | star | ⋮ | bin.
        // The buttons are placed first so the name only gets what is left (nothing is pushed off).
        let guest = pm.guest();
        let mut rows = more_rows(guest, pm.in_library(), pm.open_album().is_some());
        let look_only = pm.drive_view_only();
        rows.retain(|r| !look_only || !matches!(r.0, More::RotateLeft | More::RotateRight));
        // In my own album: what the open picture allows.
        let open_pic = pm.pics.iter().find(|p| p.id == id);
        let allows = |act| open_pic.is_none_or(|p| pm.pic_may(p, act));
        rows.retain(|r| r.0.act().is_none_or(allows));
        if pm.may(super::photos::Act::CopyToMine) && !pm.shared.look_only.contains(&id) {
            // First of the last group, after a slideshow and the turns.
            let at = rows.iter().position(|r| r.0.group() == More::CopyToMine.group()).unwrap_or(rows.len());
            rows.insert(at, (More::CopyToMine, "content_copy", "Copy to my files\u{2026}", ""));
        }
        let words = bar.width() >= BAR_WORDS_MIN;
        let keys = bar_keys(guest, !rows.is_empty(), raw_file.is_some(), cfg!(target_arch = "wasm32"));
        let mut keys = keys;
        if moving {
            keys.retain(|k| *k != "edit");
        }
        // On the shared pages and in others' folders: only for what I may do more with than look (card 586).
        if pm.bin_asks {
            keys.retain(|k| *k != "bin");
            if pm.may(super::photos::Act::Delete) && !pm.only_look(&id) {
                keys.push("bin");
            }
        }
        keys.retain(|k| !look_only || !matches!(*k, "edit" | "share" | "bin"));
        keys.retain(|k| match *k {
            "edit" => pm.may_edit(&id),
            "share" => allows(super::photos::Act::Share),
            "download" => allows(super::photos::Act::Download),
            "star" => allows(super::photos::Act::Favourite),
            "bin" => allows(super::photos::Act::Delete),
            _ => true,
        });
        let slots = bar_slots(bar, &keys, words);
        let back = bar_back(bar);
        for (k, r) in &slots {
            let mut c = ui.new_child(egui::UiBuilder::new().max_rect(*r).layout(egui::Layout::left_to_right(egui::Align::Center)));
            house::view_bar_style(&mut c);
            let ui = &mut c;
            match *k {
                "raw" => {
                    let label = if v.raw { "JPEG" } else { "RAW" };
                    let tip = if v.raw { "Show the JPEG (Alt-R)" } else { "Show the RAW file (Alt-R)" };
                    if bar_text(ui, None, label, tip, v.raw, "viewer:raw").clicked() {
                        v.raw = !v.raw;
                    }
                }
                "edit" => {
                    if bar_pill(ui, "edit", "Edit", 88.0, "Edit (E)", true, words, "viewer:edit") {
                        edit = true;
                    }
                }
                "info" => {
                    if bar_round(ui, "info", "Info (I)", v.info) {
                        v.info = !v.info;
                    }
                }
                "share" => {
                    if bar_pill(ui, "share", "Share", 100.0, "Share", false, words, "viewer:share") {
                        #[cfg(target_arch = "wasm32")]
                        {
                            let name = pm.pics.get(v.index()).map(|p| p.name.clone()).unwrap_or_default();
                            crate::share::share_item(ctx, super::panel::share_addresses(&super::Item::File(id.clone()), ""), &name);
                        }
                    }
                }
                "download" => {
                    if button(ui, "white_download", "Download original") {
                        if let Some(f) = &raw_file {
                            download(&f.id);
                        }
                        download(&id);
                        crate::house::toast(ctx, "Downloading the original");
                    }
                }
                "star" => {
                    let starred = pm.pics.get(v.index()).is_some_and(|p| p.starred);
                    if toggle(ui, if starred { "white_star_fill" } else { "white_star" }, "Favourite (F)", starred) {
                        acts.push(super::photos::Act::Favourite);
                    }
                }
                "more" => {
                    let r = sui::view_bar_round(ui, &painter_for("white_more_vert"), "More options", v.menu);
                    house::target(ui.ctx(), "viewer:more", r.rect);
                    if r.clicked() {
                        v.menu = !v.menu;
                        v.with = false;
                    }
                    menu_at = Some(r.rect);
                }
                _ => {
                    let r = sui::view_bar_round(ui, &painter_for("white_delete"), "Move to bin (Delete)", false);
                    house::target(ui.ctx(), "viewer:bin", r.rect);
                    if r.clicked() {
                        acts.push(super::photos::Act::Delete);
                    }
                }
            }
        }
        {
            let mut c = ui.new_child(egui::UiBuilder::new().max_rect(back).layout(egui::Layout::left_to_right(egui::Align::Center)));
            house::view_bar_style(&mut c);
            let r = sui::view_bar_round(&mut c, &painter_for("arrow_back"), "Back (Esc)", false);
            house::target(ctx, "viewer:back", r.rect);
            house::target(ctx, "viewer:close", r.rect);
            if r.clicked() {
                open = false;
            }
        }
        let title_right = slots.first().map_or(bar.right() - house::L, |s| s.1.left()) - house::S;
        let title = Rect::from_x_y_ranges(back.right() + house::S..=title_right.max(back.right() + house::S), bar.y_range());
        let mut bar_ui = ui.new_child(egui::UiBuilder::new().max_rect(title).layout(egui::Layout::top_down(egui::Align::Min)));
        house::view_bar_style(&mut bar_ui);
        bar_ui.spacing_mut().item_spacing.y = 0.0;
        bar_ui.add_space(house::M); // two text lines (about 32 px) centred in the 56 px bar
        let shown = match (&raw_file, v.raw) {
            (Some(f), true) => f.name.clone(),
            _ => name.clone(),
        };
        bar_ui.add(sui::copyable(RichText::new(&shown).size(house::BODY).color(house::VIEW_BAR_TEXT)).truncate());
        bar_ui
            .add(egui::Label::new(RichText::new(format!("{date} · {} of {}", v.pos + 1, n)).size(house::NOTE).color(house::VIEW_BAR_DIM)).truncate());
        // Zoom at the bottom right, as round buttons: − / how big / + (Google Photos). The
        // percentage is one picture pixel per screen pixel; a click on it fits the picture again.
        if !v.show && !is_video {
            let bottom = if v.info_sheet { photo_bottom } else { rect.bottom() - house::L };
            zoom_buttons(ctx, &mut v, pos2(rect.right() - side - house::L, bottom));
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
                    _ if moving => {}
                    _ => edit = true,
                }
            } else if let Some(m) = chosen {
                v.menu = m == More::OpenWith;
                v.with = m == More::OpenWith;
                use super::photos::Act;
                match m {
                    More::Slideshow if v.show => v.stop_show(),
                    More::Slideshow => v.start_show(now),
                    More::RotateLeft => acts.push(Act::RotateLeft),
                    More::RotateRight => acts.push(Act::RotateRight),
                    More::AddTo => acts.push(Act::AddTo),
                    More::CopyToMine => acts.push(Act::CopyToMine),
                    More::Remove => acts.push(Act::Remove),
                    More::OpenWith => {}
                    More::ShowInFolder => acts.push(Act::ShowInFolder),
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
        let info_area = Rect::from_min_max(pos2(rect.left(), sheet_top.unwrap_or(rect.top() + house::VIEW_BAR_HEIGHT)), rect.max);
        if !v.info {
            // Closed by I, Esc or the bar's ⓘ: keep the shared panel's memory in step.
            let sp = starbase_design::ui::side_panel(ui, &starbase_design::ui::Look::DARK, INFO_PANEL, "Info", info_area, &mut v.info, |_| ());
            info_seen(ctx, &mut v, &sp);
        } else if let Some(p) = pm.pics.get(v.index()) {
            let in_locked = pm.locked_tab();
            let p = p.clone();
            let people = if !pm.in_library() {
                InfoPeople::OutsideLibrary
            } else if p.ask.is_some() {
                InfoPeople::NotInMyPhotos
            } else {
                info_people(pm, ctx, store, &p.id)
            };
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
            if let Some((r, body, lat, lon)) = o.map {
                let shown = super::photos::mini_map_shown(r, body, sp.rect);
                if shown.height() > 4.0 && pm.mini_map(ui, store, r, shown, lat, lon) {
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
                let r = Rect::from_center_size(pos2(x, area.center().y), vec2(48.0, 48.0));
                let hit = arrows.interact(r, egui::Id::unique(("photo_arrow", by)), Sense::click());
                painter.circle_filled(r.center(), 24.0, Color32::from_black_alpha(if hit.hovered() { 180 } else { 110 }));
                if let Some(img) = crate::icons::icon(icon) {
                    img.paint_at(&arrows, Rect::from_center_size(r.center(), vec2(32.0, 32.0)));
                }
                if hit.clicked() && !edit {
                    v.step(by);
                    v.next_at = now + v.every;
                }
            }
        }
    });
    crate::house::show_toast(ctx);
    if open && let Some(id) = shown {
        let blank = clicked && v.pressed_blank;
        for act in acts.into_iter().filter(|a| !(blank && leaves(*a))) {
            pm.act(ctx, store, act, vec![id.clone()], None);
            v.went_on();
        }
        // As above: the next one takes its place; it is drawn in the next frame.
        if v.follow(&pm.pics) {
            v.left.push(id);
            v.replaced(now);
            ctx.request_repaint();
        }
    }
    v.mark(&pm.pics);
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
    // "Open with" is there for the download as well.
    let open = pm.viewer.as_ref().and_then(|v| pm.pics.get(v.index())).map(|p| p.id.clone());
    if open.is_some_and(|id| !pm.may_edit(&id)) {
        pm.say(ctx, super::photo_bin::ONLY_LOOK.into(), None);
        return;
    }
    if let Some(v) = pm.viewer.as_mut() {
        v.playing = false;
        v.went_on();
    }
    super::photo_edit::open(pm, ctx, store);
}

fn p_has_size(w: f32, h: f32) -> bool {
    w > 1.0 && h > 1.0
}

/// The Info panel's lines, top to bottom (card-info option A): a heading starts each section.
#[derive(Debug, PartialEq)]
pub(super) enum Sec {
    /// A section heading: name, icon (test target `viewer:info:section:<name>`).
    Head(&'static str, &'static str),
    /// A line of text; dim when `true` (the quieter second line).
    Text(String, bool),
    /// An explanation, dim: not part of the picture's details, so not to be copied.
    Note(&'static str),
    /// "+ Added from <folder>" (green) under a field Duplicates > Keep filled (card 260): field, words.
    Added(&'static str, String),
    /// The box at the end after Duplicates > Keep filled details in (card 260): "Details added when
    /// you kept this copy" (test target `viewer:info:keptbox`).
    KeptBox,
    /// "In folder", then the folder (its server path) as a link with the folders above it.
    Folder(String),
    /// The picture's own tags as chips, then "+ Add tag" for someone who may edit it.
    Tags(Vec<String>),
    /// A typed field (server name, value, placeholder shown when empty).
    Edit(&'static str, String, String),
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

/// A lens string without its focal length and aperture ("iPhone back camera 4.38mm f/1.73" -> "iPhone back camera"):
/// the Optics row already shows them, so they are shown once.
fn lens_name(l: &str) -> String {
    let spec = |w: &str| {
        let w = w.trim_matches(|c: char| c == ',' || c == '(' || c == ')').to_lowercase();
        let n = |t: &str| !t.is_empty() && t.parse::<f64>().is_ok();
        w.strip_suffix("mm").is_some_and(n) || w.strip_prefix("f/").or_else(|| w.strip_prefix("ƒ/")).is_some_and(n)
    };
    l.split_whitespace().filter(|w| !spec(w)).collect::<Vec<_>>().join(" ")
}

/// The picture's facts as labelled rows (also the test hook's `info_rows`); empty ones left out.
fn fact_rows(p: &super::photos::Pic, d: &Json) -> Vec<(&'static str, String)> {
    let x = &d["exif"];
    let mut out = vec![];
    if let Some(t) = p.taken.as_deref().filter(|t| t.len() >= 10)
        && let (Ok(y), Ok(m), Ok(dd)) = (t[..4].parse::<i32>(), t[5..7].parse::<u32>(), t[8..10].parse::<u32>())
    {
        out.push(("Day", weekday(y, m, dd).to_string()));
    }
    out.push(("Taken", date_label(p.taken.as_deref(), p.modified)));
    if let Some(z) = x["zone"].as_str() {
        out.push(("Time zone", format!("UTC{z}")));
    }
    if let Some((lat, lon)) = p.gps {
        if let Some(pl) = &p.place {
            out.push(("Place", pl.clone()));
        }
        out.push(("Position", format!("{lat:.4}, {lon:.4}")));
        if let Some(a) = num(&x["alt"]) {
            out.push(("Altitude", format!("{a:.0} m")));
        }
    }
    let camera = [x["make"].as_str(), x["model"].as_str()].into_iter().flatten().collect::<Vec<_>>().join(" ");
    if !camera.is_empty() {
        out.push(("Camera", camera));
    } else if let Some(c) = &p.camera {
        out.push(("Camera", c.clone()));
    }
    let exp = [x["iso"].as_u64().map(|n| format!("ISO {n}")), num(&x["exposure"]).map(shutter)].into_iter().flatten().collect::<Vec<_>>();
    if !exp.is_empty() {
        out.push(("Exposure", exp.join(", ")));
    }
    if let Some(l) = x["lens"].as_str().map(lens_name).filter(|l| !l.is_empty()) {
        out.push(("Lens", l));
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
        out.push(("Optics", optics.join(", ")));
    }
    out.push(("Name", p.name.clone()));
    if let Some(f) = d["folder"].as_str().filter(|f| !f.is_empty()) {
        out.push(("Folder", f.to_string()));
    }
    let format = p.name.rsplit_once('.').map(|(_, e)| e.to_uppercase()).unwrap_or_default();
    if p.width > 0 {
        out.push(("Size", format!("{format}{}{} × {} px, {}", if format.is_empty() { "" } else { ", " }, p.width, p.height, human(p.size))));
    }
    if !p.stack.is_empty() {
        let mut files = vec![format!("{}, {}", p.name, human(p.size))];
        files.extend(p.stack.iter().map(|f| format!("{}, {}", f.name, human(f.size))));
        out.push(("Files", files.join("\n")));
    }
    let mut keys: Vec<String> = p.place.iter().flat_map(|pl| pl.split(',').map(|s| s.trim().to_string())).collect();
    for k in d["keywords"].as_array().into_iter().flatten().filter_map(|k| k.as_str()) {
        if !keys.iter().any(|q| q.eq_ignore_ascii_case(k)) {
            keys.push(k.to_string());
        }
    }
    keys.retain(|k| !k.is_empty());
    if !keys.is_empty() {
        out.push(("Keywords", keys.join(" · ")));
    }
    if let Some(u) = x["unique_id"].as_str() {
        out.push(("Camera ID", u.to_string()));
    }
    out
}

/// The typed fields of the Info answer: (server name, hook label, value, placeholder).
fn typed_fields(p: &super::photos::Pic, d: &Json, people: &[String]) -> Vec<(&'static str, &'static str, String, String)> {
    let (x, i) = (&d["exif"], &d["info"]);
    let text = |v: &Json| v.as_str().unwrap_or("").to_string();
    let year = p.taken.as_deref().filter(|t| t.len() >= 4).map(|t| t[..4].to_string());
    let default_title = match (people.is_empty(), &year) {
        (false, Some(y)) => format!("{} / {y}", people.join(", ")),
        (false, None) => people.join(", "),
        _ => "Add a title".into(),
    };
    let labels = i["labels"].as_array().map(|a| a.iter().filter_map(|l| l.as_str()).collect::<Vec<_>>().join(", ")).unwrap_or_default();
    // "Description" is the word Google Photos and Immich use; the stored field stays `caption`.
    let mut v = vec![
        ("labels", "Tags", labels, "Add tag".to_string()),
        ("title", "Title", text(&i["title"]), default_title),
        ("caption", "Description", text(&i["caption"]), x["description"].as_str().map_or("Add a description".into(), str::to_string)),
    ];
    for (k, label, exif) in [
        ("subject", "Subject", None),
        ("copyright", "Copyright", x["copyright"].as_str()),
        ("artist", "Artist", x["artist"].as_str()),
        ("licence", "Licence", None),
    ] {
        v.push((k, label, text(&i[k]), exif.map_or_else(|| format!("Add {}", label.to_lowercase()), str::to_string)));
    }
    v
}

/// The Info panel for picture `p` with the server's details `d` (`{}` while asking) and the named
/// people in it (for the default title). Option A order: When, Where, People, Camera, File,
/// Albums, Tags, Title and description, Rights, then Keywords and Photo ID when there are any.
/// A section with nothing to show is left out; typed fields show (empty) only to someone who may
/// change them, and Subject and Licence only once they have a value.
pub(super) fn info_sections(p: &super::photos::Pic, albums: &[&super::photos::albums::Card], d: &Json, people: &[String]) -> Vec<Sec> {
    let x = &d["exif"];
    let writable = d["writable"].as_bool() == Some(true);
    let facts = fact_rows(p, d);
    let get = |k: &str| facts.iter().find(|r| r.0 == k).map(|r| r.1.clone());
    let mut out = vec![Sec::Head("When", "event")];
    let taken = get("Taken").unwrap_or_default();
    let clock =
        p.taken.as_deref().and_then(|t| t.get(11..16)).filter(|c| c.as_bytes().get(2) == Some(&b':')).map_or(String::new(), |c| format!(", {c}"));
    out.push(Sec::Text(get("Day").map_or(taken.clone(), |day| format!("{day} {taken}")) + &clock, false));
    let source = if p.taken.is_some() { "From the photo" } else { "From the file's date" };
    out.push(Sec::Text(get("Time zone").map_or(source.to_string(), |z| format!("{source} · time zone {z}")), true));
    let added = |field: &'static str| super::photos::keep_added_note(&d["details_added"], field).map(|n| Sec::Added(field, n));
    out.extend(added("date"));
    if let Some((lat, lon)) = p.gps {
        out.extend([Sec::Head("Where", "location_on"), Sec::Map(lat, lon)]);
        if let Some(pl) = get("Place") {
            out.push(Sec::Text(pl, false));
        }
        let at = [get("Position"), get("Altitude")].into_iter().flatten().collect::<Vec<_>>();
        out.push(Sec::Text(at.join(" · "), true));
        out.extend(added("place"));
    }
    out.push(Sec::People);
    let cam = [get("Camera"), get("Lens")].into_iter().flatten().collect::<Vec<_>>().join(" · ");
    let exposure = [
        num(&x["aperture"]).map(|a| format!("ƒ/{}", (a * 10.0).round() / 10.0)),
        num(&x["exposure"]).map(shutter),
        x["iso"].as_u64().map(|n| format!("ISO {n}")),
        num(&x["focal"]).map(|f| format!("{} mm", (f * 10.0).round() / 10.0)),
    ]
    .into_iter()
    .flatten()
    .collect::<Vec<_>>()
    .join(" · ");
    if !cam.is_empty() || !exposure.is_empty() {
        out.push(Sec::Head("Camera", "photo_mode"));
        if !cam.is_empty() {
            out.push(Sec::Text(cam, false));
            out.extend(added("camera"));
        }
        if !exposure.is_empty() {
            out.push(Sec::Text(exposure, true));
        }
    }
    out.extend([Sec::Head("File", "image"), Sec::Text(p.name.clone(), false)]);
    let format = p.name.rsplit_once('.').map(|(_, e)| e.to_uppercase()).unwrap_or_default();
    let shape = (p.width > 0).then(|| format!("{} × {} px", p.width, p.height));
    let kind = [(!format.is_empty()).then_some(format), shape, (p.size > 0).then(|| human(p.size))].into_iter().flatten().collect::<Vec<_>>();
    if !kind.is_empty() {
        out.push(Sec::Text(kind.join(" · "), true));
    }
    if let Some(f) = get("Files") {
        out.push(Sec::Text(f, true));
    }
    if let Some(f) = get("Folder") {
        out.push(Sec::Folder(f));
    }
    if !albums.is_empty() {
        out.extend([Sec::Head("Albums", "photo_library"), Sec::Albums]);
    }
    let fields = typed_fields(p, d, people);
    let shown = |keys: &[&str]| -> Vec<Sec> {
        fields
            .iter()
            .filter(|f| keys.contains(&f.0))
            .filter(|f| !f.2.is_empty() || (writable && !matches!(f.0, "subject" | "licence")))
            .map(|f| Sec::Edit(f.0, f.2.clone(), f.3.clone()))
            .collect()
    };
    let ai = ai_tags(d);
    let tags: Vec<String> = d["info"]["labels"].as_array().into_iter().flatten().filter_map(|l| l.as_str()).map(str::to_string).collect();
    if writable || !tags.is_empty() || !ai.is_empty() {
        out.push(Sec::Head("Tags", "label"));
        out.push(Sec::Tags(tags));
        out.extend(added("labels"));
        if !ai.is_empty() {
            out.push(Sec::AiTags(ai));
        }
    }
    let words = shown(&["title", "caption", "subject"]);
    if !words.is_empty() {
        out.push(Sec::Head("Title and description", "description"));
        out.extend(words);
        out.extend(added("title"));
        out.extend(added("caption"));
        if writable {
            out.push(Sec::Note("Title shows under the photo; description is for longer notes."));
        }
    }
    let rights = shown(&["copyright", "artist", "licence"]);
    if !rights.is_empty() {
        out.push(Sec::Head("Rights", "copyright"));
        out.extend(rights);
    }
    if let Some(k) = get("Keywords") {
        out.extend([Sec::Head("Keywords", "search"), Sec::Text(k, false)]);
    }
    if let Some(u) = get("Camera ID") {
        out.extend([Sec::Head("Photo ID", "numbers_123"), Sec::Text(u, false)]);
    }
    if d["details_added"].as_object().is_some_and(|o| !o.is_empty()) {
        out.push(Sec::KeptBox);
    }
    out
}

/// The Info panel's section headings in order (the test hook's `info_sections`).
#[cfg_attr(not(any(target_arch = "wasm32", test)), allow(dead_code))]
pub(super) fn info_heads(secs: &[Sec]) -> Vec<&'static str> {
    secs.iter()
        .filter_map(|s| match s {
            Sec::Head(h, _) => Some(*h),
            Sec::People => Some("People"),
            _ => None,
        })
        .collect()
}

/// The same facts as one labelled list (the test hook's `info_rows`): facts, then typed fields
/// that are set and the AI tags.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub(super) fn info_lines(p: &super::photos::Pic, _albums: &[&super::photos::albums::Card], d: &Json) -> Vec<(&'static str, String)> {
    let mut out = fact_rows(p, d);
    for (field, label, v, _) in typed_fields(p, d, &[]) {
        if !v.is_empty() {
            out.push((label, v));
        }
        if field == "labels" {
            let ai = ai_tags(d);
            if !ai.is_empty() {
                out.push(("AI tags", ai.into_iter().map(|(w, _)| w).collect::<Vec<_>>().join(", ")));
            }
        }
    }
    out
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
    /// Outside the folders my Photos show: the server names nobody there.
    NotInMyPhotos,
    Asking,
    Off,
    /// By an album whose owner shows no names, has named nobody in this picture, or doesn't have it in their People.
    AlbumHidesNames,
    AlbumNamesNobody,
    AlbumKnowsNoNames,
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
    if people.is_empty() && unnamed == 0 { nobody(&v) } else { InfoPeople::Found(people, unnamed) }
}

/// Why the server's answer `v` names nobody. Only the answer for a picture by an album has `names`.
fn nobody(v: &Json) -> InfoPeople {
    match (v["names"].as_bool(), v["on"].as_bool()) {
        (Some(false), _) => InfoPeople::AlbumHidesNames,
        (_, Some(false)) => InfoPeople::Off,
        (Some(true), _) => InfoPeople::AlbumNamesNobody,
        _ if v.get("names").is_some_and(Json::is_null) => InfoPeople::AlbumKnowsNoNames,
        _ => InfoPeople::Found(Vec::new(), 0),
    }
}

/// The quiet line under "People" when there is nothing to link to.
fn people_note(p: &InfoPeople) -> Option<&'static str> {
    match p {
        InfoPeople::OutsideLibrary => None,
        InfoPeople::NotInMyPhotos => Some("Faces are shown only for the folders in your Photos."),
        InfoPeople::Asking => Some("Looking for faces…"),
        InfoPeople::Off => Some("Face recognition is off."),
        InfoPeople::AlbumHidesNames => Some("This album doesn't show people's names."),
        InfoPeople::AlbumNamesNobody => Some("The album's owner has named nobody in this picture."),
        InfoPeople::AlbumKnowsNoNames => Some("No names are known for this picture."),
        InfoPeople::Found(v, 0) if v.is_empty() => Some("No faces found"),
        InfoPeople::Found(..) => None,
    }
}

/// "1 unnamed face", "3 unnamed faces".
fn unnamed_label(n: u64) -> String {
    format!("{n} unnamed face{}", if n == 1 { "" } else { "s" })
}

/// The faces' size in the Info panel's People section.
const FACE_D: f32 = 36.0;

/// The width of one face and its name in the People section.
const FACE_CELL: f32 = 56.0;

/// Below this window width Info opens below the picture as a sheet (card-info option A at 640).
const SHEET_BELOW: f32 = 800.0;

/// Where the Info sheet starts in viewer `rect` on a narrow window (None: a side panel). The picture
/// keeps the top 40 % under the bar.
pub(super) fn info_sheet_top(rect: Rect) -> Option<f32> {
    let top = rect.top() + house::VIEW_BAR_HEIGHT;
    (rect.width() < SHEET_BELOW).then(|| top + (rect.bottom() - top) * 0.4)
}

/// The viewer bar's buttons left to right (card-info option A): Edit | Info | Share | download |
/// star | ⋮ | bin, with RAW/JPEG first for a RAW pair. `guest`: in an album shared with me (looking
/// only); `menu`: ⋮ has rows; `share`: the web app (the desktop app has no server sharing).
pub(super) fn bar_keys(guest: Option<bool>, menu: bool, raw: bool, share: bool) -> Vec<&'static str> {
    let mine = guest.is_none();
    let mut v = vec![];
    if raw {
        v.push("raw");
    }
    if mine {
        v.push("edit");
    }
    v.push("info");
    if mine && share {
        v.push("share");
    }
    if mine {
        v.extend(["download", "star"]);
    }
    if menu {
        v.push("more");
    }
    if mine {
        v.push("bin");
    }
    v
}

/// A bar button's width: 40 px, the Edit and Share pills wider while they say their word.
fn bar_key_width(key: &str, words: bool) -> f32 {
    match key {
        "edit" => sui::view_bar_pill_width(88.0, words),
        "share" => sui::view_bar_pill_width(100.0, words),
        "raw" => 56.0,
        _ => starbase_design::current::size::VIEW_BAR_BTN,
    }
}

/// Where each of `keys` goes on bar `bar`: right-aligned, 8 px apart, centred on the bar.
pub(super) fn bar_slots(bar: Rect, keys: &[&'static str], words: bool) -> Vec<(&'static str, Rect)> {
    let h = starbase_design::current::size::VIEW_BAR_BTN;
    let mut x = bar.right() - house::L;
    let mut out: Vec<(&'static str, Rect)> = keys
        .iter()
        .rev()
        .map(|k| {
            let w = bar_key_width(k, words);
            let r = Rect::from_min_size(pos2(x - w, bar.center().y - h / 2.0), vec2(w, h));
            x -= w + starbase_design::current::size::VIEW_BAR_GAP;
            (*k, r)
        })
        .collect();
    out.reverse();
    out
}

/// The back arrow's place on the bar: its left end.
pub(super) fn bar_back(bar: Rect) -> Rect {
    let h = starbase_design::current::size::VIEW_BAR_BTN;
    Rect::from_min_size(pos2(bar.left() + house::L, bar.center().y - h / 2.0), vec2(h, h))
}

/// Below this bar width the Edit and Share pills show their icon only.
const BAR_WORDS_MIN: f32 = 960.0;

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
    /// The small map: its full rect, the part of the scroll body showing it, and the place.
    map: Option<(Rect, Rect, f64, f64)>,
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

/// The "Suggested by AI" tags under the picture's own tags: each a chip with a dashed-looking
/// outline (so it reads apart from the people's own tags); for someone who may edit the picture,
/// ✓ (keep: it becomes one of the picture's tags) and ✕ (wrong: gone for everyone) inside the chip.
/// Targets: `viewer:info:ai-tags` (the row), `viewer:info:ai-tag:N`, `viewer:info:ai-keep:N`,
/// `viewer:info:ai-remove:N`.
fn ai_tags_row(c: &mut egui::Ui, ctx: &egui::Context, tags: &[(String, f64)], writable: bool, out: &mut Option<(String, bool)>) {
    let top = c.cursor().top();
    c.add_space(house::S);
    let note = if writable { "Suggested by AI: tick to keep, cross if wrong" } else { "Suggested by AI" };
    sui::info_note(c, note);
    c.add_space(house::XS);
    c.horizontal_wrapped(|row| {
        row.spacing_mut().item_spacing = vec2(house::XS, house::XS);
        for (n, (word, score)) in tags.iter().enumerate() {
            // A chip never wraps inside itself: when it will not fit the rest of the row it starts the next one.
            let word_w = row.painter().layout_no_wrap(word.clone(), egui::FontId::proportional(house::NOTE), house::VIEW_BAR_TEXT).size().x;
            let chip_w = 2.0 * house::S + 14.0 + house::XS + word_w + if writable { 2.0 * (house::XS + 24.0) } else { 0.0 } + 2.0;
            if row.available_width() < chip_w {
                row.end_row();
            }
            let r = egui::Frame::new()
                .stroke(egui::Stroke::new(1.0, house::VIEW_BAR_DIM))
                .corner_radius(egui::CornerRadius::same(house::BUTTON_RADIUS))
                .inner_margin(egui::Margin::symmetric(house::S as i8, 2))
                .show(row, |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = house::XS;
                        if let Some(img) = crate::icons::icon_in("photo_filter", house::VIEW_BAR_LINK) {
                            ui.add(img.fit_to_exact_size(vec2(14.0, 14.0)));
                        }
                        ui.add(egui::Label::new(RichText::new(word).size(house::NOTE).color(house::VIEW_BAR_TEXT)).extend());
                        if writable {
                            for (icon, keep, tip) in [
                                ("check", true, format!("Keep \"{word}\": add it to this picture's tags")),
                                ("close", false, format!("\"{word}\" is wrong: remove it (for everyone)")),
                            ] {
                                let (b, r) = ui.allocate_exact_size(vec2(24.0, 24.0), Sense::click());
                                let r = r.on_hover_text(tip);
                                if r.hovered() {
                                    ui.painter().circle_filled(b.center(), 12.0, house::VIEW_BAR_FIELD);
                                }
                                if let Some(img) = crate::icons::icon_in(icon, house::VIEW_BAR_TEXT) {
                                    img.paint_at(ui, Rect::from_center_size(b.center(), vec2(16.0, 16.0)));
                                }
                                house::target(ctx, &format!("viewer:info:ai-{}:{n}", if keep { "keep" } else { "remove" }), b);
                                if r.clicked() {
                                    *out = Some((word.clone(), keep));
                                }
                            }
                        }
                    })
                })
                .response;
            let tip = if *score > 0.0 { format!("Suggested by AI ({:.0}% sure)", score * 100.0) } else { "Suggested by AI".to_string() };
            let r = r.on_hover_text(tip);
            house::target(ctx, &format!("viewer:info:ai-tag:{n}"), r.rect);
        }
    });
    house::target(ctx, "viewer:info:ai-tags", Rect::from_min_max(pos2(c.max_rect().left(), top), pos2(c.max_rect().right(), c.cursor().top())));
}

/// A section heading in the Info panel: its icon, then the name.
fn info_heading(c: &mut egui::Ui, heading: &str, icon: &str) -> egui::Response {
    sui::info_heading(c, heading, &painter_for(icon))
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

/// What the page calls the words typed in the Info panel.
const DETAILS: &str = "a photo's details";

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
    edit: &mut Option<(String, Draft)>,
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
            Sec::Edit(f, v, _) => Some((*f, v.clone())),
            _ => None,
        })
        .collect();
    egui::ScrollArea::vertical().auto_shrink([false, true]).show(c, |c| {
        let mut first_edit = true;
        for sec in secs {
            match sec {
                Sec::Head(h, icon) => {
                    first_edit = true;
                    let r = info_heading(c, h, icon);
                    house::target(&ctx, &format!("viewer:info:section:{h}"), r.rect);
                }
                Sec::Added(field, t) => {
                    let r = c.add(egui::Label::new(RichText::new(t).size(house::NOTE).color(house::GREEN)).wrap());
                    house::target(&ctx, &format!("viewer:info:added:{field}"), r.rect);
                    c.add_space(2.0);
                }
                Sec::KeptBox => {
                    c.add_space(house::M);
                    let r = egui::Frame::new()
                        .fill(house::VIEW_BAR_ON)
                        .stroke(egui::Stroke::new(1.0, house::VIEW_BAR_DIM.gamma_multiply(0.5)))
                        .corner_radius(house::PANEL_RADIUS)
                        .inner_margin(house::M)
                        .show(c, |c| {
                            c.set_width(c.available_width());
                            c.add(
                                egui::Label::new(
                                    RichText::new("Details added when you kept this copy").size(house::BODY).color(house::VIEW_BAR_TEXT),
                                )
                                .wrap(),
                            );
                            c.add(
                                egui::Label::new(
                                    RichText::new("Saved next to the picture; the file itself is unchanged.")
                                        .size(house::NOTE)
                                        .color(house::VIEW_BAR_DIM),
                                )
                                .wrap(),
                            );
                        });
                    house::target(&ctx, "viewer:info:keptbox", r.response.rect);
                }
                Sec::Note(t) => {
                    c.add(egui::Label::new(RichText::new(t).size(house::NOTE).color(house::VIEW_BAR_DIM)).wrap());
                }
                Sec::Text(t, dim) => {
                    if dim {
                        c.add(sui::copyable(RichText::new(t).size(house::NOTE).color(house::VIEW_BAR_DIM)).wrap());
                    } else {
                        c.add(sui::copyable(RichText::new(t).size(house::BODY).color(house::VIEW_BAR_TEXT)).wrap());
                    }
                    c.add_space(2.0);
                }
                Sec::Folder(path) => {
                    // The folder's own name as a link (opens it in Photos' folder view), the server
                    // folders above it on a grey line so two folders of the same name differ.
                    c.add_space(house::S);
                    sui::info_note(c, "In folder");
                    c.add_space(house::XS);
                    let (name, above) = folder_label(&path);
                    let r = c.horizontal(|h| {
                        h.spacing_mut().item_spacing.x = house::XS;
                        if let Some(img) = crate::icons::icon_in("folder", house::VIEW_BAR_LINK) {
                            h.add(img.fit_to_exact_size(vec2(house::BODY + 2.0, house::BODY + 2.0)));
                        }
                        h.add(egui::Label::new(RichText::new(&name).size(house::BODY).color(house::VIEW_BAR_LINK)).sense(Sense::click()))
                    });
                    let r = sui::link_hover(c, r.inner.on_hover_text("Open this folder in Photos"), &name);
                    house::target(&ctx, "viewer:info:folder", r.rect);
                    if r.clicked() {
                        folder = Some(path.clone());
                    }
                    if !above.is_empty() {
                        sui::info_note(c, &above);
                    }
                }
                Sec::Albums => {
                    c.horizontal_wrapped(|w| {
                        w.spacing_mut().item_spacing = vec2(house::S, house::XS);
                        for (n, a) in albums.iter().enumerate() {
                            let r = sui::info_link(w, &a.name);
                            house::target(&ctx, &format!("viewer:info:album:{n}"), r.rect);
                            if r.clicked() {
                                go = Some((*a).clone());
                            }
                        }
                    });
                }
                Sec::Map(lat, lon) => {
                    let (r, _) = c.allocate_exact_size(vec2(c.available_width(), 120.0), Sense::hover());
                    // The scroll body's visible part: the map (and its pin) must not paint outside it.
                    map = Some((r, c.clip_rect(), lat, lon));
                    c.add_space(house::S);
                }
                Sec::Edit(field, value, ph) => {
                    if !first_edit {
                        c.add_space(house::S);
                    }
                    first_edit = false;
                    if writable {
                        // Always the shared boxed field (dark colours), so leaving it does not
                        // change the panel's height: the click that ends typing lands where it
                        // was aimed (a shorter panel used to slide the folder link under it).
                        let look = sui::Look::DARK;
                        let editing = edit.as_ref().is_some_and(|e| e.0 == field);
                        let mut shown = Draft::from_saved(DETAILS, value.as_str());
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
                            let typed = edit.take().map(|e| e.1.text().to_string()).unwrap_or_default();
                            if !ctx.input(|i| i.key_pressed(egui::Key::Escape)) && typed.trim() != value.trim() {
                                save = Some((field.to_string(), typed));
                            }
                        } else if !editing && (r.has_focus() || r.changed()) {
                            // Another field still holds typed text: keep it (clicking away saves, like Tab).
                            if let Some((f, typed)) = edit.take().map(|e| (e.0, e.1.text().to_string()))
                                && let Some((_, was)) = saved.iter().find(|s| s.0 == f)
                                && typed.trim() != was.trim()
                            {
                                save = Some((f, typed));
                            }
                            *edit = Some((field.to_string(), shown));
                        }
                    } else {
                        let (shown, colour) = if value.is_empty() { (ph, house::VIEW_BAR_DIM) } else { (value.clone(), house::VIEW_BAR_TEXT) };
                        let r = c.add(sui::copyable(RichText::new(shown).size(house::BODY).color(colour)).wrap());
                        house::target(&ctx, &format!("viewer:info:edit:{field}"), r.rect);
                    }
                }
                Sec::AiTags(tags) => ai_tags_row(c, &ctx, &tags, writable, &mut ai),
                Sec::Tags(tags) => {
                    // Option A: each tag a chip (× takes it off), then "+ Add tag", which turns into a
                    // box for one new tag; Enter or clicking away adds it, Esc drops it.
                    let adding = writable && edit.as_ref().is_some_and(|e| e.0 == "tag");
                    let joined = |t: &[&String]| t.iter().map(|s| s.as_str()).collect::<Vec<_>>().join(", ");
                    c.horizontal_wrapped(|row| {
                        row.spacing_mut().item_spacing = vec2(house::XS, house::XS);
                        for (n, t) in tags.iter().enumerate() {
                            let (chip, x) = sui::info_chip(row, t, writable);
                            house::target(&ctx, &format!("viewer:info:tag:{n}"), chip.rect);
                            if let Some(x) = x {
                                house::target(&ctx, &format!("viewer:info:tag-remove:{n}"), x.rect);
                                if x.clicked() {
                                    save = Some(("labels".into(), joined(&tags.iter().filter(|o| *o != t).collect::<Vec<_>>())));
                                }
                            }
                        }
                        if writable && !adding {
                            let r = sui::info_add_pill(row, &painter_for("add"), "Add tag").on_hover_text("Add a tag to this picture");
                            house::target(&ctx, "viewer:info:add-tag", r.rect);
                            if r.clicked() {
                                *edit = Some(("tag".into(), Draft::empty(DETAILS)));
                            }
                        }
                    });
                    if adding && let Some(e) = edit.as_mut() {
                        c.add_space(house::XS);
                        let r = sui::text_field(c, &sui::Look::DARK, "info_field:tag", &mut e.1, "New tag");
                        house::target(&ctx, "viewer:info:field:tag", r.rect);
                        if r.lost_focus() {
                            let typed = edit.take().map(|e| e.1.text().to_string()).unwrap_or_default();
                            if !ctx.input(|i| i.key_pressed(egui::Key::Escape)) && !typed.trim().is_empty() {
                                let mut all: Vec<&String> = tags.iter().collect();
                                all.push(&typed);
                                save = Some(("labels".into(), joined(&all)));
                            }
                        } else if !r.has_focus() {
                            r.request_focus();
                        }
                    }
                }
                Sec::People => {
                    if matches!(people, InfoPeople::OutsideLibrary) {
                        continue;
                    }
                    // Each named person (round face, name under it: opens their page), then the
                    // unnamed faces as "+N  Name them".
                    let top = c.cursor().top();
                    let r = info_heading(c, "People", "group");
                    house::target(&ctx, "viewer:info:section:People", r.rect);
                    if let Some(note) = people_note(people) {
                        sui::info_note(c, note);
                    }
                    if let InfoPeople::Found(named, unnamed) = people {
                        c.horizontal_wrapped(|row| {
                            row.spacing_mut().item_spacing = vec2(house::S, house::S);
                            for (n, (card, tex)) in named.iter().enumerate() {
                                let (cell, r) = row.allocate_exact_size(vec2(FACE_CELL, FACE_D + 18.0), Sense::click());
                                let r = r.on_hover_text(&card.name);
                                let face = Rect::from_center_size(pos2(cell.center().x, cell.top() + FACE_D / 2.0), vec2(FACE_D, FACE_D));
                                match tex {
                                    Some(t) => {
                                        egui::Image::new((t.id(), face.size())).corner_radius(FACE_D / 2.0).paint_at(row, face);
                                    }
                                    None => {
                                        row.painter().circle_filled(face.center(), FACE_D / 2.0, house::VIEW_BAR_FIELD);
                                    }
                                }
                                let name = row.painter().layout(
                                    card.name.clone(),
                                    egui::FontId::proportional(house::NOTE),
                                    if r.hovered() { house::VIEW_BAR_LINK } else { house::VIEW_BAR_TEXT },
                                    FACE_CELL,
                                );
                                let at = pos2(cell.center().x - name.size().x.min(FACE_CELL) / 2.0, face.bottom() + 2.0);
                                row.painter().with_clip_rect(cell).galley(at, name, house::VIEW_BAR_TEXT);
                                house::target(&ctx, &format!("photos:info-person:{n}"), cell);
                                if r.clicked() {
                                    who = Some(Some(card.clone()));
                                }
                            }
                            if *unnamed > 0 {
                                let (cell, r) = row.allocate_exact_size(vec2(FACE_CELL, FACE_D + 18.0), Sense::click());
                                let r = r.on_hover_text(unnamed_label(*unnamed));
                                let face = Rect::from_center_size(pos2(cell.center().x, cell.top() + FACE_D / 2.0), vec2(FACE_D, FACE_D));
                                let p = row.painter();
                                p.circle_stroke(face.center(), FACE_D / 2.0 - 0.5, egui::Stroke::new(1.0, house::VIEW_BAR_DIM));
                                p.text(
                                    face.center(),
                                    egui::Align2::CENTER_CENTER,
                                    format!("+{unnamed}"),
                                    egui::FontId::proportional(house::NOTE),
                                    house::VIEW_BAR_TEXT,
                                );
                                p.text(
                                    pos2(cell.center().x, face.bottom() + 2.0),
                                    egui::Align2::CENTER_TOP,
                                    "Name them",
                                    egui::FontId::proportional(house::NOTE),
                                    house::VIEW_BAR_LINK,
                                );
                                house::target(&ctx, "photos:info-people-unnamed", cell);
                                if r.clicked() {
                                    who = Some(None);
                                }
                            }
                        });
                    }
                    house::target(
                        &ctx,
                        "photos:info-people",
                        Rect::from_min_max(pos2(c.max_rect().left(), top), pos2(c.max_rect().right(), c.cursor().top())),
                    );
                }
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
    #[test]
    fn lens_line_does_not_repeat_focal_length_and_aperture() {
        assert_eq!(super::lens_name("iPhone 15 back camera 4.38mm f/1.73"), "iPhone 15 back camera");
        assert_eq!(super::lens_name("EF24-70mm f/2.8L II USM"), "EF24-70mm f/2.8L II USM");
        assert_eq!(super::lens_name("Sigma 35mm F1.4 DG 4.4mm \u{192}/1.7"), "Sigma F1.4 DG");
    }
    #[test]
    fn small_pictures_stay_at_100_and_big_ones_shrink() {
        use egui::vec2;
        assert_eq!(super::fit_scale(vec2(1000.0, 800.0), vec2(200.0, 100.0)), 1.0);
        assert_eq!(super::fit_scale(vec2(1000.0, 800.0), vec2(2000.0, 400.0)), 0.5);
    }

    /// The header's Slideshow starts the slideshow with its strip showing, as the viewer's ⋮
    /// row does (card 170 verify fault A: it opened the viewer with `show` false).
    #[test]
    fn start_show_shows_the_strip_and_plays() {
        let mut v = super::Viewer::new(0, 3);
        v.start_show(1.0);
        assert!(v.show && v.playing);
    }

    use super::*;
    use starbase_design::half_written::half_written;

    #[test]
    fn info_sections_in_order_with_exif_and_typed_fields() {
        let mut p = super::super::photos::Pic { name: "IMG_2041.jpg".into(), ..Default::default() };
        // Nothing known and not writable: only When and File (empty sections hidden).
        assert_eq!(info_heads(&info_sections(&p, &[], &json!({}), &[])), ["When", "People", "File"]);
        // Writable: the typed sections show their empty boxes (Subject and Licence only once set).
        let w = json!({"writable": true});
        assert_eq!(info_heads(&info_sections(&p, &[], &w, &[])), ["When", "People", "File", "Tags", "Title and description", "Rights"]);
        p.width = 4032;
        p.height = 3024;
        p.size = 3_100_000;
        p.taken = Some("2024-07-14T19:05:33".into());
        p.gps = Some((38.72, -9.14));
        p.place = Some("Lisbon, Portugal".into());
        let d = json!({"writable": true, "folder": "ann/Trip", "exif": {"make": "Google", "model": "Pixel 8", "iso": 640, "exposure": 0.0833, "lens": "Main", "focal": 6.9, "aperture": 1.8, "focal35": 26, "zone": "+01:00", "alt": 12.4, "unique_id": "U1"}, "info": {"title": "Bay", "labels": ["sea"]}, "keywords": ["Trip", "sea"], "ai_tags": [{"word": "boat", "score": 0.8}]});
        let s = info_sections(&p, &[], &d, &["Ann".into()]);
        assert_eq!(info_heads(&s), ["When", "Where", "People", "Camera", "File", "Tags", "Title and description", "Rights", "Keywords", "Photo ID"]);
        let text = |s: &[Sec]| s.iter().filter_map(|x| if let Sec::Text(t, _) = x { Some(t.clone()) } else { None }).collect::<Vec<_>>();
        let t = text(&s);
        for want in [
            "Sunday 14 July 2024, 19:05",
            "From the photo · time zone UTC+01:00",
            "Lisbon, Portugal",
            "38.7200, -9.1400 · 12 m",
            "Google Pixel 8 · Main",
            "ƒ/1.8 · 1/12 s · ISO 640 · 6.9 mm",
            "IMG_2041.jpg",
            "JPG · 4032 × 3024 px · 3.1 MB",
        ] {
            assert!(t.iter().any(|x| x == want), "{want} missing from {t:?}");
        }
        // The map sits right under Where; the folder under File; the AI tags under Tags.
        let at = |f: &dyn Fn(&Sec) -> bool| s.iter().position(f).unwrap();
        assert_eq!(at(&|x| matches!(x, Sec::Map(..))), at(&|x| x == &Sec::Head("Where", "location_on")) + 1);
        assert!(at(&|x| matches!(x, Sec::Folder(f) if f == "ann/Trip")) < at(&|x| x == &Sec::Head("Tags", "label")));
        assert_eq!(at(&|x| matches!(x, Sec::AiTags(..))), at(&|x| matches!(x, Sec::Tags(t) if t == &["sea"])) + 1);
        let edits = s.iter().filter_map(|x| if let Sec::Edit(f, ..) = x { Some(*f) } else { None }).collect::<Vec<_>>();
        assert_eq!(edits, ["title", "caption", "copyright", "artist"]);
        let rows = info_lines(&p, &[], &d);
        let get = |k: &str| rows.iter().find(|r| r.0 == k).map(|r| r.1.clone()).unwrap_or_default();
        assert_eq!((get("Title"), get("Day"), get("Time zone")), ("Bay".into(), "Sunday".into(), "UTC+01:00".into()));
        assert_eq!((get("Exposure"), get("Optics")), ("ISO 640, 1/12 s".into(), "6.9 mm, ƒ/1.8, 26 mm (35 mm equiv.)".into()));
        assert_eq!((get("Position"), get("Altitude"), get("Size")), ("38.7200, -9.1400".into(), "12 m".into(), "JPG, 4032 × 3024 px, 3.1 MB".into()));
        assert_eq!((get("Keywords"), get("AI tags"), get("Tags")), ("Lisbon · Portugal · Trip · sea".into(), "boat".into(), "sea".into()));
        assert!(s.iter().any(|x| matches!(x, Sec::Edit("title", v, _) if v == "Bay")));
        // No year in the empty title's hint (it read like part of the instruction).
        assert!(info_sections(&p, &[], &w, &[]).iter().any(|x| matches!(x, Sec::Edit("title", _, h) if h == "Add a title")));
        assert!(info_sections(&p, &[], &w, &[]).iter().any(|x| matches!(x, Sec::Edit("caption", _, h) if h == "Add a description")));
        // A set Subject shows (in Title and description) even though empty ones don't.
        let sub = json!({"writable": true, "info": {"subject": "Sea"}});
        assert!(info_sections(&p, &[], &sub, &[]).iter().any(|x| matches!(x, Sec::Edit("subject", v, _) if v == "Sea")));
        assert_eq!(info_with(&d, "labels", "sea, , boats ")["labels"], json!(["sea", "boats"]));
    }

    #[test]
    fn the_bar_keeps_a_fixed_pitch_and_fits_at_1280_and_640() {
        for (w, words) in [(1280.0, true), (640.0, false)] {
            let bar = Rect::from_min_size(pos2(0.0, 0.0), vec2(w, house::VIEW_BAR_HEIGHT));
            let keys = bar_keys(None, true, false, true);
            assert_eq!(keys, ["edit", "info", "share", "download", "star", "more", "bin"]);
            let slots = bar_slots(bar, &keys, w >= BAR_WORDS_MIN);
            assert_eq!(w >= BAR_WORDS_MIN, words);
            let back = bar_back(bar);
            assert!(back.left() >= bar.left() && slots[0].1.left() - back.right() > 120.0, "{w}: room for the name");
            for (k, r) in &slots {
                assert!(bar.contains_rect(*r), "{w}: {k} off the bar");
                assert_eq!(r.height(), 40.0);
                if !words || !matches!(*k, "edit" | "share") {
                    assert_eq!(r.width(), 40.0, "{w}: {k} is a 40 px button");
                }
            }
            for p in slots.windows(2) {
                assert_eq!(p[1].1.left() - p[0].1.right(), 8.0, "{w}: 8 px between {} and {}", p[0].0, p[1].0);
            }
            assert_eq!(slots.last().unwrap().1.right(), w - house::L);
        }
        // A shared album: looking only (Info, and ⋮ when it has rows); no bin, edit or star.
        assert_eq!(bar_keys(Some(false), true, false, true), ["info", "more"]);
        assert_eq!(bar_keys(None, true, true, false), ["raw", "edit", "info", "download", "star", "more", "bin"]);
    }

    #[test]
    fn info_opens_below_the_picture_on_a_narrow_window() {
        let r = |w: f32| Rect::from_min_size(pos2(0.0, 0.0), vec2(w, 720.0));
        assert_eq!(info_sheet_top(r(1280.0)), None);
        let top = info_sheet_top(r(640.0)).unwrap();
        assert!(top > house::VIEW_BAR_HEIGHT + 200.0 && top < 400.0, "{top}");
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
        let d = json!({"writable": true, "exif": {"model": "X", "lens": "L"}, "ai_tags": [{"word": "sky", "score": 0.9}], "keywords": ["k"]});
        let mut seen: Vec<&str> = vec!["group"];
        assert!(crate::icons::icon("group").is_some(), "People icon missing");
        for x in info_sections(&p, &[], &d, &[]) {
            let Sec::Head(_, icon) = x else { continue };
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
        let at = |h: &str| s.iter().position(|x| matches!((x, h), (Sec::Tags(_), "Tags") | (Sec::AiTags(_), "AI tags")));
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
        let says = |v: Json| people_note(&nobody(&v)).unwrap();
        assert_eq!(says(json!({"on": true, "people": [], "unnamed": 0})), "No faces found");
        assert_eq!(says(json!({"on": false, "people": [], "unnamed": 0})), "Face recognition is off.");
        assert_eq!(says(json!({"on": true, "names": false})), "This album doesn't show people's names.");
        assert_eq!(says(json!({"on": false, "names": false})), "This album doesn't show people's names.");
        assert_eq!(says(json!({"on": true, "names": true})), "The album's owner has named nobody in this picture.");
        assert_eq!(says(json!({"on": true, "names": null})), "No names are known for this picture.");
        assert_eq!(says(json!({"on": false, "names": true})), "Face recognition is off.");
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
        assert_eq!(keys(more_rows(None, true, true)), "slideshow rotate-left rotate-right add-to-album show-in-folder remove-from-album open-with");
        assert_eq!(keys(more_rows(None, false, false)), "slideshow rotate-left rotate-right open-with", "Drive: no albums");
        assert_eq!(keys(more_rows(None, true, false)), "slideshow rotate-left rotate-right add-to-album show-in-folder open-with");
        // A shared album: looking only, and Remove for Editors; never the bin.
        assert_eq!(keys(more_rows(Some(false), true, true)), "slideshow");
        assert_eq!(keys(more_rows(Some(true), true, true)), "slideshow remove-from-album");
        // Every row with a key says which.
        for (m, _, label, keys) in more_rows(None, true, true) {
            assert!(matches!(m, More::OpenWith | More::ShowInFolder) || !keys.is_empty(), "{label} has no shortcut");
        }
        // Move to bin has its own button on the bar (card-info option A), never in ⋮.
        assert!(bar_keys(None, true, false, true).ends_with(&["more", "bin"]));
        assert!(!bar_keys(Some(true), true, false, true).contains(&"bin"));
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
        edit: Option<(String, Draft)>,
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

    /// Kittest: the drawn panel (320 px side panel at 1280, the 640 px sheet) shows option A's
    /// sections top to bottom, every one inside the panel's width.
    #[test]
    fn the_drawn_info_panel_follows_option_a() {
        for width in [320.0, 640.0] {
            let mut h = egui_kittest::Harness::builder().with_size(vec2(width, 2400.0)).build_ui_state(
                move |ui, st: &mut std::collections::HashMap<String, Rect>| {
                ui.ctx().set_visuals(egui::Visuals::dark());
                let mut p = super::super::photos::Pic { id: "p1".into(), name: "IMG_1.jpg".into(), width: 40, height: 30, size: 5000, ..Default::default() };
                p.taken = Some("2024-12-20T14:32:00".into());
                p.gps = Some((54.6, -3.13));
                let d = json!({"writable": true, "folder": "ann/Trip", "exif": {"model": "Pixel 8", "iso": 100, "copyright": "Ann"}, "ai_tags": [{"word": "cat", "score": 0.9}]});
                let people = InfoPeople::Found(vec![], 2);
                let mut edit = None;
                house::view_bar_style(ui);
                ui.spacing_mut().item_spacing = vec2(house::S, 0.0);
                info_panel(ui, &p, &[], false, &people, &d, &[], &mut edit);
                // Rects are only readable in the pass that drew them: keep them for after the run.
                for (k, _) in ui.ctx().data(|d| d.get_temp::<house::Targets>(egui::Id::NULL)).map(|t| t.0).unwrap_or_default() {
                    if let Some(r) = house::target_rect(ui.ctx(), &k) {
                        st.insert(k, r);
                    }
                }
            },
                std::collections::HashMap::new(),
            );
            h.run();
            let rects = h.state().clone();
            let mut last = f32::MIN;
            for sec in ["When", "Where", "People", "Camera", "File", "Tags", "Title and description", "Rights"] {
                let r = rects.get(&format!("viewer:info:section:{sec}")).copied().unwrap_or_else(|| panic!("{width}: {sec} not drawn"));
                assert!(r.top() > last, "{width}: {sec} out of order");
                assert!(r.right() <= width + 0.5, "{width}: {sec} clipped");
                last = r.top();
            }
            for t in [
                "viewer:info:add-tag",
                "photos:info-people-unnamed",
                "viewer:info:ai-keep:0",
                "viewer:info:ai-remove:0",
                "viewer:info:folder",
                "viewer:info:field:copyright",
            ] {
                let r = rects.get(t).copied().unwrap_or_else(|| panic!("{width}: {t} not drawn"));
                assert!(r.right() <= width + 0.5, "{width}: {t} clipped");
            }
        }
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
        let edit = h.state().edit.as_ref().map(|e| (e.0.as_str(), e.1.text()));
        assert_eq!((edit, half_written()), (Some(("title", "Bay")), Some(DETAILS)), "typing goes into the Title box");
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
            assert!(h.state().edit.is_none() && half_written().is_none(), "{width}");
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
            assert!(h.state().edit.is_none() && half_written().is_none(), "{width}");
            assert!(!h.state().closed, "{width}: the first Escape only cancels the edit, Info stays open");
            h.key_press(egui::Key::Escape);
            h.run();
            assert!(h.state().closed, "{width}: the second Escape closes Info");
        }
    }

    /// Card 287: a viewer over one picture of `media`, run for a few frames, with Space pressed.
    /// Returns the harness (its state is the Photos mode) and how often the film was asked to
    /// play/pause.
    fn space_on(media: &str) -> (egui_kittest::Harness<'static, (PhotoMode, Backend)>, u32) {
        use egui_kittest::kittest::Queryable as _;
        let mut pm = PhotoMode::default();
        pm.pics.push(super::super::photos::Pic { id: "p1".into(), name: "one".into(), media: media.into(), ..Default::default() });
        pm.viewer = Some(Viewer::new(0, 1));
        let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(1280.0, 800.0)).build_ui_state(
            |u, (pm, store): &mut (PhotoMode, Backend)| {
                ui(pm, &u.ctx().clone(), store);
            },
            (pm, Backend::default()),
        );
        h.run_steps(3);
        let before = super::super::video::toggles();
        h.key_press(egui::Key::Space);
        h.run_steps(3);
        let n = super::super::video::toggles() - before;
        (h, n)
    }

    /// Done when 1 (card 287): a film is open and Space plays/pauses it; no slideshow strip.
    #[test]
    fn kittest_card287_space_on_a_video_toggles_the_film_not_the_slideshow() {
        let (h, toggled) = space_on("video/mp4");
        assert_eq!(toggled, 1, "Space should play/pause the film once");
        use egui_kittest::kittest::Queryable as _;
        let v = h.state().0.viewer.as_ref().expect("viewer still open");
        assert!(!v.show && !v.playing, "no slideshow for a film");
        assert!(h.query_by_label("End slideshow (Esc)").is_none(), "the slideshow strip must not show");
    }

    /// Done when 2 (card 287): a still photo keeps Space = slideshow.
    #[test]
    fn kittest_card287_space_on_a_photo_starts_the_slideshow() {
        let (h, toggled) = space_on("image/jpeg");
        assert_eq!(toggled, 0, "a photo has no film to toggle");
        use egui_kittest::kittest::Queryable as _;
        let v = h.state().0.viewer.as_ref().expect("viewer still open");
        assert!(v.show && v.playing, "the slideshow starts");
        assert!(h.query_by_label("End slideshow (Esc)").is_some(), "its strip shows");
    }

    /// Card 327: a grid of four pictures with the viewer over it, drawn as Home draws them (the
    /// page first, the viewer on top). Picture 1 is opened by a real click on its tile.
    fn opened_by_click() -> egui_kittest::Harness<'static, (PhotoMode, Backend)> {
        let mut pm = PhotoMode::default();
        pm.drive_viewer = true;
        pm.pics = (0..4)
            .map(|i| super::super::photos::Pic {
                id: format!("p{i}"),
                name: format!("IMG_{i}.jpg"),
                media: "image/jpeg".into(),
                width: 300,
                height: 200,
                ..Default::default()
            })
            .collect();
        let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(1280.0, 800.0)).build_ui_state(
            |u, (pm, store): &mut (PhotoMode, Backend)| {
                pm.grid(u, store);
                ui(pm, &u.ctx().clone(), store);
            },
            (pm, Backend::default()),
        );
        h.run_steps(3);
        let c = &house::targets(&h.ctx)["photos:tile:1"];
        let at = egui::pos2(c[0].as_f64().expect("tile 1 is drawn") as f32, c[1].as_f64().expect("tile 1 is drawn") as f32);
        h.event(egui::Event::PointerMoved(at));
        h.run_steps(2);
        for pressed in [true, false] {
            h.event(egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Modifiers::NONE });
            h.run_steps(2);
        }
        assert_eq!(h.state().0.viewer.as_ref().map(|v| v.index()), Some(1), "the click opened picture 1 in the viewer");
        h
    }

    /// Done when (card 327): a picture opened by clicking its tile, Right shows the next one and
    /// Left the one before, going round at the ends (James: "the left and right arrow keys should
    /// cycle through the images").
    #[test]
    fn kittest_card327_arrows_step_after_a_click_on_a_tile() {
        let mut h = opened_by_click();
        h.key_press(egui::Key::ArrowRight);
        h.run_steps(2);
        assert_eq!(h.state().0.viewer.as_ref().map(|v| v.index()), Some(2), "Right shows the next picture");
        h.key_press(egui::Key::ArrowLeft);
        h.run_steps(2);
        h.key_press(egui::Key::ArrowLeft);
        h.run_steps(2);
        assert_eq!(h.state().0.viewer.as_ref().map(|v| v.index()), Some(0), "Left twice goes back two");
        h.key_press(egui::Key::ArrowLeft);
        h.run_steps(2);
        assert_eq!(h.state().0.viewer.as_ref().map(|v| v.index()), Some(3), "Left at the first goes round to the last");
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
#[path = "viewer_pointer_tests.rs"]
mod pointer_tests;
#[cfg(test)]
#[path = "viewer_order_tests.rs"]
mod viewer_order_tests;
