//! Card 52, design A5 (James approved 2026-11-30): the editors' two-line header, shared by Sheets,
//! Docs and Slides.
//!
//! ```text
//! [logo] File name (middle-truncated)  [(clock) Saved 2 min ago]      gap      [Search menus] [💬] [Share] (you)
//!        File  Edit  View  Insert  Format  …  More
//! ```
//!
//! - The right block (search, comments, Share, account) is placed first, one row, vertically
//!   centred; then a space-only gap (32 px at 960 px and wider, 24 below, `headerfit::gap`); the
//!   left block gets the rest. The name truncates and the menus go into "More" before the gap
//!   shrinks, so Share and the account are always visible whatever the name's length.
//! - The save chip is the way into version history (the separate History button is gone).
//! - F10 puts the keyboard on the first menu; Left/Right move along the row; Enter opens; Esc
//!   leaves. The "Search menus" box opens the app's Alt+/ command search.
//!
//! Test-hook names: `bar:logo`, `header:name`, `bar:save` (= `bar:history`, the chip),
//! `bar:place` (the folder icon, when `Bar.place` is set), `bar:retry`, `menu:<title>`, `menu:More`, `bar:search`, `bar:comments`, `bar:share`,
//! `bar:account`, `header:left`, `header:right`.

use egui::{Align, Color32, FontId, Layout, Pos2, Rect, RichText, Sense, Stroke, Ui, UiBuilder, vec2};

use crate::headerfit;
use crate::saved::{self, Clock, Info, Kind};
use crate::topbar::{self, ICON_BOX};
use crate::ui::Look;

/// The Search menus box height (same as Share and the account picture).
pub const SEARCH_H: f32 = topbar::CONTROL_H;
/// The header's Share button height (same line, same height).
pub const SHARE_H: f32 = topbar::CONTROL_H;
/// The header's height: two 28 px lines and a little air (design A5). Drive's top bar is the same
/// height, so the logo and the account picture sit at the same place in every app (card 219).
pub const HEIGHT: f32 = 64.0;
/// The space left and right of every app's top bar (Drive, Photos, Sheets, Docs, Slides): the
/// logo starts this far from the window's left edge, the account picture ends this far from the
/// right (card 219: the editors used 12 px on the left and 2 px on top, so their logo sat 4 px left
/// and 2 px lower than Drive's, and their picture 2 px lower).
pub const SIDE: i8 = 16;
/// One line of the left block.
pub const LINE: f32 = 28.0;
/// Menu titles' text size and side padding.
pub const MENU_TEXT: f32 = 14.0;
pub const MENU_PAD: f32 = 7.0;
/// The name's text size.
pub const NAME_TEXT: f32 = 18.0;

/// What the header shows.
pub struct Bar<'a> {
    pub save: &'a Info,
    pub dark: bool,
    pub page: Color32,
    /// `Some(open)` shows the comments button (Docs, Slides); `None` hides it (Sheets).
    pub comments: Option<bool>,
    /// `None`: no Share (desktop files only). Viewers and commenters get it greyed (share_rule).
    pub share: Option<Share>,
    /// Shows the "Search menus" box.
    pub search: bool,
    /// The app's slug ("sheets", "docs", "slides", …): its logo and the switcher's "current".
    pub app: &'static str,
    /// Who is signed in; `None` hides the account button (desktop files, signed out).
    pub me: Option<crate::account::Me<'a>>,
    /// `Some`: the folder icon between the name and the save chip (card 310); `None`: nothing is
    /// drawn (Notes, desktop files, a file whose place is not known yet).
    pub place: Option<Place<'a>>,
}

/// Where the open file lives (the reply of `GET api/files/<id>/place`): the folder icon's hover
/// text and what a click should offer.
pub struct Place<'a> {
    /// The crumbs from the top, each a label (and the folder it opens in Drive, `None` for a
    /// heading such as "Shared with me").
    pub crumbs: &'a [(String, Option<String>)],
    /// The crumbs joined with " › " (what the hover shows).
    pub text: &'a str,
    /// False for a viewer: the app offers "Show in Drive" instead of Move.
    pub can_move: bool,
}

/// The Share button's state.
#[derive(Clone, Copy, Default)]
pub struct Share {
    pub enabled: bool,
    /// How many people it is shared with, when the app knows: `Some(0)` = only you (lock badge),
    /// `Some(n)` = faces badge; `None` = no badge.
    pub shared_with: Option<usize>,
}

/// The parts the app draws itself (they differ per app).
pub enum Part {
    /// The name, at most this wide; the app makes it clickable to rename when it may.
    Name(f32),
    /// The top-level menu button of menu `i` (and its popup); return its response.
    Menu(usize),
    /// Menu `i`'s items inside "More" (the heading is drawn already).
    MoreGroup(usize),
    /// An app-only button just left of Share (Slides' Slideshow, card 129). Draw nothing for the
    /// apps without one; add your own [`topbar::GAP`] first when a Share button is there.
    BeforeShare,
    /// App-only buttons just left of the account picture (Slides' Slideshow, Sheets' people here).
    Extras,
}

/// What happened, and where everything is (for the test hook).
#[derive(Default)]
pub struct Out {
    pub history: bool,
    pub retry: bool,
    pub share: bool,
    /// The folder icon was clicked.
    pub place: bool,
    /// The greyed Share's note is showing (hover, or a recent click or tap).
    pub share_note: bool,
    pub comments: bool,
    pub search: bool,
    /// The chip's words ("Saved 2 min ago").
    pub chip: String,
    /// What pointing at it says, a line each.
    pub more: Vec<String>,
    pub menus_shown: usize,
    pub gap: f32,
    pub name_room: f32,
    pub targets: Vec<(String, Rect)>,
    /// The app picked in the switcher (a slug of `topbar::APPS`).
    pub switch: Option<&'static str>,
    /// What the account button did.
    pub account: crate::account::Out,
}

impl Out {
    fn at(&mut self, name: impl Into<String>, r: Rect) {
        self.targets.push((name.into(), r));
    }
}

/// The chip's icon for a save state; its words are [`saved::chip`].
pub fn chip_icon(kind: Kind) -> &'static str {
    match kind {
        Kind::New | Kind::Opening | Kind::Unsaved | Kind::Saving | Kind::Saved => "clock",
        Kind::Offline => "plug",
        Kind::SignedOut | Kind::Problem | Kind::Refused | Kind::Gone => "warning",
        Kind::ViewOnly | Kind::CommentOnly => "eye",
    }
}

const CLOCK_KEY: &str = "starbase_header_clock";

/// Tests: the clock the chip reads in `ctx`, instead of this computer's.
#[doc(hidden)]
pub fn set_clock(ctx: &egui::Context, clock: Clock) {
    ctx.data_mut(|d| d.insert_temp(egui::Id::unique(CLOCK_KEY), clock));
}

fn clock_of(ctx: &egui::Context) -> Clock {
    ctx.data(|d| d.get_temp(egui::Id::unique(CLOCK_KEY))).unwrap_or_else(Clock::here)
}

/// The whole header. Call it inside the header panel; `titles` are the menu titles in order.
pub fn two_line(ui: &mut Ui, look: &Look, bar: &Bar, titles: &[&str], draw: &mut dyn FnMut(&mut Ui, Part) -> Option<egui::Response>) -> Out {
    let mut out = Out::default();
    let full = ui.max_rect();
    let window = ui.ctx().content_rect().width();
    out.gap = headerfit::gap(window);

    // 1. The right block first, at its own width.
    let right = ui
        .scope_builder(UiBuilder::new().max_rect(full).layout(Layout::right_to_left(Align::Center)), |ui| {
            right_block(ui, look, bar, window, draw, &mut out)
        })
        .response
        .rect;
    out.at("header:right", right);

    // 2. The logo, spanning both lines.
    let logo = ui
        .scope_builder(UiBuilder::new().max_rect(full).layout(Layout::left_to_right(Align::Center)), |ui| {
            let sw = topbar::app_switcher(ui, look, topbar::app_logo(bar.app, topbar::LOGO), bar.app);
            out.switch = sw.chosen;
            out.targets.extend(sw.targets);
        })
        .response
        .rect;

    // 3. The left block: the rest, minus the gap.
    let left_x = logo.max.x + 8.0;
    let right_x = if right.width() > 0.0 { right.min.x } else { full.max.x };
    let width = (right_x - out.gap - left_x).max(headerfit::NAME_MIN);
    let lines_top = full.center().y - LINE;
    let left = Rect::from_min_size(Pos2::new(left_x, lines_top), vec2(width, LINE * 2.0));
    out.at("header:left", left);

    // Line 1: name, then the chip (fixed width, never truncated).
    let (now, offset) = clock_of(ui.ctx()).for_info(bar.save);
    let words = saved::chip(bar.save, now, offset);
    if bar.save.kind == Kind::Saved {
        // Keeps "just now" / "1 min ago" moving.
        ui.ctx().request_repaint_after(std::time::Duration::from_secs(15));
    }
    let chip_w = chip_width(ui, &words, bar.save.can_retry());
    let place_w = if bar.place.is_some() { PLACE_GAP + PLACE_BOX } else { 0.0 };
    out.name_room = (width - chip_w - 8.0 - place_w).max(headerfit::NAME_MIN.min(width));
    let line1 = Rect::from_min_size(left.min, vec2(width, LINE));
    ui.scope_builder(UiBuilder::new().max_rect(line1).layout(Layout::left_to_right(Align::Center)), |ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        let name = ui.scope(|ui| {
            ui.set_max_width(out.name_room);
            draw(ui, Part::Name(out.name_room));
        });
        out.at("header:name", name.response.rect);
        let text = ui.ctx().data_mut(|d| d.get_temp::<Rect>(egui::Id::unique(NAME_TEXT_KEY)));
        out.at("header:name_text", text.unwrap_or(Rect::NOTHING));
        if let Some(place) = &bar.place {
            place_button(ui, look, place, &mut out);
        }
        ui.add_space(8.0);
        out.more = saved::hover(bar.save, now, offset);
        let more = out.more.clone();
        save_chip(ui, look, bar, &words, &more, &mut out);
    });
    out.chip = words;

    // Line 2: the menus at a fixed start; overflow into More from the right.
    let line2 = Rect::from_min_size(left.min + vec2(-MENU_PAD, LINE), vec2(width + MENU_PAD, LINE));
    ui.scope_builder(UiBuilder::new().max_rect(line2).layout(Layout::left_to_right(Align::Center)), |ui| {
        menu_row(ui, look, titles, line2.width(), draw, &mut out)
    });
    let targets = out.targets.clone();
    ui.ctx().data_mut(|d| d.insert_temp(egui::Id::unique(TARGETS_KEY), targets));
    out
}

const TARGETS_KEY: &str = "starbase_header_targets";

/// Where the header drew each piece last frame (test hooks and the apps' kittests).
pub fn last_targets(ctx: &egui::Context) -> Vec<(String, Rect)> {
    ctx.data(|d| d.get_temp(egui::Id::unique(TARGETS_KEY))).unwrap_or_default()
}

/// The header panel's frame: every app uses it, so the header sits at the same x/y everywhere.
/// `bottom` is the app's own space under whatever else it puts in the panel (toolbar).
pub fn frame(fill: Color32, bottom: i8) -> egui::Frame {
    egui::Frame::NONE.fill(fill).inner_margin(egui::Margin { left: SIDE, right: SIDE, top: 0, bottom })
}

/// The header's own area: exactly [`HEIGHT`] tall, full width, at the top of the panel made
/// with [`frame`]. Apps put nothing above it.
pub fn place<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> (R, Rect) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), HEIGHT), Sense::hover());
    (ui.scope_builder(UiBuilder::new().max_rect(rect), add).inner, rect)
}

const ROOT_KEY: &str = "starbase_header_root";

/// Kittests: remember the app's root area (the harness adds its own margin), so
/// [`check_app`] builds the reference in the same place.
pub fn note_root(ui: &Ui) {
    let r = ui.max_rect();
    ui.ctx().data_mut(|d| d.insert_temp(egui::Id::unique(ROOT_KEY), r));
}

/// The pieces whose place must not depend on the app or the file: (name, compare whole rect).
/// `header:name` and `header:name_text` (where the name's text starts) by their left edge and
/// middle, `bar:save` by its middle (it follows the name).
pub const FIXED: &[(&str, bool)] = &[
    ("bar:logo", true),
    ("header:name", false),
    ("header:name_text", false),
    ("bar:save", false),
    ("bar:search", true),
    ("bar:share", true),
    ("bar:account", true),
];

/// The reference header at `w` px: the shared panel, frame and place, with the given Share and
/// account. Each app's kittest compares its real frame against this (same window, same data).
/// `before` = the width of the app's own [`Part::BeforeShare`] button (Slides' Slideshow, card
/// 129), if it draws one: the reference reserves that width (plus the gap after Share), so the
/// name and search box are checked against where they belong with that button there.
pub fn reference(w: f32, root: Rect, share: Option<Share>, me: bool, before: Option<f32>) -> Vec<(String, Rect)> {
    let ctx = egui::Context::default();
    let input = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(w, 800.0))), ..Default::default() };
    let titles = ["File"];
    let mut frame = ctx.run_ui(input, |ui| {
        ui.scope_builder(UiBuilder::new().max_rect(root), |ui| {
            egui::Panel::top("ref").show_separator_line(false).frame(frame(Color32::WHITE, 0)).show(ui, |ui| {
                place(ui, |ui| {
                    let info = Info::new(Kind::Saved);
                    let me = me.then(|| crate::account::Me { name: "Ada", username: "ada", colour: "#3366cc", ..Default::default() });
                    let bar =
                        Bar { save: &info, dark: false, page: Color32::WHITE, comments: None, share, search: true, app: "sheets", me, place: None };
                    two_line(ui, &Look::LIGHT, &bar, &titles, &mut |ui, part| match part {
                        Part::Name(room) => {
                            name_box(ui, "x", &mut None, room, true, Color32::BLACK);
                            None
                        }
                        Part::Menu(_) => Some(ui.button("File")),
                        Part::BeforeShare => before.map(|bw| {
                            if share.is_some() {
                                ui.add_space(topbar::GAP);
                            }
                            ui.allocate_exact_size(vec2(bw, SHARE_H), Sense::hover()).1
                        }),
                        _ => None,
                    });
                });
            });
        });
    });
    frame.textures_delta.clear();
    last_targets(&ctx)
}

/// For an app's kittest: compares the header the app just drew in `ctx` (window `w` px wide)
/// with the shared reference given the same Share/account presence. Empty = identical.
pub fn check_app(ctx: &egui::Context, w: f32) -> Vec<String> {
    let got = last_targets(ctx);
    if got.is_empty() {
        return vec!["no header drawn".into()];
    }
    let has = |n: &str| got.iter().any(|t| t.0 == n);
    let share = has("bar:share").then_some(Share { enabled: true, shared_with: None });
    let root = ctx.data(|d| d.get_temp(egui::Id::unique(ROOT_KEY))).unwrap_or_else(|| Rect::from_min_size(Pos2::ZERO, vec2(w, 800.0)));
    // The app's own part left of Share (header:before_share is a zero rect when it drew none).
    let before = got.iter().find(|t| t.0 == "header:before_share").map(|t| t.1.width()).filter(|bw| *bw > 0.5);
    compare(&got, &reference(w, root, share, has("bar:account"), before))
}

/// Compares an app's real header (`got`, from [`last_targets`]) with [`reference`]; returns the
/// differences in words (empty = identical).
pub fn compare(got: &[(String, Rect)], want: &[(String, Rect)]) -> Vec<String> {
    let mut bad = Vec::new();
    for (name, whole) in FIXED {
        let find = |v: &[(String, Rect)]| v.iter().find(|t| t.0 == *name).map(|t| t.1);
        match (find(got), find(want)) {
            (None, None) => {}
            (Some(g), Some(w)) => {
                let same = if *whole {
                    (g.min - w.min).length() < 0.5 && (g.max - w.max).length() < 0.5
                } else {
                    (*name == "bar:save" || (g.min.x - w.min.x).abs() < 0.5) && (g.center().y - w.center().y).abs() < 0.5
                };
                if !same {
                    bad.push(format!("{name}: app {g:?} vs shared {w:?}"));
                }
            }
            (g, w) => bad.push(format!("{name}: app {g:?} vs shared {w:?}")),
        }
    }
    bad
}

/// One top-level menu of the menu bar (File, Edit, View…), the same in every app (card 155 follow-up,
/// James 2026-12-01: Slides' menus were in a different font). Flat button, [`MENU_PAD`] each side,
/// [`MENU_TEXT`] in the header [`font`], [`Look::text`]; hover and open fill from `look`. `popup`
/// is the app's own dropdown style (`None` = egui's menu style). Every app's `Part::Menu` draws
/// through this; a test checks no app draws its own.
pub fn menu_title<R>(
    ui: &mut Ui,
    look: &Look,
    title: &str,
    popup: Option<egui::style::StyleModifier>,
    add: impl FnOnce(&mut Ui) -> R,
) -> egui::Response {
    menu_bar_look(ui, look);
    let text = RichText::new(title).font(font(ui.ctx(), MENU_TEXT)).color(look.text);
    let mut config = egui::containers::menu::MenuConfig::new();
    if let Some(style) = popup {
        config = config.style(style);
    }
    egui::containers::menu::MenuButton::new(text).config(config).ui(ui, add).0
}

/// The menu bar buttons' look: no outline, see-through until hovered, `look.hover` under the pointer
/// and `look.selected` while open, 4 px corners, [`MENU_PAD`] side padding.
pub fn menu_bar_look(ui: &mut Ui, look: &Look) {
    ui.spacing_mut().button_padding = vec2(MENU_PAD, 2.0);
    let w = &mut ui.style_mut().visuals.widgets;
    for (state, fill) in
        [(&mut w.inactive, Color32::TRANSPARENT), (&mut w.hovered, look.hover), (&mut w.active, look.selected), (&mut w.open, look.selected)]
    {
        state.bg_stroke = Stroke::NONE;
        state.weak_bg_fill = fill;
        state.corner_radius = egui::CornerRadius::same(4);
        state.expansion = 0.0;
    }
}

/// The header's own face: Roboto Regular (OFL 1.1, `starsheets/crates/design/roboto/OFL.txt`), registered once under
/// this name by [`font`], so no app's own font install (Docs' Inter, Slides' Inter, Sheets' Roboto roles)
/// can change the header's widths. Every header text goes through [`font`], never `FontId::proportional`.
pub const FAMILY: &str = "sb-header";
use crate::fonts::roboto::REGULAR as FACE;

/// The bold UI face: Roboto Medium (same licence), registered by the design crate itself under this name
/// by [`bold`], so every app gets the same bold names (the switcher panel) without its own font setup.
pub const BOLD_FAMILY: &str = "sb-ui-bold";
use crate::fonts::roboto::MEDIUM as BOLD_FACE;

/// The header font at `size`. Registers [`FAMILY`] when the context has not got it (first frame, or an app
/// replaced all its fonts); until egui has taken it the proportional font is used for that one frame.
pub fn font(ctx: &egui::Context, size: f32) -> FontId {
    shared_face(ctx, FAMILY, FACE, size)
}

/// The bold UI font at `size` ([`BOLD_FAMILY`]), registered the same way as [`font`].
pub fn bold(ctx: &egui::Context, size: f32) -> FontId {
    shared_face(ctx, BOLD_FAMILY, BOLD_FACE, size)
}

/// Passes a shared face may stay missing after it was handed to egui before debug builds stop on it:
/// a face that never arrives means an app keeps throwing the design crate's fonts away.
const MISSING_PASSES: u64 = 10;

/// One shared face at `size`: the family when the context has it, else it is handed to egui (once per
/// pass) and the plain font stands in for that frame.
fn shared_face(ctx: &egui::Context, name: &'static str, face: &'static [u8], size: f32) -> FontId {
    let family = egui::FontFamily::Name(name.into());
    if ctx.fonts(|f| f.definitions().families.contains_key(&family)) {
        return FontId::new(size, family);
    }
    let asked = egui::Id::unique(("sb-shared-face-asked", name));
    let pass = ctx.cumulative_pass_nr();
    // (first pass it was missing in this run of misses, last pass asked)
    let (first, last) = ctx.data_mut(|d| d.get_temp::<(u64, u64)>(asked)).unwrap_or((pass, u64::MAX));
    if last != pass {
        let first = if last.wrapping_add(1) == pass { first } else { pass };
        debug_assert!(pass - first < MISSING_PASSES, "shared font {name} still missing after {MISSING_PASSES} passes");
        ctx.data_mut(|d| d.insert_temp(asked, (first, pass)));
        ctx.add_font(egui::epaint::text::FontInsert::new(
            name,
            egui::FontData::from_static(face),
            vec![egui::epaint::text::InsertFontFamily { family: family.clone(), priority: egui::epaint::text::FontPriority::Highest }],
        ));
    }
    FontId::proportional(size)
}

fn text_width(ui: &Ui, text: &str, size: f32) -> f32 {
    ui.painter().layout_no_wrap(text.to_string(), font(ui.ctx(), size), Color32::WHITE).size().x
}

/// The chip's width: icon + words + padding (+ "Retry" where it shows).
fn chip_width(ui: &Ui, words: &str, retry: bool) -> f32 {
    let base = 10.0 + 16.0 + 6.0 + text_width(ui, words, 13.0) + 12.0;
    if retry { base + 8.0 + text_width(ui, "Retry", 13.0) + 16.0 } else { base }
}

/// The folder button's box (a round 28 px button) and the space before it.
pub const PLACE_BOX: f32 = 28.0;
pub const PLACE_GAP: f32 = 4.0;

/// The folder icon beside the name (card 310): hover shows where the file is ("My files › Work ›
/// 2026"), a click sets `out.place` (the app then opens its Move dialog, or "Show in Drive" for a
/// viewer). Test-hook name `bar:place`.
pub fn place_button(ui: &mut Ui, look: &Look, place: &Place, out: &mut Out) {
    ui.add_space(PLACE_GAP);
    let (rect, _) = ui.allocate_exact_size(vec2(PLACE_BOX, PLACE_BOX), Sense::hover());
    let r = ui.interact(rect, ui.scope_id().with("header_place"), Sense::click());
    let said = format!("Where this file is: {}", place.text);
    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &said));
    if r.hovered() {
        ui.painter().circle_filled(rect.center(), PLACE_BOX / 2.0, look.hover);
    }
    folder(ui.painter(), Rect::from_center_size(rect.center(), vec2(18.0, 18.0)), look.dim);
    let r = r.on_hover_text(place.text);
    if r.clicked() {
        out.place = true;
    }
    out.at("bar:place", rect);
}

/// A folder outline (the mockup's shape: a tab on the left, a body below).
pub fn folder(p: &egui::Painter, r: Rect, c: Color32) {
    let at = |x: f32, y: f32| Pos2::new(r.min.x + r.width() * x / 24.0, r.min.y + r.height() * y / 24.0);
    let pts = vec![at(3.0, 5.5), at(9.1, 5.5), at(11.1, 7.7), at(21.0, 7.7), at(21.0, 19.5), at(3.0, 19.5)];
    p.add(egui::Shape::closed_line(pts, Stroke::new(1.8, c)));
}

/// The save chip: soft rounded background at rest, underline + darker on hover; a click opens
/// version history. Pointing at it shows `more`, a line each ([`saved::hover`]); Retry stands beside it
/// where it can help ([`Info::can_retry`]).
fn save_chip(ui: &mut Ui, look: &Look, bar: &Bar, words: &str, more: &[String], out: &mut Out) {
    let pal = topbar::save_palette(bar.dark, look, bar.page);
    let colour = match bar.save.kind {
        Kind::Offline | Kind::SignedOut => pal.ochre,
        Kind::Problem | Kind::Refused | Kind::Gone => pal.red,
        _ => look.dim,
    };
    let w = 10.0 + 16.0 + 6.0 + text_width(ui, words, 13.0) + 12.0;
    let (rect, _) = ui.allocate_exact_size(vec2(w, 24.0), Sense::hover());
    let clickable = bar.save.history;
    let r = ui.interact(rect, ui.scope_id().with("header_chip"), if clickable { Sense::click() } else { Sense::hover() });
    let said = format!("{words}. {}", more.join(" "));
    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, clickable, &said));
    let hot = clickable && (r.hovered() || r.has_focus());
    let fill = if hot { look.selected } else { look.hover };
    ui.painter().rect_filled(rect, 12.0, fill);
    let icon_rect = Rect::from_center_size(Pos2::new(rect.min.x + 10.0 + 8.0, rect.center().y), vec2(16.0, 16.0));
    match chip_icon(bar.save.kind) {
        "plug" => plug(ui.painter(), icon_rect, colour),
        "warning" => warning(ui.painter(), icon_rect, colour),
        "eye" => eye(ui.painter(), icon_rect, colour),
        _ => history_clock(ui.painter(), icon_rect, colour),
    }
    let text_pos = Pos2::new(icon_rect.max.x + 6.0, rect.center().y);
    let g = ui.painter().layout_no_wrap(words.to_string(), font(ui.ctx(), 13.0), colour);
    let tw = g.size().x;
    ui.painter().galley(text_pos - vec2(0.0, g.size().y / 2.0), g, colour);
    if hot {
        let y = rect.center().y + 8.0;
        ui.painter().line_segment([Pos2::new(text_pos.x, y), Pos2::new(text_pos.x + tw, y)], Stroke::new(1.0, colour));
    }
    let r = r.on_hover_text(more.join("\n"));
    if clickable && r.clicked() {
        out.history = true;
    }
    out.at("bar:save", rect);
    out.at("bar:history", rect);
    if bar.save.can_retry() {
        ui.add_space(8.0);
        // Its own edge: the apps' button styles differ (Docs drew one, Slides none).
        let retry = egui::Button::new(RichText::new("Retry").font(font(ui.ctx(), 13.0)).color(pal.red));
        let retry = retry.fill(Color32::TRANSPARENT).stroke(Stroke::new(1.0, pal.red)).corner_radius(4.0).min_size(vec2(32.0, 24.0));
        let retry = ui.add(retry).on_hover_cursor(egui::CursorIcon::PointingHand);
        out.retry = retry.clicked();
        out.at("bar:retry", retry.rect);
    }
}

/// The menus, in order, then "More" holding the ones that don't fit (headed groups).
fn menu_row(ui: &mut Ui, look: &Look, titles: &[&str], room: f32, draw: &mut dyn FnMut(&mut Ui, Part) -> Option<egui::Response>, out: &mut Out) {
    ui.spacing_mut().item_spacing.x = 0.0;
    let widths: Vec<f32> = titles.iter().map(|t| text_width(ui, t, MENU_TEXT) + 2.0 * MENU_PAD).collect();
    let more_w = text_width(ui, "More", MENU_TEXT) + 2.0 * MENU_PAD;
    let shown = headerfit::menus_fit(&widths, room, more_w);
    out.menus_shown = shown;
    let mut buttons = Vec::new();
    for (i, t) in titles.iter().enumerate().take(shown) {
        if let Some(r) = draw(ui, Part::Menu(i)) {
            out.at(format!("menu:{t}"), r.rect);
            buttons.push(r);
        }
    }
    if shown < titles.len() {
        let r = ui
            .menu_button(RichText::new("More").font(font(ui.ctx(), MENU_TEXT)).color(look.text), |ui| {
                ui.set_min_width(220.0);
                for (i, t) in titles.iter().enumerate().skip(shown) {
                    ui.label(RichText::new(*t).font(font(ui.ctx(), 12.0)).strong().color(look.dim));
                    draw(ui, Part::MoreGroup(i));
                    ui.add_space(4.0);
                }
            })
            .response;
        out.at("menu:More", r.rect);
        buttons.push(r);
    }
    keyboard(ui, &buttons);
}

/// F10 = the keyboard on the menu row; Left/Right move; Esc (or a click elsewhere) leaves.
fn keyboard(ui: &Ui, buttons: &[egui::Response]) {
    let id = egui::Id::unique("starbase_header_menu_focus");
    let mut at: Option<usize> = ui.ctx().data(|d| d.get_temp(id)).flatten();
    if ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::F10)) {
        at = Some(0);
    }
    if let Some(i) = at {
        let n = buttons.len().max(1);
        let (left, right, esc, click) = ui.input_mut(|inp| {
            (
                inp.consume_key(egui::Modifiers::NONE, egui::Key::ArrowLeft),
                inp.consume_key(egui::Modifiers::NONE, egui::Key::ArrowRight),
                inp.key_pressed(egui::Key::Escape),
                inp.pointer.any_pressed(),
            )
        });
        let mut i = i.min(n - 1);
        if right {
            i = (i + 1) % n;
        }
        if left {
            i = (i + n - 1) % n;
        }
        if esc || click {
            if let Some(b) = buttons.get(i) {
                b.surrender_focus();
            }
            at = None;
        } else {
            if let Some(b) = buttons.get(i)
                && !b.has_focus()
            {
                b.request_focus();
            }
            at = Some(i);
        }
    }
    ui.ctx().data_mut(|d| d.insert_temp(id, at));
}

/// Account, Share (+ badge), comments, search: right to left.
fn right_block(ui: &mut Ui, look: &Look, bar: &Bar, window: f32, draw: &mut dyn FnMut(&mut Ui, Part) -> Option<egui::Response>, out: &mut Out) {
    ui.spacing_mut().item_spacing.x = 0.0;
    if let Some(me) = &bar.me {
        out.account = crate::account::button(ui, look, me, &mut out.targets);
        ui.add_space(topbar::GAP);
    }
    if let Some(share) = bar.share {
        let wide = headerfit::share_wide(window);
        let size = if wide { vec2(104.0, SHARE_H) } else { vec2(40.0, SHARE_H) };
        let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
        // Greyed Share still senses clicks: a click or tap shows the note (crate::share_rule).
        let id = ui.scope_id().with("header_share");
        let r = ui.interact(rect, id, Sense::click());
        let r = if share.enabled { r.on_hover_text("Share with people or by link") } else { r };
        r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, share.enabled, "Share"));
        let fill = if !share.enabled {
            look.dim
        } else if r.hovered() {
            look.accent.gamma_multiply(0.85)
        } else {
            look.accent
        };
        ui.painter().rect_filled(rect, 18.0, fill);
        let icon = if wide {
            Rect::from_center_size(Pos2::new(rect.min.x + 26.0, rect.center().y), vec2(18.0, 18.0))
        } else {
            Rect::from_center_size(rect.center(), vec2(18.0, 18.0))
        };
        nodes(ui.painter(), icon, look.on_accent);
        if wide {
            ui.painter().text(Pos2::new(icon.max.x + 8.0, rect.center().y), egui::Align2::LEFT_CENTER, "Share", font(ui.ctx(), 14.0), look.on_accent);
        }
        match share.shared_with {
            Some(0) => lock_badge(ui.painter(), Pos2::new(rect.max.x - 4.0, rect.min.y + 4.0), look),
            Some(n) if !wide => count_badge(ui.painter(), Pos2::new(rect.max.x - 4.0, rect.min.y + 4.0), n, look),
            _ => {}
        }
        out.share = share.enabled && r.clicked();
        out.at("bar:share", rect);
        if !share.enabled && crate::share_rule::note_on(ui, &r, id) {
            out.share_note = true;
            out.at("share:note", rect);
        }
        if let Some(n) = share.shared_with.filter(|n| *n > 0 && wide) {
            ui.add_space(6.0);
            faces(ui, n, look);
        }
    }
    // The button's own rect (the scope also holds the gap and spans the row's height).
    let before = ui.scope(|ui| draw(ui, Part::BeforeShare));
    out.at("header:before_share", before.inner.map_or(before.response.rect, |r| r.rect));
    if bar.search {
        ui.add_space(topbar::GAP);
        let wide = headerfit::search_wide(window);
        let w = if wide { if window >= 1100.0 { 200.0 } else { 160.0 } } else { 32.0 };
        let (rect, _) = ui.allocate_exact_size(vec2(w, SEARCH_H), Sense::hover());
        let r = ui.interact(rect, ui.scope_id().with("header_search"), Sense::click()).on_hover_text("Search menus (Alt+/)");
        r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, "Search menus (Alt+/)"));
        ui.painter().rect(rect, 16.0, if r.hovered() { look.hover } else { look.card }, Stroke::new(1.0, look.edge), egui::StrokeKind::Inside);
        let glass = Rect::from_center_size(Pos2::new(rect.min.x + 16.0, rect.center().y), vec2(14.0, 14.0));
        magnifier(ui.painter(), glass, look.dim);
        if wide {
            ui.painter().text(
                Pos2::new(glass.max.x + 8.0, rect.center().y),
                egui::Align2::LEFT_CENTER,
                "Search menus",
                font(ui.ctx(), 13.0),
                look.dim,
            );
        }
        out.search = r.clicked();
        out.at("bar:search", rect);
        topbar::mark(ui.ctx(), "search", rect);
    }
    if let Some(open) = bar.comments {
        ui.add_space(topbar::GAP);
        let r = topbar::icon_button(ui, look, "bar_comments", open, true, "Comments (Ctrl+Alt+M)", topbar::speech_bubble);
        out.comments = r.clicked();
        out.at("bar:comments", r.rect);
    }
    // App buttons (Slideshow, people here) sit LEFT of Search, so Share, Search and the
    // picture keep the same places in every app.
    ui.add_space(topbar::GAP);
    let extras = ui.scope(|ui| draw(ui, Part::Extras)).response.rect;
    out.at("header:extras", extras);
    let _ = ICON_BOX;
}

/// Up to three small faces of people it is shared with, "+N" for the rest.
fn faces(ui: &mut Ui, n: usize, look: &Look) {
    let shown = n.min(3);
    let extra = n - shown;
    let w = 14.0 + shown as f32 * 14.0 + if extra > 0 { 22.0 } else { 0.0 };
    let (rect, _) = ui.allocate_exact_size(vec2(w, 28.0), Sense::hover());
    for k in 0..shown {
        let c = Pos2::new(rect.min.x + 14.0 + k as f32 * 14.0, rect.center().y);
        ui.painter().circle(c, 12.0, look.selected, Stroke::new(2.0, look.card));
        person(ui.painter(), Rect::from_center_size(c, vec2(14.0, 14.0)), look.dim);
    }
    if extra > 0 {
        ui.painter().text(Pos2::new(rect.max.x, rect.center().y), egui::Align2::RIGHT_CENTER, format!("+{extra}"), font(ui.ctx(), 12.0), look.dim);
    }
}

fn lock_badge(p: &egui::Painter, c: Pos2, look: &Look) {
    p.circle(c, 8.0, look.card, Stroke::new(1.0, look.edge));
    let body = Rect::from_center_size(c + vec2(0.0, 1.5), vec2(8.0, 6.0));
    p.rect_filled(body, 1.0, look.text);
    p.circle_stroke(c + vec2(0.0, -1.5), 2.5, Stroke::new(1.3, look.text));
}

fn count_badge(p: &egui::Painter, c: Pos2, n: usize, look: &Look) {
    p.circle(c, 9.0, look.card, Stroke::new(1.0, look.edge));
    p.text(c, egui::Align2::CENTER_CENTER, format!("+{n}"), font(p.ctx(), 9.0), look.text);
}

/// The share icon: three connected nodes.
pub fn nodes(p: &egui::Painter, r: Rect, c: Color32) {
    let a = Pos2::new(r.max.x - r.width() * 0.2, r.min.y + r.height() * 0.2);
    let b = Pos2::new(r.min.x + r.width() * 0.2, r.center().y);
    let d = Pos2::new(r.max.x - r.width() * 0.2, r.max.y - r.height() * 0.2);
    let s = Stroke::new(1.6, c);
    p.line_segment([a, b], s);
    p.line_segment([b, d], s);
    for q in [a, b, d] {
        p.circle_filled(q, r.width() * 0.16, c);
    }
}

/// Version history: a clock with a circular back-arrow.
pub fn history_clock(p: &egui::Painter, r: Rect, c: Color32) {
    let s = Stroke::new(1.5, c);
    let centre = r.center();
    let rad = r.width() * 0.42;
    // An open ring (a gap at the top left) and the arrow head at the gap.
    let pts: Vec<Pos2> = (0..=28)
        .map(|k| {
            let t = std::f32::consts::PI * (-0.75 + 1.75 * k as f32 / 28.0);
            centre + vec2(t.cos(), t.sin()) * rad
        })
        .collect();
    let start = pts[0];
    p.add(egui::Shape::line(pts, s));
    p.line_segment([start, start + vec2(-3.0, 0.5)], s);
    p.line_segment([start, start + vec2(0.0, 3.0)], s);
    p.line_segment([centre, centre + vec2(0.0, -rad * 0.6)], s);
    p.line_segment([centre, centre + vec2(rad * 0.45, rad * 0.3)], s);
}

/// Offline: a plug.
pub fn plug(p: &egui::Painter, r: Rect, c: Color32) {
    let s = Stroke::new(1.5, c);
    let body = Rect::from_min_max(
        Pos2::new(r.min.x + r.width() * 0.25, r.min.y + r.height() * 0.3),
        Pos2::new(r.max.x - r.width() * 0.25, r.min.y + r.height() * 0.65),
    );
    p.rect_stroke(body, 2.0, s, egui::StrokeKind::Middle);
    for x in [body.min.x + body.width() * 0.3, body.max.x - body.width() * 0.3] {
        p.line_segment([Pos2::new(x, r.min.y + 1.0), Pos2::new(x, body.min.y)], s);
    }
    p.line_segment([Pos2::new(body.center().x, body.max.y), Pos2::new(body.center().x, r.max.y - 1.0)], s);
}

/// Can't save: a warning triangle.
pub fn warning(p: &egui::Painter, r: Rect, c: Color32) {
    let s = Stroke::new(1.5, c);
    let top = Pos2::new(r.center().x, r.min.y + 1.0);
    let bl = Pos2::new(r.min.x + 1.0, r.max.y - 1.0);
    let br = Pos2::new(r.max.x - 1.0, r.max.y - 1.0);
    p.add(egui::Shape::closed_line(vec![top, br, bl], s));
    p.line_segment([r.center() + vec2(0.0, -2.0), r.center() + vec2(0.0, 2.5)], s);
    p.circle_filled(Pos2::new(r.center().x, r.max.y - 3.5), 0.9, c);
}

/// View only: an eye.
pub fn eye(p: &egui::Painter, r: Rect, c: Color32) {
    let s = Stroke::new(1.5, c);
    let n = 16;
    let lid = |sign: f32| -> Vec<Pos2> {
        (0..=n)
            .map(|k| {
                let t = k as f32 / n as f32;
                let x = r.min.x + t * r.width();
                let y = r.center().y + sign * (std::f32::consts::PI * t).sin() * r.height() * 0.32;
                Pos2::new(x, y)
            })
            .collect()
    };
    p.add(egui::Shape::line(lid(-1.0), s));
    p.add(egui::Shape::line(lid(1.0), s));
    p.circle_filled(r.center(), r.width() * 0.16, c);
}

fn magnifier(p: &egui::Painter, r: Rect, c: Color32) {
    let s = Stroke::new(1.6, c);
    let centre = r.min + vec2(r.width() * 0.42, r.height() * 0.42);
    p.circle_stroke(centre, r.width() * 0.32, s);
    p.line_segment([centre + vec2(r.width() * 0.23, r.height() * 0.23), r.max], s);
}

fn person(p: &egui::Painter, r: Rect, c: Color32) {
    p.circle_filled(r.center() + vec2(0.0, -r.height() * 0.18), r.width() * 0.2, c);
    p.circle_filled(r.center() + vec2(0.0, r.height() * 0.42), r.width() * 0.36, c);
}

/// The truncated name for `room` px at the header's name size (middle truncation).
pub fn fit_name(ui: &Ui, name: &str, room: f32) -> String {
    headerfit::middle_truncate(name, |s| text_width(ui, s, NAME_TEXT) + 16.0 <= room)
}

const NAME_TEXT_KEY: &str = "starbase_header_name_text";
/// The open name box: missing before all of its name was selected, `false` once it is, `true` from the first move or
/// letter in it.
const NAME_PICKED_KEY: &str = "starbase_header_name_picked";
/// The open box while a window lies over it: it gets the keyboard back the moment that is gone.
const NAME_UNDER_KEY: &str = "starbase_header_name_under";
/// The name as the open box began.
const NAME_FROM_KEY: &str = "starbase_header_name_from";

/// The file name in the header, shared by every app so the name's text starts at the same x
/// everywhere: shown, it is a plain click-to-rename label (no button padding); renaming, a text
/// box that keeps the keyboard until Enter, Escape or a click elsewhere (the page must not get
/// the letters: Docs' page took them while its box only asked for focus once). `draft` is the
/// open rename (`Some` = renaming; the app may set it to start one, e.g. from a menu). Returns
/// the new name when a rename is confirmed and differs from `name`. Under a window (`ui::is_covered`) it reads
/// nothing: what was typed so far is there again when the window has gone.
pub fn name_box(ui: &mut Ui, name: &str, draft: &mut Option<String>, room: f32, may_rename: bool, colour: Color32) -> Option<String> {
    let Some(text) = draft.as_mut() else {
        let shown = fit_name(ui, name, room);
        let label = egui::Label::new(RichText::new(shown).font(font(ui.ctx(), NAME_TEXT)).color(colour)).selectable(false);
        let r = ui.add(if may_rename { label.sense(Sense::click()) } else { label }).on_hover_text(name);
        // A label's text starts at its left edge.
        ui.ctx().data_mut(|d| d.insert_temp(egui::Id::unique(NAME_TEXT_KEY), r.rect));
        if may_rename && r.clicked() {
            *draft = Some(name.to_string());
        }
        ui.data_mut(|d| {
            d.remove_temp::<bool>(egui::Id::unique(NAME_PICKED_KEY));
            d.remove_temp::<String>(egui::Id::unique(NAME_FROM_KEY));
            d.remove_temp::<Option<egui::Id>>(egui::Id::unique(NAME_UNDER_KEY));
        });
        return None;
    };
    // The file can get its real name under the open box (it was still opening, or somebody renamed it): a box in which
    // nobody typed anything must not put the old one back.
    let from = ui.data_mut(|d| d.get_temp_mut_or_insert_with(egui::Id::unique(NAME_FROM_KEY), || text.clone()).clone());
    let covered = crate::ui::is_covered(ui);
    // Before the box is drawn: a letter typed in this very frame is for the name.
    if !covered && let Some(id) = ui.data_mut(|d| d.remove_temp::<Option<egui::Id>>(egui::Id::unique(NAME_UNDER_KEY))).flatten() {
        ui.memory_mut(|m| m.request_focus(id));
    }
    // The box hugs the name (it grows as you type): 6 px margins, a 2 px accent outline.
    let font = font(ui.ctx(), NAME_TEXT);
    let width = (text_width(ui, text, NAME_TEXT) + 18.0).clamp(40.0, room.max(40.0));
    let r = ui
        .scope(|ui| {
            let v = ui.visuals_mut();
            let accent = v.selection.bg_fill;
            // egui gives the selected letters the colour of the outline, which it draws too: the letters get a colour
            // that reads on the selection, and the outline is drawn below.
            let picked = if v.dark_mode { crate::deep_space::DARK } else { crate::deep_space::LIGHT };
            v.selection.bg_fill = crate::ui::rgb(picked.sel);
            v.selection.stroke = Stroke::new(0.0, crate::ui::rgb(picked.sel_text));
            for w in [&mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active] {
                w.bg_stroke = Stroke::new(2.0, accent);
                w.corner_radius = egui::CornerRadius::same(4);
            }
            let r = ui.add(egui::TextEdit::singleline(text).font(font).text_color(colour).margin(vec2(6.0, 0.0)).desired_width(width));
            ui.painter().rect_stroke(r.rect, 4.0, Stroke::new(2.0, accent), egui::StrokeKind::Inside);
            r
        })
        .inner;
    ui.ctx().data_mut(|d| d.insert_temp(egui::Id::unique(NAME_TEXT_KEY), r.rect.shrink2(vec2(6.0, 0.0))));
    // It ends on Enter, Tab, Escape or a click elsewhere, never because something else asked
    // for the keyboard (Docs' page does after a click): then it takes the keyboard straight back,
    // or the letters would land in the page.
    // A press anywhere outside the box ends it too, even when the page grabs the keyboard in the
    // same frame (then the box never sees `lost_focus` together with the press).
    // Not a press on a message that came by itself, nor on a special character, which goes into the name.
    let pressed = !covered
        && ui.input(|i| i.pointer.any_pressed())
        && !crate::ui::message_bar::on_notice_bar(ui.ctx())
        && !crate::ui::character_picker::beside_search(ui.ctx());
    let pressed_elsewhere = pressed && ui.input(|i| i.pointer.interact_pos().is_some_and(|p| !r.rect.contains(p)));
    let ended = (!covered && r.lost_focus() && (pressed || ui.input(|i| i.key_pressed(egui::Key::Enter) || i.key_pressed(egui::Key::Tab))))
        || pressed_elsewhere;
    // So `ui::keep_keys`, which leaves the keyboard to another box, is not for this one.
    let asked = !r.has_focus() && !ended && !covered;
    if asked {
        r.request_focus();
    }
    if covered {
        ui.data_mut(|d| d.insert_temp(egui::Id::unique(NAME_UNDER_KEY), Some(r.id)));
        // Nothing says when the window above closes.
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(250));
    }
    if r.has_focus() {
        ui.memory_mut(|m| {
            m.set_focus_lock_filter(r.id, egui::EventFilter { tab: true, horizontal_arrows: true, vertical_arrows: true, escape: true })
        });
    }
    // The whole name starts selected, so typing replaces it. It stays so, also when the page or the closing menu search
    // took the keyboard for a moment, until somebody moves in the name or types: from then on it is never selected again.
    let picked = egui::Id::unique(NAME_PICKED_KEY);
    let mut state = egui::TextEdit::load_state(ui.ctx(), r.id).unwrap_or_default();
    let all = egui::text_selection::CCursorRange::two(egui::text::CCursor::new(0), egui::text::CCursor::new(text.chars().count()));
    let was_all = ui.data(|d| d.get_temp::<bool>(picked));
    let moved = was_all == Some(false) && r.has_focus() && !r.gained_focus() && !asked && state.cursor.char_range() != Some(all);
    if text.as_str() != name || moved {
        ui.data_mut(|d| d.insert_temp(picked, true));
    } else if was_all != Some(true) {
        state.cursor.set_char_range(Some(all));
        state.store(ui.ctx(), r.id);
        ui.data_mut(|d| d.insert_temp(picked, false));
    }
    let cancel = !covered && ui.input(|i| i.key_pressed(egui::Key::Escape));
    if ended || cancel {
        // The Enter that confirms the name is used up here, or the page/grid would read it too.
        ui.input_mut(|i| i.events.retain(|e| !matches!(e, egui::Event::Key { key: egui::Key::Enter, .. })));
        let new = text.trim().to_string();
        *draft = None;
        ui.data_mut(|d| {
            d.remove_temp::<bool>(picked);
            d.remove_temp::<String>(egui::Id::unique(NAME_FROM_KEY));
        });
        if !cancel && !new.is_empty() && new != name && new != from.trim() {
            return Some(new);
        }
    }
    None
}

/// Whether the header's rename box is open (the app's page must not take the keyboard then).
pub fn renaming(draft: &Option<String>) -> bool {
    draft.is_some()
}

/// What a person sees of Share in a header, after hovering away and clicking it (for each app's
/// tests of the one Share rule, `share_rule`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ShareProbe {
    /// The Share button is on the bar at all.
    pub shown: bool,
    /// A click opened the Share dialog.
    pub opened: bool,
    /// The note shows after the click with the pointer gone (touch has no hover).
    pub note: bool,
}

/// Draws a header with `share` in headless egui frames, clicks Share, then moves the pointer away.
/// The apps' tests feed in their own Share state (from the signed-in person's role).
#[doc(hidden)]
pub fn probe_share(share: Option<Share>) -> ShareProbe {
    let ctx = egui::Context::default();
    let frame = |events: Vec<egui::Event>| {
        let mut got = Out::default();
        let input = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1280.0, 800.0))), events, ..Default::default() };
        let mut f = ctx.run_ui(input, |ui| {
            egui::Panel::top("probe").exact_size(HEIGHT).show(ui, |ui| {
                let info = Info::new(Kind::Saved);
                let bar = Bar {
                    save: &info,
                    dark: false,
                    page: Color32::WHITE,
                    comments: None,
                    share,
                    search: false,
                    app: "sheets",
                    me: None,
                    place: None,
                };
                got = two_line(ui, &Look::LIGHT, &bar, &["File"], &mut |ui, part| match part {
                    Part::Menu(_) => Some(ui.label("File")),
                    _ => None,
                });
            });
        });
        f.textures_delta.clear();
        got
    };
    let first = frame(Vec::new());
    let Some(at) = first.targets.iter().find(|t| t.0 == "bar:share").map(|t| t.1.center()) else {
        return ShareProbe { shown: false, opened: false, note: false };
    };
    let button = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
    frame(vec![egui::Event::PointerMoved(at), button(true)]);
    let click = frame(vec![button(false)]);
    let gone = frame(vec![egui::Event::PointerGone]);
    ShareProbe { shown: true, opened: click.share, note: gone.share_note }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The chip is drawn from the facts: every state's words, on the clock of the server's last save, and
    /// Retry only with a failed save that can be sent.
    #[test]
    fn the_chip_shows_the_facts_and_retry_only_where_it_helps() {
        let ctx = egui::Context::default();
        let now = 1_797_000_000;
        set_clock(&ctx, Clock { now, offset_min: Some(0) });
        let draw = |info: &Info| {
            let mut got = Out::default();
            let input = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1280.0, 800.0))), ..Default::default() };
            let mut f = ctx.run_ui(input, |ui| {
                let bar = Bar {
                    save: info,
                    dark: false,
                    page: Color32::WHITE,
                    comments: None,
                    share: None,
                    search: false,
                    app: "sheets",
                    me: None,
                    place: None,
                };
                got = two_line(ui, &Look::LIGHT, &bar, &["File"], &mut |ui, part| match part {
                    Part::Menu(_) => Some(ui.label("File")),
                    _ => None,
                });
            });
            f.textures_delta.clear();
            got
        };
        for kind in Kind::ALL {
            let info = Info { retry: true, last: saved::LastSave::new(now - 300, saved::By::You), ..Info::new(kind) };
            let got = draw(&info);
            assert_eq!(got.chip, saved::chip(&info, now, 0), "{kind:?}");
            assert_eq!(got.targets.iter().any(|t| t.0 == "bar:retry"), kind == Kind::Problem, "{kind:?}");
        }
        let old = Info { last: saved::LastSave::new(now - 300, saved::By::You), ..Info::new(Kind::Saved) };
        assert_eq!(draw(&old).chip, "Saved 5 min ago", "the first frame counts from the save, not from opening");
        assert!(!draw(&Info::new(Kind::Problem)).targets.iter().any(|t| t.0 == "bar:retry"), "nothing to send: no Retry");
    }

    /// Runs the header in a headless egui frame `w` wide with a long name and 8 menus.
    fn run(w: f32, share: Option<Share>) -> Out {
        run_app(w, share, "sheets", false)
    }

    fn run_app(w: f32, share: Option<Share>, app: &'static str, dark: bool) -> Out {
        run_app_in(&egui::Context::default(), w, share, app, dark, Vec::new())
    }

    /// [`run`] on a given context with input events (for clicks).
    fn run_in(ctx: &egui::Context, w: f32, share: Option<Share>, events: Vec<egui::Event>) -> Out {
        run_app_in(ctx, w, share, "sheets", false, events)
    }

    fn run_app_in(ctx: &egui::Context, w: f32, share: Option<Share>, app: &'static str, dark: bool, events: Vec<egui::Event>) -> Out {
        run_full(ctx, w, share, app, dark, events, None, 150, app == "slides").0
    }

    /// Every piece of text painted in a frame, found in its shapes.
    fn texts(shapes: &[egui::epaint::ClippedShape]) -> Vec<String> {
        fn walk(s: &egui::epaint::Shape, into: &mut Vec<String>) {
            match s {
                egui::epaint::Shape::Text(t) => into.push(t.galley.text().to_string()),
                egui::epaint::Shape::Vec(v) => v.iter().for_each(|s| walk(s, into)),
                _ => {}
            }
        }
        let mut out = Vec::new();
        shapes.iter().for_each(|c| walk(&c.shape, &mut out));
        out
    }

    /// The header with an optional folder icon, a name of `name_len` letters, and with or without a
    /// Slideshow button as the app's [`Part::BeforeShare`]; also returns the text painted in the
    /// frame (tooltips included).
    #[allow(clippy::too_many_arguments)]
    fn run_full(
        ctx: &egui::Context,
        w: f32,
        share: Option<Share>,
        app: &'static str,
        dark: bool,
        events: Vec<egui::Event>,
        place: Option<&Place>,
        name_len: usize,
        slideshow: bool,
    ) -> (Out, Vec<String>) {
        let mut got = Out::default();
        let titles = ["File", "Edit", "View", "Insert", "Format", "Data", "Tools", "Help"];
        let name = "A".repeat(name_len);
        let input = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(w, 800.0))), events, ..Default::default() };
        let mut frame = ctx.run_ui(input, |ui| {
            egui::Panel::top("h").exact_size(HEIGHT).show(ui, |ui| {
                let info = Info::new(Kind::Saved);
                let me = crate::account::Me { name: "Ada", username: "ada", colour: "#3366cc", ..Default::default() };
                let bar = Bar {
                    save: &info,
                    dark,
                    page: Color32::WHITE,
                    comments: Some(false),
                    share,
                    search: true,
                    app,
                    me: Some(me),
                    place: place.map(|p| Place { crumbs: p.crumbs, text: p.text, can_move: p.can_move }),
                };
                let look = if dark { Look::DARK } else { Look::LIGHT };
                got = two_line(ui, &look, &bar, &titles, &mut |ui, part| match part {
                    Part::Name(room) => {
                        let shown = fit_name(ui, &name, room);
                        ui.label(RichText::new(shown).font(font(ui.ctx(), NAME_TEXT)));
                        None
                    }
                    Part::Menu(i) => Some(menu_title(ui, &look, titles[i], None, |ui| {
                        ui.label("x");
                    })),
                    Part::MoreGroup(_) => None,
                    Part::BeforeShare if slideshow => {
                        ui.add_space(topbar::GAP);
                        Some(ui.add(crate::ui::plain_button(&look, "\u{25b6} Slideshow").min_size(vec2(0.0, SHARE_H)).exact_height(SHARE_H)))
                    }
                    Part::BeforeShare | Part::Extras => None,
                });
            });
        });
        frame.textures_delta.clear();
        (got, texts(&frame.shapes))
    }

    /// Card 129: Slideshow (Slides' own part) sits just left of Share, as tall as Share, with
    /// Share and the picture still at the right edge.
    #[test]
    fn before_share_part_sits_left_of_share() {
        for (w, dark) in [(1280.0, false), (960.0, true), (640.0, false)] {
            let out = run_app_in(&egui::Context::default(), w, Some(Share { enabled: true, shared_with: None }), "slides", dark, vec![]);
            let (before, share) = (rect(&out, "header:before_share"), rect(&out, "bar:share"));
            assert!(before.width() > 30.0, "Slideshow drew at {w}");
            assert!(before.max.x <= share.min.x + 0.5 && share.min.x - before.max.x < 16.0, "Slideshow just left of Share at {w}");
            assert!(
                (before.height() - share.height()).abs() <= 1.0,
                "same height as Share at {w}: Slideshow {} vs Share {}",
                before.height(),
                share.height()
            );
        }
    }

    fn rect(out: &Out, name: &str) -> Rect {
        out.targets.iter().find(|t| t.0 == name).unwrap_or_else(|| panic!("no {name}")).1
    }

    #[test]
    fn long_names_never_push_share_or_the_account_off_screen() {
        for w in [1280.0, 960.0, 640.0] {
            let out = run(w, Some(Share { enabled: true, shared_with: None }));
            for name in ["bar:share", "bar:account", "bar:save", "bar:search"] {
                let r = rect(&out, name);
                assert!(r.max.x <= w + 0.5 && r.min.x >= 0.0, "{w}: {name} {r:?}");
            }
            // The name, chip and menus all end before the gap.
            let right = rect(&out, "header:right");
            for name in ["header:name", "bar:save"] {
                assert!(rect(&out, name).max.x <= right.min.x - out.gap + 0.5, "{w}: {name}");
            }
            // The menus sit under the name, left-aligned with it.
            let file = rect(&out, "menu:File");
            assert!(file.min.y > rect(&out, "header:name").min.y, "{w}: menus under the name");
            assert!(out.menus_shown >= 1, "{w}");
        }
    }

    /// James 2026-11-30: a greyed Share (viewer, commenter, failed item) shows the note on hover
    /// and stays showing after a click or tap (touch has no hover); it never opens the dialog.
    #[test]
    fn greyed_share_shows_the_note_on_click_and_never_opens() {
        let ctx = egui::Context::default();
        let greyed = Some(Share { enabled: false, shared_with: None });
        let first = run_in(&ctx, 1280.0, greyed, Vec::new());
        assert!(!first.share_note, "no note before any pointer");
        let at = rect(&first, "bar:share").center();
        let button = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
        let hover = run_in(&ctx, 1280.0, greyed, vec![egui::Event::PointerMoved(at)]);
        assert!(hover.share_note, "note on hover");
        run_in(&ctx, 1280.0, greyed, vec![button(true)]);
        let click = run_in(&ctx, 1280.0, greyed, vec![button(false)]);
        assert!(!click.share, "a greyed Share never opens the dialog");
        let gone = run_in(&ctx, 1280.0, greyed, vec![egui::Event::PointerGone]);
        assert!(gone.share_note, "the note stays after a tap, with no hover");
        assert!(gone.targets.iter().any(|t| t.0 == "share:note"));
        // Enabled (editor, owner): opens, no note.
        let ctx = egui::Context::default();
        let on = Some(Share { enabled: true, shared_with: None });
        run_in(&ctx, 1280.0, on, Vec::new());
        run_in(&ctx, 1280.0, on, vec![egui::Event::PointerMoved(at), button(true)]);
        let click = run_in(&ctx, 1280.0, on, vec![button(false)]);
        assert!(click.share && !click.share_note);
    }

    #[test]
    fn probe_sees_greyed_and_enabled_share() {
        let p = probe_share(Some(Share { enabled: false, shared_with: None }));
        assert_eq!(p, ShareProbe { shown: true, opened: false, note: true });
        let p = probe_share(Some(Share { enabled: true, shared_with: None }));
        assert_eq!(p, ShareProbe { shown: true, opened: true, note: false });
        assert!(!probe_share(None).shown);
    }

    #[test]
    fn desktop_files_get_no_share() {
        let out = run(1280.0, None);
        assert!(out.targets.iter().all(|t| t.0 != "bar:share"));
    }

    /// Card "One shared app header": Sheets, Docs and Slides given the same data put every shared
    /// piece (logo, name, chip, search, Share, account) in the same place at the same size, at
    /// 1280 and 640 px, light and dark.
    #[test]
    fn header_font_ignores_the_apps_proportional_font() {
        let ctx = egui::Context::default();
        let width = |ctx: &egui::Context| {
            let mut w = 0.0;
            for _ in 0..3 {
                let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
                    w = ui.painter().layout_no_wrap("Untitled document".into(), font(ui.ctx(), NAME_TEXT), Color32::WHITE).size().x;
                });
                out.textures_delta.clear();
            }
            w
        };
        let before = width(&ctx);
        // An app installs a different Proportional face (the way Docs installs Inter) and drops our family.
        let mut fonts = egui::FontDefinitions::default();
        fonts.font_data.insert("wide".into(), std::sync::Arc::new(egui::FontData::from_static(FACE)));
        fonts.families.insert(egui::FontFamily::Proportional, vec!["wide".into()]);
        ctx.set_fonts(fonts);
        let after = width(&ctx);
        assert!(before > 50.0 && (before - after).abs() < 0.01, "header text width {before} -> {after}");
    }

    /// Card 216: the shared bar records the logo, search box and account picture for the test
    /// hooks' `bar_boxes` (what testing/topbar-align.py compares across apps), and they are the
    /// same boxes the header reports as targets.
    #[test]
    fn bar_boxes_match_the_header_targets() {
        let ctx = egui::Context::default();
        let out = run_app_in(&ctx, 1440.0, None, "docs", true, Vec::new());
        let boxes = topbar::bar_boxes(&ctx);
        for (part, target) in [("logo", "bar:logo"), ("search", "bar:search"), ("avatar", "bar:account")] {
            let r = rect(&out, target);
            let b = boxes.iter().find(|b| b.0 == part).unwrap_or_else(|| panic!("no bar box {part}: {boxes:?}")).1;
            assert_eq!(b, [r.min.x, r.min.y, r.width(), r.height()], "{part}");
        }
        assert_eq!(boxes.len(), topbar::BAR_PARTS.len(), "{boxes:?}");
        // A part the app stopped drawing drops out two passes later (no stale box from an old page).
        for _ in 0..2 {
            ctx.run_ui(egui::RawInput::default(), |_| {}).textures_delta.clear();
        }
        assert!(topbar::bar_boxes(&ctx).is_empty());
    }

    /// Card 219: the shared frame + header put the logo and the account picture exactly where
    /// Drive's top bar puts them (Drive's panel is [`HEIGHT`] tall with [`SIDE`] px either side,
    /// both centred on it), at a wide and a narrow window.
    #[test]
    fn editors_bar_lines_up_with_drive() {
        for w in [1440.0, 900.0] {
            let root = Rect::from_min_size(Pos2::ZERO, vec2(w, 800.0));
            let got = reference(w, root, Some(Share { enabled: true, shared_with: None }), true, None);
            let find = |n: &str| got.iter().find(|t| t.0 == n).unwrap_or_else(|| panic!("no {n}: {got:?}")).1;
            let side = f32::from(SIDE);
            let logo = find("bar:logo");
            assert_eq!([logo.min.x, logo.min.y], [side, (HEIGHT - topbar::LOGO) / 2.0], "logo at {w}");
            let me = find("bar:account");
            assert_eq!([me.max.x, me.min.y], [w - side, (HEIGHT - topbar::ACCOUNT) / 2.0], "account picture at {w}");
        }
    }

    #[test]
    fn every_app_gets_the_same_header() {
        let shared = ["bar:logo", "header:name", "bar:save", "bar:search", "bar:share", "bar:account", "header:left", "header:right"];
        for w in [1280.0, 640.0] {
            for dark in [false, true] {
                let share = Some(Share { enabled: true, shared_with: Some(2) });
                let base = run_app(w, share, "sheets", dark);
                // Slides adds its own Slideshow button left of Share (card 129): it is compared
                // with the same shared header carrying that button; every other piece must match.
                let with_part = run_full(&egui::Context::default(), w, share, "sheets", dark, Vec::new(), None, 150, true).0;
                for app in ["docs", "slides"] {
                    let other = run_app(w, share, app, dark);
                    let base = if app == "slides" { &with_part } else { &base };
                    for name in shared {
                        assert_eq!(rect(base, name), rect(&other, name), "{app} {w} dark={dark}: {name}");
                    }
                }
                // The button only takes room from the name and search: logo, Share and the
                // picture stay put.
                for name in ["bar:logo", "bar:share", "bar:account"] {
                    assert_eq!(rect(&base, name), rect(&with_part, name), "slideshow moved {name} at {w}");
                }
                assert!(rect(&with_part, "bar:search").max.x < rect(&with_part, "header:before_share").min.x, "search left of Slideshow at {w}");
                let acc = rect(&base, "bar:account");
                assert_eq!(acc.size(), vec2(crate::account::SIZE, crate::account::SIZE), "{w}");
                assert!((acc.max.x - w).abs() < 40.0, "{w}: account is rightmost {acc:?}");
                assert!(rect(&base, "bar:logo").min.x < 20.0, "{w}: logo far left");
            }
        }
    }
    /// The name box asks for the keyboard all the time, but not from a window above it.
    #[test]
    fn the_name_box_leaves_the_keyboard_to_a_window_on_top() {
        for page in [false, true] {
            let ctx = egui::Context::default();
            let (mut draft, mut above, mut asked) = (Some("Report".to_string()), String::new(), false);
            for i in 0..9 {
                let events = if i > 6 { vec![egui::Event::Text("x".into())] } else { Vec::new() };
                let input = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(800.0, 400.0))), events, ..Default::default() };
                let mut out = ctx.run_ui(input, |ui| {
                    crate::ui::cover_page(ui.ctx(), page && i > 2);
                    name_box(ui, "Report", &mut draft, 300.0, true, Color32::BLACK);
                    if i > 2 {
                        egui::Modal::new(egui::Id::unique("above")).show(ui.ctx(), |ui| {
                            let r = ui.text_edit_singleline(&mut above);
                            if !std::mem::replace(&mut asked, true) {
                                r.request_focus();
                            }
                        });
                    }
                });
                out.textures_delta.clear();
            }
            assert_eq!((draft.as_deref(), above.as_str()), (Some("Report"), "xx"), "page {page}");
        }
    }

    /// Card 648: what is done in a window above it neither renames the file nor throws away what was typed, and the
    /// first letter after it goes on in the name.
    #[test]
    fn a_name_half_typed_waits_under_a_window() {
        let ctx = egui::Context::default();
        let (mut draft, mut renamed) = (Some("Report".to_string()), None);
        let key = |key| egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: Default::default() };
        let at = Pos2::new(400.0, 300.0);
        let press = egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed: true, modifiers: Default::default() };
        let mut frame = |events: Vec<egui::Event>, above: bool| {
            let input = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(800.0, 400.0))), events, ..Default::default() };
            let mut out = ctx.run_ui(input, |ui| {
                renamed = name_box(ui, "Report", &mut draft, 300.0, true, Color32::BLACK).or(renamed.take());
                if above {
                    if let Some(id) = ui.ctx().memory(|m| m.focused()) {
                        ui.ctx().memory_mut(|m| m.surrender_focus(id));
                    }
                    egui::Modal::new(egui::Id::unique("above")).show(ui.ctx(), |ui| ui.label("above"));
                }
            });
            out.textures_delta.clear();
            (draft.clone(), renamed.clone())
        };
        let half = (Some("Bud".to_string()), None);
        for events in [vec![], vec![], vec![], vec![egui::Event::Text("Bud".into())]] {
            frame(events, false);
        }
        for _ in 0..3 {
            frame(vec![], true);
        }
        for events in [vec![egui::Event::PointerMoved(at), press], vec![key(egui::Key::Enter)], vec![key(egui::Key::Escape)]] {
            assert_eq!(frame(events.clone(), true), half, "{events:?}");
        }
        frame(vec![], false);
        assert_eq!(frame(vec![egui::Event::Text("get".into())], false).0.as_deref(), Some("Budget"));
        frame(vec![key(egui::Key::Enter)], false);
        assert_eq!(frame(vec![], false), (None, Some("Budget".into())), "control: now the keys are its own");
    }

    /// Card "shared header" (real input on #383): while the name box is open it owns the
    /// keyboard. A page that asks for the keyboard back (Docs' canvas after a click) does not get
    /// the letters; they go into the name, and Enter renames.
    #[test]
    fn the_name_box_keeps_the_keyboard_from_the_page() {
        let ctx = egui::Context::default();
        let mut draft = Some("Report".to_string());
        let mut page = String::new();
        let mut renamed = None;
        let frame = |events: Vec<egui::Event>, page_asks: bool, draft: &mut Option<String>, page: &mut String| {
            let input = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(800.0, 400.0))), events, ..Default::default() };
            let mut got = None;
            let mut out = ctx.run_ui(input, |ui| {
                got = name_box(ui, "Report", draft, 300.0, true, Color32::BLACK);
                let r = ui.add(egui::TextEdit::multiline(page));
                if page_asks && !r.has_focus() {
                    r.request_focus();
                }
            });
            out.textures_delta.clear();
            got
        };
        // The box takes the keyboard, then the page asks for it back (as Docs' canvas does).
        for asks in [false, false, true, true, false, false] {
            frame(Vec::new(), asks, &mut draft, &mut page);
        }
        assert!(draft.is_some(), "the page asking for the keyboard does not close the box");
        for c in ["N", "e", "w"] {
            frame(vec![egui::Event::Text(c.into())], false, &mut draft, &mut page);
        }
        assert_eq!(page, "", "nothing typed reached the page");
        assert_eq!(draft.as_deref(), Some("New"), "typing replaced the selected name");
        let enter = egui::Event::Key { key: egui::Key::Enter, physical_key: None, pressed: true, repeat: false, modifiers: Default::default() };
        for _ in 0..2 {
            if let Some(n) = frame(vec![enter.clone()], false, &mut draft, &mut page) {
                renamed = Some(n);
            }
        }
        assert_eq!(renamed.as_deref(), Some("New"));
        assert!(draft.is_none(), "Enter closes the box");
    }

    /// The name is selected as its box opens: its letters had the colour of the selection behind them.
    #[test]
    fn the_selected_name_can_be_read() {
        for dark in [false, true] {
            let ctx = egui::Context::default();
            ctx.set_visuals(if dark { egui::Visuals::dark() } else { egui::Visuals::light() });
            let mut draft = Some("Report".to_string());
            let mut seen = Vec::new();
            for _ in 0..4 {
                let input = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(800.0, 400.0))), ..Default::default() };
                let mut out = ctx.run_ui(input, |ui| {
                    name_box(ui, "Report", &mut draft, 300.0, true, Color32::BLACK);
                });
                out.textures_delta.clear();
                seen = out
                    .shapes
                    .iter()
                    .filter_map(|c| if let egui::Shape::Text(t) = &c.shape { Some(t.galley.clone()) } else { None })
                    .flat_map(|g| g.rows.iter().flat_map(|r| r.row.visuals.mesh.vertices.iter().map(|v| v.color)).collect::<Vec<_>>())
                    .collect();
                seen.sort_by_key(|c| c.to_array());
                seen.dedup();
            }
            let hex = |c: &Color32| (u32::from(c.r()) << 16) | (u32::from(c.g()) << 8) | u32::from(c.b());
            assert_eq!(seen.len(), 2, "the selection and the letters on it, dark: {dark}: {seen:?}");
            assert!(crate::contrast(hex(&seen[0]), hex(&seen[1])) >= 4.5, "dark: {dark}: {seen:?}");
        }
    }

    /// Card 639: version history covers the box for a while. The name is picked as the box opens, not again when the
    /// keyboard comes back: typing goes on at the caret, also in a name that is still as it was.
    #[test]
    fn the_name_is_picked_once_for_each_opening() {
        let ctx = egui::Context::default();
        let mut draft = Some("Report".to_string());
        let key = |key| egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: Default::default() };
        let text = |t: &str| egui::Event::Text(t.into());
        let frame = |events: Vec<egui::Event>, covered: bool, draft: &mut Option<String>| {
            let input = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(800.0, 400.0))), events, ..Default::default() };
            let mut out = ctx.run_ui(input, |ui| {
                if !covered {
                    name_box(ui, "Report", draft, 300.0, true, Color32::BLACK);
                }
            });
            out.textures_delta.clear();
        };
        for _ in 0..3 {
            frame(vec![], false, &mut draft);
        }
        frame(vec![key(egui::Key::End)], false, &mut draft);
        for _ in 0..3 {
            frame(vec![], true, &mut draft);
        }
        for _ in 0..3 {
            frame(vec![], false, &mut draft);
        }
        frame(vec![text("s")], false, &mut draft);
        assert_eq!(draft.as_deref(), Some("Reports"), "added at the caret");
        frame(vec![key(egui::Key::Escape)], false, &mut draft);
        assert_eq!(draft, None);
        draft = Some("Report".to_string());
        for _ in 0..3 {
            frame(vec![], false, &mut draft);
        }
        frame(vec![text("s")], false, &mut draft);
        assert_eq!(draft.as_deref(), Some("s"), "the next opening picks all of it again");
    }

    /// Card 639, all three apps: the box opened over the stand-in of a file still coming. Untouched, it renames nothing;
    /// a name that was typed counts.
    #[test]
    fn a_name_nobody_typed_never_replaces_the_files_own() {
        for (typed, want) in [(None, None), (Some("Trips"), Some("Trips"))] {
            let ctx = egui::Context::default();
            let mut draft = Some("Untitled".to_string());
            let mut renamed = None;
            let mut frame = |events: Vec<egui::Event>, name: &str| {
                let input = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(800.0, 400.0))), events, ..Default::default() };
                let mut out = ctx.run_ui(input, |ui| {
                    if let Some(new) = name_box(ui, name, &mut draft, 300.0, true, Color32::BLACK) {
                        renamed = Some(new);
                    }
                });
                out.textures_delta.clear();
            };
            for _ in 0..3 {
                frame(vec![], "Untitled");
            }
            if let Some(t) = typed {
                frame(vec![egui::Event::Text(t.into())], "Untitled");
            }
            for _ in 0..2 {
                frame(vec![], "Budget");
            }
            let enter = egui::Event::Key { key: egui::Key::Enter, physical_key: None, pressed: true, repeat: false, modifiers: Default::default() };
            frame(vec![enter], "Budget");
            frame(vec![], "Budget");
            assert_eq!(renamed.as_deref(), want, "typed: {typed:?}");
            assert_eq!(draft, None);
        }
    }

    /// Card 284: a press on the page (which grabs the keyboard in the same frame) saves the new
    /// name and closes the box.
    #[test]
    fn clicking_the_page_saves_the_name() {
        let ctx = egui::Context::default();
        let mut draft = Some("Report".to_string());
        let mut page = String::new();
        let mut renamed = None;
        let frame = |events: Vec<egui::Event>, page_asks: bool, draft: &mut Option<String>, page: &mut String| {
            let input = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(800.0, 400.0))), events, ..Default::default() };
            let mut got = None;
            let mut out = ctx.run_ui(input, |ui| {
                got = name_box(ui, "Report", draft, 300.0, true, Color32::BLACK);
                let r = ui.add(egui::TextEdit::multiline(page));
                if page_asks {
                    r.request_focus();
                }
            });
            out.textures_delta.clear();
            got
        };
        for _ in 0..3 {
            frame(Vec::new(), false, &mut draft, &mut page);
        }
        for c in ["N", "e", "w"] {
            frame(vec![egui::Event::Text(c.into())], false, &mut draft, &mut page);
        }
        let at = Pos2::new(400.0, 300.0);
        let press = egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed: true, modifiers: Default::default() };
        for evs in [vec![egui::Event::PointerMoved(at), press], vec![], vec![]] {
            if let Some(n) = frame(evs, true, &mut draft, &mut page) {
                renamed = Some(n);
            }
        }
        assert_eq!(renamed.as_deref(), Some("New"), "the click saved the name");
        assert!(draft.is_none(), "the click closed the box");
    }

    /// The shown name is a plain label: its text starts at the name's left edge in every app.
    #[test]
    fn the_name_text_starts_where_the_name_does() {
        let t = reference(1280.0, Rect::from_min_size(Pos2::ZERO, vec2(1280.0, 800.0)), None, false, None);
        let get = |n: &str| t.iter().find(|x| x.0 == n).map(|x| x.1).expect(n);
        assert!((get("header:name_text").min.x - get("header:name").min.x).abs() < 0.5);
    }

    fn garden() -> (Vec<(String, Option<String>)>, &'static str) {
        let crumbs = vec![
            ("My files".to_string(), Some(String::new())),
            ("Work".to_string(), Some("Work".into())),
            ("2026".to_string(), Some("Work/2026".into())),
        ];
        (crumbs, "My files \u{203a} Work \u{203a} 2026")
    }

    /// Card 310 slice 2 (a): the folder icon sits between the name and the save chip.
    #[test]
    fn folder_icon_sits_between_the_name_and_the_chip() {
        let (crumbs, text) = garden();
        let place = Place { crumbs: &crumbs, text, can_move: true };
        for w in [1280.0, 960.0, 640.0] {
            let (out, _) = run_full(&egui::Context::default(), w, None, "sheets", false, Vec::new(), Some(&place), 16, false);
            let (name, icon, chip) = (rect(&out, "header:name"), rect(&out, "bar:place"), rect(&out, "bar:save"));
            assert!(name.max.x <= icon.min.x + 0.5 && icon.max.x <= chip.min.x + 0.5, "{w}: {name:?} {icon:?} {chip:?}");
            assert!((icon.center().y - chip.center().y).abs() < 1.0, "{w}: same line as the chip");
        }
    }

    /// (b): a 150-letter name still leaves the icon, chip and Share on screen.
    #[test]
    fn a_long_name_still_leaves_the_icon_chip_and_share() {
        let (crumbs, text) = garden();
        let place = Place { crumbs: &crumbs, text, can_move: true };
        for w in [1280.0, 960.0, 640.0] {
            let share = Some(Share { enabled: true, shared_with: None });
            let (out, _) = run_full(&egui::Context::default(), w, share, "sheets", false, Vec::new(), Some(&place), 150, false);
            let right = rect(&out, "header:right");
            for name in ["bar:place", "bar:save", "bar:share"] {
                let r = rect(&out, name);
                assert!(r.min.x >= 0.0 && r.max.x <= w + 0.5, "{w}: {name} {r:?}");
            }
            for name in ["header:name", "bar:place", "bar:save"] {
                assert!(rect(&out, name).max.x <= right.min.x - out.gap + 0.5, "{w}: {name} runs into Share");
            }
        }
    }

    /// Cards 129 + 310: Slideshow and the folder icon show together, left of Share, without overlap.
    #[test]
    fn slideshow_and_the_folder_icon_show_together() {
        let (crumbs, text) = garden();
        let place = Place { crumbs: &crumbs, text, can_move: true };
        for app_w in [1280.0, 960.0] {
            let share = Some(Share { enabled: true, shared_with: None });
            let (out, _) = run_full(&egui::Context::default(), app_w, share, "slides", false, Vec::new(), Some(&place), 16, true);
            let (icon, chip, before, sh) =
                (rect(&out, "bar:place"), rect(&out, "bar:save"), rect(&out, "header:before_share"), rect(&out, "bar:share"));
            assert!(before.width() > 10.0 && icon.width() > 5.0, "{app_w}: both drawn {before:?} {icon:?}");
            assert!(icon.max.x <= chip.min.x + 0.5, "{app_w}: icon left of the chip");
            assert!(
                chip.max.x <= before.min.x + 0.5 && before.max.x <= sh.min.x + 0.5,
                "{app_w}: chip, Slideshow, Share in order: {chip:?} {before:?} {sh:?}"
            );
        }
    }

    /// (c): hovering the icon shows the place, and a click is reported.
    #[test]
    fn hovering_the_icon_shows_the_place_and_a_click_is_reported() {
        let (crumbs, text) = garden();
        let place = Place { crumbs: &crumbs, text, can_move: true };
        let ctx = egui::Context::default();
        ctx.global_style_mut(|s| s.interaction.tooltip_delay = 0.0);
        let first = run_full(&ctx, 1280.0, None, "sheets", false, Vec::new(), Some(&place), 16, false).0;
        assert!(texts_of(&ctx, &place, vec![]).iter().all(|t| t != text), "no tip before the pointer arrives");
        let at = rect(&first, "bar:place").center();
        run_full(&ctx, 1280.0, None, "sheets", false, vec![egui::Event::PointerMoved(at)], Some(&place), 16, false);
        let (_, shown) = run_full(&ctx, 1280.0, None, "sheets", false, Vec::new(), Some(&place), 16, false);
        assert!(shown.iter().any(|t| t == "My files \u{203a} Work \u{203a} 2026"), "hover text missing: {shown:?}");
        let button = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
        run_full(&ctx, 1280.0, None, "sheets", false, vec![button(true)], Some(&place), 16, false);
        let (click, _) = run_full(&ctx, 1280.0, None, "sheets", false, vec![button(false)], Some(&place), 16, false);
        assert!(click.place, "a click on the folder icon is reported");
    }

    fn texts_of(ctx: &egui::Context, place: &Place, events: Vec<egui::Event>) -> Vec<String> {
        run_full(ctx, 1280.0, None, "sheets", false, events, Some(place), 16, false).1
    }

    /// (d): no place, nothing drawn, and the name keeps its old room.
    #[test]
    fn no_place_draws_nothing() {
        let (crumbs, text) = garden();
        let place = Place { crumbs: &crumbs, text, can_move: true };
        let none = run_full(&egui::Context::default(), 1280.0, None, "sheets", false, Vec::new(), None, 150, false).0;
        assert!(none.targets.iter().all(|t| t.0 != "bar:place"));
        let with = run_full(&egui::Context::default(), 1280.0, None, "sheets", false, Vec::new(), Some(&place), 150, false).0;
        assert!(none.name_room - with.name_room >= PLACE_BOX + PLACE_GAP - 0.5, "the icon takes its room from the name only");
    }
}
