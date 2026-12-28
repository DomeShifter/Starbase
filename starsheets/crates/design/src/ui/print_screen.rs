//! Card 648: the ONE print screen. It fills the window: choices on the left with Print and
//! Save as PDF pinned above them, the page as it will print on the right, with a pager and a zoom.
//!
//! The app is a [`PrintSource`]: it draws its own choices with [`print_choice`], [`print_pair`],
//! [`print_tick`], [`print_note`] and [`print_range`], and gives the pages and their pictures. The
//! screen says what was pressed ([`PrintAct`]); making the PDF, printing it and every message about
//! that stay with the app. Nothing here changes the document.

use super::{Dropdown, Fill, Look, Slider, dialog_scroll, list_below, plural, primary_button, quiet_button, rgb, scroll_style, secondary_button};
use super::{notice_strip_button, shared_style, text_button, text_field, tick_box, tick_list};
use crate::current::{sheets, size, space, text};
use crate::half_written::WindowField;
use egui::{Align, Color32, Id, Layout, Rect, Response, RichText, Stroke, TextureId, Ui, UiBuilder, Vec2, pos2, vec2};

/// The left column, the space beside what is in it, and how wide the fields are.
const COLUMN: f32 = 404.0;
const INSET: f32 = space::XL;
pub const PRINT_FIELD: f32 = 340.0;
/// The bar with the pager and the zoom.
const BAR: f32 = 56.0;
/// Around the page when all of it shows.
const AROUND: f32 = 28.0;
/// Screen points to one point of paper at 100%: the paper's true size.
const TRUE_SIZE: f32 = 96.0 / 72.0;
const SMALLEST: f32 = 0.1;
const LARGEST: f32 = 3.0;
const STEPS: [f32; 9] = [0.1, 0.25, 0.5, 0.75, 1.0, 1.25, 1.5, 2.0, 3.0];

/// An app's icon by its name, tinted. The screen asks for `arrow_back`, `chevron_left`,
/// `chevron_right`, `add` and `remove`.
pub type PrintIcon = fn(&str, Color32) -> Option<egui::Image<'static>>;

/// What the person asked for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PrintAct {
    /// Back to the document.
    Back,
    /// Make the PDF now. "Making the PDF" is on the screen already.
    Print,
    Save,
    /// Show the document as it is now.
    Refresh,
}

/// What an app prints.
pub trait PrintSource {
    /// The choices, from top to bottom, [`PRINT_FIELD`] wide.
    fn settings(&mut self, ui: &mut Ui, look: &Look);
    /// How many pages the PDF has with these choices, or what to say when there is nothing to print.
    fn pages(&mut self) -> Result<usize, String>;
    /// A page's size in points of 1/72 inch.
    fn size(&mut self, page: usize) -> Vec2;
    /// The page as it prints, `scale` pixels to the point. Asked for the page in view only, every
    /// frame: keep the last one.
    fn picture(&mut self, ctx: &egui::Context, page: usize, scale: f32) -> Option<TextureId>;
    /// For an app that draws the page itself, letters and lines, instead of giving a picture: called
    /// for the page in view, every frame, with the paper's place. The paper is white already.
    fn paint(&mut self, _painter: &egui::Painter, _page: usize, _at: Rect) {}
    /// The document's name for itself when it changed since the screen opened ("presentation").
    fn changed(&self) -> Option<&'static str> {
        None
    }
}

/// The screen while it is open: which page is in view, how large, and what is being made.
#[derive(Default)]
pub struct PrintScreen {
    page: usize,
    /// `None`: the whole page.
    zoom: Option<f32>,
    drawn: bool,
    making: Option<(PrintAct, u64)>,
    /// The scale asked for last frame, and the one the picture has.
    scale: (f32, f32),
    rects: Vec<(String, Rect)>,
}

impl PrintScreen {
    /// The page in view, from 0.
    pub fn page(&self) -> usize {
        self.page
    }

    pub fn is_making(&self) -> bool {
        self.making.is_some()
    }

    /// Where the controls are, for a test hook.
    pub fn rects(&self) -> &[(String, Rect)] {
        &self.rects
    }

    /// Draws the screen over everything else in the window.
    pub fn show(&mut self, ctx: &egui::Context, dark: bool, icon: PrintIcon, source: &mut impl PrintSource) -> Option<PrintAct> {
        let look = Look::pick(dark);
        let (side, back) = if dark { (sheets::dark::PAGE, sheets::dark::CARD) } else { (sheets::PAGE, sheets::TOOLBAR) };
        let first = !std::mem::replace(&mut self.drawn, true);
        if first && let Some(id) = ctx.memory(|m| m.focused()) {
            ctx.memory_mut(|m| m.surrender_focus(id));
        }
        // Read before the fields run: Enter makes a text box let go of the keys.
        let typing = crate::typing::is_typing(ctx);
        let free = typing || ctx.memory(|m| m.focused()).is_none();
        self.rects.clear();
        let mut act = None;
        let screen = ctx.content_rect();
        let id = Id::unique("starbase_print_screen");
        let shown = egui::Modal::new(id).frame(egui::Frame::NONE.fill(rgb(side))).show(ctx, |ui| {
            shared_style(ui);
            ui.spacing_mut().scroll = scroll_style();
            ui.allocate_exact_size(screen.size(), egui::Sense::hover());
            let all = Rect::from_min_size(ui.min_rect().min, screen.size());
            let left = Rect::from_min_size(all.min, vec2(COLUMN.min(all.width() / 2.0), all.height()));
            let right = Rect::from_min_max(left.right_top(), all.max);
            ui.painter().rect_filled(right, 0.0, rgb(back));
            let pages = self.column(ui, look, rgb(side), icon, left, source, &mut act);
            self.preview(ui, look, icon, right, &pages, source, &mut act);
            pages
        });
        if let Some((what, since)) = self.making {
            // One frame with "Making the PDF" is on the screen before the work holds everything up.
            ctx.request_repaint();
            if ctx.cumulative_frame_nr() < since + 2 {
                return None;
            }
            self.making = None;
            return Some(what);
        }
        if !first && !shown.any_popup_open && shown.is_top_modal {
            if crate::typing::escape_pressed(ctx) {
                act = act.or(Some(PrintAct::Back));
            }
            let enter = |e: &egui::Event| matches!(e, egui::Event::Key { key: egui::Key::Enter, pressed: true, repeat: false, modifiers, .. } if modifiers.is_none());
            // On a button that has the keys, Enter presses that button.
            if act.is_none() && free && shown.inner.is_ok() && ctx.input(|i| i.events.iter().any(enter)) {
                act = Some(PrintAct::Print);
            }
        }
        if let Some(what @ (PrintAct::Print | PrintAct::Save)) = act {
            self.making = Some((what, ctx.cumulative_frame_nr()));
            ctx.request_repaint();
            return None;
        }
        act
    }

    fn note(&mut self, name: &str, r: &Response) {
        self.rects.push((format!("print:{name}"), r.rect));
    }

    #[allow(clippy::too_many_arguments, reason = "one part of the screen, drawn once")]
    fn column(
        &mut self,
        ui: &mut Ui,
        look: &Look,
        fill: Color32,
        icon: PrintIcon,
        left: Rect,
        source: &mut impl PrintSource,
        act: &mut Option<PrintAct>,
    ) -> Result<usize, String> {
        let making = self.making.is_some();
        // The arrow itself stands above the fields' edge, not its round face.
        let room = Rect::from_min_max(left.min + vec2(INSET - space::S, 0.0), left.max);
        let mut title = ui.new_child(UiBuilder::new().id_salt("title").max_rect(room).layout(Layout::top_down(Align::Min)));
        title.add_space(space::M);
        title.horizontal(|ui| {
            let r = tool(ui, look, icon, "arrow_back", "Back");
            self.note("back", &r);
            if r.clicked() {
                *act = Some(PrintAct::Back);
            }
            ui.label(RichText::new("Print").size(text::TITLE).color(look.text));
        });
        let mut pages = source.pages();
        let room = Rect::from_min_max(pos2(left.left() + INSET, title.min_rect().bottom()), left.max);
        let mut top = ui.new_child(UiBuilder::new().id_salt("head").max_rect(room).layout(Layout::top_down(Align::Min)));
        top.add_space(space::M);
        top.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = space::M;
            let on = pages.is_ok() && !making;
            let print = ui.add_enabled(on, primary_button(look, "Print").min_size(vec2(110.0, 0.0)));
            let save = ui.add_enabled(on, secondary_button(look, "Save as PDF").min_size(vec2(140.0, 0.0)));
            self.note("print", &print);
            self.note("save", &save);
            if print.clicked() {
                *act = Some(PrintAct::Print);
            } else if save.clicked() {
                *act = Some(PrintAct::Save);
            }
        });
        top.add_space(space::S);
        let words = match &pages {
            _ if making => "Making the PDF".to_string(),
            Ok(n) => format!("{} will print", plural(*n as u64, "page", "pages")),
            Err(why) => why.clone(),
        };
        top.set_max_width(PRINT_FIELD);
        let r = top.label(RichText::new(words).size(text::BODY).color(look.text));
        self.note("count", &r);
        let from = top.min_rect().bottom() + space::S;
        let below = Rect::from_min_max(pos2(left.left(), from), left.max);
        let mut rest = ui.new_child(UiBuilder::new().id_salt("choices").max_rect(below).layout(Layout::top_down(Align::Min)));
        rest.set_clip_rect(below.intersect(ui.clip_rect()));
        // The bar's track is the column's own colour.
        rest.visuals_mut().window_fill = fill;
        if making {
            rest.disable();
        }
        let area = egui::ScrollArea::vertical().id_salt("print_choices").auto_shrink([false, false]);
        dialog_scroll(&mut rest, area, |ui| {
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                ui.add_space(INSET);
                ui.vertical(|ui| {
                    ui.set_width(PRINT_FIELD);
                    ui.spacing_mut().item_spacing = vec2(space::S, 0.0);
                    ui.add_space(space::S);
                    source.settings(ui, look);
                    ui.add_space(INSET);
                });
            });
        });
        if !making {
            // As the choices are now, so that the page beside them is never the one before.
            pages = source.pages();
        }
        pages
    }

    #[allow(clippy::too_many_arguments, reason = "one part of the screen, drawn once")]
    fn preview(
        &mut self,
        ui: &mut Ui,
        look: &Look,
        icon: PrintIcon,
        right: Rect,
        pages: &Result<usize, String>,
        source: &mut impl PrintSource,
        act: &mut Option<PrintAct>,
    ) {
        let mut view = Rect::from_min_max(right.min, right.max - vec2(0.0, BAR));
        if let Some(thing) = source.changed() {
            let strip = Rect::from_min_size(view.min + vec2(AROUND, space::M), vec2(view.width() - 2.0 * AROUND, size::BUTTON_HEIGHT + 20.0));
            let mut ui = ui.new_child(UiBuilder::new().id_salt("changed").max_rect(strip));
            let (rect, clicked) = notice_strip_button(&mut ui, look, None, &format!("The {thing} has changed."), "Refresh");
            self.rects.push(("print:refresh".into(), rect));
            if clicked && self.making.is_none() {
                *act = Some(PrintAct::Refresh);
            }
            view.min.y = strip.bottom();
        }
        let count = *pages.as_ref().unwrap_or(&0);
        if count == 0 {
            return;
        }
        self.page = self.page.min(count - 1);
        let paper = source.size(self.page).max(Vec2::splat(1.0));
        let room = (view.size() - Vec2::splat(2.0 * AROUND)).max(Vec2::splat(1.0));
        let whole = (room.x / paper.x).min(room.y / paper.y) / TRUE_SIZE;
        let bar = Rect::from_min_max(pos2(right.left(), view.bottom()), right.max);
        self.bar(ui, look, icon, bar, count, whole);
        let zoom = self.zoom.unwrap_or(whole);
        let sheet = paper * zoom * TRUE_SIZE;

        // A picture is made when the size stands still: not for each step of a slide or of the window.
        let scale = zoom * TRUE_SIZE * ui.ctx().pixels_per_point();
        if self.scale.1 == 0.0 || (self.scale.0 == scale && self.scale.1 != scale) {
            self.scale.1 = scale;
        }
        if self.scale.1 != scale {
            ui.ctx().request_repaint();
        }
        self.scale.0 = scale;
        // Another size than the picture's own is right again when it is drawn; a page of another size isn't held up.
        let picture = source.picture(ui.ctx(), self.page, self.scale.1);

        let mut view_ui = ui.new_child(UiBuilder::new().id_salt("page").max_rect(view));
        view_ui.set_clip_rect(view.intersect(ui.clip_rect()));
        egui::ScrollArea::both().id_salt(("print_page", self.page)).auto_shrink([false, false]).show(&mut view_ui, |ui| {
            let need = sheet + Vec2::splat(2.0 * AROUND);
            // Less than a point over is the rounding of "Whole page", and no reason for a bar.
            let place = need.max(ui.available_size() - Vec2::splat(1.0));
            let (area, _) = ui.allocate_exact_size(if self.zoom.is_none() { ui.available_size() } else { place }, egui::Sense::hover());
            let at = Rect::from_center_size(area.center(), sheet);
            let p = ui.painter();
            let shadow = egui::epaint::Shadow { offset: [1, 2], blur: 6, spread: 0, color: Color32::from_black_alpha(60) };
            p.add(shadow.as_shape(at, 0.0));
            // Paper is white in the dark look too.
            p.rect_filled(at, 0.0, Look::LIGHT.card);
            if let Some(t) = picture {
                p.image(t, at, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
            }
            source.paint(ui.painter(), self.page, at);
            let r = ui.interact(at, ui.scope_id().with("sheet"), egui::Sense::hover());
            let name = format!("Preview of page {}", self.page + 1);
            r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Image, true, &name));
            self.note("sheet", &r);
        });
    }

    fn bar(&mut self, ui: &mut Ui, look: &Look, icon: PrintIcon, bar: Rect, count: usize, whole: f32) {
        ui.painter().hline(bar.x_range(), bar.top(), Stroke::new(1.0, look.edge.gamma_multiply(0.4)));
        let inner = bar.shrink2(vec2(space::L, 0.0));
        let mut l = ui.new_child(UiBuilder::new().id_salt("pager").max_rect(inner).layout(Layout::left_to_right(Align::Center)));
        l.add_enabled_ui(self.page > 0, |ui| {
            let r = tool(ui, look, icon, "chevron_left", "Previous page");
            self.note("previous", &r);
            if r.clicked() {
                self.page -= 1;
            }
        });
        let r = l.label(RichText::new(format!("Page {} of {count}", self.page + 1)).size(text::BODY).color(look.text));
        self.note("where", &r);
        l.add_enabled_ui(self.page + 1 < count, |ui| {
            let r = tool(ui, look, icon, "chevron_right", "Next page");
            self.note("next", &r);
            if r.clicked() {
                self.page += 1;
            }
        });
        let mut r = ui.new_child(UiBuilder::new().id_salt("zoom").max_rect(inner).layout(Layout::right_to_left(Align::Center)));
        let zoom = self.zoom.unwrap_or(whole);
        r.allocate_ui_with_layout(vec2(44.0, BAR), Layout::right_to_left(Align::Center), |ui| {
            ui.set_min_width(44.0);
            let r = ui.label(RichText::new(format!("{:.0}%", zoom * 100.0)).size(text::BODY).color(look.text));
            self.note("percent", &r);
        });
        r.add_enabled_ui(zoom < LARGEST, |ui| {
            let r = tool(ui, look, icon, "add", "Zoom in");
            self.note("in", &r);
            if r.clicked() {
                self.zoom = STEPS.iter().copied().find(|s| *s > zoom + 0.005);
            }
        });
        let mut v = zoom.clamp(SMALLEST, LARGEST);
        let s = Slider::new("Zoom", SMALLEST, LARGEST)
            .fill(Fill::Left)
            .width(106.0)
            .colours(look.edge.gamma_multiply(0.5), look.accent)
            .show(&mut r, &mut v);
        self.note("zoom", &s);
        if s.changed() {
            self.zoom = Some(v);
        }
        r.add_enabled_ui(zoom > SMALLEST, |ui| {
            let r = tool(ui, look, icon, "remove", "Zoom out");
            self.note("out", &r);
            if r.clicked() {
                self.zoom = STEPS.iter().copied().rev().find(|s| *s < zoom - 0.005);
            }
        });
        let w = r.add(text_button(look, "Whole page"));
        self.note("whole", &w);
        if w.clicked() {
            self.zoom = None;
        }
    }
}

/// A round button with one of the app's icons.
fn tool(ui: &mut Ui, look: &Look, icon: PrintIcon, picture: &str, name: &str) -> Response {
    let ink = if ui.is_enabled() { look.text } else { look.dim };
    let r = ui.add(quiet_button(look, icon(picture, ink), "", false));
    let on = ui.is_enabled();
    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, on, name));
    r.on_hover_text(name)
}

fn label(ui: &mut Ui, look: &Look, words: &str) {
    let font = crate::header::bold(ui.ctx(), text::LABEL);
    ui.label(RichText::new(words).font(font).color(look.text));
    ui.add_space(space::XS);
}

/// A field with its label above and a list of choices; true when another one was chosen.
pub fn print_choice<T: Copy + PartialEq>(ui: &mut Ui, look: &Look, name: &str, options: &[(T, &str)], value: &mut T) -> bool {
    let width = ui.available_width();
    label(ui, look, name);
    let word = options.iter().find(|o| o.0 == *value).map_or("", |o| o.1);
    let field = ui.add(Dropdown::field(look, word, width).name(format!("{name}: {word}")));
    let picked = list_below(ui, &field, |ui| {
        // A list starts from the app's own letters, not from the field's.
        ui.style_mut().override_font_id = Some(crate::header::font(ui.ctx(), text::BODY));
        let width = ui.available_width();
        tick_list(ui, look, width, options.iter().map(|(v, w)| (*v, w.to_string(), *v == *value)))
    });
    ui.add_space(space::M);
    let picked = picked.and_then(|p| p.inner).filter(|v| *v != *value);
    if let Some(v) = picked {
        *value = v;
    }
    picked.is_some()
}

/// Two fields side by side, as Paper and Direction.
pub fn print_pair(ui: &mut Ui, one: impl FnOnce(&mut Ui), two: impl FnOnce(&mut Ui)) {
    let w = (ui.available_width() - space::M) / 2.0;
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        ui.push_id("one", |ui| {
            ui.vertical(|ui| {
                ui.set_width(w);
                ui.spacing_mut().item_spacing = vec2(space::S, 0.0);
                one(ui);
            })
        });
        ui.add_space(space::M);
        ui.push_id("two", |ui| {
            ui.vertical(|ui| {
                ui.set_width(w);
                ui.spacing_mut().item_spacing = vec2(space::S, 0.0);
                two(ui);
            })
        });
    });
}

/// A tick box on a line of its own.
pub fn print_tick(ui: &mut Ui, look: &Look, name: &str, on: &mut bool) -> Response {
    ui.add_space(space::XS);
    let r = tick_box(ui, look, on, RichText::new(name).size(text::BODY));
    ui.add_space(space::M);
    r
}

/// A small line that explains the choices above it.
pub fn print_note(ui: &mut Ui, look: &Look, words: &str) {
    ui.label(RichText::new(words).size(text::NOTE).color(look.dim));
    ui.add_space(space::M);
}

/// The box for "1-3, 5" under a field that says Some; `now`: it was chosen this frame, so typing starts there.
pub fn print_range(ui: &mut Ui, look: &Look, typed: &mut String, now: bool) -> Response {
    let r = text_field(ui, look, "print_range", &mut WindowField(typed), "1-3, 5");
    if now {
        r.request_focus();
    }
    ui.add_space(space::M);
    r
}

#[cfg(test)]
#[path = "print_screen_tests.rs"]
mod tests;
