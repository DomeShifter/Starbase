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

use starbase_photo_edit::{
    Aspect, Crop, Edits, Filter, FilterName, MAX_RED_EYE, RedEye, RgbaImage, auto_enhance, output_size, render, render_preview,
};

mod colour;
mod crop;
mod curve;
mod detail;
mod filters;
mod light;
mod quick;
#[cfg(test)]
mod tests;
mod tools;
mod zoom;
use crop::*;
use detail::*;
use light::*;
pub(super) use tools::Tool;
use tools::{TOOL_SETTING, heading};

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
    /// The photo's real size from its file header.
    Dims(u32, u32),
    /// The full-size photo for the 100 % view.
    Full(Option<egui::ColorImage>),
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
    pub tab: Tool,
    /// The picture at 100 % (real pixels, drag to pan) rather than fitted (card 98).
    pub zoom100: bool,
    /// The photo's size from the file header (before the EXIF turn).
    full_dims: Option<(u32, u32)>,
    /// The full-size photo (asked for the first time 100 % is chosen) and its render without
    /// Detail, for the edits it was made with.
    full: Option<RgbaImage>,
    full_asked: bool,
    full_base: Option<(Edits, RgbaImage)>,
    /// 100 %: the top-left of the view in the full render's pixels, and the part on screen.
    pan: egui::Vec2,
    pan_set: bool,
    view: [u32; 4],
    part: Option<egui::TextureHandle>,
    part_key: Option<(Edits, [u32; 4])>,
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
    /// Colour mix: the band shown under the swatches (index into `BANDS`).
    pub mix_band: usize,
    /// Colour mix's Pick from photo is on: the next click on the picture picks a band.
    pub picking: bool,
    /// Light shows the Curve instead of the sliders.
    pub light_curve: bool,
    /// The tool panel's content height minus its visible height (> 0 = it needs a scroll).
    pub panel_overflow: f32,
    /// The curve shown (All, Red, Green, Blue).
    pub curve_channel: starbase_photo_edit::Channel,
    /// The selected curve point (its in/out is shown under the box).
    pub curve_point: Option<usize>,
    /// The message in the strip offers Undo (a tool was just reset).
    pub undo_link: bool,
    /// Compare clicked on: the original stays on screen until it is clicked again.
    pub compare_on: bool,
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
        // The tool open last time (per person).
        if let Some(t) = store.setting(TOOL_SETTING).as_deref().and_then(Tool::from_name) {
            ed.tab = t;
        }
        ed
    }

    /// An editor with nothing asked for yet (tests set the source and replies themselves).
    pub fn empty(id: &str, name: &str) -> Editor {
        Editor {
            id: id.to_string(),
            name: name.to_string(),
            tab: Tool::Light,
            zoom100: false,
            full_dims: None,
            full: None,
            full_asked: false,
            full_base: None,
            pan: egui::Vec2::ZERO,
            pan_set: false,
            view: [0; 4],
            part: None,
            part_key: None,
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
            mix_band: 5,
            picking: false,
            light_curve: false,
            panel_overflow: 0.0,
            curve_channel: starbase_photo_edit::Channel::All,
            curve_point: None,
            undo_link: false,
            compare_on: false,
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
                Ok((200, bytes)) => {
                    if let Some((w, h)) = zoom::header_dims(&bytes) {
                        Self::push(&inbox, &ctx2, Got::Dims(w, h));
                    }
                    decode(bytes, max, inbox, ctx2, false)
                }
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
    fn logic(&mut self, ctx: &egui::Context, store: &Backend) {
        if self.zoom100 && !self.full_asked && self.src.is_some() {
            self.full_asked = true;
            let max = ctx.input(|i| i.max_texture_side) as u32;
            let (inbox, ctx2) = (self.inbox.clone(), ctx.clone());
            store.call(
                ctx,
                Method::Get,
                &format!("api/files/{}/raw", self.id),
                None,
                Box::new(move |a| match a {
                    Ok((200, bytes)) => decode(bytes, max.max(4096) * 4, inbox, ctx2, true),
                    _ => Self::push(&inbox, &ctx2, Got::Full(None)),
                }),
            );
        }
        let got: Vec<Got> = std::mem::take(&mut *self.inbox.lock().unwrap_or_else(|e| e.into_inner()));
        for g in got {
            match g {
                Got::Loaded(a) => self.take_loaded(a),
                Got::Dims(w, h) => self.full_dims = Some((w, h)),
                Got::Full(img) => {
                    self.full = img.and_then(|i| {
                        RgbaImage::from_raw(i.size[0] as u32, i.size[1] as u32, i.pixels.iter().flat_map(|p| p.to_srgba_unmultiplied()).collect())
                    });
                    if self.full.is_none() {
                        self.error = Some("The full-size picture couldn't be opened.".into());
                        self.zoom100 = false;
                    }
                }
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
                            self.undo_link = false;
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
        self.undo_link = false;
    }

    pub fn do_undo(&mut self) {
        self.settle(false);
        if self.undo_link {
            self.message = None;
            self.undo_link = false;
        }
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
        if self.tab == Tool::Crop { flat(&self.edits) } else { self.edits.clone() }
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
        let (fw, fh) = self.full_size();
        let rendered = render_preview(from, &want, fw, fh);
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

    // ------------------------------------------------------------ drawing

    /// Keys, answers, drawing: one frame of the editor.
    pub fn ui(&mut self, ctx: &egui::Context, store: &Backend) -> Outcome {
        self.logic(ctx, store);
        // Every key is the editor's while it's open: its own first, then the rest are dropped so
        // nothing behind (the viewer, the Drive) sees them. A question takes Enter and Esc.
        let mut held_compare = false;
        let mut pick: Option<Tool> = None;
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
                if !typing && self.picking && i.consume_key(Modifiers::NONE, Key::Escape) {
                    self.picking = false;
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
                // Q / C / L / O / F open a tool, A opens Light as the old Adjust tab did (the
                // editor has no text field a letter could belong to).
                for tool in Tool::ALL {
                    if i.consume_key(Modifiers::NONE, tool.key()) {
                        pick = Some(tool);
                    }
                }
                if i.consume_key(Modifiers::NONE, Key::A) {
                    pick = Some(Tool::Light);
                }
            }
            if !asking && self.tab == Tool::Crop {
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
        if let Some(t) = pick {
            self.open_tool(t, Some(store));
        }
        self.comparing = self.compare_on || held_compare || self.compare_button || self.compare_held || self.picture_hold;
        let dragging = ctx.input(|i| i.pointer.any_down());
        self.update_preview(ctx, dragging);
        if self.tab == Tool::Filters {
            self.update_filter_tiles(ctx);
        }
        let screen = ctx.content_rect();
        egui::Area::new(egui::Id::unique("photo_edit")).order(Order::Foreground).fixed_pos(screen.min).show(ctx, |ui| {
            let (rect, _) = ui.allocate_exact_size(screen.size(), Sense::click());
            ui.painter().rect_filled(rect, 0, theme::page());
            // The shared side panel keeps its own width (drag its edge); the picture is always
            // pushed aside, never covered.
            let rail_w = starbase_design::ui::tool_rail_width(rect.width());
            let panel_w = starbase_design::ui::side_width(ctx, PANEL_ID, rect.width() - rail_w);
            let rail = Rect::from_min_max(pos2(rect.right() - rail_w, rect.top() + TOP), rect.max);
            let panel = Rect::from_min_max(pos2(rail.left() - panel_w, rect.top() + TOP), rail.left_bottom());
            let top = Rect::from_min_size(rect.min, vec2(rect.width(), TOP));
            let strip_h = if self.error.is_some() || self.message.is_some() { STRIP } else { 0.0 };
            let strip = Rect::from_min_max(pos2(rect.left(), top.bottom()), pos2(panel.left(), top.bottom() + strip_h));
            let stage = Rect::from_min_max(pos2(rect.left(), strip.bottom()), pos2(panel.left(), rect.bottom()));
            self.top_ui(ui, top, ctx, store);
            self.stage_ui(ui, stage);
            if strip_h > 0.0 {
                self.strip_ui(ui, strip);
            }
            self.panel_ui(ui, Rect::from_min_max(pos2(rect.left(), panel.top()), rail.left_bottom()));
            self.rail_ui(ui, rail, store);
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
        // Compare: a click keeps the original on screen until the next click; holding the
        // button (or \\) shows it only while held (James, 4 Dec).
        let cmp = m
            .add(house::quiet_with(Some("visibility"), "Compare", self.comparing).sense(Sense::click_and_drag()))
            .on_hover_text("Click to see the original, click again to go back; or hold (\\)");
        self.compare_button = cmp.is_pointer_button_down_on();
        if cmp.clicked() {
            self.compare_on = !self.compare_on;
        }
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
        // "Light put back to the original.  Undo" after a tool's Reset.
        if self.error.is_none() && self.message.is_some() && self.undo_link {
            let undo = s.add(house::link("Undo"));
            house::target(s.ctx(), "photo_edit:undo_link", undo.rect);
            if undo.clicked() {
                self.do_undo();
                return;
            }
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
        if self.tab == Tool::Crop {
            let tools = Rect::from_min_max(pos2(stage.left(), stage.bottom() - TOOLS), stage.max);
            stage.set_bottom(tools.top());
            self.crop_tools_ui(ui, tools);
        }
        let area = stage.shrink(house::XL + if self.tab == Tool::Crop { GRAB } else { 0.0 });
        // Press and hold on the picture to compare. Not in Crop (a press there drags the box) and
        // not while the red-eye tool is armed (a press there marks an eye).
        let red_eye = self.tab == Tool::Quick && self.red_eye_on && self.red_eye_possible();
        let picking = self.tab == Tool::Colour && self.picking;
        let hold_ok = self.tab != Tool::Crop && !red_eye && !picking && self.ask.is_none() && !self.zoom100;
        let held = hold_ok && ui.interact(area, ui.scope_id().with("photo_edit_hold"), Sense::drag()).is_pointer_button_down_on();
        if held != self.picture_hold {
            self.picture_hold = held;
            ui.ctx().request_repaint();
        }
        if self.tab != Tool::Crop && self.ask.is_none() {
            let dbl = ui.input(|i| {
                i.pointer.button_double_clicked(egui::PointerButton::Primary) && i.pointer.interact_pos().is_some_and(|p| stage.contains(p))
            });
            if dbl {
                self.zoom100 = !self.zoom100;
            }
            if self.zoom100 && !self.comparing && self.zoom_ui(ui, stage) {
                self.zoom_switch(ui, stage);
                return;
            }
        }
        house::target(ui.ctx(), "photo_edit:picture", area);
        let tex = if self.comparing { self.original.as_ref() } else { self.preview.as_ref() };
        let Some(tex) = tex else {
            let text = if self.error.is_some() && self.src.is_none() { "" } else { "Loading…" };
            painter.text(stage.center(), egui::Align2::CENTER_CENTER, text, egui::FontId::proportional(house::BODY), theme::text_dim());
            if self.tab != Tool::Crop {
                self.zoom_switch(ui, stage);
            }
            return;
        };
        let [w, h] = tex.size();
        let (w, h) = (w.max(1) as f32, h.max(1) as f32);
        if self.tab == Tool::Crop && !self.comparing {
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
        } else if self.red_eye_on && self.tab == Tool::Quick && self.red_eye_possible() {
            self.red_eye_ui(ui, r);
        } else if self.picking && self.tab == Tool::Colour {
            self.pick_ui(ui, r);
        }
        if self.tab != Tool::Crop {
            self.zoom_switch(ui, stage);
        }
    }

    /// The shared side panel on the right of `area` (the editor under its top bar).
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
    ("Hold \\", "Compare with the original (or click Compare)"),
    ("Q  /  C  /  L  /  O  /  F", "Quick fix, Crop, Light, Colour, Filters (A also opens Light)"),
    ("R", "Crop: rotate left"),
    ("H", "Crop: flip"),
    ("Arrow keys", "Crop: nudge the crop box"),
    ("Shift + arrow keys", "Crop: nudge the crop box further"),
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

/// A slider row: the label, its value at the right, the shared slider under them (filled from
/// the middle when the range crosses 0). A double click puts it back to `default`. True when the
/// value changed.
fn slider_row(ui: &mut Ui, label: &str, v: &mut f32, min: f32, max: f32, (default, step): (f32, f64), fmt: impl Fn(f32) -> String) -> (bool, Rect) {
    use starbase_design::ui as dui;
    let slider = dui::Slider::new(label, min, max).step(step).reset(default).fill(dui::Fill::Centre).colours(dui::DARK_RAIL, paint::accent());
    // A tight row (label 16 px, 2 px gap, slider 18 px; the mockup's 44 px pitch with the panel's
    // 8 px between rows) so Light and Colour with its mix fit the panel without a scroll at 960x640.
    let r = ui
        .scope(|ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            ui.spacing_mut().interact_size.y = 16.0;
            ui.horizontal(|ui| {
                ui.label(RichText::new(label).size(house::BODY).color(theme::text()));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(RichText::new(fmt(*v)).size(house::NOTE).color(theme::text_dim()));
                });
            });
            ui.spacing_mut().interact_size.y = 18.0;
            slider.show(ui, v)
        })
        .inner;
    (r.changed(), r.rect)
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
fn decode(bytes: Vec<u8>, max: u32, inbox: Arc<Mutex<Vec<Got>>>, ctx: egui::Context, full: bool) {
    let got = move |img| if full { Got::Full(img) } else { Got::Source(img) };
    #[cfg(target_arch = "wasm32")]
    wasm_bindgen_futures::spawn_local(async move {
        let img = super::photos::decode_web(bytes, max).await;
        Editor::push(&inbox, &ctx, got(img));
    });
    #[cfg(not(target_arch = "wasm32"))]
    std::thread::spawn(move || {
        let img = super::photos::decode_native(&bytes, max);
        Editor::push(&inbox, &ctx, got(img));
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
            "mixBand": starbase_photo_edit::BANDS[self.mix_band].key,
            "picking": self.picking,
            "curve": self.curve_snapshot(),
            "panelOverflow": self.panel_overflow.round(),
            "hits": self.hits.map(|h| h.map(|r| [r.left(), r.top(), r.right(), r.bottom()])),
            "canUndo": self.can_undo(),
            "canRedo": self.can_redo(),
            "renderMs": (self.render_ms * 100.0).round() / 100.0,
            "renders": self.renders,
            "zoom": if self.zoom100 { "100" } else { "fit" },
            "fullLoaded": self.full.is_some(),
            "view": self.view_rect(),
            "uploads": self.uploads,
            "preview": match &self.shown { None => "none", Some((_, true)) => "coarse", Some(_) => "full" },
            "colours": paint::snapshot(),
            // Card 95 PR 3: the panel is the shared side panel (targets photo_edit:panel, tab:<name>).
            "panel": { "shared": true, "current": self.tab.name(), "title": self.tab.title(), "reset": self.tab.reset_label() },
            // Card 98 slice 1: the tool rail (targets photo_edit:rail, tool:<name>, tool_reset:<name>).
            "rail": Tool::ALL.iter().map(|t| json!({"name": t.name(), "label": t.label(), "key": t.key_name(), "changes": self.changes(*t), "open": *t == self.tab})).collect::<Vec<_>>(),
            "compareOn": self.compare_on,
            "undoLink": self.undo_link && self.message.is_some(),
            // Card 95 PR 4: Adjust groups (targets photo_edit:group:<g>, group_reset:<g>, slider:<key>, menu, auto, red_eye).
            "adjust": {
                "histogram": self.hist.as_ref().map(|h| json!({"pixels": h[0].iter().sum::<u32>(), "lumaMean": hist_mean(&h[0]), "lumaMin": h[0].iter().position(|&n| n > 0), "lumaMax": h[0].iter().rposition(|&n| n > 0)})),
                "groups": GROUPS.iter().enumerate().map(|(i, g)| json!({"key": g.0, "changed": self.group_changed(i)})).collect::<Vec<_>>(),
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
            "tab" | "tool" => {
                let t = s("tab").or_else(|| s("tool")).and_then(|t| Tool::from_name(&t)).ok_or("tool is quick, crop, light, colour or filters")?;
                self.open_tool(t, Some(store));
            }
            "tool_reset" => self.reset_tool(s("tool").and_then(|t| Tool::from_name(&t)).ok_or("tool_reset needs {tool}")?),
            "compare_toggle" => self.compare_on = !self.compare_on,
            "set" => self.set_json(params)?,
            "slider" => {
                let key = s("key").ok_or("slider needs {key, value}")?;
                let v = params.get("value").and_then(Json::as_f64).ok_or("slider needs {key, value}")? as f32;
                let k = knobs().into_iter().chain(detail::detail_knobs()).find(|k| k.key == key).ok_or_else(|| format!("no slider `{key}`"))?;
                (k.set)(&mut self.edits, v);
                self.settle(false);
            }
            "auto" => self.auto(),
            "redeye" => {
                let g = |k: &str, d: f64| params.get(k).and_then(Json::as_f64).unwrap_or(d) as f32;
                self.add_red_eye(g("x", 0.5), g("y", 0.5), g("r", 0.03));
            }
            "redeye_tool" => self.red_eye_on = params.get("on").and_then(Json::as_bool).unwrap_or(true),
            "curve_mode" => {
                self.light_curve = params.get("on").and_then(Json::as_bool).unwrap_or(true);
                self.curve_point = None;
            }
            "curve_channel" => self.curve_channel_set(&s("channel").ok_or("curve_channel needs {channel: all|red|green|blue}")?)?,
            "curve_add" => {
                let x = params.get("x").and_then(Json::as_u64).ok_or("curve_add needs {x, y} (0..255)")?;
                let y = params.get("y").and_then(Json::as_u64).ok_or("curve_add needs {x, y} (0..255)")?;
                self.curve_put(x.min(255) as u8, y.min(255) as u8)?;
            }
            "curve_remove" => self.curve_remove(params.get("i").and_then(Json::as_u64).ok_or("curve_remove needs {i}")? as usize)?,
            "curve_reset" => self.reset_curve(),
            "mix_pick" => self.picking = params.get("on").and_then(Json::as_bool).unwrap_or(true),
            "mix_band" => {
                self.mix_band = s("band")
                    .and_then(|b| starbase_photo_edit::ColourMix::index(&b))
                    .ok_or("band is red, orange, yellow, green, aqua, blue, purple or magenta")?;
            }
            "mix_pick_at" => {
                let f = |k: &str| params.get(k).and_then(Json::as_f64).map(|v| v as f32);
                let (Some(x), Some(y)) = (f("x"), f("y")) else { return Err("x and y (0..1 on the picture) needed".into()) };
                self.pick_at(x, y).ok_or("no picture yet")?;
            }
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
