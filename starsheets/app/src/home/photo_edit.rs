//! The photo editor (Photos job 3; the shared contract's §4), over the viewer in viewer.rs.
//!
//! - Opened from the viewer ("Edit", or E). One right-hand panel, as in Google Photos: **Crop**
//!   (aspect presets, rotate, flip, straighten, handles on the picture), **Adjust** (eight
//!   sliders; a double click puts one back), **Filters** (six looks and how strong).
//! - Non-destructive: Save writes the edits beside the picture (`PUT api/photos/edits/ID` with
//!   `If-Match`, the server keeps them in an XMP sidecar); the file itself never changes. "Save a
//!   copy…" makes a new, edited file (`POST api/photos/export/ID`).
//! - The live preview is the picture at 1024 px through `starbase-photo-edit`'s `render`
//!   (crates/photo-edit). It is
//!   rendered at most once a frame and only when the edits change; while a slider is dragged and
//!   a render takes longer than a frame, a half-size one stands in until the mouse is let go. The
//!   texture is replaced in place ([`egui::TextureHandle::set`]), never uploaded every frame.
//! - Its own undo history (Ctrl+Z, Ctrl+Shift+Z); hold \ (or the Compare button) to see the
//!   original. While it is open, every key is the editor's: nothing reaches the viewer or the
//!   Drive behind it.
//! - One top bar holds every action (card 95, PR 2): ✕ (Esc) on the left with the title and an
//!   "Unsaved" dot; Undo, Redo and Compare in the middle; Save copy (Ctrl+Shift+S) and Save
//!   (Ctrl+S, the one filled button) on the right. Results and errors show in a one-line strip
//!   under it. There is no bottom bar.

use std::sync::{Arc, Mutex};

use egui::{Align, Color32, Key, Layout, Modifiers, Order, Rect, RichText, Sense, Stroke, Ui, pos2, vec2};
use serde_json::{Value as Json, json};

use super::photos::PhotoMode;
use crate::house;
use crate::store::{Backend, Method};
use crate::theme;

use starbase_photo_edit::{Aspect, Crop, Edits, Filter, FilterName, MAX_RED_EYE, RedEye, RgbaImage, auto_enhance, output_size, render};

/// The longest side of the preview, and of the stand-in shown while dragging.
const PREVIEW: u32 = 1024;
const COARSE: u32 = 512;
/// The filter tiles' pictures.
const TILE: u32 = 96;
/// The shared side panel's id (its width is remembered per id), and the top bar's height.
const PANEL_ID: &str = "photo_edit_panel";
const TOP: f32 = 56.0;
/// The one-line message strip under the top bar (only while there is a message).
const STRIP: f32 = 32.0;
/// A render slower than this (ms) makes slider drags use the half-size stand-in.
const FRAME_MS: f64 = 12.0;
/// Where the crop handles can be grabbed (points from the edge).
const GRAB: f32 = 14.0;
/// The smallest crop, as a fraction of a side.
const MIN_CROP: f32 = 0.05;
/// The strip under the picture in Crop: the straighten ruler and Rotate / Flip.
const TOOLS: f32 = 76.0;
/// One arrow press moves the crop box this far (a fraction of the picture); Shift moves five times as far.
const NUDGE: f32 = 0.01;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Tab {
    Crop,
    Adjust,
    Filters,
}

impl Tab {
    fn name(self) -> &'static str {
        match self {
            Tab::Crop => "crop",
            Tab::Adjust => "adjust",
            Tab::Filters => "filters",
        }
    }
    #[cfg_attr(not(any(test, target_arch = "wasm32")), allow(dead_code, reason = "the test hook's"))]
    fn from_name(s: &str) -> Option<Tab> {
        Some(match s {
            "crop" => Tab::Crop,
            "adjust" => Tab::Adjust,
            "filters" => Tab::Filters,
            _ => return None,
        })
    }
}

/// The filters offered, in the strip's order: (contract name, label).
pub(super) const FILTERS: [(&str, &str); 6] =
    [("vivid", "Vivid"), ("warm", "Warm"), ("cool", "Cool"), ("fade", "Fade"), ("bw", "Black & white"), ("sepia", "Sepia")];

/// The aspect presets: (contract name, label).
pub(super) const ASPECTS: [(&str, &str); 7] =
    [("free", "Free"), ("original", "Original"), ("1:1", "Square"), ("4:3", "4:3"), ("3:2", "3:2"), ("16:9", "16:9"), ("4:5", "4:5")];

/// One slider: its field in the edits, the label shown, its range.
pub(super) struct Knob {
    pub key: &'static str,
    pub label: &'static str,
    pub min: f32,
    pub max: f32,
    pub get: fn(&Edits) -> f32,
    pub set: fn(&mut Edits, f32),
}

/// Mean value of one histogram channel.
fn hist_mean(h: &[u32; 256]) -> f64 {
    let n: u64 = h.iter().map(|&c| c as u64).sum();
    if n == 0 { 0.0 } else { h.iter().enumerate().map(|(i, &c)| i as u64 * c as u64).sum::<u64>() as f64 / n as f64 }
}

/// Counts of the pixels per value (luminance, red, green, blue) on a fixed stride, so a big
/// picture costs little.
fn histogram(img: &RgbaImage) -> Box<[[u32; 256]; 4]> {
    let mut h = Box::new([[0u32; 256]; 4]);
    let step = (img.width() as usize * img.height() as usize / 100_000).max(1);
    for p in img.pixels().step_by(step) {
        let l = 0.2126 * p[0] as f32 + 0.7152 * p[1] as f32 + 0.0722 * p[2] as f32;
        h[0][l.round().clamp(0.0, 255.0) as usize] += 1;
        for c in 0..3 {
            h[c + 1][p[c] as usize] += 1;
        }
    }
    h
}

/// The Adjust tab's sliders, in Google Photos' order.
pub(super) fn knobs() -> [Knob; 12] {
    fn i(v: f32) -> i32 {
        v.round().clamp(-100.0, 100.0) as i32
    }
    [
        Knob { key: "exposure", label: "Brightness", min: -5.0, max: 5.0, get: |e| e.exposure, set: |e, v| e.exposure = v.clamp(-5.0, 5.0) },
        Knob { key: "contrast", label: "Contrast", min: -100.0, max: 100.0, get: |e| e.contrast as f32, set: |e, v| e.contrast = i(v) },
        Knob { key: "highlights", label: "Highlights", min: -100.0, max: 100.0, get: |e| e.highlights as f32, set: |e, v| e.highlights = i(v) },
        Knob { key: "shadows", label: "Shadows", min: -100.0, max: 100.0, get: |e| e.shadows as f32, set: |e, v| e.shadows = i(v) },
        Knob { key: "whites", label: "Whites", min: -100.0, max: 100.0, get: |e| e.whites as f32, set: |e, v| e.whites = i(v) },
        Knob { key: "blacks", label: "Blacks", min: -100.0, max: 100.0, get: |e| e.blacks as f32, set: |e, v| e.blacks = i(v) },
        Knob { key: "clarity", label: "Clarity", min: -100.0, max: 100.0, get: |e| e.clarity as f32, set: |e, v| e.clarity = i(v) },
        Knob { key: "dehaze", label: "Dehaze", min: -100.0, max: 100.0, get: |e| e.dehaze as f32, set: |e, v| e.dehaze = i(v) },
        Knob { key: "saturation", label: "Saturation", min: -100.0, max: 100.0, get: |e| e.saturation as f32, set: |e, v| e.saturation = i(v) },
        Knob { key: "vibrance", label: "Vibrance", min: -100.0, max: 100.0, get: |e| e.vibrance as f32, set: |e, v| e.vibrance = i(v) },
        Knob { key: "temperature", label: "Warmth", min: -100.0, max: 100.0, get: |e| e.temperature as f32, set: |e, v| e.temperature = i(v) },
        Knob { key: "tint", label: "Tint", min: -100.0, max: 100.0, get: |e| e.tint as f32, set: |e, v| e.tint = i(v) },
    ]
}

/// The Adjust groups: name, slider keys. Light first, then Colour.
pub(super) const GROUPS: [(&str, &str, &[&str]); 2] = [
    ("light", "Light", &["exposure", "contrast", "highlights", "shadows", "whites", "blacks", "clarity", "dehaze"]),
    ("colour", "Colour", &["saturation", "vibrance", "temperature", "tint"]),
];

/// A question over the editor.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Ask {
    /// Cancel with changes: throw them away?
    Discard,
    /// The first save over another program's edits (darktable).
    Foreign,
    /// 409: the edits were changed elsewhere since they were opened.
    Conflict,
    /// "Save a copy…": options.
    Copy,
    /// The list of keyboard shortcuts (`?` or the ⋯ menu).
    Shortcuts,
}

impl Ask {
    fn name(&self) -> &'static str {
        match self {
            Ask::Discard => "discard",
            Ask::Foreign => "foreign",
            Ask::Conflict => "conflict",
            Ask::Copy => "copy",
            Ask::Shortcuts => "shortcuts",
        }
    }
}

/// Answers from the network and the decoder (possibly another thread on the desktop).
enum Got {
    /// GET edits: status and body.
    Loaded(Result<(u16, Vec<u8>), String>),
    Source(Option<egui::ColorImage>),
    /// PUT edits: status and body; whether a copy is to be made straight after.
    Saved(Result<(u16, Vec<u8>), String>),
    Copied(Result<(u16, Vec<u8>), String>),
}

/// What the editor did this frame, for the viewer and the grid.
#[derive(Debug, PartialEq)]
pub(super) enum Outcome {
    Open,
    Closed,
    /// Saved: the picture's new thumbnail version.
    Saved(Option<String>),
}

pub(super) struct Editor {
    pub id: String,
    pub name: String,
    pub tab: Tab,
    pub edits: Edits,
    /// The edits as last loaded or saved (dirty = they differ).
    saved: Edits,
    /// The edits a "Save a copy" is being made from, and (once it worked) the ones a copy was made
    /// of: leaving the original with just these on screen needs no question (Google Photos: a
    /// copy leaves the original as it was, so there is nothing to lose).
    copy_of: Option<Edits>,
    /// The newest copy made in this session (its picture id), for the "Open" link.
    copy_id: Option<String>,
    /// "Open" clicked and the editor is leaving: the viewer shows this picture once it is listed.
    pub open_copy: Option<String>,
    copied: Option<Edits>,
    /// Undo history: the edits before each finished change.
    undo: Vec<Edits>,
    redo: Vec<Edits>,
    /// The edits when the last change finished (a drag is one change).
    settled: Edits,
    etag: Option<String>,
    pub loaded: bool,
    pub writable: bool,
    /// Why Save can't be used, when it can't.
    pub why_not: Option<String>,
    pub foreign: Vec<String>,
    /// The other program's edits were mentioned once already.
    warned: bool,
    pub saving: bool,
    pub ask: Option<Ask>,
    pub error: Option<String>,
    /// A short note in the strip under the top bar ("Saved a copy as …").
    pub message: Option<String>,
    /// The copy's options.
    pub strip_location: bool,
    pub max_side: Option<u32>,
    /// Hold to compare: the original is shown.
    pub comparing: bool,
    compare_button: bool,
    /// The picture is being pressed and held (Adjust and Filters only): the original shows.
    picture_hold: bool,
    /// Compare held by the test hook (`compare {on}`); the button's state is re-read every frame.
    compare_held: bool,
    inbox: Arc<Mutex<Vec<Got>>>,
    src: Option<RgbaImage>,
    coarse: Option<RgbaImage>,
    tiny: Option<RgbaImage>,
    preview: Option<egui::TextureHandle>,
    original: Option<egui::TextureHandle>,
    /// What the preview texture shows: the edits rendered, and whether at half size.
    shown: Option<(Edits, bool)>,
    /// Counts of the preview's pixels per value: luminance, red, green, blue (for the histogram).
    hist: Option<Box<[[u32; 256]; 4]>>,
    filter_tex: Vec<egui::TextureHandle>,
    filter_for: Option<Edits>,
    /// Time of the last render (ms) and how many there were, for the test hook.
    pub render_ms: f64,
    pub renders: u64,
    pub uploads: u64,
    /// A crop handle being dragged.
    grab: Option<Grab>,
    /// The ratio is turned the tall way (4:3 becomes 3:4). Only a screen choice, not saved.
    pub tall: bool,
    /// The red-eye tool is on: a click or drag on the picture fixes an eye.
    pub red_eye_on: bool,
    /// Adjust groups folded away: Light, Colour.
    folded: [bool; 2],
    /// Where the Auto button, the Red eye chip and the picture were last drawn (test hook).
    hits: [Option<Rect>; 3],
    /// The folder should be listed again (a copy was made).
    pub relist: bool,
    outcome: Option<Outcome>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Grab {
    Move,
    /// Edges moved: left, top, right, bottom.
    Edges(bool, bool, bool, bool),
}

impl Editor {
    /// A new editor on picture `id`; asks for its edits and the picture at 1024 px.
    pub fn open(ctx: &egui::Context, store: &Backend, id: &str, name: &str) -> Editor {
        let mut ed = Editor::empty(id, name);
        ed.load(ctx, store);
        ed.load_source(ctx, store);
        ed
    }

    /// An editor with nothing asked for yet (tests set the source and replies themselves).
    pub fn empty(id: &str, name: &str) -> Editor {
        Editor {
            id: id.to_string(),
            name: name.to_string(),
            tab: Tab::Adjust,
            edits: Edits::default(),
            saved: Edits::default(),
            undo: Vec::new(),
            redo: Vec::new(),
            settled: Edits::default(),
            etag: None,
            loaded: false,
            writable: false,
            why_not: Some("Loading…".into()),
            foreign: Vec::new(),
            warned: false,
            saving: false,
            ask: None,
            error: None,
            message: None,
            strip_location: true,
            max_side: None,
            comparing: false,
            compare_button: false,
            picture_hold: false,
            compare_held: false,
            inbox: Arc::default(),
            src: None,
            coarse: None,
            tiny: None,
            preview: None,
            original: None,
            shown: None,
            hist: None,
            filter_tex: Vec::new(),
            filter_for: None,
            render_ms: 0.0,
            renders: 0,
            uploads: 0,
            grab: None,
            tall: false,
            red_eye_on: false,
            folded: [false; 2],
            hits: [None; 3],
            relist: false,
            copy_of: None,
            copy_id: None,
            open_copy: None,
            copied: None,
            outcome: None,
        }
    }

    /// There are changes that would be lost on leaving (those already copied don't count).
    pub fn dirty(&self) -> bool {
        self.unsaved() && self.copied.as_ref() != Some(&self.edits)
    }

    /// The edits differ from the original's saved ones (so Save has something to write).
    fn unsaved(&self) -> bool {
        self.edits != self.saved
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty() || self.edits != self.settled
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    fn push(inbox: &Arc<Mutex<Vec<Got>>>, ctx: &egui::Context, g: Got) {
        inbox.lock().unwrap_or_else(|e| e.into_inner()).push(g);
        ctx.request_repaint();
    }

    fn load(&mut self, ctx: &egui::Context, store: &Backend) {
        let (inbox, ctx2) = (self.inbox.clone(), ctx.clone());
        store.call(ctx, Method::Get, &format!("api/photos/edits/{}", self.id), None, Box::new(move |a| Self::push(&inbox, &ctx2, Got::Loaded(a))));
    }

    /// The picture itself, made no bigger than 1024 px (the thumbnails show the edited view, so
    /// the editor starts from the original file). Both decoders apply the EXIF orientation, so
    /// `render` gets the upright picture it expects.
    fn load_source(&mut self, ctx: &egui::Context, store: &Backend) {
        let max = PREVIEW.min(ctx.input(|i| i.max_texture_side) as u32);
        let (inbox, ctx2) = (self.inbox.clone(), ctx.clone());
        store.call(
            ctx,
            Method::Get,
            &format!("api/files/{}/raw", self.id),
            None,
            Box::new(move |a| match a {
                Ok((200, bytes)) => decode(bytes, max, inbox, ctx2),
                _ => Self::push(&inbox, &ctx2, Got::Source(None)),
            }),
        );
    }

    /// Takes the picture to edit (the 1024 px one).
    pub fn set_source(&mut self, img: &egui::ColorImage) {
        let raw: Vec<u8> = img.pixels.iter().flat_map(|p| p.to_srgba_unmultiplied()).collect();
        let Some(src) = RgbaImage::from_raw(img.size[0] as u32, img.size[1] as u32, raw) else { return };
        let small = |max: u32| {
            let (w, h) = src.dimensions();
            let s = (max as f32 / w.max(h) as f32).min(1.0);
            let (nw, nh) = (((w as f32 * s).round() as u32).max(1), ((h as f32 * s).round() as u32).max(1));
            image::imageops::resize(&src, nw, nh, image::imageops::FilterType::Triangle)
        };
        self.coarse = Some(small(COARSE));
        self.tiny = Some(small(TILE));
        self.src = Some(src);
        self.shown = None;
        self.original = None;
        self.filter_for = None;
    }

    /// The GET edits reply: `{"edits", "etag", "writable", "foreign"}`.
    fn take_loaded(&mut self, a: Result<(u16, Vec<u8>), String>) {
        self.loaded = true;
        match a {
            Ok((200, b)) => {
                let v: Json = serde_json::from_slice(&b).unwrap_or_default();
                match serde_json::from_value::<Edits>(v["edits"].clone()) {
                    Ok(e) => {
                        self.edits = e.clone();
                        self.saved = e.clone();
                        self.settled = e;
                    }
                    Err(_) => self.error = Some("This picture's saved edits couldn't be read; you are starting from the original.".into()),
                }
                self.etag = v["etag"].as_str().map(str::to_string);
                self.writable = v["writable"].as_bool().unwrap_or(false);
                self.foreign = v["foreign"].as_array().into_iter().flatten().filter_map(|f| f.as_str().map(str::to_string)).collect();
                self.why_not = (!self.writable).then(|| {
                    v["reason"].as_str().map_or("This picture's folder can't be changed, so edits can't be saved here.".to_string(), str::to_string)
                });
            }
            Ok((404, _)) => {
                self.writable = false;
                self.why_not = Some("This server can't keep picture edits yet.".into());
            }
            Ok((403, _)) => {
                self.writable = false;
                self.why_not = Some("You can view this picture but not change it.".into());
            }
            Ok((s, b)) => {
                let v: Json = serde_json::from_slice(&b).unwrap_or_default();
                self.writable = false;
                self.why_not = Some("The edits couldn't be loaded.".into());
                self.error = Some(crate::home::photos::said(&v, s));
            }
            Err(e) => {
                self.writable = false;
                self.why_not = Some("The edits couldn't be loaded.".into());
                self.error = Some(e);
            }
        }
    }

    /// Answers since last frame.
    fn logic(&mut self, _ctx: &egui::Context, _store: &Backend) {
        let got: Vec<Got> = std::mem::take(&mut *self.inbox.lock().unwrap_or_else(|e| e.into_inner()));
        for g in got {
            match g {
                Got::Loaded(a) => self.take_loaded(a),
                Got::Source(Some(img)) => self.set_source(&img),
                Got::Source(None) => {
                    if self.src.is_none() {
                        self.error = Some("The picture couldn't be opened.".into());
                    }
                }
                Got::Saved(a) => {
                    self.saving = false;
                    match a {
                        Ok((200, b)) => {
                            let v: Json = serde_json::from_slice(&b).unwrap_or_default();
                            self.etag = v["etag"].as_str().map(str::to_string).or(self.etag.take());
                            self.saved = self.edits.clone();
                            self.outcome = Some(Outcome::Saved(v["thumb_v"].as_str().map(str::to_string)));
                        }
                        Ok((409 | 412, _)) => self.ask = Some(Ask::Conflict),
                        Ok((s, b)) => {
                            let v: Json = serde_json::from_slice(&b).unwrap_or_default();
                            self.error = Some(crate::home::photos::said_in(&v, s, "Not saved"));
                        }
                        Err(e) => self.error = Some(format!("Not saved: {e}")),
                    }
                }
                Got::Copied(a) => {
                    self.saving = false;
                    match a {
                        Ok((200 | 201, b)) => {
                            let v: Json = serde_json::from_slice(&b).unwrap_or_default();
                            let path = v["path"].as_str().unwrap_or("");
                            let name = path.rsplit('/').next().unwrap_or(path);
                            self.copied = self.copy_of.take();
                            self.copy_id = v["id"].as_str().map(str::to_string);
                            self.message = Some(format!("Saved a copy as \u{201C}{name}\u{201D}"));
                            self.relist = true;
                        }
                        Ok((s, b)) => {
                            let v: Json = serde_json::from_slice(&b).unwrap_or_default();
                            self.error = Some(crate::home::photos::said_in(&v, s, "No copy made"));
                        }
                        Err(e) => self.error = Some(format!("No copy made: {e}")),
                    }
                }
            }
        }
    }

    // ------------------------------------------------------------ changes

    /// Ends a change (a drag counts once, when the mouse is let go): the edits before it go on
    /// the undo list.
    fn settle(&mut self, pointer_down: bool) {
        if pointer_down || self.edits == self.settled {
            return;
        }
        self.undo.push(std::mem::replace(&mut self.settled, self.edits.clone()));
        self.redo.clear();
        self.message = None;
    }

    pub fn do_undo(&mut self) {
        self.settle(false);
        if let Some(e) = self.undo.pop() {
            self.redo.push(std::mem::replace(&mut self.edits, e.clone()));
            self.settled = e;
        }
    }

    pub fn do_redo(&mut self) {
        self.settle(false);
        if let Some(e) = self.redo.pop() {
            self.undo.push(std::mem::replace(&mut self.edits, e.clone()));
            self.settled = e;
        }
    }

    /// One-click Auto: sets the tone sliders from the picture's histogram (one undo step).
    pub fn auto(&mut self) {
        if let Some(src) = &self.src {
            self.edits = auto_enhance(src, &self.edits);
            self.settle(false);
        }
    }

    /// The red-eye tool works on the picture as it was shot, so only while it isn't turned,
    /// straightened or cropped.
    pub fn red_eye_possible(&self) -> bool {
        self.edits.geometry_is_identity()
    }

    /// Fixes red eye at (`x`, `y`) with radius `r` (fractions of the picture); one undo step.
    pub fn add_red_eye(&mut self, x: f32, y: f32, r: f32) {
        if self.edits.red_eye.len() < MAX_RED_EYE && self.red_eye_possible() {
            self.edits.red_eye.push(RedEye { x: x.clamp(0.0, 1.0), y: y.clamp(0.0, 1.0), r: r.clamp(0.005, 0.5) });
            self.settle(false);
        }
    }

    /// Back to the original picture (as one step that can be undone).
    pub fn reset(&mut self) {
        self.edits = Edits::default();
        self.settle(false);
    }

    /// Puts one Adjust group's sliders back to 0 and leaves everything else (one undo step).
    pub fn reset_group(&mut self, group: usize) {
        for k in knobs().iter().filter(|k| GROUPS[group].2.contains(&k.key)) {
            (k.set)(&mut self.edits, 0.0);
        }
        self.settle(false);
    }

    /// True when any slider of the group is off zero.
    fn group_changed(&self, group: usize) -> bool {
        knobs().iter().filter(|k| GROUPS[group].2.contains(&k.key)).any(|k| (k.get)(&self.edits) != 0.0)
    }

    /// Cancel: closes, or asks first when there are changes.
    pub fn cancel(&mut self) {
        if self.dirty() {
            self.ask = Some(Ask::Discard);
        } else {
            self.outcome = Some(Outcome::Closed);
        }
    }

    /// "Save copy" (button or Ctrl+Shift+S): the copy's options.
    pub fn ask_copy(&mut self) {
        if self.writable && !self.saving && self.ask.is_none() {
            self.ask = Some(Ask::Copy);
        }
    }

    /// Save: writes the edits beside the picture.
    pub fn save(&mut self, ctx: &egui::Context, store: &Backend) {
        self.save_then(ctx, store);
    }

    fn save_then(&mut self, ctx: &egui::Context, store: &Backend) {
        if !self.writable || self.saving {
            return;
        }
        if !self.foreign.is_empty() && !self.warned {
            self.ask = Some(Ask::Foreign);
            return;
        }
        if !self.unsaved() {
            self.outcome = Some(Outcome::Closed);
            return;
        }
        // The sliders keep every field in range; this is the last check before anything is sent.
        if let Err(e) = self.edits.validate() {
            self.error = Some(format!("These edits can't be saved: {e}"));
            return;
        }
        self.saving = true;
        self.error = None;
        let body = serde_json::to_vec(&self.edits).unwrap_or_default();
        let (inbox, ctx2) = (self.inbox.clone(), ctx.clone());
        store.call_if(
            ctx,
            Method::Put,
            &format!("api/photos/edits/{}", self.id),
            Some(body),
            self.etag.clone(),
            Box::new(move |a| Self::push(&inbox, &ctx2, Got::Saved(a))),
        );
    }

    /// "Save a copy…" confirmed: the copy is made from the edits as they are now, sent in the
    /// request. Nothing is saved to the original's sidecar: it stays as it was before this session.
    pub fn copy(&mut self, ctx: &egui::Context, store: &Backend) {
        self.ask = None;
        if self.saving {
            return;
        }
        if let Err(e) = self.edits.validate() {
            self.error = Some(format!("No copy made: {e}"));
            return;
        }
        self.copy_now(ctx, store);
    }

    fn copy_now(&mut self, ctx: &egui::Context, store: &Backend) {
        self.saving = true;
        self.copy_of = Some(self.edits.clone());
        self.error = None;
        let body = json!({ "format": "jpeg", "quality": 90, "max_side": self.max_side, "strip_location": self.strip_location, "edits": self.edits });
        let (inbox, ctx2) = (self.inbox.clone(), ctx.clone());
        store.call(
            ctx,
            Method::Post,
            &format!("api/photos/export/{}", self.id),
            Some(body.to_string().into_bytes()),
            Box::new(move |a| Self::push(&inbox, &ctx2, Got::Copied(a))),
        );
    }

    /// Answers the question shown: `yes` = its main button.
    pub fn answer(&mut self, ctx: &egui::Context, store: &Backend, yes: bool) {
        let Some(ask) = self.ask.take() else { return };
        match (ask, yes) {
            (Ask::Discard, true) => self.outcome = Some(Outcome::Closed),
            (Ask::Foreign, true) => {
                self.warned = true;
                self.save(ctx, store);
            }
            (Ask::Conflict, true) => {
                // Reload: their edits replace these (this is a new start, so no undo across it).
                self.loaded = false;
                self.undo.clear();
                self.redo.clear();
                self.load(ctx, store);
            }
            (Ask::Copy, true) => self.copy(ctx, store),
            _ => {}
        }
    }

    /// Picks an aspect preset: the crop becomes the largest of that shape around its middle.
    pub fn set_aspect(&mut self, name: &str) {
        self.edits.aspect = aspect_from(name);
        if let Some(a) = self.aspect_ratio() {
            self.edits.crop = fit_aspect(self.edits.crop, a, self.frame_ratio());
        }
    }

    /// Wide / Tall: turns the chosen ratio on its side and fits the box to it again.
    pub fn set_tall(&mut self, tall: bool) {
        self.tall = tall;
        if let Some(a) = self.aspect_ratio() {
            self.edits.crop = fit_aspect(self.edits.crop, a, self.frame_ratio());
        }
    }

    /// Whether Wide / Tall means anything for the chosen ratio.
    fn can_turn(&self) -> bool {
        matches!(self.edits.aspect, Some(Aspect::R4x3 | Aspect::R3x2 | Aspect::R16x9 | Aspect::R4x5))
    }

    /// Reset crop: the whole picture again, and nothing else (not the turn, flip, angle or colours).
    pub fn reset_crop(&mut self) {
        self.edits.crop = Crop::FULL;
    }

    /// Moves the crop box by (`dx`, `dy`) as fractions of the picture, keeping its size, inside the picture.
    pub fn nudge(&mut self, dx: f32, dy: f32) {
        let c = self.edits.crop;
        let dx = dx.clamp(-c.l, 1.0 - c.r);
        let dy = dy.clamp(-c.t, 1.0 - c.b);
        self.edits.crop = Crop { l: c.l + dx, t: c.t + dy, r: c.r + dx, b: c.b + dy };
    }

    /// Turns the picture a quarter to the left, as Google Photos does (the crop turns with it).
    pub fn rotate(&mut self) {
        let e = &mut self.edits;
        // Shown = flip(rot(picture)): a turn to the left of what's shown is a turn to the right
        // underneath when it is flipped.
        e.rot90 = (e.rot90 + if e.flip_h { 1 } else { 3 }) % 4;
        let c = e.crop;
        e.crop = Crop { l: c.t, t: 1.0 - c.r, r: c.b, b: 1.0 - c.l };
        if let Some(a) = self.aspect_ratio() {
            self.edits.crop = fit_aspect(self.edits.crop, a, self.frame_ratio());
        }
    }

    pub fn flip(&mut self) {
        let e = &mut self.edits;
        e.flip_h = !e.flip_h;
        let c = e.crop;
        e.crop = Crop { l: 1.0 - c.r, r: 1.0 - c.l, ..c };
    }

    /// Width / height of the picture turned and straightened (what the crop is a part of).
    fn frame_ratio(&self) -> f32 {
        let (w, h) = self.src.as_ref().map_or((4, 3), |s| s.dimensions());
        let (w, h) = output_size(w, h, &uncropped(&self.edits));
        w.max(1) as f32 / h.max(1) as f32
    }

    /// The chosen aspect as width / height, None for free.
    fn aspect_ratio(&self) -> Option<f32> {
        let r = match self.edits.aspect? {
            Aspect::Free => return None,
            Aspect::Original => {
                let (w, h) = self.src.as_ref().map_or((4, 3), |s| s.dimensions());
                let r = w.max(1) as f32 / h.max(1) as f32;
                if self.edits.rot90 % 2 == 1 { 1.0 / r } else { r }
            }
            Aspect::Square => 1.0,
            Aspect::R4x3 => 4.0 / 3.0,
            Aspect::R3x2 => 1.5,
            Aspect::R16x9 => 16.0 / 9.0,
            Aspect::R4x5 => 0.8,
        };
        // Wide / Tall turns a ratio on its side (a square and "original" have no other way round).
        let turnable = !matches!(self.edits.aspect, Some(Aspect::Original | Aspect::Square));
        Some(if self.tall && turnable { 1.0 / r } else { r })
    }

    /// Sets fields from JSON (the test hook and tests): `{exposure: 1.2, contrast: 20, filter:
    /// {name, amount}, …}`; one change on the undo list.
    #[cfg_attr(not(any(test, target_arch = "wasm32")), allow(dead_code, reason = "the test hook's"))]
    pub fn set_json(&mut self, params: &Json) -> Result<(), String> {
        let mut v = serde_json::to_value(&self.edits).map_err(|e| e.to_string())?;
        let (Some(obj), Some(p)) = (v.as_object_mut(), params.as_object()) else { return Err("needs an object of edit fields".into()) };
        for (k, val) in p {
            if !obj.contains_key(k) {
                return Err(format!("unknown edit field `{k}`"));
            }
            obj.insert(k.clone(), val.clone());
        }
        let e: Edits = serde_json::from_value(v).map_err(|e| format!("not valid edits: {e}"))?;
        self.edits = e;
        self.settle(false);
        Ok(())
    }

    /// The edits the preview shows: none while comparing; in the Crop tab the whole picture, not
    /// straightened (the stage turns it and draws the auto-crop box over it).
    fn view_edits(&self) -> Edits {
        if self.tab == Tab::Crop { flat(&self.edits) } else { self.edits.clone() }
    }

    /// Renders the preview when the edits changed (at most once a frame), at half size while a
    /// drag is going on and a full render is too slow for a frame.
    fn update_preview(&mut self, ctx: &egui::Context, dragging: bool) {
        let Some(src) = &self.src else { return };
        if self.original.is_none() {
            self.original = Some(ctx.load_texture(format!("photo-edit-original-{}", self.id), to_color_image(src), egui::TextureOptions::LINEAR));
            self.uploads += 1;
        }
        let want = self.view_edits();
        let coarse = dragging && self.render_ms > FRAME_MS;
        let stale = match &self.shown {
            None => true,
            Some((e, was_coarse)) => *e != want || (*was_coarse && !coarse),
        };
        if !stale {
            return;
        }
        let from = if coarse { self.coarse.as_ref().unwrap_or(src) } else { src };
        let t0 = now_ms();
        let rendered = render(from, &want);
        if !coarse {
            self.hist = Some(histogram(&rendered));
        }
        let img = to_color_image(&rendered);
        let ms = now_ms() - t0;
        if !coarse {
            self.render_ms = ms;
        }
        self.renders += 1;
        match &mut self.preview {
            Some(t) => t.set(img, egui::TextureOptions::LINEAR),
            None => self.preview = Some(ctx.load_texture(format!("photo-edit-{}", self.id), img, egui::TextureOptions::LINEAR)),
        }
        self.uploads += 1;
        self.shown = Some((want, coarse));
    }

    /// The filter tiles, made again only when the other edits change.
    fn update_filter_tiles(&mut self, ctx: &egui::Context) {
        let Some(tiny) = &self.tiny else { return };
        let mut base = uncropped(&self.edits);
        base.filter = None;
        base.crop = self.edits.crop;
        if self.filter_for.as_ref() == Some(&base) && self.filter_tex.len() == FILTERS.len() {
            return;
        }
        let imgs: Vec<egui::ColorImage> = FILTERS
            .iter()
            .map(|(name, _)| {
                let mut e = base.clone();
                e.filter = filter_from(name).map(|name| Filter { name, amount: 1.0 });
                to_color_image(&render(tiny, &e))
            })
            .collect();
        if self.filter_tex.len() == imgs.len() {
            for (t, img) in self.filter_tex.iter_mut().zip(imgs) {
                t.set(img, egui::TextureOptions::LINEAR);
            }
        } else {
            self.filter_tex = imgs
                .into_iter()
                .enumerate()
                .map(|(i, img)| ctx.load_texture(format!("photo-edit-filter-{i}"), img, egui::TextureOptions::LINEAR))
                .collect();
        }
        self.uploads += FILTERS.len() as u64;
        self.filter_for = Some(base);
    }

    // ------------------------------------------------------------ drawing

    /// Keys, answers, drawing: one frame of the editor.
    pub fn ui(&mut self, ctx: &egui::Context, store: &Backend) -> Outcome {
        self.logic(ctx, store);
        // Every key is the editor's while it's open: its own first, then the rest are dropped so
        // nothing behind (the viewer, the Drive) sees them. A question takes Enter and Esc.
        let mut held_compare = false;
        let mut save_key = false;
        let asking = self.ask.is_some();
        let typing = starbase_design::typing::is_typing(ctx);
        let ruler_focus = ctx.memory(|m| m.has_focus(egui::Id::NULL.with("photo_edit_ruler")));
        ctx.input_mut(|i| {
            if !asking {
                if i.consume_key(Modifiers::COMMAND | Modifiers::SHIFT, Key::Z) || i.consume_key(Modifiers::COMMAND, Key::Y) {
                    self.do_redo();
                }
                if i.consume_key(Modifiers::COMMAND, Key::Z) {
                    self.do_undo();
                }
                // Shift first: Ctrl+S also matches Ctrl+Shift+S.
                if i.consume_key(Modifiers::COMMAND | Modifiers::SHIFT, Key::S) {
                    self.ask_copy();
                }
                if i.consume_key(Modifiers::COMMAND, Key::S) {
                    save_key = true;
                }
                if !typing && i.consume_key(Modifiers::NONE, Key::Escape) {
                    self.cancel();
                }
                // ? lists the shortcuts (Shift+/ on most keyboards).
                if i.consume_key(Modifiers::NONE, Key::Questionmark) || i.consume_key(Modifiers::SHIFT, Key::Slash) {
                    self.ask = Some(Ask::Shortcuts);
                }
            }
            if !asking {
                // C / A / F pick the tab (the editor has no text field a letter could belong to).
                for (key, tab) in [(Key::C, Tab::Crop), (Key::A, Tab::Adjust), (Key::F, Tab::Filters)] {
                    if i.consume_key(Modifiers::NONE, key) {
                        self.tab = tab;
                    }
                }
            }
            if !asking && self.tab == Tab::Crop {
                // Crop: R turns, H flips, the arrows nudge the box (Shift = a bigger step).
                if i.consume_key(Modifiers::NONE, Key::R) {
                    self.rotate();
                }
                if i.consume_key(Modifiers::NONE, Key::H) {
                    self.flip();
                }
                for (key, dx, dy) in [(Key::ArrowLeft, -1.0, 0.0), (Key::ArrowRight, 1.0, 0.0), (Key::ArrowUp, 0.0, -1.0), (Key::ArrowDown, 0.0, 1.0)]
                {
                    // With the ruler focused, Left / Right step the angle instead (see ruler_ui).
                    if ruler_focus && dy == 0.0 {
                        continue;
                    }
                    // Shift first: a bare arrow also matches Shift+arrow.
                    for (mods, step) in [(Modifiers::SHIFT, 5.0 * NUDGE), (Modifiers::NONE, NUDGE)] {
                        if i.consume_key(mods, key) {
                            self.nudge(dx * step, dy * step);
                        }
                    }
                }
            }
            held_compare = i.key_down(Key::Backslash);
        });
        if save_key {
            self.save(ctx, store);
        }
        self.comparing = held_compare || self.compare_button || self.compare_held || self.picture_hold;
        let dragging = ctx.input(|i| i.pointer.any_down());
        self.update_preview(ctx, dragging);
        if self.tab == Tab::Filters {
            self.update_filter_tiles(ctx);
        }
        let screen = ctx.content_rect();
        egui::Area::new(egui::Id::unique("photo_edit")).order(Order::Foreground).fixed_pos(screen.min).show(ctx, |ui| {
            let (rect, _) = ui.allocate_exact_size(screen.size(), Sense::click());
            ui.painter().rect_filled(rect, 0, theme::page());
            // The shared side panel keeps its own width (drag its edge); the picture is always
            // pushed aside, never covered.
            let panel_w = starbase_design::ui::side_width(ctx, PANEL_ID, rect.width());
            let panel = Rect::from_min_max(pos2(rect.right() - panel_w, rect.top() + TOP), rect.max);
            let top = Rect::from_min_size(rect.min, vec2(rect.width(), TOP));
            let strip_h = if self.error.is_some() || self.message.is_some() { STRIP } else { 0.0 };
            let strip = Rect::from_min_max(pos2(rect.left(), top.bottom()), pos2(panel.left(), top.bottom() + strip_h));
            let stage = Rect::from_min_max(pos2(rect.left(), strip.bottom()), pos2(panel.left(), rect.bottom()));
            self.top_ui(ui, top, ctx, store);
            self.stage_ui(ui, stage);
            if strip_h > 0.0 {
                self.strip_ui(ui, strip);
            }
            self.panel_ui(ui, Rect::from_min_max(pos2(rect.left(), panel.top()), rect.max));
        });
        self.ask_ui(ctx, store);
        self.settle(ctx.input(|i| i.pointer.any_down()));
        ctx.input_mut(|i| {
            i.events.retain(|e| {
                !matches!(e, egui::Event::Key { .. } | egui::Event::Text(_) | egui::Event::Copy | egui::Event::Cut | egui::Event::Paste(_))
            })
        });
        self.outcome.take().unwrap_or(Outcome::Open)
    }

    /// The top bar: ✕, title, "Unsaved" on the left; Undo, Redo, Compare in the middle; ⋮, Save copy
    /// and Save on the right.
    fn top_ui(&mut self, ui: &mut Ui, top: Rect, ctx: &egui::Context, store: &Backend) {
        ui.painter().rect_filled(top, 0, theme::page());
        ui.painter().hline(top.x_range(), top.bottom(), Stroke::new(1.0, theme::divider()));
        let inner = top.shrink2(vec2(house::M, house::S));
        let mut bar = ui.new_child(egui::UiBuilder::new().max_rect(inner).layout(Layout::left_to_right(Align::Center)));
        house::form_style(&mut bar);
        let close = bar_icon(&mut bar, "close", "Close (Esc)", true);
        house::target(bar.ctx(), "photo_edit:close", close.rect);
        if close.clicked() {
            self.cancel();
        }
        bar.add_space(house::S);
        bar.label(RichText::new("Edit photo").size(house::TITLE).color(theme::text()));
        bar.add_space(house::M);
        let name = bar.add(egui::Label::new(RichText::new(&self.name).size(house::BODY).color(theme::text_dim())).truncate());
        house::target(bar.ctx(), "photo_edit:title", name.rect);

        // The middle group, centred on the stage (the picture), as in the mockup.
        let mid_w = 2.0 * house::BUTTON_HEIGHT + 140.0;
        let cx = ((top.left() + top.right() - starbase_design::ui::side_width(ctx, PANEL_ID, top.width())) / 2.0)
            .max(name.rect.right() + mid_w / 2.0 + house::M);
        let mid = Rect::from_center_size(pos2(cx, top.center().y), vec2(mid_w, top.height()));
        let mut m = ui.new_child(egui::UiBuilder::new().max_rect(mid).layout(Layout::left_to_right(Align::Center)));
        house::form_style(&mut m);
        let undo = bar_icon(&mut m, "undo", "Undo (Ctrl+Z)", self.can_undo());
        house::target(m.ctx(), "photo_edit:undo", undo.rect);
        if undo.clicked() {
            self.do_undo();
        }
        let redo = bar_icon(&mut m, "redo", "Redo (Ctrl+Shift+Z)", self.can_redo());
        house::target(m.ctx(), "photo_edit:redo", redo.rect);
        if redo.clicked() {
            self.do_redo();
        }
        m.add_space(house::S);
        // Hold to compare: the original while the button is held down.
        let cmp = m
            .add(house::quiet_with(Some("visibility"), "Compare", self.comparing).sense(Sense::click_and_drag()))
            .on_hover_text("Hold to see the original (\\)");
        self.compare_button = cmp.is_pointer_button_down_on();
        house::target(m.ctx(), "photo_edit:compare", cmp.rect);

        let right = Rect::from_min_max(pos2(mid.right(), inner.top()), inner.max);
        let mut r = ui.new_child(egui::UiBuilder::new().max_rect(right).layout(Layout::right_to_left(Align::Center)));
        house::form_style(&mut r);
        r.spacing_mut().item_spacing.x = house::S;
        self.more_menu(&mut r);
        let label = if self.saving { "Saving…" } else { "Save" };
        let ok = self.writable && !self.saving;
        let b = if ok { house::primary_on(label, paint::accent(), paint::on_accent()) } else { house::primary_off(label) };
        let save = r.add_enabled(ok, b);
        house::target(r.ctx(), "photo_edit:save", save.rect);
        let save = match &self.why_not {
            Some(why) if !self.writable => save.on_disabled_hover_text(why.as_str()),
            _ => save.on_hover_text("Keep these edits (Ctrl+S; the picture file itself doesn't change)"),
        };
        if save.clicked() {
            self.save(ctx, store);
        }
        let copy = r.add_enabled(self.writable && !self.saving, house::secondary_in("Save copy", paint::accent()));
        house::target(r.ctx(), "photo_edit:copy", copy.rect);
        if copy.on_hover_text("Make a new picture with these edits (Ctrl+Shift+S)").clicked() {
            self.ask_copy();
        }
        if self.unsaved() {
            r.add_space(house::S);
            // A painted dot, not a "\u{25CF}" glyph: the bundled font has no such glyph (the kittests panicked on it).
            // Right-to-left row: the label goes in first so the dot sits on its left.
            let label = r.label(RichText::new("Unsaved").size(house::NOTE).color(theme::text_dim()));
            let (dot, _) = r.allocate_exact_size(egui::vec2(8.0, 8.0), egui::Sense::hover());
            r.painter().circle_filled(dot.center(), 3.5, paint::accent());
            house::target(r.ctx(), "photo_edit:unsaved", dot.union(label.rect));
        }
        if let Some(why) = self.why_not.as_ref().filter(|_| !self.writable && self.loaded) {
            r.add(egui::Label::new(RichText::new(why).size(house::NOTE).color(theme::text_dim())).truncate());
        }
    }

    /// The one-line strip under the top bar: the last result ("Saved a copy as …") or error.
    fn strip_ui(&mut self, ui: &mut Ui, strip: Rect) {
        ui.painter().rect_filled(strip, 0, theme::card());
        ui.painter().hline(strip.x_range(), strip.bottom(), Stroke::new(1.0, theme::divider()));
        house::target(ui.ctx(), "photo_edit:message", strip);
        let mut s = ui.new_child(egui::UiBuilder::new().max_rect(strip.shrink2(vec2(house::L, 0.0))).layout(Layout::right_to_left(Align::Center)));
        if bar_icon(&mut s, "close", "Dismiss", true).clicked() {
            self.error = None;
            self.message = None;
            return;
        }
        // "Saved a copy as X  Open": the link opens the new picture in the viewer.
        if self.error.is_none() && self.message.is_some() && self.copy_id.is_some() {
            let open = s.add(house::link("Open"));
            house::target(s.ctx(), "photo_edit:open_copy", open.rect);
            if open.clicked() {
                self.cancel();
                if matches!(self.outcome, Some(Outcome::Closed)) {
                    self.open_copy = self.copy_id.clone();
                }
                return;
            }
        }
        let mut t = s.new_child(egui::UiBuilder::new().max_rect(s.available_rect_before_wrap()).layout(Layout::left_to_right(Align::Center)));
        if let Some(e) = &self.error {
            t.add(egui::Label::new(RichText::new(e).size(house::BODY).color(house::ERROR)).truncate());
        } else if let Some(m) = &self.message {
            t.add(egui::Label::new(RichText::new(m).size(house::BODY).color(theme::text())).truncate());
        }
    }

    /// The picture: fitted in the middle, the crop over it in the Crop tab.
    fn stage_ui(&mut self, ui: &mut Ui, stage: Rect) {
        let painter = ui.painter_at(stage);
        painter.rect_filled(stage, 0, paint::stage());
        let mut stage = stage;
        if self.tab == Tab::Crop {
            let tools = Rect::from_min_max(pos2(stage.left(), stage.bottom() - TOOLS), stage.max);
            stage.set_bottom(tools.top());
            self.crop_tools_ui(ui, tools);
        }
        let area = stage.shrink(house::XL + if self.tab == Tab::Crop { GRAB } else { 0.0 });
        // Press and hold on the picture to compare. Not in Crop (a press there drags the box) and
        // not while the red-eye tool is armed (a press there marks an eye).
        let red_eye = self.tab == Tab::Adjust && self.red_eye_on && self.red_eye_possible();
        let hold_ok = self.tab != Tab::Crop && !red_eye && self.ask.is_none();
        let held = hold_ok && ui.interact(area, ui.scope_id().with("photo_edit_hold"), Sense::drag()).is_pointer_button_down_on();
        if held != self.picture_hold {
            self.picture_hold = held;
            ui.ctx().request_repaint();
        }
        house::target(ui.ctx(), "photo_edit:picture", area);
        let tex = if self.comparing { self.original.as_ref() } else { self.preview.as_ref() };
        let Some(tex) = tex else {
            let text = if self.error.is_some() && self.src.is_none() { "" } else { "Loading…" };
            painter.text(stage.center(), egui::Align2::CENTER_CENTER, text, egui::FontId::proportional(house::BODY), theme::text_dim());
            return;
        };
        let [w, h] = tex.size();
        let (w, h) = (w.max(1) as f32, h.max(1) as f32);
        if self.tab == Tab::Crop && !self.comparing {
            // The whole picture turned by the angle, with the auto-crop (the straightened
            // rectangle) as the frame the crop box lives in.
            let (bound, corners) = tilted_quad(area, w, h, self.edits.angle);
            let mut g = flat(&self.edits);
            (g.rot90, g.flip_h, g.angle) = (0, false, self.edits.angle);
            let (sw, sh) = output_size(w as u32, h as u32, &g);
            let k = bound.width() / tilted_size(w, h, self.edits.angle).0.max(1.0);
            let r = Rect::from_center_size(area.center(), vec2(sw as f32, sh as f32) * k);
            self.hits[2] = Some(r);
            let mut mesh = egui::Mesh::with_texture(tex.id());
            for (p, uv) in corners.into_iter().zip([pos2(0.0, 0.0), pos2(1.0, 0.0), pos2(1.0, 1.0), pos2(0.0, 1.0)]) {
                mesh.vertices.push(egui::epaint::Vertex { pos: p, uv, color: Color32::WHITE });
            }
            mesh.indices.extend([0, 1, 2, 0, 2, 3]);
            painter.add(egui::Shape::mesh(mesh));
            self.crop_ui(ui, r, bound);
            return;
        }
        let fit = (area.width() / w).min(area.height() / h);
        let r = Rect::from_center_size(area.center(), vec2(w, h) * fit);
        self.hits[2] = Some(r);
        painter.image(tex.id(), r, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
        if self.comparing {
            let label = Rect::from_min_size(r.min + vec2(house::S, house::S), vec2(72.0, 24.0));
            painter.rect_filled(label, 12, Color32::from_black_alpha(150));
            painter.text(label.center(), egui::Align2::CENTER_CENTER, "Original", egui::FontId::proportional(house::NOTE), Color32::WHITE);
        } else if self.red_eye_on && self.tab == Tab::Adjust && self.red_eye_possible() {
            self.red_eye_ui(ui, r);
        }
    }

    /// Click an eye (or drag out a circle) to take the red out; `r` is the whole picture.
    fn red_eye_ui(&mut self, ui: &mut Ui, r: Rect) {
        let resp = ui.interact(r, ui.scope_id().with("red-eye"), Sense::click_and_drag());
        let side = r.width().min(r.height()).max(1.0);
        let to_frac = |p: egui::Pos2| ((p.x - r.left()) / r.width(), (p.y - r.top()) / r.height());
        let origin = ui.input(|i| i.pointer.press_origin());
        if let (true, Some(o), Some(now)) = (resp.dragged(), origin, resp.interact_pointer_pos()) {
            ui.painter().circle_stroke(o, o.distance(now).max(2.0), Stroke::new(1.5, Color32::WHITE));
        }
        if resp.drag_stopped() {
            if let (Some(o), Some(now)) = (origin, resp.interact_pointer_pos()) {
                let (x, y) = to_frac(o);
                self.add_red_eye(x, y, (o.distance(now) / side).max(0.01));
            }
        } else if resp.clicked()
            && let Some(now) = resp.interact_pointer_pos()
        {
            let (x, y) = to_frac(now);
            self.add_red_eye(x, y, 0.03);
        }
    }

    /// The crop box over the picture at `r` (the straightened frame): everything else inside
    /// `outer` dimmed, thirds lines, handles to drag.
    fn crop_ui(&mut self, ui: &mut Ui, r: Rect, outer: Rect) {
        let c = self.edits.crop;
        let at = |x: f32, y: f32| pos2(r.left() + x * r.width(), r.top() + y * r.height());
        let cr = Rect::from_min_max(at(c.l, c.t), at(c.r, c.b));
        let p = ui.painter();
        let dim = Color32::from_black_alpha(150);
        let o = outer.union(r);
        for d in [
            Rect::from_min_max(o.min, pos2(o.right(), cr.top())),
            Rect::from_min_max(pos2(o.left(), cr.bottom()), o.max),
            Rect::from_min_max(pos2(o.left(), cr.top()), pos2(cr.left(), cr.bottom())),
            Rect::from_min_max(pos2(cr.right(), cr.top()), pos2(o.right(), cr.bottom())),
        ] {
            p.rect_filled(d, 0, dim);
        }
        let thin = Stroke::new(1.0, Color32::from_white_alpha(140));
        for k in [1.0 / 3.0, 2.0 / 3.0] {
            p.vline(cr.left() + cr.width() * k, cr.y_range(), thin);
            p.hline(cr.x_range(), cr.top() + cr.height() * k, thin);
        }
        p.rect_stroke(cr, 0, Stroke::new(1.5, Color32::WHITE), egui::StrokeKind::Inside);
        for corner in [cr.left_top(), cr.right_top(), cr.left_bottom(), cr.right_bottom()] {
            let sx = if corner.x == cr.left() { 1.0 } else { -1.0 };
            let sy = if corner.y == cr.top() { 1.0 } else { -1.0 };
            let thick = Stroke::new(4.0, Color32::WHITE);
            p.line_segment([corner, corner + vec2(18.0 * sx, 0.0)], thick);
            p.line_segment([corner, corner + vec2(0.0, 18.0 * sy)], thick);
        }
        let resp = ui.interact(cr.expand(GRAB), egui::Id::unique("photo_edit_crop"), Sense::drag());
        if let Some(pos) = resp.hover_pos().or(resp.interact_pointer_pos()) {
            let g = self.grab.unwrap_or_else(|| grab_at(cr, pos));
            ui.ctx().set_cursor_icon(match g {
                Grab::Move => egui::CursorIcon::Grab,
                Grab::Edges(l, t, rr, b) if (l && t) || (rr && b) => egui::CursorIcon::ResizeNwSe,
                Grab::Edges(l, t, rr, b) if (rr && t) || (l && b) => egui::CursorIcon::ResizeNeSw,
                Grab::Edges(l, _, rr, _) if l || rr => egui::CursorIcon::ResizeHorizontal,
                _ => egui::CursorIcon::ResizeVertical,
            });
        }
        if resp.drag_started()
            && let Some(pos) = resp.interact_pointer_pos()
        {
            self.grab = Some(grab_at(cr, pos));
        }
        if resp.dragged()
            && let Some(g) = self.grab
        {
            let d = resp.drag_delta();
            let (dx, dy) = (d.x / r.width().max(1.0), d.y / r.height().max(1.0));
            self.edits.crop = drag_crop(self.edits.crop, g, dx, dy, self.aspect_ratio(), r.width() / r.height().max(1.0));
        }
        if resp.drag_stopped() {
            self.grab = None;
        }
    }

    /// The shared side panel on the right of `area` (the editor under its top bar).
    fn panel_ui(&mut self, ui: &mut Ui, area: Rect) {
        let look = starbase_design::ui::Look::DARK;
        let mut open = true;
        let sp = starbase_design::ui::side_panel(ui, &look, PANEL_ID, "", area, &mut open, |ui| {
            house::form_style(ui);
            let tabs = [Tab::Crop, Tab::Adjust, Tab::Filters];
            let mut tab = tabs.iter().position(|t| *t == self.tab).unwrap_or(1);
            let items = [("crop", "Crop", "C"), ("tune", "Adjust", "A"), ("photo_filter", "Filters", "F")];
            if house::icon_tabs(ui, &mut tab, &items) {
                self.tab = tabs[tab];
            }
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                ui.set_width(ui.available_width() - house::SCROLL_ROOM);
                match self.tab {
                    Tab::Crop => self.crop_panel(ui),
                    Tab::Adjust => self.adjust_panel(ui),
                    Tab::Filters => self.filters_panel(ui),
                }
            });
        });
        house::target(ui.ctx(), "photo_edit:panel", sp.rect);
        let _ = open;
    }

    /// The title row's "⋮" menu (far right): "Reset all edits" (back to the original; one undo
    /// step, so a slip is not lost) and the shortcut list.
    fn more_menu(&mut self, ui: &mut Ui) {
        let mut reset = false;
        {
            let more = house::icon_button(ui, "more_vert", "More", false);
            house::target(ui.ctx(), "photo_edit:menu", more.rect);
            let enabled = !self.edits.is_identity();
            egui::Popup::menu(&more).show(|ui| {
                house::menu(ui, 220.0);
                if house::menu_row(ui, None, "Reset all edits", "", enabled) {
                    reset = true;
                    ui.close();
                }
                if house::menu_row(ui, None, "Keyboard shortcuts", "?", true) {
                    self.ask = Some(Ask::Shortcuts);
                    ui.close();
                }
            });
        }
        if reset {
            self.reset();
        }
    }

    /// The strip under the picture in Crop: Rotate left, the straighten ruler, Flip.
    fn crop_tools_ui(&mut self, ui: &mut Ui, r: Rect) {
        let mid = r.center().x;
        let ruler_w = (r.width() - 220.0).clamp(120.0, 380.0);
        let ruler = Rect::from_center_size(pos2(mid, r.top() + 46.0), vec2(ruler_w, 28.0));
        let text = format!("Straighten  {:+.1}\u{B0}", self.edits.angle);
        ui.painter().text(pos2(mid, r.top() + 14.0), egui::Align2::CENTER_CENTER, text, egui::FontId::proportional(house::NOTE), theme::text_dim());
        let mut angle = self.edits.angle;
        if ruler_ui(ui, ruler, &mut angle) {
            self.edits.angle = angle;
        }
        house::target(ui.ctx(), "photo_edit:ruler", ruler);
        let spot = |x: f32| Rect::from_min_size(pos2(x, r.top() + 30.0), vec2(44.0, 32.0));
        let mut left = ui.new_child(egui::UiBuilder::new().max_rect(spot(ruler.left() - 56.0)).layout(Layout::left_to_right(Align::Center)));
        house::form_style(&mut left);
        let rot = bar_icon(&mut left, "rotate_left", "Rotate left (R)", true);
        house::target(left.ctx(), "photo_edit:rotate", rot.rect);
        if rot.clicked() {
            self.rotate();
        }
        let mut right = ui.new_child(egui::UiBuilder::new().max_rect(spot(ruler.right() + 12.0)).layout(Layout::left_to_right(Align::Center)));
        house::form_style(&mut right);
        let flip = bar_icon(&mut right, "flip", "Flip (H)", true);
        house::target(right.ctx(), "photo_edit:flip", flip.rect);
        if flip.clicked() {
            self.flip();
        }
    }

    fn crop_panel(&mut self, ui: &mut Ui) {
        house::caps(ui, "Aspect ratio");
        let current = self.edits.aspect.map_or_else(|| "free".to_string(), name_of);
        for (name, label) in ASPECTS {
            let on = current == name;
            let (clicked, rect) = ratio_row(ui, label, on);
            house::target(ui.ctx(), &format!("photo_edit:ratio:{name}"), rect);
            if clicked {
                self.set_aspect(name);
            }
        }
        house::gap(ui);
        house::caps(ui, "Orientation");
        let can = self.can_turn();
        ui.add_enabled_ui(can, |ui| {
            ui.horizontal(|ui| {
                for (label, tall) in [("Wide", false), ("Tall", true)] {
                    let (clicked, rect) = chip_rect(ui, label, can && self.tall == tall);
                    house::target(ui.ctx(), &format!("photo_edit:{}", label.to_lowercase()), rect);
                    if clicked {
                        self.set_tall(tall);
                    }
                }
            });
        });
        if !can {
            house::note(ui, "Pick 4:3, 3:2, 16:9 or 4:5 to turn it wide or tall.");
        }
        house::gap(ui);
        let full = self.edits.crop.is_full();
        let reset = ui.add_enabled(!full, house::secondary_in("Reset crop", paint::accent()));
        house::target(ui.ctx(), "photo_edit:reset_crop", reset.rect);
        if reset.clicked() {
            self.reset_crop();
        }
        house::gap(ui);
        house::note(
            ui,
            "Drag the corners or edges of the box on the picture, or drag inside it to move it. The arrow keys nudge the box (Shift for more).",
        );
    }

    fn adjust_panel(&mut self, ui: &mut Ui) {
        house::caps(ui, "Quick fixes");
        ui.horizontal_wrapped(|ui| {
            let auto = ui.add(quick_fix("Auto fix", false)).on_hover_text("Set brightness, contrast and colour balance from the picture");
            self.hits[0] = Some(auto.rect);
            house::target(ui.ctx(), "photo_edit:auto", auto.rect);
            if auto.clicked() {
                self.auto();
            }
            let possible = self.red_eye_possible();
            let red = ui.add(quick_fix("Red eye", self.red_eye_on && possible));
            let (clicked, rect) = (red.clicked(), red.rect);
            self.hits[1] = Some(rect);
            house::target(ui.ctx(), "photo_edit:red_eye", rect);
            if clicked && possible {
                self.red_eye_on = !self.red_eye_on;
            }
        });
        if !self.red_eye_possible() {
            house::note(ui, "Red eye works on the picture before it is turned or cropped: reset those first.");
        } else if self.red_eye_on {
            house::note(ui, "Click an eye, or drag a circle around it. Undo takes it back.");
        }
        for g in 0..GROUPS.len() {
            house::gap(ui);
            let key = GROUPS[g].0;
            let changed = self.group_changed(g);
            let mut reset = false;
            ui.horizontal(|ui| {
                let icon = if self.folded[g] { "chevron_right" } else { "expand_more" };
                let head = ui.add(house::quiet_with(Some(icon), GROUPS[g].1, false)).on_hover_text("Fold or unfold this group");
                house::target(ui.ctx(), &format!("photo_edit:group:{key}"), head.rect);
                if head.clicked() {
                    self.folded[g] = !self.folded[g];
                }
                if changed {
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let r = ui.add(house::quiet_in("Reset", paint::accent())).on_hover_text("Put this group's sliders back to 0");
                        house::target(ui.ctx(), &format!("photo_edit:group_reset:{key}"), r.rect);
                        reset = r.clicked();
                    });
                }
            });
            if reset {
                self.reset_group(g);
            }
            if self.folded[g] {
                continue;
            }
            if key == "light" {
                self.histogram_chart(ui);
            }
            for k in knobs().iter().filter(|k| GROUPS[g].2.contains(&k.key)) {
                let mut v = (k.get)(&self.edits);
                let exposure = k.key == "exposure";
                let fmt = move |v: f32| shown(exposure, v);
                let step = if exposure { 0.05 } else { 1.0 };
                let (changed, rect) = slider_row(ui, k.label, &mut v, k.min, k.max, (0.0, step), fmt);
                house::target(ui.ctx(), &format!("photo_edit:slider:{}", k.key), rect);
                if changed {
                    (k.set)(&mut self.edits, v);
                }
                ui.add_space(house::XS);
            }
        }
        // Room under the last slider so it never sits against the panel's edge.
        ui.add_space(house::XL);
    }

    /// A small chart of the preview's tones: luminance filled, red, green and blue as lines.
    fn histogram_chart(&self, ui: &mut Ui) {
        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 64.0), Sense::hover());
        house::target(ui.ctx(), "photo_edit:histogram", rect);
        let p = ui.painter();
        p.rect_filled(rect, 4.0, theme::menu_hover());
        if let Some(h) = &self.hist {
            let top = h.iter().flatten().copied().max().unwrap_or(1).max(1) as f32;
            let at = |i: usize, v: u32| {
                pos2(rect.left() + rect.width() * (i as f32 + 0.5) / 256.0, rect.bottom() - 2.0 - (rect.height() - 4.0) * (v as f32 / top).sqrt())
            };
            for (i, &n) in h[0].iter().enumerate() {
                p.line_segment(
                    [pos2(at(i, 0).x, rect.bottom() - 2.0), at(i, n)],
                    Stroke::new(rect.width() / 256.0, theme::text_dim().gamma_multiply(0.6)),
                );
            }
            // The red/green/blue lines name the channels, so they are fixed colours on purpose.
            for (c, col) in [(1, Color32::from_rgb(230, 90, 90)), (2, Color32::from_rgb(90, 200, 110)), (3, Color32::from_rgb(100, 140, 240))] {
                let line: Vec<egui::Pos2> = (0..256).map(|i| at(i, h[c][i])).collect();
                p.add(egui::Shape::line(line, Stroke::new(1.0, col.gamma_multiply(0.8))));
            }
        }
        ui.add_space(house::XS);
    }

    fn filters_panel(&mut self, ui: &mut Ui) {
        let current = self.edits.filter.map(|f| name_of(f.name));
        let side = ((ui.available_width() - 2.0 * house::S) / 3.0).floor();
        let mut picked: Option<Option<&str>> = None;
        let mut row = |ui: &mut Ui, items: &[(Option<&'static str>, &'static str, Option<usize>)]| {
            ui.horizontal(|ui| {
                for (name, label, tex) in items {
                    let on = current.as_deref() == *name;
                    ui.vertical(|ui| {
                        ui.set_width(side);
                        let (r, resp) = ui.allocate_exact_size(vec2(side, side), Sense::click());
                        let p = ui.painter();
                        let t = match tex {
                            Some(i) => self.filter_tex.get(*i),
                            None => self.original.as_ref(),
                        };
                        p.rect_filled(r, 8, theme::menu_hover());
                        if let Some(t) = t {
                            let [w, h] = t.size();
                            p.image(t.id(), r, super::photos::cover_uv(w as f32, h as f32), Color32::WHITE);
                        }
                        if on {
                            p.rect_stroke(r, 8, Stroke::new(3.0, paint::accent()), egui::StrokeKind::Inside);
                        } else if resp.hovered() {
                            p.rect_stroke(r, 8, Stroke::new(1.0, theme::edge()), egui::StrokeKind::Inside);
                        }
                        let resp = resp.on_hover_text(*label);
                        resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, on, *label));
                        let colour = if on { paint::accent() } else { theme::text() };
                        let (cap, _) = ui.allocate_exact_size(vec2(side, 18.0), Sense::hover());
                        ui.painter().text(cap.left_center(), egui::Align2::LEFT_CENTER, *label, egui::FontId::proportional(house::NOTE), colour);
                        if resp.clicked() {
                            picked = Some(*name);
                        }
                    });
                }
            });
        };
        let mut all: Vec<(Option<&'static str>, &'static str, Option<usize>)> = vec![(None, "None", None)];
        all.extend(FILTERS.iter().enumerate().map(|(i, (n, l))| (Some(*n), *l, Some(i))));
        for chunk in all.chunks(3) {
            row(ui, chunk);
        }
        if let Some(p) = picked {
            let amount = self.edits.filter.map_or(1.0, |f| f.amount);
            self.edits.filter = p.and_then(filter_from).map(|name| Filter { name, amount });
        }
        if let Some(f) = &mut self.edits.filter {
            house::gap(ui);
            let mut a = f.amount * 100.0;
            if slider_row(ui, "Strength", &mut a, 0.0, 100.0, (100.0, 1.0), |v| format!("{}", v.round() as i32)).0 {
                f.amount = (a / 100.0).clamp(0.0, 1.0);
            }
        }
    }

    fn ask_ui(&mut self, ctx: &egui::Context, store: &Backend) {
        let Some(ask) = self.ask.clone() else { return };
        let mut close = false;
        let (title, body, labels): (&str, String, &[&str]) = match ask {
            Ask::Discard => {
                ("Discard your changes?", "The edits you made since opening this picture will be lost.".into(), &["Keep editing", "Discard"])
            }
            Ask::Foreign => (
                "Edited in another program",
                format!(
                    "This picture also has edits from {}. Starbase keeps its own edits beside them: {} won't show Starbase's changes, and Starbase doesn't show its.",
                    self.foreign.join(", "),
                    if self.foreign.len() == 1 { self.foreign[0].as_str() } else { "those programs" }
                ),
                &["Cancel", "Save anyway"],
            ),
            Ask::Conflict => (
                "Changed somewhere else",
                "Someone changed this picture's edits since you opened it. Reload theirs? Your changes here will be lost.".into(),
                &["Keep editing", "Reload"],
            ),
            Ask::Copy => ("Save a copy", String::new(), &["Cancel", "Save copy"]),
            Ask::Shortcuts => ("Keyboard shortcuts", String::new(), &["Close"]),
        };
        let hit = house::dialog(ctx, "photo_edit_ask", 440.0, title, Some(&mut close), |ui| {
            if ask == Ask::Shortcuts {
                shortcut_list(ui);
            } else if ask == Ask::Copy {
                house::text(ui, "A new JPEG picture with these edits, next to this one. The original stays as it is.");
                if self.dirty() {
                    house::note(ui, "Your edits are not saved onto this picture: Save does that.");
                }
                house::gap(ui);
                ui.checkbox(&mut self.strip_location, RichText::new("Leave out the location (where it was taken)").size(house::BODY));
                house::note(ui, "Recommended when you share the copy.");
                house::gap(ui);
                house::label(ui, "Size", "");
                let sizes = [None, Some(4096), Some(2048), Some(1024)];
                let mut k = sizes.iter().position(|s| *s == self.max_side).unwrap_or(0);
                if house::select(ui, "photo_edit_size", 240.0, &mut k, &["Full size", "4096 px", "2048 px", "1024 px"], &[]) {
                    self.max_side = sizes[k];
                }
            } else {
                house::text(ui, &body);
            }
            house::actions_on(ui, labels, paint::accent(), paint::on_accent())
        });
        let enter = ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Enter));
        if close || hit == Some(0) || starbase_design::typing::consume_escape(ctx) {
            self.ask = None;
        } else if hit == Some(1) || enter {
            self.answer(ctx, store, true);
        }
    }
}

/// Every key the editor answers to: (keys, what it does). Kept next to `ui`'s key handling.
const SHORTCUTS: &[(&str, &str)] = &[
    ("Esc", "Close the editor (asks first if there are unsaved changes)"),
    ("Ctrl+S", "Save"),
    ("Ctrl+Shift+S", "Save a copy"),
    ("Ctrl+Z", "Undo"),
    ("Ctrl+Shift+Z  or  Ctrl+Y", "Redo"),
    ("Hold \\", "Compare with the original"),
    ("C  /  A  /  F", "Crop, Adjust, Filters tab"),
    ("R", "Crop tab: rotate left"),
    ("H", "Crop tab: flip"),
    ("Arrow keys", "Crop tab: nudge the crop box"),
    ("Shift + arrow keys", "Crop tab: nudge the crop box further"),
    ("Left / Right on a slider", "Nudge it (Shift: further)"),
    ("?", "This list"),
];

/// The two-column shortcut list for the dialog.
fn shortcut_list(ui: &mut Ui) {
    egui::Grid::new("photo_edit_shortcuts").num_columns(2).spacing(vec2(house::XL, house::S)).show(ui, |ui| {
        for (keys, what) in SHORTCUTS {
            ui.label(RichText::new(*keys).size(house::BODY).strong().color(theme::text()));
            ui.label(RichText::new(*what).size(house::BODY).color(theme::text_dim()));
            ui.end_row();
        }
    });
    house::target(ui.ctx(), "photo_edit:shortcuts", ui.min_rect());
}

/// An aspect preset from its contract name ("1:1", "free", …).
fn aspect_from(name: &str) -> Option<Aspect> {
    serde_json::from_value(json!(name)).ok()
}

/// A filter from its contract name ("bw", "sepia", …).
fn filter_from(name: &str) -> Option<FilterName> {
    serde_json::from_value(json!(name)).ok()
}

/// The contract name of an aspect or filter.
fn name_of<T: serde::Serialize>(v: T) -> String {
    serde_json::to_value(v).ok().and_then(|v| v.as_str().map(str::to_string)).unwrap_or_default()
}

/// The edits without the crop (the Crop tab shows the whole picture with the box over it).
fn uncropped(e: &Edits) -> Edits {
    let mut v = e.clone();
    v.crop = Crop::default();
    v
}

/// The edits without the crop and the straighten angle: what the Crop tab renders (the stage
/// turns it by the angle itself, so the whole tilted picture shows while straightening).
fn flat(e: &Edits) -> Edits {
    let mut v = uncropped(e);
    v.angle = 0.0;
    v
}

/// Width and height of the box around a `w` × `h` picture turned by `angle` degrees.
fn tilted_size(w: f32, h: f32, angle: f32) -> (f32, f32) {
    let a = angle.to_radians();
    let (s, c) = (a.sin().abs(), a.cos().abs());
    (w * c + h * s, w * s + h * c)
}

/// A `w` × `h` picture turned `angle` degrees clockwise and fitted into `area`: the box around
/// it and its corners (top-left, top-right, bottom-right, bottom-left of the picture).
fn tilted_quad(area: Rect, w: f32, h: f32, angle: f32) -> (Rect, [egui::Pos2; 4]) {
    let (bw, bh) = tilted_size(w, h, angle);
    let fit = (area.width() / bw.max(1.0)).min(area.height() / bh.max(1.0));
    let a = angle.to_radians();
    let (s, c) = (a.sin(), a.cos());
    let m = area.center();
    let (hw, hh) = (w * fit / 2.0, h * fit / 2.0);
    let turn = |x: f32, y: f32| pos2(m.x + c * x - s * y, m.y + s * x + c * y);
    let bound = Rect::from_center_size(m, vec2(bw, bh) * fit);
    (bound, [turn(-hw, -hh), turn(hw, -hh), turn(hw, hh), turn(-hw, hh)])
}

/// The largest crop of shape `aspect` (width / height in pixels) around `c`'s middle, inside the
/// picture, whose own shape is `frame` (width / height).
fn fit_aspect(c: Crop, aspect: f32, frame: f32) -> Crop {
    // In fractions, a crop w × h has the pixel shape (w / h) · frame.
    let want = aspect / frame.max(1e-6);
    let (cx, cy) = ((c.l + c.r) / 2.0, (c.t + c.b) / 2.0);
    let (mut w, mut h) = (c.r - c.l, c.b - c.t);
    if w / h > want {
        w = h * want;
    } else {
        h = w / want;
    }
    // Never bigger than the picture.
    if w > 1.0 {
        h /= w;
        w = 1.0;
    }
    if h > 1.0 {
        w /= h;
        h = 1.0;
    }
    let l = (cx - w / 2.0).clamp(0.0, 1.0 - w);
    let t = (cy - h / 2.0).clamp(0.0, 1.0 - h);
    Crop { l, t, r: l + w, b: t + h }
}

/// Which part of the crop box `pos` grabs: an edge or corner near the border, else the inside.
fn grab_at(cr: Rect, pos: egui::Pos2) -> Grab {
    let l = (pos.x - cr.left()).abs() <= GRAB;
    let r = !l && (pos.x - cr.right()).abs() <= GRAB;
    let t = (pos.y - cr.top()).abs() <= GRAB;
    let b = !t && (pos.y - cr.bottom()).abs() <= GRAB;
    if l || r || t || b { Grab::Edges(l, t, r, b) } else { Grab::Move }
}

/// The crop after dragging `g` by (`dx`, `dy`) (fractions of the picture), keeping `aspect`
/// (pixels) when one is chosen; `frame` is the picture's own width / height.
fn drag_crop(c: Crop, g: Grab, dx: f32, dy: f32, aspect: Option<f32>, frame: f32) -> Crop {
    let mut n = c;
    match g {
        Grab::Move => {
            let (w, h) = (c.r - c.l, c.b - c.t);
            n.l = (c.l + dx).clamp(0.0, 1.0 - w);
            n.t = (c.t + dy).clamp(0.0, 1.0 - h);
            n.r = n.l + w;
            n.b = n.t + h;
            return n;
        }
        Grab::Edges(l, t, r, b) => {
            if l {
                n.l = (c.l + dx).clamp(0.0, c.r - MIN_CROP);
            }
            if r {
                n.r = (c.r + dx).clamp(c.l + MIN_CROP, 1.0);
            }
            if t {
                n.t = (c.t + dy).clamp(0.0, c.b - MIN_CROP);
            }
            if b {
                n.b = (c.b + dy).clamp(c.t + MIN_CROP, 1.0);
            }
            let Some(a) = aspect else { return n };
            // Keep the shape: the side dragged leads, the other follows (from the fixed edge).
            let want = a / frame.max(1e-6);
            let (w, h) = (n.r - n.l, n.b - n.t);
            if (l || r) && !(t || b) || ((l || r) && (t || b) && dx.abs() >= dy.abs()) {
                let mut nh = w / want;
                if t {
                    nh = nh.min(n.b);
                    n.t = n.b - nh;
                } else {
                    nh = nh.min(1.0 - n.t);
                    n.b = n.t + nh;
                }
                let nw = nh * want;
                if l { n.l = n.r - nw } else { n.r = n.l + nw }
            } else {
                let mut nw = h * want;
                if l {
                    nw = nw.min(n.r);
                    n.l = n.r - nw;
                } else {
                    nw = nw.min(1.0 - n.l);
                    n.r = n.l + nw;
                }
                let nh = nw / want;
                if t { n.t = n.b - nh } else { n.b = n.t + nh }
            }
        }
    }
    n
}

/// What an Adjust slider shows: every one on the same -100..+100 scale. Brightness is stored in
/// stops (-5..+5), so it is shown times 20.
fn shown(exposure: bool, v: f32) -> String {
    let v = if exposure { v * 20.0 } else { v };
    match v.round() as i32 {
        0 => "0".to_string(),
        n => format!("{n:+}"),
    }
}

/// A slider row: the label, its value at the right, the shared slider under them (filled from
/// the middle when the range crosses 0). A double click puts it back to `default`. True when the
/// value changed.
fn slider_row(ui: &mut Ui, label: &str, v: &mut f32, min: f32, max: f32, (default, step): (f32, f64), fmt: impl Fn(f32) -> String) -> (bool, Rect) {
    use starbase_design::ui as dui;
    let slider = dui::Slider::new(label, min, max).step(step).reset(default).fill(dui::Fill::Centre).colours(dui::DARK_RAIL, paint::accent());
    let r = dui::slider_row(ui, (theme::text(), theme::text_dim()), label, &fmt(*v), slider, v);
    (r.changed(), r.rect)
}

/// A pill-shaped choice (aspect presets, Red eye): the shared quiet button, lit when `on`.
/// A Quick fixes button: the house outlined pill in the editor's accent, filled while it is on.
fn quick_fix(label: &str, on: bool) -> starbase_design::ui::Pill {
    let pill = house::secondary_in(label, paint::accent());
    if on { pill.fill(paint::accent().gamma_multiply(0.25)) } else { pill }
}

fn chip_rect(ui: &mut Ui, label: &str, on: bool) -> (bool, Rect) {
    let r = ui.add(house::quiet_with(None, label, on));
    (r.clicked(), r.rect)
}

/// One line of the ratio list: the name, a tick when chosen.
fn ratio_row(ui: &mut Ui, label: &str, on: bool) -> (bool, Rect) {
    let (rect, r) = ui.allocate_exact_size(vec2(ui.available_width(), 32.0), Sense::click());
    r.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, on, label));
    if r.hovered() {
        ui.painter().rect_filled(rect, 6, Color32::from_white_alpha(14));
    }
    let ink = if on { paint::accent() } else { theme::text() };
    if on && let Some(tick) = crate::icons::icon("check") {
        let t = Rect::from_center_size(pos2(rect.left() + 16.0, rect.center().y), vec2(16.0, 16.0));
        tick.tint(ink).paint_at(ui, t);
    }
    ui.painter().text(pos2(rect.left() + 36.0, rect.center().y), egui::Align2::LEFT_CENTER, label, egui::FontId::proportional(house::BODY), ink);
    (r.clicked(), rect)
}

/// The straighten ruler: ticks every degree (longer every five), -45 to +45 across its width. A
/// click or drag puts the angle where the pointer is (to a tenth, sticking at 0); a double click is 0.
fn ruler_ui(ui: &mut Ui, r: Rect, angle: &mut f32) -> bool {
    let resp = ui.interact(r, egui::Id::NULL.with("photo_edit_ruler"), Sense::click_and_drag());
    // A press focuses the ruler; then Left / Right step the angle by one degree (Shift = five).
    if resp.is_pointer_button_down_on() || resp.clicked() {
        resp.request_focus();
    }
    resp.widget_info(|| egui::WidgetInfo::slider(true, f64::from(*angle), "Straighten"));
    let (x0, x1) = (r.left() + 8.0, r.right() - 8.0);
    let at = |deg: f32| x0 + (x1 - x0) * ((deg + 45.0) / 90.0);
    let p = ui.painter_at(r.expand(2.0));
    for d in -45..=45 {
        let long = d % 5 == 0;
        let h = if long { 12.0 } else { 6.0 };
        p.vline(
            at(d as f32),
            r.center().y - h / 2.0..=r.center().y + h / 2.0,
            Stroke::new(1.0, Color32::from_white_alpha(if long { 150 } else { 70 })),
        );
    }
    let now = at(*angle);
    p.line_segment([pos2(now, r.top() + 2.0), pos2(now, r.bottom() - 2.0)], Stroke::new(2.0, paint::accent()));
    p.circle_filled(pos2(now, r.top() + 2.0), 3.0, paint::accent());
    let before = *angle;
    if resp.double_clicked() {
        *angle = 0.0;
    } else if (resp.dragged() || resp.clicked() || resp.is_pointer_button_down_on())
        && let Some(pos) = resp.interact_pointer_pos()
    {
        let deg = ((pos.x - x0) / (x1 - x0).max(1.0) * 90.0 - 45.0).clamp(-45.0, 45.0);
        let deg = (deg * 10.0).round() / 10.0;
        *angle = if deg.abs() < 0.4 { 0.0 } else { deg };
    }
    if resp.has_focus() {
        // Keep Left / Right for the ruler instead of letting egui move the focus along.
        ui.memory_mut(|m| m.set_focus_lock_filter(resp.id, egui::EventFilter { horizontal_arrows: true, ..Default::default() }));
        let step = ui.input_mut(|i| {
            let mut n = 0.0;
            for (mods, k) in [(Modifiers::SHIFT, 5.0), (Modifiers::NONE, 1.0)] {
                if i.consume_key(mods, Key::ArrowRight) {
                    n += k;
                }
                if i.consume_key(mods, Key::ArrowLeft) {
                    n -= k;
                }
            }
            n
        });
        if step != 0.0 {
            *angle = (angle.round() + step).clamp(-45.0, 45.0);
        }
    }
    if resp.has_focus() {
        ui.painter().rect_stroke(r.expand(2.0), 4.0, Stroke::new(1.0, paint::accent()), egui::StrokeKind::Outside);
    }
    *angle != before
}

/// An icon button of the top bar (the shared one), greyed when not `enabled`, named by its tip.
fn bar_icon(ui: &mut Ui, icon: &str, tip: &str, enabled: bool) -> egui::Response {
    let r = ui.add_enabled_ui(enabled, |ui| house::icon_button(ui, icon, tip, false)).inner;
    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, tip));
    r
}

fn to_color_image(img: &RgbaImage) -> egui::ColorImage {
    egui::ColorImage::from_rgba_unmultiplied([img.width() as usize, img.height() as usize], img.as_raw())
}

/// Wall-clock milliseconds, for measuring a render.
fn now_ms() -> f64 {
    #[cfg(target_arch = "wasm32")]
    {
        js_sys::Date::now()
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64() * 1000.0)
    }
}

/// Decodes the picture (the browser on the web, a thread on the desktop) into the inbox.
fn decode(bytes: Vec<u8>, max: u32, inbox: Arc<Mutex<Vec<Got>>>, ctx: egui::Context) {
    #[cfg(target_arch = "wasm32")]
    wasm_bindgen_futures::spawn_local(async move {
        let img = super::photos::decode_web(bytes, max).await;
        Editor::push(&inbox, &ctx, Got::Source(img));
    });
    #[cfg(not(target_arch = "wasm32"))]
    std::thread::spawn(move || {
        let img = super::photos::decode_native(&bytes, max);
        Editor::push(&inbox, &ctx, Got::Source(img));
    });
}

// ------------------------------------------------------------ the viewer's side

/// One frame of the editor over the viewer: what it saved goes to the grid.
pub(super) fn ui(pm: &mut PhotoMode, ctx: &egui::Context, store: &Backend) {
    let Some(mut ed) = pm.editor.take() else { return };
    let out = ed.ui(ctx, store);
    if std::mem::take(&mut ed.relist)
        && let Some(f) = pm.folder.clone()
    {
        pm.list(ctx, store, &f);
    }
    match out {
        Outcome::Open => pm.editor = Some(ed),
        Outcome::Closed => {
            if let Some(id) = ed.open_copy.take() {
                // The listing was asked for when the copy was made; the viewer moves to the copy when it arrives.
                pm.open_when_listed = Some(id);
                pm.show_listed_copy();
            }
        }
        Outcome::Saved(v) => pm.edited(&ed.id, v),
    }
}

/// The editor's own colours (card #95 PR 1). The editor opens over Photo Mode's viewer, which is
/// always dark, so these are the dark design tokens there; the light ones only where no dark look
/// is on (the unit tests). Every other colour comes from `theme`'s dark-aware functions.
mod paint {
    use crate::theme;
    use egui::Color32;
    use starbase_design::current::photos as tok;
    use starbase_design::current::sheets as ds;

    /// Buttons' text, selected outlines, slider fill.
    pub fn accent() -> Color32 {
        if theme::photo_dark() { theme::rgb(tok::EDIT_ACCENT) } else { super::super::ACCENT }
    }

    /// Text on a filled accent button.
    pub fn on_accent() -> Color32 {
        if theme::photo_dark() { theme::rgb(tok::EDIT_ON_ACCENT) } else { theme::rgb(ds::ON_ACCENT) }
    }

    /// Behind the picture.
    pub fn stage() -> Color32 {
        if theme::photo_dark() { theme::rgb(tok::EDIT_STAGE) } else { theme::MENU_HOVER }
    }

    /// For the test hook: the colours being painted now, so a check can prove there is no light area.
    #[cfg_attr(not(any(test, target_arch = "wasm32")), allow(dead_code, reason = "the test hook is the web app's"))]
    pub fn snapshot() -> serde_json::Value {
        let hex = |c: Color32| format!("#{:02X}{:02X}{:02X}", c.r(), c.g(), c.b());
        serde_json::json!({
            "dark": theme::photo_dark(),
            "page": hex(theme::page()),
            "bars": hex(theme::page()),
            "stage": hex(stage()),
            "panel": hex(theme::card()),
            "accent": hex(accent()),
            "text": hex(theme::text()),
        })
    }
}

/// Opens the editor on the picture the viewer shows.
pub(super) fn open(pm: &mut PhotoMode, ctx: &egui::Context, store: &Backend) {
    let Some(i) = pm.viewer.as_ref().map(|v| v.index()) else { return };
    let Some(p) = pm.pics.get(i) else { return };
    if matches!(p.state.as_str(), "failed" | "unsupported") {
        return;
    }
    pm.editor = Some(Editor::open(ctx, store, &p.id.clone(), &p.name.clone()));
}

#[cfg_attr(not(any(test, target_arch = "wasm32")), allow(dead_code, reason = "the test hook is the web app's; tests use it too"))]
impl Editor {
    /// The test hook's view (app/TESTING.md).
    pub(super) fn test_state(&self) -> Json {
        json!({
            "open": true,
            "id": self.id,
            "tab": self.tab.name(),
            "edits": self.edits,
            "dirty": self.dirty(),
            "unsaved": self.unsaved(),
            "panelHeader": false,
            "menuInTitleRow": true,
            "copied": self.copied.is_some(),
            "writable": self.writable,
            "whyNot": self.why_not,
            "foreign": self.foreign,
            "loaded": self.loaded,
            "source": self.src.as_ref().map(|s| [s.width(), s.height()]),
            "saving": self.saving,
            "ask": self.ask.as_ref().map(Ask::name),
            "error": self.error,
            "message": self.message,
            "copyId": self.copy_id,
            "stripLocation": self.strip_location,
            "openCopyLink": self.error.is_none() && self.message.is_some() && self.copy_id.is_some(),
            "comparing": self.comparing,
            "pictureHold": self.picture_hold,
            "redEyeTool": self.red_eye_on,
            "hits": self.hits.map(|h| h.map(|r| [r.left(), r.top(), r.right(), r.bottom()])),
            "canUndo": self.can_undo(),
            "canRedo": self.can_redo(),
            "renderMs": (self.render_ms * 100.0).round() / 100.0,
            "renders": self.renders,
            "uploads": self.uploads,
            "preview": match &self.shown { None => "none", Some((_, true)) => "coarse", Some(_) => "full" },
            "colours": paint::snapshot(),
            // Card 95 PR 3: the panel is the shared side panel (targets photo_edit:panel, tab:<name>).
            "panel": { "shared": true, "tabs": ["Crop", "Adjust", "Filters"], "tabKeys": ["C", "A", "F"], "current": self.tab.name() },
            // Card 95 PR 4: Adjust groups (targets photo_edit:group:<g>, group_reset:<g>, slider:<key>, menu, auto, red_eye).
            "adjust": {
                "histogram": self.hist.as_ref().map(|h| json!({"pixels": h[0].iter().sum::<u32>(), "lumaMean": hist_mean(&h[0]), "lumaMin": h[0].iter().position(|&n| n > 0), "lumaMax": h[0].iter().rposition(|&n| n > 0)})),
                "groups": GROUPS.iter().enumerate().map(|(i, g)| json!({"key": g.0, "folded": self.folded[i], "changed": self.group_changed(i)})).collect::<Vec<_>>(),
                "sliderFrom": "middle",
                "arrowStep": 1,
                "resetAllIn": "menu",
            },
            // Card 95 PR 5: Crop (targets photo_edit:ruler, rotate, flip, ratio:<name>, wide, tall, reset_crop).
            "crop": {
                "ratio": self.edits.aspect.map_or_else(|| "free".to_string(), name_of),
                "tall": self.tall,
                "canTurn": self.can_turn(),
                "full": self.edits.crop.is_full(),
                "angle": self.edits.angle,
                "ratios": ASPECTS.map(|a| a.0),
                "keys": { "rotate": "R", "flip": "H", "nudge": "arrows", "bigNudge": "Shift+arrows" },
                "nudgeStep": NUDGE,
            },
            // Card 95 PR 2: every action is in the top bar; these say what it shows.
            "bar": {
                "bottomBar": false,
                "unsavedDot": self.unsaved(),
                "strip": self.error.as_ref().or(self.message.as_ref()),
                "saveEnabled": self.writable && !self.saving,
                "copyEnabled": self.writable && !self.saving,
                "keys": { "save": "Ctrl+S", "copy": "Ctrl+Shift+S", "close": "Esc" },
            },
        })
    }

    /// The test hook's commands (`home:photos:edit:<what>`): `tab {tab}`, `set {fields…}`,
    /// `slider {key, value}`, `undo`, `redo`, `reset`, `compare {on}`, `cancel`, `save`, `copy
    /// {strip_location, max_side}`, `ask_copy`, `answer {yes}`, `aspect {name}`, `rotate`, `flip`, `orientation {tall}`, `reset_crop`, `nudge {dx, dy}`, `auto`, `redeye {x, y, r}`, `redeye_tool {on}`.
    pub(super) fn test_run(&mut self, ctx: &egui::Context, store: &Backend, what: &str, params: &Json) -> Result<(), String> {
        let s = |k: &str| params.get(k).and_then(Json::as_str).map(str::to_string);
        match what {
            "tab" => self.tab = Tab::from_name(&s("tab").unwrap_or_default()).ok_or("tab is crop, adjust or filters")?,
            "set" => self.set_json(params)?,
            "slider" => {
                let key = s("key").ok_or("slider needs {key, value}")?;
                let v = params.get("value").and_then(Json::as_f64).ok_or("slider needs {key, value}")? as f32;
                let k = knobs().into_iter().find(|k| k.key == key).ok_or_else(|| format!("no slider `{key}`"))?;
                (k.set)(&mut self.edits, v);
                self.settle(false);
            }
            "auto" => self.auto(),
            "redeye" => {
                let g = |k: &str, d: f64| params.get(k).and_then(Json::as_f64).unwrap_or(d) as f32;
                self.add_red_eye(g("x", 0.5), g("y", 0.5), g("r", 0.03));
            }
            "redeye_tool" => self.red_eye_on = params.get("on").and_then(Json::as_bool).unwrap_or(true),
            "undo" => self.do_undo(),
            "redo" => self.do_redo(),
            "reset" => self.reset(),
            "group_reset" => {
                let g = s("group").and_then(|g| GROUPS.iter().position(|x| x.0 == g)).ok_or("group_reset needs {group: light|colour}")?;
                self.reset_group(g);
            }
            "compare" => self.compare_held = params.get("on").and_then(Json::as_bool).unwrap_or(true),
            "cancel" => self.cancel(),
            "ask_copy" => self.ask_copy(),
            "save" => self.save(ctx, store),
            "copy" => {
                if let Some(b) = params.get("strip_location").and_then(Json::as_bool) {
                    self.strip_location = b;
                }
                self.max_side = params.get("max_side").and_then(Json::as_u64).map(|v| v as u32);
                self.copy(ctx, store);
            }
            "answer" => {
                let yes = params.get("yes").and_then(Json::as_bool).unwrap_or(true);
                if yes {
                    self.answer(ctx, store, true);
                } else {
                    self.ask = None;
                }
            }
            "aspect" => {
                self.set_aspect(&s("name").ok_or("aspect needs {name}")?);
                self.settle(false);
            }
            "rotate" => {
                self.rotate();
                self.settle(false);
            }
            "flip" => {
                self.flip();
                self.settle(false);
            }
            "orientation" => {
                self.set_tall(params.get("tall").and_then(Json::as_bool).ok_or("orientation needs {tall}")?);
                self.settle(false);
            }
            "reset_crop" => {
                self.reset_crop();
                self.settle(false);
            }
            "nudge" => {
                let g = |k: &str| params.get(k).and_then(Json::as_f64).unwrap_or(0.0) as f32;
                self.nudge(g("dx"), g("dy"));
                self.settle(false);
            }
            _ => return Err(format!("unknown editor command `{what}`")),
        }
        ctx.request_repaint();
        Ok(())
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, reason = "tests")]

    use std::cell::RefCell;
    use std::rc::Rc;

    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;

    use super::*;
    use crate::store::{Answer, Done, Store};

    /// One call to the fake server: method, address, If-Match, body.
    type Call = (Method, String, Option<String>, Option<Json>);

    /// A server that answers from a script and remembers what it was asked.
    #[derive(Default)]
    struct Fake {
        calls: RefCell<Vec<Call>>,
        get: RefCell<Option<Answer>>,
        put: RefCell<Vec<Answer>>,
    }

    impl Store for Fake {
        fn call(&self, ctx: &egui::Context, method: Method, url: &str, body: Option<Vec<u8>>, done: Done) {
            self.call_if(ctx, method, url, body, None, done);
        }
        fn call_if(&self, _ctx: &egui::Context, method: Method, url: &str, body: Option<Vec<u8>>, if_match: Option<String>, done: Done) {
            let body = body.and_then(|b| serde_json::from_slice(&b).ok());
            self.calls.borrow_mut().push((method, url.to_string(), if_match, body));
            let a = match method {
                Method::Get if url.contains("/raw") => Ok((404, Vec::new())),
                Method::Get => self.get.borrow().clone().unwrap_or(Ok((404, Vec::new()))),
                Method::Put => self.put.borrow_mut().pop().unwrap_or(Ok((500, Vec::new()))),
                _ => Ok((200, br#"{"path":"ada/Pics/pic (edited).jpg","id":"x2"}"#.to_vec())),
            };
            done(a);
        }
        fn open(&self, _: &str, _: &str) -> Result<(), String> {
            Ok(())
        }
        fn new_file(&self, _: &str, _: bool) -> Result<(), String> {
            Ok(())
        }
        fn pick_files(&self, _: Box<dyn Fn(String, Vec<u8>)>) {}
        fn download(&self, _: &str, _: &[u8]) -> Result<(), String> {
            Ok(())
        }
        fn setting(&self, _: &str) -> Option<String> {
            None
        }
        fn set_setting(&self, _: &str, _: &str) {}
        fn has_photos(&self) -> bool {
            true
        }
    }

    struct St {
        ed: Editor,
        store: Backend,
        fake: Rc<Fake>,
        out: Vec<Outcome>,
    }

    fn reply(writable: bool, foreign: &[&str]) -> Answer {
        Ok((200, json!({ "edits": {"exposure": 0.5}, "etag": "e1", "writable": writable, "foreign": foreign }).to_string().into_bytes()))
    }

    fn harness(get: Answer) -> Harness<'static, St> {
        let fake = Rc::new(Fake::default());
        *fake.get.borrow_mut() = Some(get);
        let store = Backend(fake.clone());
        let ctx = egui::Context::default();
        let mut ed = Editor::open(&ctx, &store, "p1", "pic.jpg");
        ed.set_source(&egui::ColorImage::new([64, 48], vec![Color32::from_rgb(120, 90, 60); 64 * 48]));
        // 1/60 s a frame, so two quick clicks fit egui's 0.3 s double-click window (the default
        // step is 0.5 s a frame).
        let mut h = Harness::builder().with_size(vec2(1280.0, 800.0)).with_step_dt(1.0 / 60.0).build_ui_state(
            |ui, st: &mut St| {
                let o = st.ed.ui(ui.ctx(), &st.store);
                if o != Outcome::Open {
                    st.out.push(o);
                }
            },
            St { ed, store, fake, out: Vec::new() },
        );
        h.run();
        h
    }

    #[test]
    fn opens_with_the_saved_edits_and_closes_clean() {
        let mut h = harness(reply(true, &[]));
        let st = h.state();
        assert!(st.ed.loaded && st.ed.writable);
        assert_eq!(st.ed.edits.exposure, 0.5);
        assert!(!st.ed.dirty());
        assert_eq!(st.ed.test_state()["preview"], "full");
        let calls = st.fake.calls.borrow().iter().map(|c| c.1.clone()).collect::<Vec<_>>();
        assert_eq!(calls, vec!["api/photos/edits/p1", "api/files/p1/raw"]);
        h.get_by_label("Close (Esc)").click();
        h.run();
        assert_eq!(h.state().out, vec![Outcome::Closed], "nothing changed: closes without asking");
    }

    #[test]
    fn a_slider_changes_the_edits_and_a_drag_is_one_undo_step() {
        let mut h = harness(reply(true, &[]));
        let c = egui::Context::default();
        let store = h.state().store.clone();
        h.state_mut().ed.test_run(&c, &store, "slider", &json!({"key": "contrast", "value": 30})).unwrap();
        h.state_mut().ed.test_run(&c, &store, "slider", &json!({"key": "temperature", "value": -20})).unwrap();
        h.run();
        let ed = &h.state().ed;
        assert_eq!((ed.edits.contrast, ed.edits.temperature), (30, -20));
        assert!(ed.dirty() && ed.can_undo());
        // A drag (pointer held) settles once, when let go.
        let ed = &mut h.state_mut().ed;
        ed.edits.shadows = 10;
        ed.settle(true);
        ed.edits.shadows = 40;
        ed.settle(true);
        ed.settle(false);
        assert_eq!(ed.undo.len(), 3, "two slider commands and one drag");
        ed.do_undo();
        assert_eq!(ed.edits.shadows, 0);
        assert!(ed.test_run(&c, &store, "slider", &json!({"key": "nope", "value": 1})).is_err());
    }

    #[test]
    fn the_shared_slider_takes_shift_arrows_and_a_double_click_resets_it() {
        use egui::accesskit::Role;
        let mut h = harness(reply(true, &[]));
        h.state_mut().ed.tab = Tab::Adjust;
        h.run();
        let at = h.get_by_role_and_label(Role::Slider, "Contrast").rect().center();
        // A press focuses it (and sets the value under the pointer); then the arrows nudge it.
        press(&mut h, at, true);
        press(&mut h, at, false);
        let v0 = h.state().ed.edits.contrast;
        h.key_press(Key::ArrowRight);
        h.run();
        let v1 = h.state().ed.edits.contrast;
        assert_eq!(v1 - v0, 1, "{v0} -> {v1}");
        h.key_press_modifiers(Modifiers::SHIFT, Key::ArrowLeft);
        h.run();
        let v2 = h.state().ed.edits.contrast;
        assert_eq!(v1 - v2, 10, "Shift = ten steps: {v1} -> {v2}");
        // Move it away from 0, then a double click puts it back.
        for _ in 0..3 {
            h.key_press_modifiers(Modifiers::SHIFT, Key::ArrowRight);
            h.run();
        }
        assert_ne!(h.state().ed.edits.contrast, 0);
        let off = at + egui::vec2(40.0, 0.0);
        // One frame per event (see `click_step`): a press held over many frames is not a click.
        for _ in 0..2 {
            click_step(&mut h, off, true);
            click_step(&mut h, off, false);
        }
        h.run();
        assert_eq!(h.state().ed.edits.contrast, 0, "double click resets");
    }

    /// Like `press` but one frame only: `run()` keeps stepping while the hover tip repaints, and
    /// a double click must fit in egui's 0.3 s window.
    fn click_step(h: &mut Harness<'static, St>, at: egui::Pos2, down: bool) {
        h.event(egui::Event::PointerMoved(at));
        h.event(egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed: down, modifiers: Modifiers::NONE });
        h.step();
    }

    fn press(h: &mut Harness<'static, St>, at: egui::Pos2, down: bool) {
        h.event(egui::Event::PointerMoved(at));
        h.event(egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed: down, modifiers: Modifiers::NONE });
        h.run();
    }

    #[test]
    fn holding_the_picture_compares_except_in_crop() {
        let mut h = harness(reply(true, &[]));
        h.run();
        let at = h.state().ed.hits[2].expect("the picture is drawn").center();
        for tab in [Tab::Adjust, Tab::Filters] {
            h.state_mut().ed.tab = tab;
            h.run();
            let at = h.state().ed.hits[2].map_or(at, |r| r.center());
            press(&mut h, at, true);
            h.run();
            assert!(h.state().ed.comparing && h.state().ed.picture_hold, "{tab:?}: held");
            press(&mut h, at, false);
            h.run();
            assert!(!h.state().ed.comparing, "{tab:?}: let go");
        }
        h.state_mut().ed.tab = Tab::Crop;
        h.run();
        let at = h.state().ed.hits[2].map_or(at, |r| r.center());
        press(&mut h, at, true);
        h.run();
        assert!(!h.state().ed.comparing, "no hold-compare in Crop");
        press(&mut h, at, false);
    }

    #[test]
    fn question_mark_lists_the_shortcuts_and_esc_closes() {
        let mut h = harness(reply(true, &[]));
        h.run();
        h.key_press(Key::Questionmark);
        h.run();
        assert_eq!(h.state().ed.ask, Some(Ask::Shortcuts));
        h.run();
        h.key_press(Key::Escape);
        h.run();
        assert_eq!(h.state().ed.ask, None);
        assert!(h.state().out.is_empty(), "Esc closed the list, not the editor");
    }

    #[test]
    fn undo_and_redo_keys_belong_to_the_editor() {
        let mut h = harness(reply(true, &[]));
        let c = egui::Context::default();
        let store = h.state().store.clone();
        h.state_mut().ed.test_run(&c, &store, "set", &json!({"saturation": 25, "rot90": 1})).unwrap();
        h.run();
        h.key_press_modifiers(Modifiers::COMMAND, Key::Z);
        h.run();
        assert_eq!((h.state().ed.edits.saturation, h.state().ed.edits.rot90), (0, 0));
        assert!(h.state().ed.can_redo());
        h.key_press_modifiers(Modifiers::COMMAND | Modifiers::SHIFT, Key::Z);
        h.run();
        assert_eq!(h.state().ed.edits.saturation, 25);
        // Keys never reach what is behind the editor.
        h.key_press(Key::ArrowRight);
        h.run();
        assert!(h.ctx.input(|i| i.events.iter().all(|e| !matches!(e, egui::Event::Key { .. }))));
        // Hold \ to compare.
        h.key_down(Key::Backslash);
        h.run();
        assert!(h.state().ed.comparing);
        h.key_up(Key::Backslash);
        h.run();
        assert!(!h.state().ed.comparing);
    }

    #[test]
    fn sliders_share_one_scale_and_a_double_click_resets() {
        let mut h = harness(reply(true, &[]));
        let c = egui::Context::default();
        let store = h.state().store.clone();
        h.state_mut().ed.test_run(&c, &store, "slider", &json!({"key": "exposure", "value": 0.8})).unwrap();
        h.state_mut().ed.test_run(&c, &store, "slider", &json!({"key": "contrast", "value": 40})).unwrap();
        h.run();
        assert_eq!(shown(true, 0.8), "+16");
        assert_eq!(shown(true, -5.0), "-100");
        assert_eq!(shown(false, 40.0), "+40");
        assert!(h.query_by_label("+0.80").is_none(), "no stops shown");
        assert!(h.query_by_label("+16").is_some());
        let s = h.get_all_by_role(egui::accesskit::Role::Slider).nth(1).unwrap();
        s.click();
        s.click();
        h.run();
        assert_eq!(h.state().ed.edits.contrast, 0, "double click resets");
    }

    #[test]
    fn a_group_reset_puts_back_only_its_group() {
        let mut h = harness(reply(true, &[]));
        let c = egui::Context::default();
        let store = h.state().store.clone();
        for (k, v) in [("contrast", 30), ("shadows", -10), ("saturation", 25), ("tint", 5)] {
            h.state_mut().ed.test_run(&c, &store, "slider", &json!({"key": k, "value": v})).unwrap();
        }
        h.run();
        let before = h.state().ed.undo.len();
        h.get_all_by_label("Reset").next().unwrap().click();
        h.run();
        let e = &h.state().ed.edits;
        assert_eq!((e.contrast, e.shadows, e.exposure), (0, 0, 0.0), "Light is back");
        assert_eq!((e.saturation, e.tint), (25, 5), "Colour untouched");
        assert_eq!(h.state().ed.undo.len(), before + 1, "one undo step");
        assert!(h.state().ed.test_state()["adjust"]["groups"][0]["changed"] == false);
        // Reset all edits lives in the panel's menu, not as a loose button.
        assert!(h.query_by_label("Reset all edits").is_none());
    }

    #[test]
    fn an_arrow_key_nudges_the_focused_slider() {
        let mut h = harness(reply(true, &[]));
        h.run();
        let s = h.get_all_by_role(egui::accesskit::Role::Slider).nth(1).unwrap();
        s.focus();
        h.run();
        h.key_press(Key::ArrowRight);
        h.run();
        assert_eq!(h.state().ed.edits.contrast, 1, "one step right");
        h.key_press(Key::ArrowLeft);
        h.key_press(Key::ArrowLeft);
        h.run();
        assert_eq!(h.state().ed.edits.contrast, -1);
    }

    #[test]
    fn cancel_with_changes_asks_first() {
        let mut h = harness(reply(true, &[]));
        let c = egui::Context::default();
        let store = h.state().store.clone();
        h.state_mut().ed.test_run(&c, &store, "slider", &json!({"key": "exposure", "value": 1.0})).unwrap();
        h.run();
        h.get_by_label("Close (Esc)").click();
        h.run();
        assert_eq!(h.state().ed.ask, Some(Ask::Discard));
        assert!(h.state().out.is_empty());
        h.get_by_label("Keep editing").click();
        h.run();
        assert_eq!(h.state().ed.ask, None);
        h.key_press(Key::Escape);
        h.run();
        assert_eq!(h.state().ed.ask, Some(Ask::Discard), "Esc is Cancel too");
        h.get_by_label("Discard").click();
        h.run();
        assert_eq!(h.state().out, vec![Outcome::Closed]);
    }

    #[test]
    fn save_sends_if_match_and_a_conflict_offers_reload() {
        let mut h = harness(reply(true, &[]));
        let c = egui::Context::default();
        let store = h.state().store.clone();
        h.state().fake.put.borrow_mut().push(Ok((409, br#"{"error":"changed"}"#.to_vec())));
        h.state_mut().ed.test_run(&c, &store, "slider", &json!({"key": "vibrance", "value": 15})).unwrap();
        h.run();
        h.get_by_label("Save").click();
        h.run();
        h.run();
        {
            let calls = h.state().fake.calls.borrow();
            let put = calls.iter().find(|c| c.0 == Method::Put).unwrap();
            assert_eq!(put.1, "api/photos/edits/p1");
            assert_eq!(put.2.as_deref(), Some("e1"));
            assert_eq!(put.3.as_ref().unwrap()["vibrance"], 15);
        }
        assert_eq!(h.state().ed.ask, Some(Ask::Conflict));
        assert!(h.state().out.is_empty() && h.state().ed.dirty());
        h.get_by_label("Reload").click();
        h.run();
        h.run();
        assert_eq!(h.state().ed.edits.vibrance, 0, "their edits are back");
        assert!(!h.state().ed.dirty());
        // Saving again goes through and closes, with the new thumbnail version.
        h.state().fake.put.borrow_mut().push(Ok((200, br#"{"etag":"e2","thumb_v":"t2"}"#.to_vec())));
        h.state_mut().ed.test_run(&c, &store, "slider", &json!({"key": "tint", "value": 5})).unwrap();
        h.state_mut().ed.test_run(&c, &store, "save", &json!({})).unwrap();
        h.run();
        assert_eq!(h.state().out, vec![Outcome::Saved(Some("t2".into()))]);
    }

    #[test]
    fn read_only_pictures_cannot_be_saved_and_say_why() {
        let mut h = harness(reply(false, &[]));
        let c = egui::Context::default();
        let store = h.state().store.clone();
        h.state_mut().ed.test_run(&c, &store, "slider", &json!({"key": "contrast", "value": 10})).unwrap();
        h.run();
        assert!(!h.state().ed.writable);
        h.get_by_label_contains("can't be changed");
        h.state_mut().ed.test_run(&c, &store, "save", &json!({})).unwrap();
        h.run();
        assert!(h.state().fake.calls.borrow().iter().all(|c| c.0 != Method::Put), "never sent");
        // No server support at all: the same, with its own reason.
        let h = harness(Ok((404, Vec::new())));
        assert!(!h.state().ed.writable && h.state().ed.why_not.as_deref().unwrap_or("").contains("can't keep"));
    }

    #[test]
    fn in_photo_modes_dark_look_the_editor_paints_no_light_area() {
        let was = crate::theme::photo_dark();
        crate::theme::set_photo_dark(true);
        let c = super::paint::snapshot();
        crate::theme::set_photo_dark(was);
        assert_eq!(c["dark"], true);
        for k in ["page", "bars", "stage", "panel"] {
            let h = c[k].as_str().unwrap();
            let v = u32::from_str_radix(&h[1..], 16).unwrap();
            let brightest = [v >> 16, (v >> 8) & 0xFF, v & 0xFF].into_iter().max().unwrap();
            assert!(brightest < 0x40, "{k} is {h}: too light for the dark editor");
        }
        assert_eq!(c["stage"], "#0A0B0D", "the mockup's stage");
        assert_eq!(c["accent"], "#8AB4F8", "the mockup's accent");
    }

    #[test]
    fn save_a_copy_sends_the_edits_and_never_saves_the_original() {
        let mut h = harness(reply(true, &[]));
        let c = egui::Context::default();
        let store = h.state().store.clone();
        h.state_mut().ed.test_run(&c, &store, "slider", &json!({"key": "contrast", "value": 30})).unwrap();
        h.state_mut().ed.test_run(&c, &store, "copy", &json!({})).unwrap();
        h.run();
        let calls = h.state().fake.calls.borrow().clone();
        assert!(calls.iter().all(|c| c.0 != Method::Put), "the original's edits are not saved");
        let post = calls.iter().find(|c| c.0 == Method::Post).expect("export asked");
        assert_eq!(post.1, "api/photos/export/p1");
        let body = post.3.clone().unwrap();
        assert_eq!(body["edits"]["contrast"], json!(h.state().ed.edits.contrast), "{body}");
        assert_eq!(body["edits"]["exposure"], 0.5);
    }

    #[test]
    fn open_link_after_a_copy_closes_and_hands_over_the_copy() {
        let mut h = harness(reply(true, &[]));
        {
            let ed = &mut h.state_mut().ed;
            ed.message = Some("Saved a copy as \u{201C}x.jpg\u{201D}".into());
            ed.copy_id = Some("c9".into());
        }
        h.run();
        assert_eq!(h.state().ed.test_state()["openCopyLink"], true);
        h.get_by_label("Open").click();
        h.run();
        assert_eq!(h.state().ed.open_copy.as_deref(), Some("c9"));
        assert_eq!(h.state().out, vec![Outcome::Closed]);
    }

    #[test]
    fn the_location_box_is_ticked_by_default() {
        let mut h = harness(reply(true, &[]));
        assert!(h.state().ed.strip_location, "ticked by default");
        h.state_mut().ed.ask_copy();
        assert_eq!(h.state().ed.test_state()["stripLocation"], true);
    }

    #[test]
    fn after_save_a_copy_the_original_is_clean_until_edited_again() {
        let mut h = harness(reply(true, &[]));
        let c = egui::Context::default();
        let store = h.state().store.clone();
        h.run(); // the saved edits arrive first
        h.state_mut().ed.rotate();
        assert!(h.state().ed.dirty(), "rotated, not yet copied");
        h.state_mut().ed.copy(&c, &store);
        let ed = &mut h.state_mut().ed;
        ed.logic(&c, &store); // takes the server's answer, as the next frame would
        assert!(ed.message.as_deref().unwrap_or("").contains("Saved a copy"));
        assert!(!ed.dirty(), "the copy has the rotation; the original is unchanged");
        assert!(ed.unsaved(), "Save would still write it to the original");
        ed.cancel();
        assert!(ed.ask.is_none() && matches!(ed.outcome, Some(Outcome::Closed)), "leaving asks nothing");
        // Another change after the copy is a change again.
        ed.outcome = None;
        ed.rotate();
        assert!(ed.dirty());
        ed.cancel();
        assert_eq!(ed.ask, Some(Ask::Discard));
    }

    #[test]
    fn a_failed_copy_leaves_the_edits_dirty() {
        let mut h = harness(reply(true, &[]));
        let c = egui::Context::default();
        let store = h.state().store.clone();
        h.state_mut().ed.rotate();
        h.state_mut().ed.copy(&c, &store);
        // The fake answers 200 to every POST, so make the failure by hand.
        h.state_mut().ed.copied = None;
        assert!(h.state().ed.dirty());
    }

    #[test]
    fn darktable_edits_are_mentioned_once_before_the_first_save() {
        let mut h = harness(reply(true, &["darktable"]));
        let c = egui::Context::default();
        let store = h.state().store.clone();
        h.state().fake.put.borrow_mut().push(Ok((200, br#"{"etag":"e2","thumb_v":"t2"}"#.to_vec())));
        h.state_mut().ed.test_run(&c, &store, "slider", &json!({"key": "contrast", "value": 10})).unwrap();
        h.state_mut().ed.test_run(&c, &store, "save", &json!({})).unwrap();
        h.run();
        assert_eq!(h.state().ed.ask, Some(Ask::Foreign));
        h.get_by_label_contains("darktable");
        h.get_by_label("Save anyway").click();
        h.run();
        h.run();
        assert_eq!(h.state().out, vec![Outcome::Saved(Some("t2".into()))]);
    }

    #[test]
    fn tabs_and_the_crop_tools() {
        let mut h = harness(reply(true, &[]));
        h.get_by_label("Filters").click();
        h.run();
        assert_eq!(h.state().ed.tab, Tab::Filters);
        assert_eq!(h.state().ed.filter_tex.len(), 6);
        h.get_by_label("Sepia").click();
        h.run();
        assert_eq!(h.state().ed.edits.filter.map(|f| f.name), Some(FilterName::Sepia));
        h.get_by_label("Crop").click();
        h.run();
        h.get_by_label("Square").click();
        h.run();
        let c = h.state().ed.edits.crop;
        // 64 × 48: a square is 0.75 of the width, all of the height, in the middle.
        assert!((c.r - c.l - 0.75).abs() < 1e-4 && (c.b - c.t - 1.0).abs() < 1e-4 && (c.l - 0.125).abs() < 1e-4, "{c:?}");
        h.get_by_label("Rotate left (R)").click();
        h.run();
        assert_eq!(h.state().ed.edits.rot90, 3, "a quarter to the left");
        h.get_by_label("Flip (H)").click();
        h.run();
        assert!(h.state().ed.edits.flip_h);
        h.get_by_label("More").click();
        h.run();
        h.get_by_label("Reset all edits").click();
        h.run();
        assert!(h.state().ed.edits.is_identity());
        let renders = h.state().ed.renders;
        h.run();
        h.run();
        assert_eq!(h.state().ed.renders, renders, "nothing rendered again when nothing changed");
    }

    #[test]
    fn the_panel_tabs_have_icons_and_c_a_f_keys() {
        let mut h = harness(reply(true, &[]));
        for (key, tab) in [(Key::C, Tab::Crop), (Key::F, Tab::Filters), (Key::A, Tab::Adjust)] {
            h.key_press(key);
            h.run();
            assert_eq!(h.state().ed.tab, tab, "{key:?}");
        }
        assert!(["crop", "tune", "photo_filter"].iter().all(|n| crate::icons::has(n)));
    }

    #[test]
    fn crop_mode_ratios_wide_tall_reset_keys_and_ruler() {
        let mut h = harness(reply(true, &[]));
        h.get_by_label("Crop").click();
        h.run();
        // The ratio list is one row each, with Wide / Tall that turns 4:3 on its side.
        assert_eq!(h.state().ed.test_state()["crop"]["ratios"].as_array().map(Vec::len), Some(7));
        h.get_by_label("4:3").click();
        h.run();
        let ratio = |h: &Harness<'_, St>| {
            let c = h.state().ed.edits.crop;
            let (w, hh) = h.state().ed.src.as_ref().map_or((64, 48), |s| s.dimensions());
            ((c.r - c.l) * w as f32) / ((c.b - c.t) * hh as f32)
        };
        assert!((ratio(&h) - 4.0 / 3.0).abs() < 1e-3, "wide 4:3: {}", ratio(&h));
        h.get_by_label("Tall").click();
        h.run();
        assert!((ratio(&h) - 3.0 / 4.0).abs() < 1e-3, "tall 4:3: {}", ratio(&h));
        h.get_by_label("Wide").click();
        h.run();
        assert!((ratio(&h) - 4.0 / 3.0).abs() < 1e-3);
        // Arrow keys nudge the box; Shift = five times as far; it stays inside the picture.
        h.get_by_label("Tall").click();
        h.run();
        let l0 = h.state().ed.edits.crop.l;
        h.key_press(Key::ArrowRight);
        h.run();
        let l1 = h.state().ed.edits.crop.l;
        assert!((l1 - l0 - NUDGE).abs() < 1e-5, "{l0} -> {l1}");
        h.key_press_modifiers(Modifiers::SHIFT, Key::ArrowRight);
        h.run();
        let l2 = h.state().ed.edits.crop.l;
        assert!((l2 - l1 - 5.0 * NUDGE).abs() < 1e-5, "{l1} -> {l2}");
        for _ in 0..40 {
            h.key_press_modifiers(Modifiers::SHIFT, Key::ArrowRight);
            h.run();
        }
        assert!((h.state().ed.edits.crop.r - 1.0).abs() < 1e-5, "stopped at the edge");
        // R turns left, H flips.
        h.key_press(Key::R);
        h.run();
        assert_eq!(h.state().ed.edits.rot90, 3);
        h.key_press(Key::H);
        h.run();
        assert!(h.state().ed.edits.flip_h);
        // Reset crop: the full picture, and nothing else.
        h.state_mut().ed.edits.angle = 3.0;
        h.state_mut().ed.edits.contrast = 20;
        let before = h.state().ed.edits.clone();
        assert!(!before.crop.is_full());
        h.get_by_label("Reset crop").click();
        h.run();
        let after = h.state().ed.edits.clone();
        assert!(after.crop.is_full());
        assert_eq!((after.rot90, after.flip_h, after.angle, after.contrast), (before.rot90, before.flip_h, before.angle, before.contrast));
        // The ruler is a slider named Straighten; its end stops are +-45.
        h.get_by_label("Straighten").click();
        h.run();
        let (a0, l0) = (h.state().ed.edits.angle, h.state().ed.edits.crop.l);
        h.key_press(Key::ArrowRight);
        h.run();
        assert!((h.state().ed.edits.angle - (a0.round() + 1.0)).abs() < 1e-4, "ruler Right = +1 degree");
        assert_eq!(h.state().ed.edits.crop.l, l0, "and the box does not move");
        h.key_press(Key::ArrowLeft);
        h.run();
        let back = h.state().ed.edits.angle;
        assert!((back - a0.round()).abs() < 1e-4, "ruler Left = -1 degree: {back} from {a0}");
    }

    #[test]
    fn straightening_turns_the_preview_and_the_box_stays_inside() {
        let mut h = harness(reply(true, &[]));
        h.get_by_label("Crop").click();
        h.run();
        let flat = h.state().ed.preview.as_ref().map(|t| t.size()).unwrap();
        h.state_mut().ed.edits.angle = -27.0;
        h.run();
        h.run();
        let st = h.state();
        assert_eq!(st.ed.shown.as_ref().map(|(e, _)| e.angle), Some(0.0), "the Crop preview is not straightened by the renderer");
        let tilted = st.ed.preview.as_ref().map(|t| t.size()).unwrap();
        // Card 105: while straightening the whole picture shows (turned on the stage), not the
        // auto-cropped result; the frame the crop box lives in is the smaller straightened one.
        assert_eq!(tilted, flat, "the Crop preview is the whole picture, not the auto-crop");
        let frame = st.ed.hits[2].unwrap();
        let mut g = super::flat(&st.ed.edits);
        g.angle = -27.0;
        let (sw, sh) = output_size(flat[0] as u32, flat[1] as u32, &g);
        let want = sw as f32 / sh as f32;
        assert!((frame.width() / frame.height() - want).abs() < 0.05, "the box frame is the straightened part: {frame:?} vs {want}");
        let c = st.ed.edits.crop;
        assert!(c.l >= 0.0 && c.t >= 0.0 && c.r <= 1.0 && c.b <= 1.0, "box inside the straightened picture");
    }

    #[test]
    fn ruler_maths_nudge_and_reset_crop_in_code() {
        let mut e = Editor::empty("x", "x.jpg");
        e.edits.crop = Crop { l: 0.1, t: 0.1, r: 0.5, b: 0.5 };
        e.nudge(-0.5, 0.0);
        assert_eq!((e.edits.crop.l, e.edits.crop.r), (0.0, 0.4), "size kept, stops at the edge");
        e.edits.aspect = Some(Aspect::Square);
        e.set_tall(true);
        assert!(!e.can_turn(), "a square has no other way round");
        e.reset_crop();
        assert!(e.edits.crop.is_full());
    }

    #[test]
    fn crop_maths() {
        let full = Crop::default();
        let sq = fit_aspect(full, 1.0, 2.0);
        assert!((sq.r - sq.l - 0.5).abs() < 1e-6 && (sq.b - sq.t - 1.0).abs() < 1e-6);
        let moved = drag_crop(sq, Grab::Move, 0.9, 0.0, Some(1.0), 2.0);
        assert!((moved.r - 1.0).abs() < 1e-6, "stays inside");
        let smaller = drag_crop(sq, Grab::Edges(false, false, true, false), -0.1, 0.0, Some(1.0), 2.0);
        assert!(((smaller.r - smaller.l) * 2.0 - (smaller.b - smaller.t)).abs() < 1e-5, "keeps square: {smaller:?}");
        let free = drag_crop(full, Grab::Edges(true, true, false, false), 0.2, 0.3, None, 2.0);
        assert_eq!((free.l, free.t, free.r, free.b), (0.2, 0.3, 1.0, 1.0));
        let tiny = drag_crop(full, Grab::Edges(true, false, false, false), 2.0, 0.0, None, 1.0);
        assert!(tiny.r - tiny.l >= MIN_CROP - 1e-6);
    }

    #[test]
    fn every_action_is_in_the_top_bar_with_its_keys() {
        let mut h = harness(reply(true, &[]));
        // The copy question's Size drop-down draws "\u{25BE}", which the app's own fonts have but the
        // test harness's default fonts don't.
        h.ctx.set_missing_glyph_policy(egui::MissingGlyphPolicy::Tofu);
        let c = egui::Context::default();
        let store = h.state().store.clone();
        // One way out, no bottom bar: no Cancel, no "Save a copy…" button.
        assert!(h.query_by_label("Cancel").is_none() && h.query_by_label("Save a copy…").is_none());
        for l in ["Close (Esc)", "Undo (Ctrl+Z)", "Redo (Ctrl+Shift+Z)", "Compare", "Save copy", "Save"] {
            h.get_by_label(l);
        }
        assert!(h.query_by_label_contains("Unsaved").is_none(), "nothing changed yet");
        assert_eq!(h.state().ed.test_state()["bar"]["unsavedDot"], false);
        // Every button sits in the top bar.
        let bar_bottom = h.get_by_label("Close (Esc)").rect().max.y + 16.0;
        for l in ["Undo (Ctrl+Z)", "Compare", "Save copy", "Save"] {
            assert!(h.get_by_label(l).rect().max.y <= bar_bottom, "{l} is in the top bar");
        }
        // Save is right of Save copy, at the right edge.
        assert!(h.get_by_label("Save").rect().min.x > h.get_by_label("Save copy").rect().max.x);
        h.state_mut().ed.test_run(&c, &store, "slider", &json!({"key": "tint", "value": 10})).unwrap();
        h.run();
        h.get_by_label_contains("Unsaved");
        h.get_by_label("Undo (Ctrl+Z)").click();
        h.run();
        assert_eq!(h.state().ed.edits.tint, 0, "the top bar's Undo");
        h.get_by_label("Redo (Ctrl+Shift+Z)").click();
        h.run();
        assert_eq!(h.state().ed.edits.tint, 10, "the top bar's Redo");
        // Ctrl+Shift+S: the copy's options; Esc puts the question away.
        h.key_press_modifiers(Modifiers::COMMAND | Modifiers::SHIFT, Key::S);
        h.run();
        assert_eq!(h.state().ed.ask, Some(Ask::Copy));
        assert!(h.state().fake.calls.borrow().iter().all(|c| c.0 != Method::Put), "Ctrl+Shift+S doesn't save");
        h.key_press(Key::Escape);
        h.run();
        assert_eq!(h.state().ed.ask, None);
        // Esc with edits asks first.
        h.key_press(Key::Escape);
        h.run();
        assert_eq!(h.state().ed.ask, Some(Ask::Discard));
        h.get_by_label("Keep editing").click();
        h.run();
        // A result shows in the strip under the bar, and can be put away.
        h.state_mut().ed.message = Some("Saved a copy as \u{201C}x.jpg\u{201D}".into());
        h.run();
        let strip = h.get_by_label_contains("Saved a copy as").rect();
        assert!(strip.min.y >= bar_bottom - 16.0 && strip.max.y < bar_bottom + 48.0, "just under the bar");
        h.get_by_label("Dismiss").click();
        h.run();
        assert!(h.state().ed.message.is_none());
        // Ctrl+S saves and closes.
        h.state().fake.put.borrow_mut().push(Ok((200, br#"{"etag":"e2","thumb_v":"t2"}"#.to_vec())));
        h.key_press_modifiers(Modifiers::COMMAND, Key::S);
        h.run();
        h.run();
        assert!(h.state().fake.calls.borrow().iter().any(|c| c.0 == Method::Put), "Ctrl+S saves");
        assert_eq!(h.state().out, vec![Outcome::Saved(Some("t2".into()))]);
    }

    #[test]
    fn esc_without_edits_closes_at_once() {
        let mut h = harness(reply(true, &[]));
        h.key_press(Key::Escape);
        h.run();
        assert_eq!(h.state().ed.ask, None);
        assert_eq!(h.state().out, vec![Outcome::Closed]);
    }
}
