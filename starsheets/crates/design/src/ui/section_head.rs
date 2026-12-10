//! The top section of a page (card 250, design v2): row 1 is back, forward and up then the path
//! (parents in the secondary colour, the current folder 22 px medium); row 2 is a 36 px toolbar
//! with the page's own things on the left (Share pill, Include subfolders switch, count, an
//! action) and [`sort_pill`] + [`view_pill`] on the right. Shared by Drive and (slice 2) Photos.
//!
//! Narrow rows shorten in a fixed order ([`LEVELS`]), measured with the real font; a state word
//! (the sort value, "Only you", the chosen view's fill, the count) is never dropped. If the
//! shortest form still does not fit, the right group wraps under the left one. The count is laid
//! out at its longest form, so flipping Include subfolders moves nothing.

use super::{Look, share_pill_opt};
use crate::current::{size, space, text};
use egui::{Color32, CornerRadius, Rect, Response, RichText, Sense, Stroke, Ui, pos2, vec2};

/// The shortening levels, in order (level 0 = everything in full).
pub const LEVELS: [&str; 7] = [
    "full",
    "Sort: Name → Name",
    "Include subfolders → Subfolders",
    "Share loses its word",
    "Slideshow → icon",
    "view pill → icons only",
    "count drops the subfolder part",
];
/// Row 1's height and row 2's (the toolbar).
pub const PATH_ROW_H: f32 = 40.0;
/// Gap between row 1 and row 2, and under row 2.
pub const HEAD_GAP: f32 = 12.0;
pub const HEAD_GAP_BELOW: f32 = 24.0;
const NAV: f32 = 36.0;
const SEP: &str = "›";
const PATH_SIZE: f32 = 22.0;
const SWITCH_W: f32 = 36.0;
const SWITCH_H: f32 = 20.0;
const ITEM_GAP: f32 = 12.0;
const PILL_PAD: f32 = 12.0;
const MORE_W: f32 = 32.0;

/// The icons the head draws (each app keeps its own icon set).
#[derive(Default)]
pub struct HeadIcons {
    pub back: Option<egui::Image<'static>>,
    pub forward: Option<egui::Image<'static>>,
    pub up: Option<egui::Image<'static>>,
    pub clear: Option<egui::Image<'static>>,
    pub share: Option<egui::Image<'static>>,
    pub sort: Option<egui::Image<'static>>,
    pub list: Option<egui::Image<'static>>,
    pub grid: Option<egui::Image<'static>>,
    pub more: Option<egui::Image<'static>>,
    pub folder: Option<egui::Image<'static>>,
    /// Slideshow's play icon.
    pub play: Option<egui::Image<'static>>,
    /// One icon per [`SectionHead::menus`] pill, in order (missing = none).
    pub menus: Vec<Option<egui::Image<'static>>>,
}

/// One thing on row 2's left, in the order given.
pub enum HeadItem {
    /// [Share │ access]: `access` (e.g. "Only you") is a state word and always stays.
    Share { access: String, access_icon: Option<egui::Image<'static>>, can: bool },
    /// The Include subfolders switch.
    Switch { on: bool, enabled: bool, tip: Option<String> },
    /// The count: `full` ("41 items, 7 from subfolders"), `short` ("41 items") and the longest
    /// form it can take on this page (its room is reserved).
    Count { full: String, short: String, longest: String },
    /// A plain action button ("Empty bin").
    Action { label: String, enabled: bool, tip: Option<String> },
    /// "▶ Slideshow" (Photos), before the count; the play icon alone from level 4.
    Slideshow { enabled: bool },
    /// An app home's New pill (card 248): the app logo `slug` and `label` ("New document").
    New { slug: String, label: String, enabled: bool },
}

/// What row 1 shows and does.
pub struct SectionHead {
    /// Test-target and id prefix ("drive").
    pub id: String,
    /// Path parts, the current folder (or page name) last.
    pub path: Vec<String>,
    /// [back, forward, up] can be pressed.
    pub nav: [bool; 3],
    /// Search results: × (clear) where ↑ is.
    pub clear: bool,
    pub left: Vec<HeadItem>,
    /// The sort value word ("Name"); None = no Sort pill.
    pub sort: Option<String>,
    /// The chosen view (0 List, 1 Grid); None = no view pill.
    pub view: Option<usize>,
    /// Extra dropdown pills on the right before Sort, as (target name, label): Photos'
    /// "Newest first ▾" and "All types ▾". Each label is a state word and is never shortened.
    pub menus: Vec<(String, String)>,
    /// Something is ticked: row 2 becomes the selection bar (card 250), same height.
    pub selection: Option<HeadSelection>,
}

/// Row 2 while things are ticked: "3 selected" and the actions, in order.
pub struct HeadSelection {
    pub count: String,
    /// (target name, action): targets are `sel:<name>`.
    pub actions: Vec<(String, super::RowAction)>,
}

/// How the path is shown.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Fold {
    #[default]
    All,
    /// `My files › … › Parent › Current`
    KeepParent,
    /// `My files › … › Current`
    CurrentOnly,
    /// As short as it goes, the current name cut with "…" (whole on hover).
    Cut,
}

impl Fold {
    pub fn word(self) -> &'static str {
        match self {
            Fold::All => "all",
            Fold::KeepParent => "keep-parent",
            Fold::CurrentOnly => "current-only",
            Fold::Cut => "cut",
        }
    }
}

/// One shown part of a folded path.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Crumb {
    Part(usize),
    /// The "…" button and the parts it hides.
    More(Vec<usize>),
}

/// What the head was asked to do this frame, plus where its parts are (test targets).
#[derive(Default)]
pub struct SectionHeadOut {
    pub back: bool,
    pub forward: bool,
    pub up: bool,
    pub clear: bool,
    pub crumb: Option<usize>,
    pub share: bool,
    pub switch: bool,
    pub action: bool,
    pub slideshow: bool,
    pub new: bool,
    /// The [`SectionHead::menus`] pills, in order (open a popup under each).
    pub menus: Vec<Response>,
    pub sort: Option<Response>,
    pub view: Option<usize>,
    pub view_more: Option<Response>,
    pub level: usize,
    pub wrapped: bool,
    pub fold: Fold,
    /// Path part index → its rect (drop targets).
    pub crumb_rects: Vec<(usize, Rect)>,
    /// (name, rect): `back`, `forward`, `up`, `clear`, `path`, `title`, `more`, `share`, `access`,
    /// `switch`, `count`, `action`, `sort`, `view:list`, `view:grid`, `view:more`, `toolbar`.
    pub targets: Vec<(String, Rect)>,
    /// The selection bar's ✕ was pressed.
    pub sel_clear: bool,
    /// The selection bar action pressed (index into [`HeadSelection::actions`]).
    pub sel_action: Option<usize>,
}

/// The first level whose total width fits `room`; past the last, the last level and wrap.
/// `widths[i]` is the row's width at level `i` (shortenings 1..=i applied).
pub fn pick_level(widths: &[f32], room: f32) -> (usize, bool) {
    match widths.iter().position(|w| *w <= room) {
        Some(i) => (i, false),
        None => (widths.len().saturating_sub(1), true),
    }
}

/// How a path of parts `widths` (current last) fits `room`, with `sep` per separator and `more`
/// for the "…" button.
pub fn fold_path(widths: &[f32], sep: f32, more: f32, room: f32) -> Fold {
    let n = widths.len();
    let all: f32 = widths.iter().sum::<f32>() + sep * n.saturating_sub(1) as f32;
    if all <= room || n == 0 {
        return Fold::All;
    }
    if n >= 4 && widths[0] + more + widths[n - 2] + widths[n - 1] + 3.0 * sep <= room {
        return Fold::KeepParent;
    }
    if n >= 3 && widths[0] + more + widths[n - 1] + 2.0 * sep <= room {
        return Fold::CurrentOnly;
    }
    Fold::Cut
}

/// The parts shown for `n` parts folded `fold`.
pub fn fold_parts(n: usize, fold: Fold) -> Vec<Crumb> {
    match fold {
        _ if n < 3 => (0..n).map(Crumb::Part).collect(),
        Fold::All => (0..n).map(Crumb::Part).collect(),
        Fold::KeepParent if n >= 4 => vec![Crumb::Part(0), Crumb::More((1..n - 2).collect()), Crumb::Part(n - 2), Crumb::Part(n - 1)],
        _ => vec![Crumb::Part(0), Crumb::More((1..n - 1).collect()), Crumb::Part(n - 1)],
    }
}

fn thousands(n: u64) -> String {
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

/// The count's words: ("34 items", "34 items") with subfolders off, ("41 items, 7 from
/// subfolders", "41 items") on. `noun` = (one, many).
pub fn count_words(total: u64, from_sub: Option<u64>, noun: (&str, &str)) -> (String, String) {
    let short = format!("{} {}", thousands(total), if total == 1 { noun.0 } else { noun.1 });
    match from_sub.filter(|s| *s > 0) {
        Some(s) => (format!("{short}, {} from subfolders", thousands(s)), short),
        None => (short.clone(), short),
    }
}

/// The Sort pill's word at a level: "Sort: Name", then "Name" (the value always stays).
pub fn sort_word(value: &str, level: usize) -> String {
    if level >= 1 { value.to_string() } else { format!("Sort: {value}") }
}

/// The switch's word at a level.
/// Slideshow's words at a shortening level (level 4 on: the play sign alone).
pub fn slideshow_word(level: usize) -> &'static str {
    if level >= 4 { "▶" } else { "▶ Slideshow" }
}

pub fn switch_word(level: usize) -> &'static str {
    if level >= 2 { "Subfolders" } else { "Include subfolders" }
}

fn text_w(ui: &Ui, s: &str, font: &egui::FontId) -> f32 {
    ui.painter().layout_no_wrap(s.to_string(), font.clone(), Color32::WHITE).size().x
}

fn body() -> egui::FontId {
    egui::FontId::proportional(text::BODY)
}

/// The width of a [`sort_pill`] with `label`.
pub fn sort_pill_width(ui: &Ui, label: &str) -> f32 {
    PILL_PAD * 2.0 + super::ICON_SIZE + space::S + text_w(ui, label, &body()) + space::S + CHEVRON
}

const CHEVRON: f32 = 10.0;

/// A small down chevron (the "opens a menu" mark), painted so it needs no font glyph.
pub fn paint_chevron(painter: &egui::Painter, centre: egui::Pos2, colour: Color32) {
    let h = CHEVRON / 2.0;
    let pts = vec![centre + vec2(-h, -h / 2.0), centre + vec2(0.0, h / 2.0), centre + vec2(h, -h / 2.0)];
    painter.add(egui::Shape::line(pts, Stroke::new(1.6, colour)));
}

/// The Sort pill: sort icon, "Sort: Name" and a chevron, 36 px, outlined like a dropdown button.
/// Open the menu from the response.
pub fn sort_pill(ui: &mut Ui, look: &Look, icon: Option<egui::Image<'static>>, label: &str) -> Response {
    let w = sort_pill_width(ui, label);
    let (rect, r) = ui.allocate_exact_size(vec2(w, size::BUTTON_HEIGHT), Sense::click());
    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, label));
    let p = ui.painter();
    p.rect_filled(rect, CornerRadius::same(18), if r.hovered() { look.hover } else { look.card });
    p.rect_stroke(rect, CornerRadius::same(18), Stroke::new(1.0, look.edge), egui::StrokeKind::Inside);
    let mut x = rect.left() + PILL_PAD;
    if let Some(img) = icon {
        let at = Rect::from_min_size(pos2(x, rect.center().y - super::ICON_SIZE / 2.0), vec2(super::ICON_SIZE, super::ICON_SIZE));
        img.tint(look.text).paint_at(ui, at);
    }
    x += super::ICON_SIZE + space::S;
    let g = p.layout_no_wrap(label.to_string(), body(), look.text);
    let gw = g.size().x;
    p.galley(pos2(x, rect.center().y - g.size().y / 2.0), g, look.text);
    paint_chevron(p, pos2(x + gw + space::S + CHEVRON / 2.0, rect.center().y), look.text);
    r.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// The width of a [`view_pill`] (`words`: the chosen half keeps its word).
pub fn view_pill_width(ui: &Ui, chosen: usize, words: bool) -> f32 {
    let word = if chosen == 0 { "List" } else { "Grid" };
    let on = if words { PILL_PAD * 2.0 + super::ICON_SIZE + space::XS + text_w(ui, word, &body()) } else { NAV + 4.0 };
    on + NAV + 4.0 + MORE_W
}

/// James's view pill: [List │ Grid │ ▾]. The chosen half is filled and keeps its word (icons
/// only when `words` is false, still filled); ▾ opens the chosen view's settings. Returns the
/// half clicked, the three responses (list, grid, ▾).
pub fn view_pill(ui: &mut Ui, look: &Look, icons: [Option<egui::Image<'static>>; 3], chosen: usize, words: bool) -> (Option<usize>, [Response; 3]) {
    let font = body();
    let word = |i: usize| if i == 0 { "List" } else { "Grid" };
    let half = |i: usize| if i == chosen && words { PILL_PAD * 2.0 + super::ICON_SIZE + space::XS + text_w(ui, word(i), &font) } else { NAV + 4.0 };
    let ws = [half(0), half(1), MORE_W];
    let (rect, _) = ui.allocate_exact_size(vec2(ws.iter().sum(), size::BUTTON_HEIGHT), Sense::hover());
    let painter = ui.painter().clone();
    let mut x = rect.left();
    let mut picked = None;
    let [li, gi, mi] = icons;
    let mut imgs = [li, gi, mi];
    let mut resps = Vec::new();
    for (i, w) in ws.iter().enumerate() {
        let part = Rect::from_min_size(pos2(x, rect.top()), vec2(*w, rect.height()));
        let id = ui.scope_id().with(("starbase_view_pill", i));
        let tip = ["List", "Grid", if chosen == 0 { "List settings" } else { "Grid settings" }][i];
        let r = ui.interact(part, id, Sense::click()).on_hover_text(tip);
        r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, tip));
        let on = i == chosen;
        let inner = part.shrink2(vec2(3.0, 3.0));
        if on {
            painter.rect_filled(inner, CornerRadius::same(15), look.selected);
        } else if r.hovered() {
            painter.rect_filled(inner, CornerRadius::same(15), look.hover);
        }
        let colour = if on { look.accent } else { look.text };
        let label = (on && words && i < 2).then(|| painter.layout_no_wrap(word(i).to_string(), font.clone(), colour));
        let content = super::ICON_SIZE + label.as_ref().map_or(0.0, |g| space::XS + g.size().x);
        let start = part.center().x - content / 2.0;
        let at = Rect::from_min_size(pos2(start, part.center().y - super::ICON_SIZE / 2.0), vec2(super::ICON_SIZE, super::ICON_SIZE));
        match imgs[i].take() {
            Some(img) => img.tint(colour).paint_at(ui, at),
            // No icon set: painted shapes (no font glyphs needed).
            None if i == 2 => paint_chevron(&painter, at.center(), colour),
            None if i == 0 => {
                for k in 0..3 {
                    let y = at.top() + 5.0 + 5.0 * k as f32;
                    painter.hline(at.left() + 3.0..=at.right() - 3.0, y, Stroke::new(1.5, colour));
                }
            }
            None => {
                for (dx, dy) in [(0.0, 0.0), (9.0, 0.0), (0.0, 9.0), (9.0, 9.0)] {
                    let sq = Rect::from_min_size(at.min + vec2(2.0 + dx, 2.0 + dy), vec2(7.0, 7.0));
                    painter.rect_stroke(sq, CornerRadius::same(1), Stroke::new(1.2, colour), egui::StrokeKind::Inside);
                }
            }
        }
        if let Some(g) = label {
            painter.galley(pos2(at.right() + space::XS, part.center().y - g.size().y / 2.0), g, colour);
        }
        if i == 2 {
            painter.vline(part.left(), part.y_range().shrink(8.0), Stroke::new(1.0, look.edge));
        }
        if r.clicked() && i < 2 && !on {
            picked = Some(i);
        }
        resps.push(r.on_hover_cursor(egui::CursorIcon::PointingHand));
        x += w;
    }
    painter.rect_stroke(rect, CornerRadius::same(18), Stroke::new(1.0, look.edge), egui::StrokeKind::Inside);
    let mut it = resps.into_iter();
    let (Some(a), Some(b), Some(c)) = (it.next(), it.next(), it.next()) else { unreachable!("three parts") };
    (picked, [a, b, c])
}

/// The width of a [`toggle_switch`] with `label`.
pub fn toggle_switch_width(ui: &Ui, label: &str) -> f32 {
    SWITCH_W + space::S + text_w(ui, label, &body())
}

/// An on/off switch with its word ("Include subfolders"): a 36×20 track, the knob right and
/// accent-filled when on. The whole thing is one click target.
pub fn toggle_switch(ui: &mut Ui, look: &Look, on: bool, label: &str, enabled: bool) -> Response {
    let w = toggle_switch_width(ui, label);
    let (rect, r) = ui.allocate_exact_size(vec2(w, size::BUTTON_HEIGHT), if enabled { Sense::click() } else { Sense::hover() });
    r.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, enabled, on, label));
    let p = ui.painter();
    let track = Rect::from_min_size(pos2(rect.left(), rect.center().y - SWITCH_H / 2.0), vec2(SWITCH_W, SWITCH_H));
    let t = ui.ctx().animate_bool(r.id, on);
    let (fill, knob) = if on { (look.accent, look.on_accent) } else { (look.card, look.dim) };
    p.rect_filled(track, CornerRadius::same(10), fill);
    p.rect_stroke(track, CornerRadius::same(10), Stroke::new(1.5, if on { look.accent } else { look.dim }), egui::StrokeKind::Inside);
    let x = egui::lerp(track.left() + 10.0..=track.right() - 10.0, t);
    p.circle_filled(pos2(x, track.center().y), 6.5, knob);
    let colour = if enabled { look.text } else { look.dim };
    let g = p.layout_no_wrap(label.to_string(), body(), colour);
    p.galley(pos2(track.right() + space::S, rect.center().y - g.size().y / 2.0), g, colour);
    if enabled { r.on_hover_cursor(egui::CursorIcon::PointingHand) } else { r }
}

fn item_width(ui: &Ui, item: &HeadItem, level: usize) -> f32 {
    match item {
        HeadItem::Share { access, .. } => super::share_pill_width_opt(ui, access, level < 3),
        HeadItem::Switch { .. } => toggle_switch_width(ui, switch_word(level)),
        HeadItem::Count { longest, short, .. } => text_w(ui, if level >= 6 { short } else { longest }, &body()),
        HeadItem::Action { label, .. } => text_w(ui, label, &body()) + 2.0 * space::L,
        HeadItem::Slideshow { .. } => text_w(ui, slideshow_word(level), &body()) + 2.0 * space::L,
        HeadItem::New { label, .. } => {
            use super::new_button::{NEW_BUTTON_GAP, NEW_BUTTON_LOGO, NEW_BUTTON_PAD_LEFT, NEW_BUTTON_PAD_RIGHT};
            NEW_BUTTON_PAD_LEFT + NEW_BUTTON_LOGO + NEW_BUTTON_GAP + text_w(ui, label, &body()) + NEW_BUTTON_PAD_RIGHT
        }
    }
}

/// Row 2's left and right group widths at a level.
fn group_widths(ui: &Ui, head: &SectionHead, level: usize) -> (f32, f32) {
    let left: f32 = head.left.iter().map(|i| item_width(ui, i, level)).sum::<f32>() + ITEM_GAP * head.left.len().saturating_sub(1) as f32;
    let mut right: f32 = head.menus.iter().map(|(_, l)| sort_pill_width(ui, l) + space::S).sum();
    if let Some(v) = &head.sort {
        right += sort_pill_width(ui, &sort_word(v, level));
    } else if !head.menus.is_empty() && head.view.is_none() {
        right -= space::S;
    }
    if let Some(c) = head.view {
        right += view_pill_width(ui, c, level < 5) + if head.sort.is_some() { space::S } else { 0.0 };
    }
    (left, right)
}

/// Draws both rows. `lead` is drawn first on row 1 (the narrow-window drawer button).
pub fn section_head(ui: &mut Ui, look: &Look, icons: HeadIcons, head: SectionHead, lead: impl FnOnce(&mut Ui)) -> SectionHeadOut {
    let mut out = SectionHeadOut::default();
    let mut targets: Vec<(String, Rect)> = Vec::new();
    let HeadIcons { back, forward, up, clear, share, sort, list, grid, more, folder, play: _, menus: menu_icons } = icons;
    let sel_clear_icon = clear.clone();
    let full_w = ui.available_width();
    // ---- row 1
    ui.allocate_ui_with_layout(vec2(full_w, PATH_ROW_H), egui::Layout::left_to_right(egui::Align::Center), |ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        lead(ui);
        let nav = |ui: &mut Ui, img: Option<egui::Image<'static>>, word: &str, enabled: bool, tip: &str| {
            let b = match img {
                Some(i) => egui::Button::image(i.fit_to_exact_size(vec2(22.0, 22.0))),
                None => egui::Button::new(word),
            };
            ui.add_enabled(enabled, b.frame(false).min_size(vec2(NAV, NAV)).corner_radius(18)).on_hover_text(tip).on_disabled_hover_text(tip)
        };
        let r = nav(ui, back, "←", head.nav[0], "Back (your mouse's back button)");
        targets.push(("back".into(), r.rect));
        out.back = r.clicked();
        let r = nav(ui, forward, "→", head.nav[1], "Forward");
        targets.push(("forward".into(), r.rect));
        out.forward = r.clicked();
        if head.clear {
            let r = nav(ui, clear, "×", true, "Clear search");
            targets.push(("clear".into(), r.rect));
            out.clear = r.clicked();
        } else {
            let r = nav(ui, up, "↑", head.nav[2], if head.nav[2] { "Up one folder (Backspace)" } else { "Nothing above this page" });
            targets.push(("up".into(), r.rect));
            out.up = r.clicked();
        }
        ui.add_space(space::M);
        let room = ui.available_width();
        let parent_font = egui::FontId::proportional(PATH_SIZE);
        let current_font = crate::header::bold(ui.ctx(), PATH_SIZE);
        let n = head.path.len();
        let widths: Vec<f32> =
            head.path.iter().enumerate().map(|(i, p)| text_w(ui, p, if i + 1 == n { &current_font } else { &parent_font })).collect();
        let sep_w = text_w(ui, SEP, &parent_font) + 2.0 * space::S;
        let more_w = 36.0;
        out.fold = fold_path(&widths, sep_w, more_w, room);
        let path_rect = ui.available_rect_before_wrap();
        targets.push(("path".into(), path_rect));
        ui.scope(|ui| {
            ui.set_clip_rect(path_rect.intersect(ui.clip_rect()));
            ui.spacing_mut().item_spacing.x = space::S;
            for (k, c) in fold_parts(n, out.fold).into_iter().enumerate() {
                if k > 0 {
                    ui.label(RichText::new(SEP).font(parent_font.clone()).color(look.dim));
                }
                match c {
                    Crumb::More(hidden) => {
                        let r = ui
                            .add(
                                egui::Button::new(RichText::new("…").font(parent_font.clone()).color(look.dim))
                                    .fill(look.hover)
                                    .corner_radius(6)
                                    .min_size(vec2(more_w - 8.0, 28.0)),
                            )
                            .on_hover_text("Show the hidden folders");
                        targets.push(("more".into(), r.rect));
                        egui::Popup::menu(&r).show(|ui| {
                            super::menu_style(ui, look, 260.0);
                            for h in hidden {
                                let r = super::menu_row(ui, look, folder.clone(), &head.path[h], "", true);
                                targets.push((format!("menu:{}", head.path[h]), r.rect));
                                if r.clicked() {
                                    out.crumb = Some(h);
                                }
                            }
                        });
                    }
                    Crumb::Part(i) if i + 1 == n => {
                        let r = ui.add(egui::Label::new(RichText::new(&head.path[i]).font(current_font.clone()).color(look.text)).truncate());
                        targets.push(("title".into(), r.rect));
                    }
                    Crumb::Part(i) => {
                        let r =
                            ui.add(egui::Label::new(RichText::new(&head.path[i]).font(parent_font.clone()).color(look.dim)).sense(Sense::click()));
                        if r.hovered() {
                            let y = r.rect.bottom() - 2.0;
                            ui.painter().hline(r.rect.x_range(), y, Stroke::new(1.0, look.dim));
                        }
                        out.crumb_rects.push((i, r.rect));
                        if r.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                            out.crumb = Some(i);
                        }
                    }
                }
            }
        });
    });
    ui.add_space(HEAD_GAP);
    // ---- row 2
    let room = ui.available_width();
    let widths: Vec<f32> = (0..LEVELS.len())
        .map(|l| {
            let (a, b) = group_widths(ui, &head, l);
            a + b + if a > 0.0 && b > 0.0 { 2.0 * ITEM_GAP } else { 0.0 }
        })
        .collect();
    let (level, wrapped) = pick_level(&widths, room);
    out.level = level;
    out.wrapped = wrapped;
    let top = ui.cursor().min;
    let (_, right_w) = group_widths(ui, &head, level);
    let left_ui = |ui: &mut Ui, out: &mut SectionHeadOut, targets: &mut Vec<(String, Rect)>| {
        ui.spacing_mut().item_spacing.x = ITEM_GAP;
        for item in head.left.iter() {
            match item {
                HeadItem::Share { access, access_icon, can } => {
                    let (s, a) = share_pill_opt(ui, look, share.clone(), access_icon.clone(), access, *can, level < 3);
                    targets.push(("share".into(), s.rect));
                    targets.push(("access".into(), a.rect));
                    out.share |= s.clicked() || a.clicked();
                }
                HeadItem::Switch { on, enabled, tip } => {
                    let r = toggle_switch(ui, look, *on, switch_word(level), *enabled);
                    targets.push(("switch".into(), r.rect));
                    out.switch = r.clicked();
                    if let Some(tip) = tip {
                        r.on_hover_text(tip.as_str());
                    }
                }
                HeadItem::Count { full, short, longest } => {
                    let shown = if level >= 6 { short } else { full };
                    let w = text_w(ui, if level >= 6 { short } else { longest }, &body());
                    let (rect, r) = ui.allocate_exact_size(vec2(w, size::BUTTON_HEIGHT), Sense::hover());
                    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, shown.as_str()));
                    let g = ui.painter().layout_no_wrap(shown.clone(), body(), look.dim);
                    let at = pos2(rect.left(), rect.center().y - g.size().y / 2.0);
                    targets.push(("count".into(), Rect::from_min_size(at, g.size())));
                    ui.painter().galley(at, g, look.dim);
                }
                HeadItem::Action { label, enabled, tip } => {
                    let mut r = ui.add_enabled(*enabled, super::secondary_button(look, label));
                    if let (false, Some(tip)) = (*enabled, tip) {
                        r = r.on_disabled_hover_text(tip.as_str());
                    }
                    targets.push(("action".into(), r.rect));
                    out.action = r.clicked();
                }
                HeadItem::Slideshow { enabled } => {
                    let r = ui.add_enabled(*enabled, super::secondary_button(look, slideshow_word(level))).on_hover_text("Slideshow");
                    targets.push(("slideshow".into(), r.rect));
                    out.slideshow = r.clicked();
                }
                HeadItem::New { slug, label, enabled } => {
                    let r = ui.add_enabled_ui(*enabled, |ui| super::new_button(ui, slug, label, text::BODY)).inner;
                    targets.push(("new".into(), r.rect));
                    out.new = r.clicked();
                }
            }
        }
    };
    let right_ui = |ui: &mut Ui, out: &mut SectionHeadOut, targets: &mut Vec<(String, Rect)>| {
        ui.spacing_mut().item_spacing.x = space::S;
        for (i, (name, label)) in head.menus.iter().enumerate() {
            let r = sort_pill(ui, look, menu_icons.get(i).cloned().flatten(), label);
            targets.push((name.clone(), r.rect));
            out.menus.push(r);
        }
        if let Some(v) = &head.sort {
            let r = sort_pill(ui, look, sort.clone(), &sort_word(v, level));
            targets.push(("sort".into(), r.rect));
            out.sort = Some(r);
        }
        if let Some(c) = head.view {
            let (p, [l, g, m]) = view_pill(ui, look, [list.clone(), grid.clone(), more.clone()], c, level < 5);
            targets.push(("view:list".into(), l.rect));
            targets.push(("view:grid".into(), g.rect));
            targets.push(("view:more".into(), m.rect));
            out.view = p;
            out.view_more = Some(m);
        }
    };
    let h = size::BUTTON_HEIGHT;
    if let Some(sel) = &head.selection {
        // The bar takes the row's place at the row's own height (two lines when the row wraps),
        // so nothing below moves when the first item is ticked.
        let total = if wrapped { 2.0 * h + space::S } else { h };
        let acts: Vec<super::RowAction> = sel
            .actions
            .iter()
            .map(|(_, a)| super::RowAction { icon: a.icon.clone(), label: a.label.clone(), enabled: a.enabled, tip: a.tip.clone() })
            .collect();
        ui.allocate_ui_with_layout(vec2(room, total), egui::Layout::top_down(egui::Align::Min), |ui| {
            let (c, rs) = super::selection_row(ui, look, h, sel_clear_icon, &sel.count, &acts);
            targets.push(("sel:clear".into(), c.rect));
            out.sel_clear = c.clicked();
            for (i, ((name, _), r)) in sel.actions.iter().zip(rs.iter()).enumerate() {
                targets.push((format!("sel:{name}"), r.rect));
                if r.clicked() {
                    out.sel_action = Some(i);
                }
            }
            targets.push(("selection".into(), Rect::from_min_size(top, vec2(room, h))));
            // Only when wrapped: an empty allocation still adds a row gap and the bar came out 3 px taller.
            if wrapped {
                ui.allocate_space(vec2(0.0, total - h));
            }
        });
        let bottom = ui.cursor().min.y;
        targets.push(("toolbar".into(), Rect::from_min_max(top, pos2(top.x + room, bottom))));
        out.targets = targets;
        return out;
    }
    ui.allocate_ui_with_layout(vec2(room, h), egui::Layout::left_to_right(egui::Align::Center), |ui| left_ui(ui, &mut out, &mut targets));
    let right_rect = if wrapped {
        ui.add_space(space::S);
        Rect::from_min_size(ui.cursor().min, vec2(right_w, h))
    } else {
        Rect::from_min_size(pos2(top.x + room - right_w, top.y), vec2(right_w, h))
    };
    ui.scope_builder(egui::UiBuilder::new().max_rect(right_rect).layout(egui::Layout::left_to_right(egui::Align::Center)), |ui| {
        right_ui(ui, &mut out, &mut targets)
    });
    // No extra allocation when wrapped: scope_builder already moved the cursor past the right
    // group (an allocate_space here left an empty 40 px band under a wrapped row).
    let bottom = ui.cursor().min.y;
    targets.push(("toolbar".into(), Rect::from_min_max(top, pos2(top.x + room, bottom))));
    out.targets = targets;
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shortening_picks_the_widest_form_that_fits() {
        let w = [900.0, 860.0, 800.0, 760.0, 760.0, 700.0, 650.0];
        assert_eq!(pick_level(&w, 1000.0), (0, false));
        assert_eq!(pick_level(&w, 900.0), (0, false));
        assert_eq!(pick_level(&w, 899.0), (1, false));
        assert_eq!(pick_level(&w, 780.0), (3, false));
        assert_eq!(pick_level(&w, 655.0), (6, false));
        assert_eq!(pick_level(&w, 600.0), (6, true), "nothing fits: shortest form and the right group wraps");
    }

    #[test]
    fn shortening_never_drops_a_state_word() {
        for level in 0..LEVELS.len() {
            assert!(sort_word("Last changed", level).contains("Last changed"), "level {level}");
            assert!(switch_word(level).contains("ubfolders"), "level {level}");
        }
        assert_eq!(sort_word("Name", 0), "Sort: Name");
        assert_eq!(sort_word("Name", 1), "Name");
        assert_eq!(switch_word(1), "Include subfolders");
        assert_eq!(switch_word(2), "Subfolders");
        // The count's short form keeps the number.
        let (full, short) = count_words(41, Some(7), ("item", "items"));
        assert!(full.starts_with(&short));
    }

    #[test]
    fn path_folds_keep_first_parent_and_current() {
        let w = [80.0, 70.0, 75.0, 230.0];
        assert_eq!(fold_path(&w, 20.0, 36.0, 600.0), Fold::All);
        assert_eq!(fold_path(&w, 20.0, 36.0, 490.0), Fold::KeepParent);
        assert_eq!(fold_parts(4, Fold::KeepParent), vec![Crumb::Part(0), Crumb::More(vec![1]), Crumb::Part(2), Crumb::Part(3)]);
        assert_eq!(fold_path(&w, 20.0, 36.0, 400.0), Fold::CurrentOnly);
        assert_eq!(fold_parts(4, Fold::CurrentOnly), vec![Crumb::Part(0), Crumb::More(vec![1, 2]), Crumb::Part(3)]);
        assert_eq!(fold_path(&w, 20.0, 36.0, 200.0), Fold::Cut);
        assert_eq!(fold_parts(4, Fold::Cut), vec![Crumb::Part(0), Crumb::More(vec![1, 2]), Crumb::Part(3)]);
        // Two parts never fold, they cut.
        assert_eq!(fold_parts(2, Fold::Cut), vec![Crumb::Part(0), Crumb::Part(1)]);
        assert_eq!(fold_path(&[100.0], 20.0, 36.0, 50.0), Fold::Cut);
    }

    #[test]
    fn slideshow_shortens_to_the_play_sign() {
        assert_eq!(slideshow_word(0), "▶ Slideshow");
        assert_eq!(slideshow_word(3), "▶ Slideshow");
        assert_eq!(slideshow_word(4), "▶");
    }

    #[test]
    fn count_wording() {
        assert_eq!(count_words(34, None, ("item", "items")), ("34 items".into(), "34 items".into()));
        assert_eq!(count_words(41, Some(7), ("item", "items")).0, "41 items, 7 from subfolders");
        assert_eq!(count_words(1, Some(0), ("item", "items")).0, "1 item");
        assert_eq!(count_words(12_345, Some(1_000), ("picture", "pictures")).0, "12,345 pictures, 1,000 from subfolders");
    }

    fn head_with(sel: bool, width: f32) -> SectionHeadOut {
        let ctx = egui::Context::default();
        let mut out = None;
        let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(width, 600.0))), ..Default::default() };
        let mut frame = ctx.run_ui(raw, |ui| {
            let act = |l: &str| super::super::RowAction { icon: None, label: l.into(), enabled: true, tip: None };
            let head = SectionHead {
                id: "t".into(),
                path: vec!["My files".into(), "Photos".into()],
                nav: [true, false, true],
                clear: false,
                left: vec![HeadItem::Count { full: "34 items".into(), short: "34 items".into(), longest: "34 items".into() }],
                sort: Some("Name".into()),
                view: Some(1),
                menus: Vec::new(),
                selection: sel.then(|| HeadSelection {
                    count: "3 selected".into(),
                    actions: ["share", "move", "download", "bin"].iter().map(|n| (n.to_string(), act(n))).collect(),
                }),
            };
            out = Some(section_head(ui, &Look::LIGHT, HeadIcons::default(), head, |_| {}));
        });
        frame.textures_delta.clear();
        out.expect("drawn")
    }

    fn target(out: &SectionHeadOut, name: &str) -> Option<Rect> {
        out.targets.iter().find(|(n, _)| n == name).map(|(_, r)| *r)
    }

    #[test]
    fn ticking_turns_row_two_into_the_selection_bar_at_the_same_height() {
        // A narrow window wraps row 2 onto two lines: the bar keeps that height too, and the
        // wrapped row is two button rows plus one gap, with no empty band below it.
        for (width, wraps) in [(300.0, true)] {
            let (plain, sel) = (head_with(false, width), head_with(true, width));
            assert_eq!(plain.wrapped, wraps, "width {width}");
            let (a, b) = (target(&plain, "toolbar").unwrap(), target(&sel, "toolbar").unwrap());
            assert_eq!(a.height(), b.height(), "width {width}: the row must not jump when the bar appears");
            assert!(a.height() < 2.0 * size::BUTTON_HEIGHT + 3.0 * space::S, "width {width}: wrapped row {} has a gap", a.height());
        }
        let plain = head_with(false, 1000.0);
        let sel = head_with(true, 1000.0);
        assert!(!plain.wrapped);
        let (a, b) = (target(&plain, "toolbar").unwrap(), target(&sel, "toolbar").unwrap());
        assert_eq!(a.height(), b.height(), "the row must not jump when the bar appears");
        for n in ["sel:clear", "sel:share", "sel:move", "sel:download", "sel:bin", "selection"] {
            assert!(target(&sel, n).is_some(), "{n} drawn");
        }
        assert!(target(&sel, "sort").is_none() && target(&sel, "count").is_none(), "the bar replaces row 2");
        assert!(target(&plain, "selection").is_none(), "hidden while nothing is ticked");
        // Order on screen: clear, then the actions left to right.
        let xs: Vec<f32> = ["sel:clear", "sel:share", "sel:move", "sel:download", "sel:bin"].iter().map(|n| target(&sel, n).unwrap().min.x).collect();
        assert!(xs.windows(2).all(|w| w[0] < w[1]), "{xs:?}");
    }
}
