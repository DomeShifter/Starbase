//! Card 355 S3e: Starbase Slides in PUBLIC mode: a signed-out visitor opened a shared link
//! (`slides/?view=public#pl=<token>`, sent by the server's 303 for a .pptx link). The page draws the
//! shared header (`starbase_design::public_bar`), ONE slide with arrows, and the dark view bar. It is
//! not the editor: no menus, toolbar, Share, account, slide strip, notes or comments, and the type
//! has no write path at all (no `Drive`, no save queue, no preview upload, no settings sync).
//!
//! It asks the server for exactly three things ([`Route`]): `meta` (name, app, may download),
//! `content` (the bytes it draws) and, only from the Download button and only when the link allows
//! it, `download`. `meta` is asked again every minute and when the tab shows again
//! (`PublicView::recheck_due`): a link that was turned off drops the presentation from memory.
//!
//! The browser side (fetches, key refusals, full screen) is `public_web.rs`; everything here runs
//! natively so the kittests can drive it with a fake [`Net`].

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use deckcraft_ui_egui::SlideApp;
use egui::{Color32, Rect, RichText, Sense, Stroke, Ui, vec2};
use starbase_design::public_bar;
use starbase_design::public_view::{self, PublicView, State};
use starbase_design::ui::Look;

/// The three things the viewer may ask (`/api/public/<token>/<route>`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Route {
    Meta,
    Content,
    Download,
}

impl Route {
    #[cfg(target_arch = "wasm32")]
    pub fn path(self) -> &'static str {
        match self {
            Route::Meta => "meta",
            Route::Content => "content",
            Route::Download => "download",
        }
    }
}

/// An answer to a [`Route`] request.
pub struct Reply {
    pub route: Route,
    pub status: u16,
    pub body: Vec<u8>,
}

/// Where the answers arrive (pushed by the fetch that was started).
pub type Inbox = Rc<RefCell<Vec<Reply>>>;

/// Starts a request; the answer comes back through the [`Inbox`]. The only way the viewer talks to
/// the server.
pub trait Net {
    fn get(&self, route: Route);
}

/// The link's token from the address: the query is exactly `view=public` and the fragment is
/// `#pl=<token>` (letters and digits only, so it can't carry a path).
pub fn token_from(query: &str, hash: &str) -> Option<String> {
    if query.trim_start_matches('?') != "view=public" {
        return None;
    }
    let t = hash.strip_prefix("#pl=")?;
    (!t.is_empty() && t.len() <= 128 && t.bytes().all(|b| b.is_ascii_alphanumeric())).then(|| t.to_string())
}

/// Keys a View only link refuses (copy, cut, print, save): the page never installs a clipboard
/// bridge, and the browser's own Print is swallowed by `public_web.rs`.
pub fn refuses(download: bool, ctrl: bool, key: &str) -> bool {
    !download && ctrl && matches!(key.to_ascii_lowercase().as_str(), "c" | "x" | "p" | "s")
}

pub const OPENING: &str = "Opening the presentation\u{2026}";
pub const FULL_SCREEN: &str = "Full screen";
pub const PREVIOUS: &str = "Previous slide";
pub const NEXT: &str = "Next slide";
/// The slide's widest drawing (the mockup: 960 x 540 in a 1280 window).
const SLIDE_MAX_W: f32 = 960.0;

pub struct Page {
    net: Box<dyn Net>,
    inbox: Inbox,
    view: PublicView<()>,
    app: Option<SlideApp>,
    index: usize,
    count: usize,
    meta_inflight: bool,
    content_asked: bool,
    download_asked: bool,
    /// Files the Download button fetched, for the browser to save (name, bytes).
    saved: Vec<(String, Vec<u8>)>,
    /// What the web side's key refusals read (View only until `meta` says otherwise).
    view_only: Rc<Cell<bool>>,
}

impl Page {
    /// `app`: an empty presentation window (`Services::default()`: no save, no clipboard, no downloads).
    pub fn new(app: SlideApp, net: Box<dyn Net>, inbox: Inbox) -> Self {
        Page {
            net,
            inbox,
            view: PublicView::new(),
            app: Some(app),
            index: 0,
            count: 0,
            meta_inflight: false,
            content_asked: false,
            download_asked: false,
            saved: Vec::new(),
            view_only: Rc::new(Cell::new(true)),
        }
    }

    #[cfg(test)]
    pub fn state(&self) -> State {
        self.view.state()
    }

    #[cfg(test)]
    pub fn count(&self) -> usize {
        self.count
    }

    /// Whether a presentation is held in memory.
    #[cfg(test)]
    pub fn holds_presentation(&self) -> bool {
        self.app.is_some()
    }

    /// The flag the browser listeners read; true = View only (also before `meta` has answered).
    pub fn view_only_flag(&self) -> Rc<Cell<bool>> {
        self.view_only.clone()
    }

    /// More font faces arrived: the slides are drawn again in them.
    #[cfg(target_arch = "wasm32")]
    pub fn fonts_changed(&mut self) {
        if let Some(app) = self.app.as_mut() {
            app.textures.invalidate();
        }
    }

    /// Files fetched by Download, taken once.
    pub fn take_saved(&mut self) -> Vec<(String, Vec<u8>)> {
        std::mem::take(&mut self.saved)
    }

    /// Takes the answers that arrived, asks for what is next, and asks `meta` again when it is
    /// due. `now` is in seconds; `became_visible` is true for the frame the tab shows again.
    pub fn logic(&mut self, ctx: &egui::Context, now: f64, became_visible: bool) {
        let replies: Vec<Reply> = std::mem::take(&mut *self.inbox.borrow_mut());
        for r in replies {
            match r.route {
                Route::Meta => {
                    self.meta_inflight = false;
                    self.view.meta_reply(r.status, &String::from_utf8_lossy(&r.body), now);
                    self.view_only.set(!self.view.meta().is_some_and(|m| m.download));
                    if self.view.content_due() && !self.content_asked {
                        self.content_asked = true;
                        self.net.get(Route::Content);
                    }
                }
                Route::Content => {
                    self.opened(r.status, &r.body);
                    // Still opening: the server gave no answer, so it is asked again.
                    self.content_asked = self.view.state() != State::Loading;
                }
                Route::Download => {
                    self.download_asked = false;
                    // Only what the link allows: a View only link never has a Download button, and a
                    // reply that arrives after the link changed is dropped.
                    if r.status == 200
                        && let Some(m) = self.view.meta().filter(|m| m.download)
                    {
                        self.saved.push((m.name.clone(), r.body));
                    }
                }
            }
            ctx.request_repaint();
        }
        if !matches!(self.view.state(), State::Shown | State::Loading) {
            // Gone, expired, password or too big: the presentation leaves memory.
            self.app = None;
        }
        if !self.meta_inflight && self.view.recheck_due(now, became_visible) {
            self.meta_inflight = true;
            self.net.get(Route::Meta);
        }
        // A repaint when the next minute is due, even with no input.
        ctx.request_repaint_after(std::time::Duration::from_secs_f64(self.view.wake_in(now, 5.0)));
    }

    fn opened(&mut self, status: u16, bytes: &[u8]) {
        let Some(app) = self.app.as_mut().filter(|_| status == 200) else {
            self.view.content_reply(status, None);
            return;
        };
        let name = self.view.meta().map(|m| m.name.clone()).unwrap_or_else(|| "Presentation.pptx".into());
        let _ = app.start_for_host();
        app.open_from_host(Some(&name), bytes);
        let count = app.session.active().map_or(0, |d| d.doc.slides.len());
        // A file that doesn't open as a presentation is "can't be opened", not an empty page.
        let real = app.session.active().is_some_and(|d| d.path.is_some()) && count > 0;
        if real {
            self.count = count;
            self.index = self.index.min(count - 1);
            self.view.content_reply(200, Some(()));
        } else {
            self.view.content_reply(200, None);
        }
    }

    /// Moves by `by` slides, staying inside the deck.
    pub fn go(&mut self, by: isize) {
        if self.count > 0 {
            self.index = self.index.saturating_add_signed(by).min(self.count - 1);
        }
    }

    pub fn ui(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        ctx.set_theme(egui::ThemePreference::Light);
        starbase_design::ui::arrow_over_words(&ctx);
        let look = &Look::LIGHT;
        match self.view.state() {
            State::Loading => {
                ui.centered_and_justified(|ui| {
                    drop(
                        ui.label(
                            RichText::new(self.view.opening(OPENING))
                                .size(starbase_design::current::text::HEADING)
                                .color(crate::theme::rgb(starbase_design::deep_space::LIGHT.muted)),
                        ),
                    )
                });
            }
            State::Gone(g) => {
                starbase_design::ui::status_page(ui, look, None, g.heading(), g.line(), &[]);
            }
            State::TooBig => {
                let can = self.view.meta().is_some_and(|m| m.download);
                let buttons: Vec<(&str, bool)> = if can { vec![(public_bar::DOWNLOAD, true)] } else { Vec::new() };
                let out = starbase_design::ui::status_page(ui, look, None, public_view::TOO_BIG_HEADING, "", &buttons);
                if out.first().is_some_and(|r| r.clicked()) {
                    self.ask_download();
                }
            }
            State::Shown => self.shown(ui),
        }
    }

    fn ask_download(&mut self) {
        if self.view.meta().is_some_and(|m| m.download) && !self.download_asked {
            self.download_asked = true;
            self.net.get(Route::Download);
        }
    }

    fn shown(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        let Some(meta) = self.view.meta().cloned() else { return };
        // Keys first: arrows, Page Up/Down, Space and Backspace move; nothing else is read.
        let step = ctx.input_mut(|i| {
            use egui::Key::*;
            let mut by = 0isize;
            for (k, d) in [(ArrowRight, 1), (ArrowDown, 1), (PageDown, 1), (Space, 1), (ArrowLeft, -1), (ArrowUp, -1), (PageUp, -1), (Backspace, -1)]
            {
                if i.consume_key(egui::Modifiers::NONE, k) {
                    by += d;
                }
            }
            by
        });
        self.go(step);

        egui::Panel::top("public_head").frame(egui::Frame::NONE).exact_size(starbase_design::header::HEIGHT).show(ui, |ui| {
            let out = public_bar::show(ui, &public_bar::Bar { app: "slides", name: &meta.name, download: meta.download });
            if out.download {
                self.ask_download();
            }
        });
        let mut full = None;
        egui::Panel::bottom("public_view_bar")
            .frame(egui::Frame::NONE.fill(crate::theme::rgb(starbase_design::current::house::VIEW_BAR)))
            .exact_size(starbase_design::current::size::VIEW_BAR_HEIGHT)
            .show(ui, |ui| {
                full = Some(self.view_bar(ui));
            });
        if let Some(r) = full {
            // The browser listens for the click in the click itself (Firefox allows full screen nowhere else).
            ctx.data_mut(|d| d.insert_temp(crate::shell::slideshow_rect_id(), r));
        }
        let comments = self.comments();
        if !comments.is_empty() {
            let muted = crate::theme::rgb(starbase_design::deep_space::LIGHT.muted);
            egui::Panel::bottom("public_comments")
                .frame(egui::Frame::NONE.fill(crate::theme::rgb(starbase_design::deep_space::LIGHT.bg)).inner_margin(12))
                .exact_size(96.0)
                .show(ui, |ui| {
                    egui::ScrollArea::vertical().show(ui, |ui| {
                        ui.label(RichText::new("Comments on this slide").size(starbase_design::current::text::CHIP).color(muted));
                        for (who, what) in &comments {
                            ui.add(starbase_design::ui::copyable(
                                RichText::new(format!("{who}: {what}"))
                                    .size(starbase_design::current::text::BODY)
                                    .color(crate::theme::rgb(look_text())),
                            ));
                        }
                    });
                });
        }
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE.fill(crate::theme::rgb(starbase_design::deep_space::LIGHT.chrome)))
            .show(ui, |ui| self.slide(ui));
    }

    /// The current slide's comments (author, text), read-only; replies follow their comment.
    fn comments(&self) -> Vec<(String, String)> {
        let Some(d) = self.app.as_ref().and_then(|a| a.session.active()) else { return Vec::new() };
        let Some(slide) = d.doc.slides.get(self.index) else { return Vec::new() };
        let mut out = Vec::new();
        for c in &slide.comments {
            out.push((c.author.clone(), c.text.clone()));
            out.extend(c.replies.iter().map(|r| (r.author.clone(), r.text.clone())));
        }
        out
    }

    /// ‹ 3 / 12 › in the middle, Full screen on the right. Returns the Full screen button's place.
    fn view_bar(&mut self, ui: &mut Ui) -> Rect {
        let bar = ui.max_rect();
        let mut full = Rect::NOTHING;
        ui.scope_builder(egui::UiBuilder::new().max_rect(bar).layout(egui::Layout::left_to_right(egui::Align::Center)), |ui| {
            let line = format!("{} / {}", self.index + 1, self.count);
            let w = 40.0 + 8.0 + 60.0 + 8.0 + 40.0;
            ui.add_space(((bar.width() - w) / 2.0).max(0.0));
            let prev = starbase_design::ui::view_bar_round(ui, &chevron_left, PREVIOUS, false);
            prev.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, PREVIOUS));
            if prev.clicked() {
                self.go(-1);
            }
            ui.add_sized(vec2(60.0, 40.0), egui::Label::new(RichText::new(line).size(starbase_design::current::text::LABEL).color(Color32::WHITE)));
            let next = starbase_design::ui::view_bar_round(ui, &chevron_right, NEXT, false);
            next.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, NEXT));
            if next.clicked() {
                self.go(1);
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.add_space(f32::from(starbase_design::header::SIDE));
                let r = starbase_design::ui::view_bar_pill(ui, &full_screen_icon, FULL_SCREEN, 140.0, FULL_SCREEN, true, true);
                r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, FULL_SCREEN));
                full = r.rect;
            });
        });
        full
    }

    /// The current slide: a picture of it, 16:9 as the file says, with a click moving on.
    fn slide(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        let area = ui.max_rect();
        let Some(app) = self.app.as_mut() else { return };
        let Some(d) = app.session.active() else { return };
        let (sw, sh) = (d.doc.slide_size.width.max(1.0) as f32, d.doc.slide_size.height.max(1.0) as f32);
        let room = area.shrink2(vec2(24.0, 28.0));
        let w = room.width().min(SLIDE_MAX_W).min(room.height() * sw / sh).max(1.0);
        let rect = Rect::from_center_size(area.center(), vec2(w, w * sh / sw));
        let mut budget = 1;
        let px = (w * ctx.pixels_per_point()).round().max(1.0) as u32;
        let tex = app.textures.thumb(&ctx, &d.doc, self.index, px, false, &mut budget);
        let p = ui.painter();
        p.rect_filled(rect.translate(vec2(0.0, 2.0)).expand(1.0), 2.0, Color32::BLACK.gamma_multiply(0.14));
        p.rect_filled(rect, 0.0, Color32::WHITE);
        if let Some(t) = tex {
            p.image(t.id(), rect, Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), Color32::WHITE);
        }
        if ui.interact(rect, egui::Id::unique("public_slide"), Sense::click()).clicked() {
            self.go(1);
        }
    }
}

/// Four corners pointing out.
fn look_text() -> starbase_design::Hex {
    starbase_design::deep_space::LIGHT.text
}

fn full_screen_icon(ui: &Ui, r: Rect, c: Color32) {
    let s = r.width().min(r.height());
    let stroke = Stroke::new((s * 0.09).max(1.5), c);
    let (a, l) = (s * 0.30, s * 0.14);
    for (sx, sy) in [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
        let corner = r.center() + vec2(sx * a, sy * a);
        ui.painter().line_segment([corner, corner - vec2(sx * l, 0.0)], stroke);
        ui.painter().line_segment([corner, corner - vec2(0.0, sy * l)], stroke);
    }
}

fn chevron_left(ui: &Ui, r: Rect, c: Color32) {
    chevron(ui, r, c, -1.0);
}

fn chevron_right(ui: &Ui, r: Rect, c: Color32) {
    chevron(ui, r, c, 1.0);
}

fn chevron(ui: &Ui, r: Rect, c: Color32, dir: f32) {
    let s = r.width().min(r.height());
    let at = |x: f32, y: f32| r.center() + vec2(dir * s * x, s * y);
    let stroke = Stroke::new((s * 0.11).max(1.5), c);
    ui.painter().line_segment([at(-0.12, -0.26), at(0.14, 0.0)], stroke);
    ui.painter().line_segment([at(0.14, 0.0), at(-0.12, 0.26)], stroke);
}

#[cfg(test)]
#[path = "public_tests.rs"]
mod tests;
