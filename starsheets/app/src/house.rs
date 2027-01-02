//! The StarSheets house style: one set of sizes, colours and shapes, taken from Google Sheets,
//! that every dialog, menu, card and panel uses (docs/house-style.md explains each choice).
//! Build new UI from these helpers rather than with numbers of its own.

use egui::{Align, Color32, CornerRadius, Frame, Layout, Margin, RichText, Sense, Stroke, Ui, vec2};

use crate::theme;
use crate::theme::rgb;
use starbase_design::current as d;
use starbase_design::ui;

// The house style's step 1 pieces (house-style.md): settings_section, list, list_row, snackbar…
#[path = "house_kit.rs"]
mod kit;
pub use kit::*;

/// A premultiplied `[r, g, b, a]` from the design crate (all look values live in crates/design).
const fn premultiplied([r, g, b, a]: [u8; 4]) -> Color32 {
    Color32::from_rgba_premultiplied(r, g, b, a)
}

// ── Spacing: a 4 px scale ────────────────────────────────────────────────────────────────
pub const XS: f32 = d::space::XS;
pub const S: f32 = d::space::S;
pub const M: f32 = d::space::M;
pub const L: f32 = d::space::L;
pub const XL: f32 = d::space::XL;

// ── Type ─────────────────────────────────────────────────────────────────────────────────
/// Dialog titles.
pub const TITLE: f32 = d::text::TITLE;
/// Field labels and section headings inside dialogs and panels.
pub const LABEL: f32 = d::text::LABEL;
/// Everything else people read: menu rows, values, buttons.
pub const BODY: f32 = d::text::BODY;
/// Help text under a label.
pub const NOTE: f32 = d::text::NOTE;
/// Small capitals headings, such as STANDARD and CUSTOM in the colour menu.
pub const CAPS: f32 = d::text::CAPS;

// ── Colours (on top of theme.rs) ─────────────────────────────────────────────────────────
/// Sheets' green for the main button in a dialog, and the text of the others.
pub const GREEN: Color32 = rgb(d::house::GREEN);
/// [`GREEN`] as text or a line on a mode-aware fill: the lighter green on the dark look (the
/// dark green is 2.6:1 on the dark card).
pub fn green_ink() -> Color32 {
    if theme::photo_dark() { rgb(d::house::GREEN_ON_DARK) } else { GREEN }
}
/// Google's blue: the Share dialog's buttons and Starbase Drive's accent (as in Starbase Docs).
pub const BLUE: Color32 = rgb(d::house::BLUE);
/// The scroll bar handle (and egui's resting widget fill outside forms).
pub const SCROLL_HANDLE: Color32 = rgb(d::house::SCROLL_HANDLE);
/// Error text.
pub const ERROR: Color32 = rgb(d::house::ERROR);

// ── Shapes ───────────────────────────────────────────────────────────────────────────────
/// Dialogs, menus and cards.
pub const PANEL_RADIUS: u8 = d::radius::PANEL;
/// Text boxes, drop-downs and chips.
pub const FIELD_RADIUS: u8 = d::radius::FIELD;
/// Buttons are pills: half their 36 px height.
pub const BUTTON_RADIUS: u8 = d::radius::BUTTON;
pub const BUTTON_HEIGHT: f32 = d::size::BUTTON_HEIGHT;
pub const FIELD_HEIGHT: f32 = d::size::FIELD_HEIGHT;
/// Menu rows and list rows.
pub const ROW_HEIGHT: f32 = d::size::ROW_HEIGHT;
/// Extra width a side panel keeps for its scroll bar (10 px bar and a gap), so content never
/// shifts or is cut when the panel starts to scroll.
pub const SCROLL_ROOM: f32 = d::size::SCROLL_ROOM;
/// How tall a side panel's scrolling part may be: down to the sheet-tab bar (40 px) and the
/// panel's own padding, so a long panel scrolls instead of being cut off.
pub fn panel_scroll_height(ui: &Ui) -> f32 {
    (ui.ctx().content_rect().bottom() - 40.0 - L - ui.cursor().top()).max(120.0)
}

/// The space between a menu's edge and anything in it that isn't a row (palettes, headings).
pub const MENU_INSET: i8 = d::size::MENU_INSET;

/// The colours of the shared pieces (`starbase_design::ui`) in the house style: the app's light or
/// dark text and card colours, with `accent` (green or blue) on the main button.
pub fn look_in(accent: Color32) -> ui::Look {
    ui::Look { accent, on_accent: Color32::WHITE, ..look() }
}

/// The house style's palette for the current look (Photo Mode's dark look answers dark).
pub fn palette() -> starbase_design::deep_space::Palette {
    starbase_design::deep_space::palette(theme::photo_dark())
}

/// The shared pieces' colours with the house style's navy main colour and its red for danger.
pub fn house_look() -> ui::Look {
    let p = palette();
    ui::Look { accent: rgb(p.fill), on_accent: rgb(p.on), edge: rgb(p.outline), danger: rgb(p.error), ..look() }
}

/// [`look_in`] for menus and quiet buttons: the current theme's colours as they are.
fn look() -> ui::Look {
    ui::Look {
        text: theme::text(),
        dim: theme::text_dim(),
        card: theme::card(),
        edge: theme::edge(),
        hover: theme::menu_hover(),
        selected: theme::share(),
        ..*theme::look()
    }
}

// ---------------------------------------------------------------- menus

/// Every menu (menu bar, right-click, the New button, the avatar menu…) the Sheets way: flat
/// full-width rows, 16 px from the sides, 32 px tall, grey on hover, no corners on the rows.
/// Call first thing inside the menu's closure; `width` is the menu's width (220 plain, 320 with
/// shortcuts or icons).
pub fn menu(ui: &mut Ui, width: f32) {
    crate::input::note_menu(ui.ctx());
    ui::menu_style(ui, &look(), width);
}

/// HOUSE RULE (James, to-do 2 row 8): a list menu (sheets, drop-down choices, anything whose rows
/// are names) is only as wide as its longest row, plus the 16 px row padding each side, the icon
/// column when it has one, and a little room. Fixed widths (220 / 320) are for command menus.
pub fn fit_width<'a>(ui: &Ui, labels: impl IntoIterator<Item = &'a str>, icon_column: bool) -> f32 {
    let font = egui::FontId::proportional(BODY);
    let widest = labels.into_iter().map(|t| ui.painter().layout_no_wrap(t.to_string(), font.clone(), theme::text()).size().x).fold(0.0_f32, f32::max);
    let icon = if icon_column { 20.0 + 14.0 } else { 0.0 };
    (widest + 2.0 * f32::from(MENU_INSET) + icon + 12.0).clamp(80.0, 480.0).ceil()
}

/// A menu row: an icon (Material Symbols name, or none), the label, and a grey shortcut at the
/// right. Returns true when clicked.
pub fn menu_row(ui: &mut Ui, icon: Option<&str>, label: &str, keys: &str, enabled: bool) -> bool {
    menu_row_tip(ui, icon, label, keys, "", enabled)
}

/// [`menu_row`] with a tooltip that says what will happen (also on a greyed row; "": none).
pub fn menu_row_tip(ui: &mut Ui, icon: Option<&str>, label: &str, keys: &str, tip: &str, enabled: bool) -> bool {
    named_row(ui, icon, label, keys, tip, enabled, label)
}

/// [`menu_row`] in a menu that has two rows with the same words: `name` is this one's name for tests.
pub fn menu_row_as(ui: &mut Ui, icon: Option<&str>, label: &str, name: &str) -> bool {
    named_row(ui, icon, label, "", "", true, name)
}

fn named_row(ui: &mut Ui, icon: Option<&str>, label: &str, keys: &str, tip: &str, enabled: bool, name: &str) -> bool {
    let look = look();
    let nav = nav_before(ui, enabled);
    let r = nav_scope(ui, nav.lit, |ui| match icon.map(crate::icons::icon) {
        Some(Some(img)) => ui::menu_row(ui, &look, Some(img), label, keys, enabled),
        // A named icon that isn't in the set: keep the label in line with the other rows.
        Some(None) => ui::menu_row(ui, &look, None, &format!("       {label}"), keys, enabled),
        None => ui::menu_row(ui, &look, None, label, keys, enabled),
    });
    let r = if tip.is_empty() { r } else { r.on_hover_text(tip).on_disabled_hover_text(tip) };
    target(ui.ctx(), name, r.rect);
    nav_after(ui, &r, nav) || r.clicked()
}

/// The red last row of a menu ("Move to bin"): like [`menu_row`] in the danger colour.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub fn menu_row_danger(ui: &mut Ui, icon: Option<&str>, label: &str, keys: &str, enabled: bool) -> bool {
    let look = look();
    let img = icon.and_then(crate::icons::icon);
    let nav = nav_before(ui, enabled);
    let r = nav_scope(ui, nav.lit, |ui| ui::menu_row_danger(ui, &look, img, label, keys, enabled));
    target(ui.ctx(), label, r.rect);
    nav_after(ui, &r, nav) || r.clicked()
}

// ---------------------------------------------------------------- menu keyboard

/// One key the menu listens to.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum MenuKey {
    Up,
    Down,
    Home,
    End,
}

/// Where the highlight goes when `key` is pressed: `enabled` has one entry per row (dividers are
/// not rows), greyed rows are skipped, Up/Down wrap at the ends, Home/End jump to the first/last
/// usable row. With nothing highlighted yet, Down picks the first and Up the last.
pub fn menu_step(enabled: &[bool], sel: Option<usize>, key: MenuKey) -> Option<usize> {
    let n = enabled.len();
    let usable: Vec<usize> = (0..n).filter(|&i| enabled[i]).collect();
    if usable.is_empty() {
        return None;
    }
    let (first, last) = (usable[0], usable[usable.len() - 1]);
    Some(match (key, sel) {
        (MenuKey::Home, _) => first,
        (MenuKey::End, _) => last,
        (MenuKey::Down, None) => first,
        (MenuKey::Up, None) => last,
        (MenuKey::Down, Some(i)) => usable.iter().copied().find(|&j| j > i).unwrap_or(first),
        (MenuKey::Up, Some(i)) => usable.iter().rev().copied().find(|&j| j < i).unwrap_or(last),
    })
}

/// The keyboard highlight of the open right-click menu (kept in the egui context).
#[derive(Clone, Default)]
struct MenuNav {
    on: bool,
    pass: u64,
    sel: Option<usize>,
    /// The highlight came from the keyboard (so the mouse's own hover tint stands down).
    kbd: bool,
    /// Which rows were usable last frame, in order.
    last: Vec<bool>,
    /// Rows drawn so far this frame.
    cur: Vec<bool>,
    /// The highlight moved this frame: scroll it into view.
    moved: bool,
    /// Enter was pressed: the highlighted row fires.
    fire: bool,
}

fn nav_id() -> egui::Id {
    egui::Id::unique("house_menu_nav")
}

/// What a row learns before it draws: its place and whether it is the highlighted one.
#[derive(Clone, Copy)]
struct RowNav {
    idx: Option<usize>,
    lit: bool,
}

fn nav_before(ui: &mut Ui, enabled: bool) -> RowNav {
    let ctx = ui.ctx().clone();
    let (idx, sel) = ctx.data_mut(|d| {
        let n = d.get_temp_mut_or_default::<MenuNav>(nav_id());
        if !n.on {
            return (None, None);
        }
        n.cur.push(enabled);
        (Some(n.cur.len() - 1), n.sel)
    });
    RowNav { idx, lit: idx.is_some() && idx == sel && enabled }
}

/// Draw a row; the highlighted one gets the hover tint under it, and while the keyboard drives
/// the mouse's hover tint is switched off, so there is only ever one highlighted row.
fn nav_scope(ui: &mut Ui, lit: bool, add: impl FnOnce(&mut Ui) -> egui::Response) -> egui::Response {
    let kbd = ui.ctx().data_mut(|d| d.get_temp_mut_or_default::<MenuNav>(nav_id()).kbd);
    if lit {
        let rect = egui::Rect::from_min_size(ui.cursor().min, vec2(ui.available_width(), ui::MENU_ROW_HEIGHT));
        ui.painter().rect_filled(rect, CornerRadius::ZERO, theme::menu_hover());
    }
    if kbd {
        ui.scope(|ui| {
            let w = &mut ui.style_mut().visuals.widgets;
            w.hovered.weak_bg_fill = Color32::TRANSPARENT;
            w.active.weak_bg_fill = Color32::TRANSPARENT;
            add(ui)
        })
        .inner
    } else {
        add(ui)
    }
}

/// After a row: the mouse moving onto a row takes the highlight; the highlighted row scrolls into
/// view and, when Enter was pressed, fires (returns true; the menu closes).
fn nav_after(ui: &mut Ui, r: &egui::Response, nav: RowNav) -> bool {
    let Some(i) = nav.idx else { return false };
    let ctx = ui.ctx().clone();
    let moved_mouse = r.hovered() && ctx.input(|i| i.pointer.delta() != vec2(0.0, 0.0));
    let (scroll, fire) = ctx.data_mut(|d| {
        let n = d.get_temp_mut_or_default::<MenuNav>(nav_id());
        if moved_mouse {
            n.sel = Some(i);
            n.kbd = false;
        }
        (n.moved && nav.lit, n.fire && nav.lit)
    });
    if nav.lit {
        target(&ctx, "menu:sel", r.rect);
    }
    if scroll {
        ui.scroll_to_rect(r.rect, None);
    }
    if fire {
        ctx.data_mut(|d| d.get_temp_mut_or_default::<MenuNav>(nav_id()).fire = false);
        ui.close();
    }
    fire
}

/// Start of a menu's frame: read the keys, move the highlight. A menu that was closed a moment
/// ago starts with nothing highlighted.
fn nav_begin(ctx: &egui::Context) {
    let pass = ctx.cumulative_pass_nr();
    let keys = ctx.input_mut(|i| {
        let m = egui::Modifiers::NONE;
        let mut k = None;
        for (key, mk) in [
            (egui::Key::ArrowDown, MenuKey::Down),
            (egui::Key::ArrowUp, MenuKey::Up),
            (egui::Key::Home, MenuKey::Home),
            (egui::Key::End, MenuKey::End),
        ] {
            if i.consume_key(m, key) {
                k = Some(mk);
            }
        }
        k
    });
    let enter = ctx.input(|i| i.key_pressed(egui::Key::Enter));
    ctx.data_mut(|d| {
        let n = d.get_temp_mut_or_default::<MenuNav>(nav_id());
        if pass > n.pass + 3 {
            *n = MenuNav::default();
        }
        n.pass = pass;
        n.on = true;
        n.cur.clear();
        n.moved = false;
        n.fire = false;
        if let Some(k) = keys {
            n.sel = menu_step(&n.last, n.sel, k);
            n.kbd = true;
            n.moved = true;
        }
        if enter && n.sel.is_some_and(|i| n.last.get(i).copied().unwrap_or(false)) {
            n.fire = true;
        }
    });
    if enter && ctx.data(|d| d.get_temp::<MenuNav>(nav_id()).is_some_and(|n| n.fire)) {
        ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Enter));
    }
}

fn nav_end(ctx: &egui::Context) {
    ctx.data_mut(|d| {
        let n = d.get_temp_mut_or_default::<MenuNav>(nav_id());
        n.on = false;
        n.last = std::mem::take(&mut n.cur);
        n.fire = false;
    });
}

/// The windows of Move to bin from inside the open file (card 679).
#[cfg(any(target_arch = "wasm32", test))]
pub fn to_bin(ctx: &egui::Context, window: starbase_design::to_bin::Window) -> ui::Confirm {
    crate::input::note_modal(ctx);
    let (answer, rects) = starbase_design::to_bin::draw(ctx, &look(), window);
    for (rect, which) in rects.into_iter().zip(["cancel", "ok"]) {
        target(ctx, &format!("tobin:{which}"), rect);
    }
    answer
}

/// The shared "can't be undone" dialog: Cancel and a red `action` button. `name` names its two
/// buttons for the test hook (`<name>:cancel`, `<name>:ok`).
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub fn confirm(ctx: &egui::Context, name: &str, title: &str, line: &str, action: &str) -> ui::Confirm {
    crate::input::note_modal(ctx);
    let (answer, rects) = ui::confirm_dialog_at(ctx, &look(), name, title, line, action);
    for (rect, which) in rects.into_iter().zip(["cancel", "ok"]) {
        target(ctx, &format!("{name}:{which}"), rect);
    }
    answer
}

/// [`confirm`] with `extra` under the line (e.g. an owner-only "for everyone" checkbox), and its width.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub fn confirm_with(ctx: &egui::Context, name: &str, q: &ui::Question<'_>, extra: impl FnOnce(&mut Ui)) -> ui::Confirm {
    crate::input::note_modal(ctx);
    let (answer, rects) = ui::confirm_dialog_with(ctx, &look(), name, q, extra);
    for (rect, which) in rects.into_iter().zip(["cancel", "ok"]) {
        target(ctx, &format!("{name}:{which}"), rect);
    }
    answer
}

/// The window over the page while the server does something that can't be stopped.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub fn wait(ctx: &egui::Context, name: &str, title: &str, line: &str) {
    crate::input::note_modal(ctx);
    ui::wait_dialog_at(ctx, &look(), name, title, line, false);
}

/// Where the labelled controls were last drawn, keyed by label, with the pass that drew them.
#[derive(Clone, Default)]
pub(crate) struct Targets(pub(crate) std::collections::BTreeMap<String, (u64, egui::Rect)>, u64);

/// Remembers where a labelled control was drawn, for the test hook's `targets` (app/TESTING.md):
/// real-click tests read the spot from there instead of guessing positions.
/// Card 234: the width to fit a grid of cards to, taken BEFORE its vertical scroll area: the space
/// less the scroll bar's, whether the bar shows or not. Fitted inside the scroll area, the width
/// changes with the bar; when cards grow taller as they get wider, that brings the bar back and
/// forth and the cards jump every frame. Drive, Photos albums and People all fit with this.
pub fn grid_width(ui: &egui::Ui) -> f32 {
    (ui.available_width() - ui.spacing().scroll.allocated_width()).max(0.0)
}

pub fn target(ctx: &egui::Context, label: &str, rect: egui::Rect) {
    let pass = ctx.cumulative_pass_nr();
    ctx.data_mut(|d| {
        let t = d.get_temp_mut_or_default::<Targets>(egui::Id::NULL);
        // Card 339: keep only the last two passes (all `targets` ever reads), so the map stays bounded.
        if t.1 != pass {
            t.1 = pass;
            t.0.retain(|_, (p, _)| *p + 1 >= pass);
        }
        t.0.insert(label.to_owned(), (pass, rect));
    });
}

/// Where `label` was drawn in this pass, if it was (to give a control a second, older name).
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub fn target_rect(ctx: &egui::Context, label: &str) -> Option<egui::Rect> {
    let pass = ctx.cumulative_pass_nr();
    ctx.data(|d| d.get_temp::<Targets>(egui::Id::NULL)).and_then(|t| t.0.get(label).filter(|(p, _)| *p == pass).map(|(_, r)| *r))
}

/// For tests, between two frames: where `label` was drawn in the last one, if it was.
#[cfg(test)]
pub fn target_drawn(ctx: &egui::Context, label: &str) -> Option<egui::Rect> {
    let t = ctx.data(|d| d.get_temp::<Targets>(egui::Id::NULL))?;
    t.0.get(label).filter(|(p, _)| *p == t.1).map(|(_, r)| *r)
}

/// The controls drawn in the latest pass: label → centre `[x, y]` in points (CSS pixels at 100%).
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub fn cmdsearch_state(ctx: &egui::Context) -> serde_json::Value {
    let s = starbase_cmdsearch::last_state(ctx);
    serde_json::json!({ "open": s.open, "mode": s.mode, "query": s.query, "pick": s.pick, "results": s.results, "hints": s.hints, "recents": s.recents })
}

#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub fn targets(ctx: &egui::Context) -> serde_json::Value {
    let all = ctx.data(|d| d.get_temp::<Targets>(egui::Id::NULL)).unwrap_or_default().0;
    let last = all.values().map(|(p, _)| *p).max().unwrap_or(0);
    // A control counts when it was drawn in the last pass or the one before (menus draw a pass late).
    let map: serde_json::Map<String, serde_json::Value> =
        all.into_iter().filter(|(_, (p, _))| p + 1 >= last).map(|(k, (_, r))| (k, serde_json::json!([r.center().x, r.center().y]))).collect();
    let mut map = map;
    for (name, x, y) in starbase_cmdsearch::targets(ctx) {
        map.insert(name, serde_json::json!([x, y]));
    }
    // Any other clickable control by its visible label (test mode only; registered names win).
    for (label, r) in crate::label_targets::unique(ctx) {
        map.entry(label).or_insert_with(|| serde_json::json!([r.center().x, r.center().y]));
    }
    serde_json::Value::Object(map)
}

/// Size `[w, h]` of each control `targets` lists (same filter), so a test can check that buttons share a height.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub fn target_sizes(ctx: &egui::Context) -> serde_json::Value {
    let all = ctx.data(|d| d.get_temp::<Targets>(egui::Id::NULL)).unwrap_or_default().0;
    let last = all.values().map(|(p, _)| *p).max().unwrap_or(0);
    let map: serde_json::Map<String, serde_json::Value> =
        all.into_iter().filter(|(_, (p, _))| p + 1 >= last).map(|(k, (_, r))| (k, serde_json::json!([r.width(), r.height()]))).collect();
    let mut map = map;
    for (label, r) in crate::label_targets::unique(ctx) {
        map.entry(label).or_insert_with(|| serde_json::json!([r.width(), r.height()]));
    }
    serde_json::Value::Object(map)
}

/// A menu divider: a light line with 8 px above and below.
pub fn menu_sep(ui: &mut Ui) {
    ui.add_space(S);
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover());
    ui.painter().hline(r.x_range(), r.center().y, Stroke::new(1.0, theme::divider()));
    ui.add_space(S);
}

// ---------------------------------------------------------------- text fields

/// A one-line text field the house way: the text centred top to bottom in the box (never riding
/// high), BODY size (SEARCH_TEXT for search bars), with room at the sides. Use it for every
/// single-line field: search bars, rename boxes, name fields.
pub fn field<'t>(text: &'t mut (dyn starbase_design::half_written::Kept + 't), size: f32) -> egui::TextEdit<'t> {
    starbase_design::half_written::edit_line(text).font(egui::FontId::proportional(size)).align(egui::Align2::LEFT_CENTER).margin(vec2(S, XS))
}

/// A one-line text box the shared way (rounded, padded, BODY text, dim hint). `salt` keeps two
/// boxes in one dialog apart. Named as a house target so tests can find it.
pub fn text_box(ui: &mut Ui, salt: &str, text: &mut dyn starbase_design::half_written::Kept, hint: &str) -> egui::Response {
    let r = ui::text_field(ui, &look(), salt, text, hint);
    target(ui.ctx(), salt, r.rect);
    r
}

/// A number no other call gave. A text box keeps its steps to undo under its id: a rule, a chart or a note that is opened
/// takes one for the ids of its boxes, so that Ctrl+Z never brings words of the one that was open before (card 605).
/// Taken when it is opened, not at a change: the box must stay the same one while somebody types.
pub fn next_opening() -> u64 {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
}

/// [`text_box`] for the words of `of`, a number from [`next_opening`]: another one has its own steps to undo.
pub fn text_box_of(
    ui: &mut Ui,
    of: impl egui::AsIdSalt,
    salt: &str,
    text: &mut dyn starbase_design::half_written::Kept,
    hint: &str,
) -> egui::Response {
    ui.push_id(of, |ui| text_box(ui, salt, text, hint)).inner
}

/// "Find a folder" and other in-list searches: the rounded search field with a search icon.
pub fn search_box(ui: &mut Ui, salt: &str, text: &mut dyn egui::TextBuffer, hint: &str) -> egui::Response {
    let r = ui::search_field_icon(ui, &look(), salt, text, hint, crate::icons::icon("search"));
    target(ui.ctx(), salt, r.rect);
    r
}

pub use starbase_design::ui::{SideRow, SideRowOut};

/// One row of the Drive/Photos side menu ([`ui::side_row`]) in the house colours.
pub fn side_row(ui: &mut egui::Ui, row: SideRow<'_>) -> SideRowOut {
    ui::side_row(ui, &look(), row)
}

/// The side menu's line between folders and views ([`ui::side_line`]).
pub fn side_line(ui: &mut egui::Ui) {
    ui::side_line(ui, &look())
}

/// A side-menu group heading with an optional "+" ([`ui::side_heading`], card 125), test target
/// `target` on the "+".
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub fn side_heading(ui: &mut egui::Ui, word: &str, add: Option<(&str, &str)>) -> Option<egui::Response> {
    let icon = add.and_then(|(icon, _)| crate::icons::icon(icon));
    let r = ui::side_heading(ui, &look(), word, icon)?;
    if let Some((_, target)) = add {
        self::target(ui.ctx(), target, r.rect);
    }
    Some(r)
}

/// A two-part icon switch ([`ui::icon_pair`], card 125); test targets `<key>:<i>`.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub fn icon_pair(ui: &mut egui::Ui, key: &str, icons: [&str; 2], tips: [&str; 2], chosen: usize) -> Option<usize> {
    let (clicked, parts) = ui::icon_pair(ui, &look(), icons.map(crate::icons::icon), tips, chosen);
    for (i, r) in parts.iter().enumerate() {
        self::target(ui.ctx(), &format!("{key}:{i}"), r.rect);
    }
    clicked
}

/// The outline of the open-but-not-highlighted side row ([`ui::side_outline`]).
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub fn side_outline(ui: &egui::Ui, rect: egui::Rect) {
    ui::side_outline(ui, &look(), rect)
}

/// The New/Upload button at the top of the side menu ([`ui::side_top_button`], card 170),
/// with its Google-style icon, registered as test target `target`.
pub fn side_top_button(ui: &mut egui::Ui, target: &str, icon: &str, word: &str) -> egui::Response {
    let r = ui::side_top_button(ui, &look(), crate::icons::icon(icon), word);
    self::target(ui.ctx(), target, r.rect);
    r
}

/// The colour that dims the page behind a drawer ([`ui::scrim`]).
pub fn scrim() -> egui::Color32 {
    ui::scrim()
}

/// The shared two-part switch ([`ui::segmented`]): the newly chosen part, if any, and each part.
pub fn segmented(ui: &mut Ui, labels: &[&str], chosen: usize, widths: &[f32]) -> (Option<usize>, Vec<egui::Response>) {
    ui::segmented(ui, &look(), labels, chosen, widths)
}

/// The two-part share pill ([`ui::share_pill`], card 232): [Share | access words], its parts
/// registered as test targets `share` and `chip`. Returns the Share half, then the access half;
/// a click on either opens the share window.
pub fn share_pill(ui: &mut Ui, share: &str, chip: &str, access_icon: &str, access: &str, can_share: bool) -> (egui::Response, egui::Response) {
    let (s, a) = ui::share_pill(ui, &look(), crate::icons::icon("share"), crate::icons::icon(access_icon), access, can_share);
    target(ui.ctx(), share, s.rect);
    target(ui.ctx(), chip, a.rect);
    (s, a)
}

/// [`text_box`] for a password (dots instead of the text).
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub fn password_box(ui: &mut Ui, salt: &str, text: &mut dyn starbase_design::half_written::Kept, hint: &str) -> egui::Response {
    let r = ui::password_field(ui, &look(), salt, text, hint);
    target(ui.ctx(), salt, r.rect);
    r
}

/// One row of a pick list in a dialog: label at the left, a dim detail at the right.
pub fn pick_row(ui: &mut Ui, label: &str, detail: Option<&str>) -> egui::Response {
    ui::list_row(ui, &look(), label, detail, false)
}

/// Text size in search bars.
pub const SEARCH_TEXT: f32 = d::text::SEARCH;

// ---------------------------------------------------------------- folder colours

/// The colours a folder can have (right-click › Folder colour). Muted, distinct from each other,
/// readable on white and on the light card fill; no plain primaries. A folder without a colour
/// is drawn as an outline in the text grey.
pub const FOLDER_COLOURS: [(&str, Color32); 14] = {
    let mut out = [("", Color32::WHITE); 14];
    let mut i = 0;
    while i < 14 {
        let (name, hex) = d::house::FOLDER_COLOURS[i];
        out[i] = (name, rgb(hex));
        i += 1;
    }
    out
};

/// "#RRGGBB" for a colour (how folder colours are stored).
pub fn hex(c: Color32) -> String {
    format!("#{:02X}{:02X}{:02X}", c.r(), c.g(), c.b())
}

/// A stored folder colour, if it is one of FOLDER_COLOURS.
pub fn folder_colour(hex_text: &str) -> Option<Color32> {
    FOLDER_COLOURS.iter().map(|(_, c)| *c).find(|c| hex(*c).eq_ignore_ascii_case(hex_text))
}

/// Applies the parts of the house style that egui can carry for everything at once, including
/// GridCraft's own windows: window padding, corners and shadows.
pub fn install(ctx: &egui::Context) {
    starbase_design::ui::arrow_over_words(ctx);
    ctx.all_styles_mut(|s| {
        s.spacing.window_margin = Margin::same(XL as i8);
        s.spacing.menu_margin = Margin::symmetric(0, S as i8);
        // The handle takes the widget fill colour, so forms keep their white fields inside the
        // scrolling content, not around it.
        starbase_design::ui::set_scroll_bars(s);
        s.visuals.window_corner_radius = CornerRadius::same(PANEL_RADIUS);
        s.visuals.menu_corner_radius = CornerRadius::same(PANEL_RADIUS);
        s.visuals.window_stroke = Stroke::NONE;
        s.visuals.window_fill = theme::card();
        s.visuals.window_shadow = egui::epaint::Shadow { offset: [0, 4], blur: 24, spread: 0, color: Color32::from_black_alpha(60) };
        s.visuals.popup_shadow = egui::epaint::Shadow { offset: [0, 2], blur: 10, spread: 0, color: Color32::from_black_alpha(45) };
        // Menus, pop-ups and tooltips appear at once, as in Sheets: egui fades every new area in
        // over `animation_time` (0.2 s by default), which made menus feel slow (to-do row 80).
        // Also ends the expand/collapse glide on sections; scrolling keeps its own smoothing.
        s.animation_time = 0.0;
    });
}

/// Puts the house style back if something replaced it (GridCraft re-applies its own look when it
/// sets up fonts). Cheap: a check of two values most frames.
pub fn keep(ctx: &egui::Context) {
    let st = ctx.global_style();
    if !starbase_design::ui::has_scroll_bars(&st) || st.visuals.window_corner_radius != CornerRadius::same(PANEL_RADIUS) || st.animation_time != 0.0 {
        install(ctx);
    }
}

/// Tooltips: dark grey with white text (Google's look). egui draws them in the menu frame, so the
/// tooltip layer is restyled after the frame is painted: call once per frame, after all UI.
pub const TIP_BG: Color32 = rgb(d::house::TIP_BG);
/// The bar above the grid while a filter view is open (Google's near-black grey), its text, its
/// text boxes and a hovered icon (white at about 12%). The bar is darker than [`TIP_BG`] so its
/// tooltips stand out from it.
pub const VIEW_BAR: Color32 = rgb(d::house::VIEW_BAR);
pub const VIEW_BAR_TEXT: Color32 = rgb(d::house::VIEW_BAR_TEXT);
pub const VIEW_BAR_FIELD: Color32 = TIP_BG;
pub const VIEW_BAR_HOVER: Color32 = premultiplied(d::house::VIEW_BAR_HOVER_PREMULTIPLIED);
/// Grey text on the dark bar and panel (labels, counts, the date under a name).
pub const VIEW_BAR_DIM: Color32 = rgb(d::house::VIEW_BAR_DIM);
pub const VIEW_BAR_ON: Color32 = rgb(d::house::VIEW_BAR_ON);
/// A link on the dark bar and panel (Google's light blue, readable on near-black).
pub const VIEW_BAR_LINK: Color32 = rgb(d::house::VIEW_BAR_LINK);
/// The dark bar's height (the photo viewer's, a file preview's).
pub const VIEW_BAR_HEIGHT: f32 = d::size::VIEW_BAR_HEIGHT;
/// An icon's size inside an [`icon_button`].
pub const ICON: f32 = d::size::ICON;

/// Styles a Ui on the dark bar or panel: white text, and the hovered / lit fills of its buttons
/// from the `VIEW_BAR_*` colours (so [`icon_button`] looks right there in both themes).
pub fn view_bar_style(ui: &mut Ui) {
    let v = ui.visuals_mut();
    v.override_text_color = Some(VIEW_BAR_TEXT);
    for w in [&mut v.widgets.hovered, &mut v.widgets.active] {
        w.weak_bg_fill = VIEW_BAR_HOVER;
        w.bg_fill = VIEW_BAR_HOVER;
        w.bg_stroke = Stroke::NONE;
        w.fg_stroke.color = VIEW_BAR_TEXT;
    }
    v.widgets.inactive.weak_bg_fill = VIEW_BAR_FIELD;
    v.widgets.inactive.bg_stroke = Stroke::NONE;
    v.widgets.inactive.fg_stroke.color = VIEW_BAR_TEXT;
    v.selection.bg_fill = VIEW_BAR_FIELD;
    v.selection.stroke = Stroke::new(1.0, VIEW_BAR_TEXT);
}

/// A round 36 × 36 icon button: no frame until hovered, lit when `on`, named by its tooltip.
pub fn icon_button(ui: &mut Ui, icon: &str, tip: &str, on: bool) -> egui::Response {
    let b = match crate::icons::icon(icon) {
        Some(img) => egui::Button::image(img.fit_to_exact_size(vec2(ICON, ICON))),
        None => egui::Button::new(RichText::new(tip).size(BODY)),
    };
    let b = b.selected(on).frame_when_inactive(on).corner_radius(CornerRadius::same(BUTTON_RADIUS));
    ui.add(b.min_size(vec2(BUTTON_HEIGHT, BUTTON_HEIGHT))).on_hover_text(tip)
}

/// A quiet button: no frame until hovered (grey), 32 high, round. Toolbar actions, the selection
/// bar, sorting: everything that is neither the one main action nor a plain icon.
pub fn quiet(text: &str) -> egui::Button<'static> {
    quiet_with(None, text, false)
}

/// A quiet button with its text in `colour` (accent actions on a dark note or bar).
pub fn quiet_in(text: &str, colour: Color32) -> egui::Button<'static> {
    egui::Button::new(RichText::new(text.to_string()).size(BODY).strong().color(colour))
        .frame_when_inactive(false)
        .corner_radius(CornerRadius::same(BUTTON_RADIUS))
        .min_size(vec2(ROW_HEIGHT, ROW_HEIGHT))
}

/// A quiet button with an optional icon before the text, lit (selected fill) when `on`.
pub fn quiet_with(icon: Option<&str>, text: &str, on: bool) -> egui::Button<'static> {
    ui::quiet_button(&look(), icon.and_then(crate::icons::icon), text, on)
}

/// The empty state of a page: centred, [`XL`] from the top, a dim 48 px icon, a bold title, one
/// dim hint line and, when `button` is given, one main button. True when that button is clicked.
pub fn empty_state(ui: &mut Ui, icon: Option<&str>, title: &str, hint: &str, button: Option<&str>) -> bool {
    let img = icon.and_then(|i| crate::icons::icon_in(i, theme::text_dim()));
    match ui::empty_state_with_icon(ui, &look_in(BLUE), img, title, hint, button) {
        Some(r) => {
            target(ui.ctx(), &format!("empty:{}", button.unwrap_or_default()), r.rect);
            r.clicked()
        }
        None => false,
    }
}

/// [`empty_state`] whose one button is outlined (a secondary pill), not the main one: for a page
/// whose way forward is somewhere else ("Face recognition is off" → open Settings), so the
/// page's main action stays the toolbar's. Targeted `empty:<label>`; true when clicked.
pub fn empty_state_outlined(ui: &mut Ui, icon: Option<&str>, title: &str, hint: &str, button: Option<&str>) -> bool {
    empty_state(ui, icon, title, hint, None);
    let Some(label) = button else { return false };
    let r = ui.vertical_centered(|ui| {
        ui.add_space(L);
        ui.add(secondary_in(label, BLUE))
    });
    target(ui.ctx(), &format!("empty:{label}"), r.inner.rect);
    r.inner.clicked()
}

/// A page's title row (card 127, D): the 22 px page title at the content's left edge (target
/// `photos:page-title` and `<key>:title`), and the page's actions as house buttons at the right
/// end of the same row. `actions` lays out right to left: the first button added is the
/// rightmost, so add the main action first.
pub fn page_title_row(ui: &mut Ui, key: &str, title: &str, actions: impl FnOnce(&mut Ui)) -> egui::Response {
    // One button tall, so the title is centred against the buttons and switches at its right end
    // (a plain `horizontal` row starts one text line tall and left the title above their centre).
    let size = egui::vec2(ui.available_width(), BUTTON_HEIGHT);
    ui.allocate_ui_with_layout(size, Layout::left_to_right(Align::Center), |ui| {
        let t = ui::page_title(ui, theme::look(), title);
        target(ui.ctx(), "photos:page-title", t.rect);
        target(ui.ctx(), &format!("{key}:title"), t.rect);
        ui.with_layout(Layout::right_to_left(Align::Center), actions);
        t
    })
    .inner
}

/// A "Scan for new photos now" (Settings > Photos) just finished (a `bool`; Photos takes it and
/// lists again).
pub(crate) const PHOTOS_SCAN_DONE: &str = "starbase_photos_scan_done";
/// What that scan says: `(words, running, Some(face progress 0..1))`, written by
/// home/photos/scan.rs (run by Settings).
pub(crate) const PHOTOS_SCAN_SAID: &str = "starbase_photos_scan_said";
/// Which of the account's windows to open (a `String`, see `account::request`).
pub(crate) const ACCOUNT_REQUEST: &str = "starsheets_account_request";

/// The shared empty page (design `ui::empty_page`, card 127): centred dim icon, 16 px heading,
/// one 14 px line, an optional main button and an optional outlined secondary one. Targets
/// `empty:<key>` (the heading), `empty:<key>:main`, `empty:<key>:second` and `empty:<label>` for
/// each button. Returns which button was clicked.
pub fn empty_view(ui: &mut Ui, key: &str, icon: &str, heading: &str, line: &str, button: Option<&str>, second: Option<&str>) -> Option<EmptyClick> {
    let img = crate::icons::icon_in(icon, theme::text_dim());
    let top = ui.cursor().top();
    let got = ui::empty_page(ui, &house_look(), img, heading, line, button, second);
    empty_view_targets(ui, key, top, got, button, second)
}

/// [`empty_view`] with the round grey face (head and shoulders) as its icon: People's pages.
pub fn empty_view_face(ui: &mut Ui, key: &str, heading: &str, line: &str, button: Option<&str>, second: Option<&str>) -> Option<EmptyClick> {
    let top = ui.cursor().top();
    let got = ui::empty_page_face(ui, &house_look(), heading, line, button, second);
    empty_view_targets(ui, key, top, got, button, second)
}

fn empty_view_targets(ui: &Ui, key: &str, top: f32, got: ui::EmptyPage, button: Option<&str>, second: Option<&str>) -> Option<EmptyClick> {
    let ctx = ui.ctx().clone();
    target(&ctx, &format!("empty:{key}"), egui::Rect::from_x_y_ranges(ui.max_rect().x_range(), top..=ui.cursor().top()));
    let mut click = None;
    for (r, part, label, which) in [(got.main, "main", button, EmptyClick::Main), (got.second, "second", second, EmptyClick::Second)] {
        let Some(r) = r else { continue };
        target(&ctx, &format!("empty:{key}:{part}"), r.rect);
        target(&ctx, &format!("empty:{}", label.unwrap_or_default()), r.rect);
        if r.clicked() {
            click = Some(which);
        }
    }
    click
}

/// Which button of an [`empty_view`] was clicked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EmptyClick {
    Main,
    Second,
}

/// A Drive page with nothing on it: the shared empty state with an outlined "Upload files"
/// button (when `upload`) and, under an "or" line, a plain "New folder" link (when `folder`).
/// Targets `empty:Upload files` and `empty:New folder`. Returns which was clicked.
pub fn empty_page(ui: &mut Ui, icon: &str, title: &str, hint: &str, upload: bool, folder: bool) -> Option<EmptyPick> {
    let mut pick = None;
    if empty_state_outlined(ui, Some(icon), title, hint, upload.then_some("Upload files")) {
        pick = Some(EmptyPick::Upload);
    }
    if folder {
        ui.vertical_centered(|ui| {
            if upload {
                ui.add_space(S);
                ui.label(RichText::new("or").size(NOTE).color(theme::text_dim()));
            } else {
                ui.add_space(L);
            }
            let r = ui.add(link("New folder"));
            target(ui.ctx(), "empty:New folder", r.rect);
            if r.clicked() {
                pick = Some(EmptyPick::NewFolder);
            }
        });
    }
    pick
}

/// What was clicked on an [`empty_page`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EmptyPick {
    Upload,
    NewFolder,
}

/// What a [`status_line`] says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    /// Waiting for something: a small spinner and dim text.
    Loading,
    /// Something failed: red text and a quiet Dismiss button.
    Error,
}

/// One status message line, in the same place on every page. For [`Status::Error`], true when
/// its Dismiss button is clicked.
pub fn status_line(ui: &mut Ui, kind: Status, text: &str) -> bool {
    let mut dismissed = false;
    match kind {
        Status::Loading => {
            ui.horizontal(|ui| {
                ui.add(egui::Spinner::new().size(NOTE).color(theme::text_dim()));
                ui.label(RichText::new(text).size(NOTE).color(theme::text_dim()));
            });
        }
        Status::Error => {
            ui.horizontal(|ui| {
                ui.add(starbase_design::ui::copyable(RichText::new(text).size(NOTE).color(ERROR)));
                let r = ui.add(quiet("Dismiss"));
                target(ui.ctx(), "status:dismiss", r.rect);
                dismissed = r.clicked();
            });
        }
    }
    dismissed
}

/// A secondary button on the dark bar or panel: a dark grey pill with white text.
pub fn secondary_dark(text: &str) -> egui::Button<'static> {
    egui::Button::new(RichText::new(text.to_string()).size(BODY).color(VIEW_BAR_TEXT))
        .fill(VIEW_BAR_FIELD)
        .stroke(Stroke::NONE)
        .corner_radius(CornerRadius::same(BUTTON_RADIUS))
        .min_size(vec2(88.0, BUTTON_HEIGHT))
}
/// A tooltip's faint light edge: unseen on white, it parts a tooltip from a dark bar under it.
const TIP_EDGE: Color32 = premultiplied(d::house::TIP_EDGE_PREMULTIPLIED);
/// The picked row in a dark popup (white text stays readable on it).
pub const TIP_PICKED: Color32 = rgb(d::house::TIP_PICKED);
/// A hovered row in a dark popup.
pub const TIP_HOVER: Color32 = rgb(d::house::TIP_HOVER);

/// Side padding [`style_tooltips`] paints round a tooltip, outside the box egui laid out.
pub const TIP_SIDE: f32 = S;

pub fn style_tooltips(ctx: &egui::Context) {
    // The shared bars keep their own colours (card 293 S8: the "Made" bar went mid grey here in dark mode),
    // and so does the list of tags on a Kanban card, where the colours say something (card 595).
    let own = |id| starbase_design::ui::message_bar::is_bar_layer(id) || id == ui::suggest_list::list_layer(crate::home::TAG_LIST);
    let layers: Vec<egui::LayerId> = ctx.memory(|m| m.layer_ids().filter(|l| l.order == egui::Order::Tooltip && !own(l.id)).collect());
    if layers.is_empty() {
        return;
    }
    let fill = ctx.global_style().visuals.window_fill;
    ctx.graphics_mut(|g| {
        for l in layers {
            let Some(list) = g.get_mut(l) else { continue };
            for i in 0..list.next_idx().0 {
                list.mutate_shape(egui::layers::ShapeIdx(i), |cs| {
                    if restyle_tip(&mut cs.shape, fill) {
                        cs.clip_rect = cs.clip_rect.expand2(vec2(TIP_SIDE, XS));
                    }
                });
            }
        }
    });
}

/// Restyles one tooltip shape; true when it grew (the background, given side padding).
fn restyle_tip(shape: &mut egui::Shape, fill: Color32) -> bool {
    match shape {
        egui::Shape::Rect(r) if r.fill == fill => {
            r.fill = TIP_BG;
            r.stroke = Stroke::new(1.0, TIP_EDGE);
            r.corner_radius = CornerRadius::same(FIELD_RADIUS);
            r.rect = r.rect.expand2(vec2(TIP_SIDE, 0.0));
            true
        }
        // Rows inside dark popups (GridCraft's formula suggestions share the tooltip layer): a
        // light highlight under white text can't be read, so a picked row turns strong blue and
        // a hovered one mid grey.
        egui::Shape::Rect(r) if r.fill.a() > 0 && u16::from(r.fill.r()) + u16::from(r.fill.g()) + u16::from(r.fill.b()) > 540 => {
            let bluish = r.fill.b() > r.fill.r().saturating_add(20);
            r.fill = if bluish { TIP_PICKED } else { TIP_HOVER };
            false
        }
        egui::Shape::Text(t) => {
            t.override_text_color = Some(Color32::WHITE);
            false
        }
        egui::Shape::Vec(v) => v.iter_mut().fold(false, |grew, s| restyle_tip(s, fill) | grew),
        _ => false,
    }
}

/// The frame of every dialog: the shared dialog colour (white, navy in dark), 24 px padding, 8 px corners, a soft shadow.
pub fn dialog_frame() -> Frame {
    Frame::NONE
        .fill(theme::look().dialog)
        .inner_margin(Margin::same(XL as i8))
        .corner_radius(CornerRadius::same(PANEL_RADIUS))
        .shadow(egui::epaint::Shadow { offset: [0, 4], blur: 24, spread: 0, color: Color32::from_black_alpha(60) })
}

/// The frame of a floating card (a note, a link, the date picker): 16 px padding.
/// A card with a thin accent outline and no shadow (an inline editing card, card 170 S1/S2).
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub fn card_outlined_frame() -> Frame {
    Frame::NONE
        .fill(theme::card())
        .inner_margin(Margin::symmetric(M as i8, S as i8 + 2))
        .corner_radius(CornerRadius::same(PANEL_RADIUS))
        .stroke(egui::Stroke::new(1.0, look().accent))
}
pub fn card_frame() -> Frame {
    Frame::NONE.fill(theme::card()).inner_margin(Margin::same(L as i8)).corner_radius(CornerRadius::same(PANEL_RADIUS)).shadow(egui::epaint::Shadow {
        offset: [0, 2],
        blur: 10,
        spread: 0,
        color: Color32::from_black_alpha(45),
    })
}

/// The frame of a side panel (data validation, conditional formatting): 16 px all round.
pub fn panel_frame() -> Frame {
    Frame::NONE.fill(theme::card()).inner_margin(Margin::same(L as i8)).stroke(Stroke::new(1.0, theme::divider()))
}

/// Sets a dialog or panel `Ui` up in the house style: 14 px text, 36 px fields with a thin grey
/// outline and 4 px corners, 8 px between items.
pub fn form_style(ui: &mut Ui) {
    ui::form_style(ui, theme::look(), theme::BLUE);
}

/// Shows a dialog in the house style: title (with ✕ when `close` is given), then the body.
pub fn dialog<R>(ctx: &egui::Context, id: &str, width: f32, title: &str, close: Option<&mut bool>, body: impl FnOnce(&mut Ui) -> R) -> R {
    // While it shows, keys are the dialog's, not the grid's (input.rs).
    crate::input::note_modal(ctx);
    egui::Modal::new(egui::Id::unique(id))
        .frame(dialog_frame())
        // The house scrim dims the page behind every dialog (centred by the modal itself).
        .backdrop_color(ui::scrim())
        .show(ctx, |ui| {
            form_style(ui);
            ui.set_width(width);
            // The ✕ is placed first so a long title is cut short ("…", full title on hover)
            // instead of running under it (to-do row 73).
            ui.horizontal(|ui| {
                let label = egui::Label::new(RichText::new(title).size(TITLE).color(theme::text()));
                match close {
                    Some(close) => {
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if close_button(ui) {
                                *close = true;
                            }
                            ui.add_space(S);
                            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                                ui.add(label.truncate()).on_hover_text(title);
                            });
                        });
                    }
                    None => {
                        ui.add(label.wrap());
                    }
                }
            });
            ui.add_space(L - S);
            body(ui)
        })
        .inner
}

/// A window's title row in the house style (title left, ✕ right), for windows drawn without
/// egui's own title bar. Returns true when ✕ was clicked.
#[cfg(target_arch = "wasm32")]
pub fn title_row(ui: &mut Ui, title: &str) -> bool {
    let mut close = false;
    ui.horizontal(|ui| {
        ui.label(RichText::new(title).size(TITLE).color(theme::text()));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| close = close_button(ui));
    });
    ui.add_space(L - S);
    close
}

/// A ✕ button for a dialog's corner.
pub fn close_button(ui: &mut Ui) -> bool {
    let b = match crate::icons::icon("close") {
        Some(img) => egui::Button::image(img.fit_to_exact_size(vec2(20.0, 20.0))),
        None => egui::Button::new(RichText::new("×").size(16.0)),
    };
    ui.add(b.frame(false).min_size(vec2(32.0, 32.0))).on_hover_text("Close").clicked()
}

/// A field label, with its help text underneath when there is some.
pub fn label(ui: &mut Ui, text: &str, note: &str) {
    ui.label(RichText::new(text).size(LABEL).strong().color(theme::text()));
    if !note.is_empty() {
        self::note(ui, note);
    }
}

/// A small-caps section header on a page (FOLDERS, FILES), with a little room under it.
pub fn section_caps(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text).size(NOTE).strong().color(theme::text_dim()));
    ui.add_space(S);
}

/// Help text: small and grey.
pub fn note(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text).size(NOTE).color(theme::text_dim()));
}

/// Days the server keeps things in the Bin (server `store::BIN_DAYS`).
pub const BIN_DAYS: u32 = 30;

/// How long the Bin keeps things, in words: the Bin's line before its number of items is known.
pub fn bin_kept() -> String {
    format!("Items in the Bin are deleted for good after {BIN_DAYS} days.")
}

/// The Bin's line under its title (card 170 mockup frame 16).
pub fn bin_meta(n: usize) -> String {
    format!("{n} {} · {}", if n == 1 { "item" } else { "items" }, bin_kept())
}

/// The Bin's header, the one used by every Bin in Drive (web home and desktop file browser):
/// "<N> items · Items in the Bin are deleted…" and a house "Empty bin" button beside it
/// (greyed when the bin is empty). Targets `bin:meta`, `bin:empty`. Returns the button.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))] // web Bin page uses section_head now; filebrowser (web) still uses this
pub fn bin_header(ui: &mut Ui, n: usize) -> egui::Response {
    ui.horizontal_wrapped(|ui| {
        let r = ui.label(RichText::new(bin_meta(n)).size(NOTE).color(theme::text_dim()));
        target(ui.ctx(), "bin:meta", r.rect);
        let r = ui.add_enabled(n > 0, secondary("Empty bin"));
        target(ui.ctx(), "bin:empty", r.rect);
        r
    })
    .inner
}

/// A note with more detail when the pointer is over it.
#[cfg(target_arch = "wasm32")]
pub fn note_with_tip(ui: &mut Ui, text: &str, tip: &str) {
    ui.label(RichText::new(text).size(NOTE).color(theme::text_dim())).on_hover_text(tip);
}

/// A small-capitals heading (STANDARD, CUSTOM).
pub fn caps(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text.to_uppercase()).size(CAPS).strong().color(theme::text_dim()));
}

/// A sentence in a window: a message, an explanation, an error. Copyable without being marked
/// (`ui::sentence`, card 578); words that only name something are [`plain_words`], [`label`] or [`note`].
pub fn text(ui: &mut Ui, text: &str) {
    ui.add(ui::copyable(RichText::new(text).size(BODY).color(theme::text())));
}

/// Words that name what stands beside them (a switch, a list), in the size of [`text`]: not copyable.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub fn plain_words(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text).size(BODY).color(theme::text()));
}

/// The main button: a navy pill (`deep_space` `fill`) with `on` text, light or dark (house style).
pub fn primary(text: &str) -> ui::Pill {
    ui::primary_button(&house_look(), text)
}

/// A main button in another accent ([`BLUE`] in the Share dialog, as in Google's).
pub fn primary_in(text: &str, accent: Color32) -> ui::Pill {
    primary_on(text, accent, Color32::WHITE)
}

/// A main button in any accent, with the text colour that reads on it (a light accent needs dark text).
pub fn primary_on(text: &str, accent: Color32, ink: Color32) -> ui::Pill {
    ui::primary_button(&ui::Look { accent, on_accent: ink, ..look() }, text)
}

/// A main button that can't be used yet: add it with `add_enabled(false, …)`, which greys it.
pub fn primary_off(text: &str) -> ui::Pill {
    primary(text)
}

/// Any other button: a pill with a 1 px `outline` edge and navy (`accent`) text.
pub fn secondary(text: &str) -> ui::Pill {
    ui::secondary_button(&house_look(), text)
}

/// An outlined pill in the text colour (no accent): see [`ui::plain_button`].
pub fn plain(text: &str) -> ui::Pill {
    ui::plain_button(&house_look(), text)
}

/// Any other button, its text in another accent.
pub fn secondary_in(text: &str, accent: Color32) -> ui::Pill {
    ui::secondary_button(&look_in(accent), text)
}

/// A text-only button (navy `accent`, no outline), for actions inside a list such as "Restore".
pub fn link(text: &str) -> egui::Button<'static> {
    text_button(text)
}

/// A dialog's buttons, at the bottom right with 24 px above and 8 px between. The last one is
/// the main (green) one. Returns the index of the one clicked.
pub fn actions(ui: &mut Ui, labels: &[&str]) -> Option<usize> {
    footer(ui, labels, &house_look(), true)
}

/// `actions` in another accent, with each button's own enabled state; also returns every button's rect.
pub fn actions_each(ui: &mut Ui, labels: &[&str], accent: Color32, enabled: &[bool]) -> (Option<usize>, Vec<egui::Rect>) {
    let rs = ui::dialog_footer_each(ui, &look_in(accent), labels, enabled);
    let mut hit = None;
    for (i, (l, r)) in labels.iter().zip(&rs).enumerate() {
        target(ui.ctx(), l, r.rect);
        if r.clicked() {
            hit = Some(i);
        }
    }
    (hit, rs.iter().map(|r| r.rect).collect())
}

/// `actions` in a light accent: `ink` is the main button's text colour.
pub fn actions_on(ui: &mut Ui, labels: &[&str], accent: Color32, ink: Color32) -> Option<usize> {
    footer(ui, labels, &ui::Look { accent, on_accent: ink, ..look() }, true)
}

/// A dialog's buttons with the main (last) one greyed out and not clickable while `main_on` is
/// false, e.g. "Add" before anything is chosen.
pub fn actions_gated(ui: &mut Ui, labels: &[&str], main_on: bool) -> Option<usize> {
    footer(ui, labels, &house_look(), main_on)
}

/// The dialog footer in `look`, the main (last) button greyed out until `ready`.
fn footer(ui: &mut Ui, labels: &[&str], look: &ui::Look, ready: bool) -> Option<usize> {
    let rs = ui::dialog_footer(ui, look, labels, ready);
    let mut hit = None;
    for (i, (l, r)) in labels.iter().zip(&rs).enumerate() {
        target(ui.ctx(), l, r.rect);
        if r.clicked() {
            hit = Some(i);
        }
    }
    hit
}

/// Space between two sections of a dialog (24 px, guide section 4).
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub fn section_gap(ui: &mut Ui) {
    ui.add_space(XL);
}

/// The title of a section inside a dialog (`ui::section_title`).
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub fn section(ui: &mut Ui, title: &str) -> egui::Response {
    ui::section_title(ui, &look(), title)
}

/// A group heading with its count muted beside it ("Faces 214"; `ui::group_heading`).
pub fn group_heading(ui: &mut Ui, title: &str, note: &str) -> egui::Response {
    ui::group_heading(ui, &look(), title, note)
}

/// An on/off switch (a pill with a knob); `name` is what a screen reader says. `on` flips on a click and the response reports `changed`.
/// The drawing lives in the design crate (card 397 slice 1c), shared by every app.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub fn switch(ui: &mut Ui, on: &mut bool, name: &str) -> egui::Response {
    ui::switch(ui, &look(), on, name)
}

/// One setting: its label on the left with a grey hint below, `control` on the right. The
/// control's response is returned (the whole row is kept 16 px from the next with [`gap`]).
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub fn setting_row<R>(ui: &mut Ui, label: &str, hint: &str, control: impl FnOnce(&mut Ui) -> R) -> R {
    ui::setting_row(ui, &look(), label, hint, control)
}

/// A setting with an on/off switch; `target` names the switch for the test hook.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub fn switch_row(ui: &mut Ui, target_name: &str, label: &str, hint: &str, on: &mut bool, enabled: bool) -> egui::Response {
    let ctx = ui.ctx().clone();
    setting_row(ui, label, hint, |ui| {
        let r = ui.add_enabled_ui(enabled, |ui| switch(ui, on, &format!("{label} switch"))).inner;
        target(&ctx, target_name, r.rect);
        r
    })
}

/// A setting with a button on the right (`secondary`, never filled); `target_name` for the test hook.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub fn button_row(ui: &mut Ui, target_name: &str, label: &str, hint: &str, button: &str, enabled: bool) -> egui::Response {
    let ctx = ui.ctx().clone();
    let add = |ui: &mut Ui| {
        let r = ui.add_enabled(enabled, secondary(button));
        target(&ctx, target_name, r.rect);
        r
    };
    if hint.is_empty() { ui::setting_line(ui, &look(), label, add) } else { setting_row(ui, label, hint, add) }
}

/// Space between two groups of fields in a dialog or panel.
pub fn gap(ui: &mut Ui) {
    ui.add_space(L);
}

/// Content inside a menu that isn't a row (a palette, a heading), kept 16 px from the sides.
pub fn menu_inset<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    Frame::NONE.inner_margin(Margin::symmetric(MENU_INSET, XS as i8)).show(ui, add).inner
}

/// A drop-down field: a 36 px box with the chosen label and ▾, opening a Sheets menu with every
/// choice at once (a ✓ by the current one; `dividers_after` puts a line after those indexes).
/// Returns true when the choice changed.
pub fn select(ui: &mut Ui, id: &str, width: f32, current: &mut usize, labels: &[&str], dividers_after: &[usize]) -> bool {
    let shown = labels.get(*current).copied().unwrap_or_default();
    let r = ui.add(starbase_design::ui::Dropdown::field(theme::look(), shown, width));
    target(ui.ctx(), &format!("select:{id}"), r.rect);
    let mut changed = false;
    egui::Popup::menu(&r).id(egui::Id::unique(id)).show(|ui| {
        crate::shell::menu_style_width(ui, width.max(200.0));
        ui.spacing_mut().button_padding.x = 40.0;
        // As tall as the screen allows; a scroll bar when it still doesn't fit.
        egui::ScrollArea::vertical().max_height(menu_max_height(ui.ctx())).show(ui, |ui| {
            for (i, label) in labels.iter().enumerate() {
                let row = ui.add(
                    egui::Button::new(RichText::new(*label).size(BODY).color(theme::text()))
                        .shortcut_text("")
                        .frame_when_inactive(false)
                        .min_size(vec2(0.0, ROW_HEIGHT)),
                );
                target(ui.ctx(), &format!("select:{id}:{label}"), row.rect);
                if i == *current {
                    ui.painter().text(
                        row.rect.left_center() + vec2(L, 0.0),
                        egui::Align2::LEFT_CENTER,
                        "✔",
                        egui::FontId::proportional(16.0),
                        theme::text(),
                    );
                }
                if row.clicked() {
                    changed = i != *current;
                    *current = i;
                    ui.close();
                }
                if dividers_after.contains(&i) {
                    crate::shell::menu_sep_width(ui, width.max(200.0));
                }
            }
        });
    });
    changed
}

/// A row of tabs (Google's dialog tabs): text labels, the chosen one blue with a 3 px blue bar
/// under it, a 1 px divider under the whole row. Returns true when the choice changed.
/// Drawn with `tab_chrome`: a soft hover tint, never a button frame, and a
/// focus ring only for keyboard focus (a mouse click leaves none).
pub fn tabs(ui: &mut Ui, current: &mut usize, labels: &[&str]) -> bool {
    tabs_rects(ui, current, labels).0
}

/// [`tabs`], also giving each tab's rect (for test targets). When the labels at their usual
/// width are wider than the room, every tab narrows to fit (never below its text and a little air).
pub fn tabs_rects(ui: &mut Ui, current: &mut usize, labels: &[&str]) -> (bool, Vec<egui::Rect>) {
    let mut changed = false;
    let mut rects = Vec::new();
    let galleys: Vec<_> = labels
        .iter()
        .enumerate()
        .map(|(i, l)| {
            let colour = if i == *current { theme::BLUE } else { theme::text_dim() };
            ui.painter().layout_no_wrap(l.to_string(), egui::FontId::proportional(BODY), colour)
        })
        .collect();
    let usual: Vec<f32> = galleys.iter().map(|g| (g.size().x + 2.0 * L).max(88.0)).collect();
    let total: f32 = usual.iter().sum();
    let room = ui.available_width();
    let widths: Vec<f32> = if total <= room {
        usual
    } else {
        let k = room / total;
        usual.iter().zip(&galleys).map(|(w, g)| (w * k).max(g.size().x + 2.0 * S)).collect()
    };
    let row = ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        for (i, label) in labels.iter().enumerate() {
            let on = i == *current;
            let colour = if on { theme::BLUE } else { theme::text_dim() };
            let galley = galleys[i].clone();
            let (rect, r) = ui.allocate_exact_size(vec2(widths[i], FIELD_HEIGHT + XS), Sense::click());
            let r = tab_chrome(ui, rect, r, on, label);
            ui.painter().galley(rect.center() - galley.size() / 2.0, galley, colour);
            rects.push(rect);
            if r.clicked() && !on {
                *current = i;
                changed = true;
            }
        }
    });
    let r = row.response.rect;
    ui.painter().hline(ui.max_rect().x_range(), r.bottom(), Stroke::new(1.0, theme::divider()));
    ui.add_space(L);
    (changed, rects)
}

/// What every tab shares (`tabs`): the hover tint on a tab that is not chosen, the blue
/// bar under the chosen one, a focus ring only while it has keyboard focus (a click gives the focus
/// back, so clicking never leaves a box), the `tab:<label>` target and the accessibility role.
fn tab_chrome(ui: &mut Ui, rect: egui::Rect, r: egui::Response, on: bool, label: &str) -> egui::Response {
    if r.clicked() {
        r.surrender_focus();
    }
    if r.hovered() && !on {
        ui.painter().rect_filled(rect.shrink2(vec2(S, XS)), CornerRadius::same(BUTTON_RADIUS), theme::menu_hover());
    }
    if on {
        let bar = egui::Rect::from_min_max(egui::pos2(rect.left() + S, rect.bottom() - 3.0), egui::pos2(rect.right() - S, rect.bottom()));
        ui.painter().rect_filled(bar, CornerRadius { nw: 3, ne: 3, sw: 0, se: 0 }, theme::BLUE);
    }
    if r.has_focus() && !r.clicked() {
        ui.painter().rect_stroke(
            rect.shrink2(vec2(S, XS)),
            CornerRadius::same(BUTTON_RADIUS),
            Stroke::new(2.0, theme::BLUE),
            egui::StrokeKind::Inside,
        );
    }
    target(ui.ctx(), &format!("tab:{label}"), rect);
    r.widget_info(|| egui::WidgetInfo::selected(egui::Role::Tab, true, on, label));
    r
}

/// A right-click menu that always fits the window: its rows sit in a scroll area no taller than
/// [`menu_max_height`], so a menu taller than a short window scrolls inside itself (wheel) and
/// every row stays reachable. egui itself moves the menu up when it opens near the bottom edge.
/// Every right-click menu in the apps goes through this, never `Response::context_menu`.
pub fn context_menu(resp: &egui::Response, add: impl FnOnce(&mut Ui)) -> Option<egui::InnerResponse<()>> {
    resp.context_menu(|ui| {
        nav_begin(ui.ctx());
        // Card 323: a menu opened low in the window only had the room BELOW the click (egui gives the
        // popup that much), so it was cut short and then moved up, hiding its last rows (Cut,
        // Paste into folder) behind a scroll. Give it the whole window's height; egui moves it up to fit.
        ui.set_max_height(menu_max_height(ui.ctx()));
        let out = egui::ScrollArea::vertical().max_height(menu_max_height(ui.ctx())).show(ui, add);
        nav_end(ui.ctx());
        // The part of the menu on screen, for the real-input checks (rows below it are wheel-scrolled in).
        target(ui.ctx(), "menu:area", out.inner_rect);
    })
}

/// The tallest a menu's list gets in a window `window_h` tall (see [`menu_max_height`]).
pub fn menu_height_for(window_h: f32) -> f32 {
    (window_h - 2.0 * XL).max(160.0)
}

/// The most a menu's list may take before it scrolls: the window's height less a margin.
pub fn menu_max_height(ctx: &egui::Context) -> f32 {
    menu_height_for(ctx.content_rect().height())
}

#[cfg(test)]
mod tests {
    /// Card 293 S1: the house dialog frame fills with the shared dialog token, navy in dark (was the field grey).
    #[test]
    fn dialog_frame_fills_with_the_dialog_token() {
        for dark in [false, true] {
            crate::theme::set_photo_dark(dark);
            let h = starbase_design::deep_space::dialog_bg(dark);
            let f = super::dialog_frame().fill;
            assert_eq!((f.r(), f.g(), f.b()), ((h >> 16) as u8, (h >> 8) as u8, h as u8), "dark={dark}");
        }
        crate::theme::set_photo_dark(false);
    }

    /// A menu never asks for more height than the window has: 640 and 800 tall windows, and a
    /// tiny one still leaves a usable list.
    /// Card 274: the highlight skips greyed rows, wraps, and Home/End jump.
    #[test]
    fn menu_highlight_skips_greyed_and_wraps() {
        use super::{MenuKey::*, menu_step as st};
        let e = [true, false, true, true, false];
        assert_eq!(st(&e, None, Down), Some(0));
        assert_eq!(st(&e, None, Up), Some(3));
        assert_eq!(st(&e, Some(0), Down), Some(2));
        assert_eq!(st(&e, Some(3), Down), Some(0));
        assert_eq!(st(&e, Some(0), Up), Some(3));
        assert_eq!(st(&e, Some(2), Up), Some(0));
        assert_eq!(st(&e, Some(2), Home), Some(0));
        assert_eq!(st(&e, Some(0), End), Some(3));
        assert_eq!(st(&[false, false], None, Down), None);
        assert_eq!(st(&[], Some(0), Up), None);
    }

    #[test]
    fn menu_height_fits_short_windows() {
        for h in [640.0_f32, 800.0, 300.0] {
            let m = super::menu_height_for(h);
            assert!(m <= h || m == 160.0, "{m} in {h}");
            assert!(m >= 160.0);
        }
        assert!(super::menu_height_for(640.0) < 640.0);
    }

    /// A ticked box shows its tick in the dark look and the light one (Photos > Duplicates had a
    /// light tick on a light grey box in the dark look): tick against box fill at least 3:1.
    #[test]
    fn ticked_box_tick_shows_in_dark_and_light() {
        let ratio = |a: egui::Color32, b: egui::Color32| {
            starbase_design::contrast(u32::from_be_bytes([0, a.r(), a.g(), a.b()]), u32::from_be_bytes([0, b.r(), b.g(), b.b()]))
        };
        for dark in [false, true] {
            let ctx = egui::Context::default();
            crate::theme::set_photo_dark(!dark);
            crate::theme::sync_dark(&ctx, dark);
            let v = ctx.global_style().visuals.clone();
            assert_eq!(v.dark_mode, dark);
            let w = &v.widgets.inactive;
            let r = ratio(w.fg_stroke.color, w.bg_fill);
            assert!(r >= 3.0, "tick on resting box {r:.2}:1, dark={dark}");
            super::keep(&ctx);
            assert_eq!(ctx.global_style().visuals.widgets.inactive.bg_fill, starbase_design::ui::scroll_handle(&v), "keep() leaves it, dark={dark}");
        }
        crate::theme::set_photo_dark(false);
    }

    #[test]
    fn the_spacing_scale_steps_in_fours() {
        for v in [super::XS, super::S, super::M, super::L, super::XL] {
            assert_eq!(v % 4.0, 0.0);
        }
        assert_eq!(super::BUTTON_RADIUS as f32 * 2.0, super::BUTTON_HEIGHT);
    }

    /// Card 81: the outlined empty-state button is drawn, centred, named `empty:<label>` and
    /// clickable; without a label there is no button.
    #[test]
    fn empty_state_outlined_button() {
        use egui_kittest::Harness;
        use egui_kittest::kittest::Queryable;
        let clicked = std::cell::Cell::new(false);
        let mut h = Harness::builder().with_size(egui::vec2(800.0, 400.0)).build_ui(|ui| {
            ui.ctx().set_visuals(egui::Visuals::dark());
            if super::empty_state_outlined(ui, None, "Face recognition is off", "Hint", Some("Open face recognition settings")) {
                clicked.set(true);
            }
        });
        h.run();
        h.get_by_label("Face recognition is off");
        let b = h.get_by_label("Open face recognition settings");
        let r = b.rect();
        assert!((r.center().x - 400.0).abs() < 2.0, "button centred: {r:?}");
        assert!((r.height() - super::BUTTON_HEIGHT).abs() < 1.0, "button height: {r:?}");
        b.click();
        h.run();
        drop(h);
        assert!(clicked.get());
        let mut h = Harness::builder().with_size(egui::vec2(800.0, 400.0)).build_ui(|ui| {
            assert!(!super::empty_state_outlined(ui, None, "T", "H", None));
        });
        h.run();
        assert!(h.query_by_label("Open face recognition settings").is_none());
    }

    /// Card 127: the shared empty page's secondary button ("Show as files") is a real button,
    /// right of the main one, and reports `Second` when clicked.
    #[test]
    fn empty_view_secondary_button_clicks() {
        use egui_kittest::Harness;
        use egui_kittest::kittest::Queryable;
        let got = std::cell::Cell::new(None);
        let mut h = Harness::builder().with_size(egui::vec2(800.0, 400.0)).build_ui(|ui| {
            ui.ctx().set_visuals(egui::Visuals::dark());
            if let Some(c) =
                super::empty_view(ui, "ask", "photo_library", "Show this folder as photos?", "Line", Some("Turn on"), Some("Show as files"))
            {
                got.set(Some(c));
            }
        });
        h.run();
        let (main, second) = (h.get_by_label("Turn on").rect(), h.get_by_label("Show as files").rect());
        assert!(main.right() <= second.left(), "{main:?} {second:?}");
        h.get_by_label("Show as files").click();
        h.run();
        drop(h);
        assert_eq!(got.get(), Some(super::EmptyClick::Second));
    }

    /// Card 83: Drive's empty page has the outlined Upload files button and the New folder link
    /// under "or"; a page where nothing can be added has neither.
    #[test]
    fn empty_page_upload_and_new_folder() {
        use egui_kittest::Harness;
        use egui_kittest::kittest::Queryable;
        let picked = std::cell::Cell::new(None);
        let mut h = Harness::builder().with_size(egui::vec2(800.0, 500.0)).build_ui(|ui| {
            if let Some(p) = super::empty_page(ui, "folder_open", "This folder is empty", "Hint", true, true) {
                picked.set(Some(p));
            }
        });
        h.run();
        h.get_by_label("This folder is empty");
        h.get_by_label("or");
        let up = h.get_by_label("Upload files");
        assert!((up.rect().center().x - 400.0).abs() < 2.0, "upload centred: {:?}", up.rect());
        up.click();
        h.run();
        assert_eq!(picked.get(), Some(super::EmptyPick::Upload));
        h.get_by_label("New folder").click();
        h.run();
        assert_eq!(picked.get(), Some(super::EmptyPick::NewFolder));
        drop(h);
        let mut h = Harness::builder().with_size(egui::vec2(800.0, 500.0)).build_ui(|ui| {
            assert!(super::empty_page(ui, "star", "Nothing starred yet", "Hint", false, false).is_none());
        });
        h.run();
        assert!(h.query_by_label("Upload files").is_none() && h.query_by_label("New folder").is_none() && h.query_by_label("or").is_none());
    }

    /// Card 83: the shared confirm dialog says "Delete forever?", Cancel closes it without
    /// the action, the red button answers Yes, and both are named targets.
    #[test]
    fn delete_forever_confirm_dialog() {
        use egui_kittest::Harness;
        use egui_kittest::kittest::Queryable;
        let answer = std::cell::Cell::new(starbase_design::ui::Confirm::Open);
        let mut h = Harness::builder().with_size(egui::vec2(800.0, 500.0)).build_ui(|ui| {
            let a = super::confirm(ui.ctx(), "t", "Delete forever?", "This can't be undone.", "Delete forever");
            if a != starbase_design::ui::Confirm::Open {
                answer.set(a);
            }
        });
        h.run();
        h.get_by_label("Delete forever?");
        h.get_by_label("This can't be undone.");
        let t = super::targets(&h.ctx);
        assert!(t.get("t:cancel").is_some() && t.get("t:ok").is_some(), "targets: {t}");
        h.get_by_label("Cancel").click();
        h.run();
        assert_eq!(answer.get(), starbase_design::ui::Confirm::Cancel);
        h.get_by_label("Delete forever").click();
        h.run();
        assert_eq!(answer.get(), starbase_design::ui::Confirm::Yes);
    }

    /// Card 86: a small dialog's footer puts Cancel left of the main button, the main button is
    /// greyed while `main_on` is false, and its text box is a named target.
    #[test]
    fn dialog_footer_and_text_box() {
        use egui_kittest::Harness;
        use egui_kittest::kittest::Queryable;
        let hit = std::cell::Cell::new(None);
        let mut text = String::new();
        let mut h = Harness::builder().with_size(egui::vec2(500.0, 300.0)).build_ui(|ui| {
            super::text_box(ui, "Format code", &mut starbase_design::half_written::WindowField(&mut text), "e.g. #,##0.00");
            if let Some(i) = super::actions_gated(ui, &["Cancel", "Save"], !text.is_empty()) {
                hit.set(Some(i));
            }
        });
        h.run();
        let t = super::targets(&h.ctx);
        let (cancel, apply) = (t["Cancel"].as_array().unwrap()[0].as_f64().unwrap(), t["Save"].as_array().unwrap()[0].as_f64().unwrap());
        assert!(cancel < apply, "Cancel must sit left of Save");
        assert!(t.get("Format code").is_some(), "the text box is a named target");
        h.get_by_label("Save").click();
        h.run();
        assert_eq!(hit.get(), None, "a greyed main button does nothing");
        h.get_by_label("Cancel").click();
        h.run();
        assert_eq!(hit.get(), Some(0));
    }

    #[test]
    fn card484_a_message_shown_by_one_test_is_not_seen_by_another() {
        let shown = std::thread::spawn(|| {
            let mut h = egui_kittest::Harness::new_ui(|ui| {
                super::toast(ui.ctx(), "Copied");
                super::show_message(ui.ctx());
            });
            h.step();
            super::toast_text()
        });
        assert_eq!(shown.join().unwrap().as_deref(), Some("Copied"));
        assert_eq!(super::toast_text(), None);
    }
}

/// A short confirmation on the shared message bar ("Sharing saved"; `ui::message_bar`).
pub fn toast(ctx: &egui::Context, text: &str) {
    starbase_design::ui::message_bar::say(ctx, "app", text, None);
}

/// A message with two buttons on the shared bar ("Ada added you to the shared drive Family   Open
/// Dismiss", card 303). `owner` reads the clicks with [`toast_first`] / [`toast_second`].
pub fn toast_two(ctx: &egui::Context, owner: &str, text: &str, first: &str, second: &str) {
    starbase_design::ui::message_bar::say_two(ctx, owner, text, first, second);
}

/// True once after `owner`'s message had its first button clicked.
pub fn toast_first(ctx: &egui::Context, owner: &str) -> bool {
    starbase_design::ui::message_bar::take_action(ctx, owner)
}

/// True once after `owner`'s two-button message had its second button clicked.
pub fn toast_second(ctx: &egui::Context, owner: &str) -> bool {
    starbase_design::ui::message_bar::take_second(ctx, owner)
}

/// The app-wide message showing now, if any (for the test hook).
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub fn toast_text() -> Option<String> {
    TOAST_SEEN.with_borrow(Clone::clone)
}

thread_local! {
    /// One per thread: tests run side by side, and one test's message showed up in another's page state (card 484).
    static TOAST_SEEN: std::cell::RefCell<Option<String>> = const { std::cell::RefCell::new(None) };
}

/// Draws the shared message bar (once a frame, however many screens call it) and names its
/// targets: `message-bar`, `message-bar:action`, `message-bar:close`.
pub fn show_message(ctx: &egui::Context) -> starbase_design::ui::MessageBarOut {
    show_message_in(ctx, None)
}

/// Like [`show_message`], on the bottom-left edge of `inside` (a dialog) when given.
pub fn show_message_in(ctx: &egui::Context, inside: Option<egui::Rect>) -> starbase_design::ui::MessageBarOut {
    let out = starbase_design::ui::message_bar::show_editor_in(ctx, inside);
    starbase_design::browser_print::frame(ctx);
    TOAST_SEEN.set(starbase_design::ui::message_bar::current(ctx).map(|m| m.text));
    name_message_targets(ctx, &out);
    out
}

/// Names a drawn message bar's parts for the test hook.
pub fn name_message_targets(ctx: &egui::Context, out: &starbase_design::ui::MessageBarOut) {
    let undo = out.action.filter(|_| out.undo);
    for (name, rect) in [
        ("message-bar", out.bar),
        ("message-bar:action", out.action),
        ("message-bar:second", out.second),
        ("message-bar:close", out.close),
        ("message:undo", undo),
    ] {
        if let Some(r) = rect {
            target(ctx, name, r);
        }
    }
}

/// Draws the current toast, if any. Call once a frame from a screen that can raise one.
pub fn show_toast(ctx: &egui::Context) {
    show_message(ctx);
}

/// A shared side panel's remembered state (`starbase_design::ui::side_panel`, card #54). On the web
/// the first call per panel puts back what [`remember_side`] saved in local storage, so the open
/// state and width survive a reload (desktop: eframe persists egui memory).
pub fn side_state(ctx: &egui::Context, id: &str) -> starbase_design::ui::SideState {
    #[cfg(target_arch = "wasm32")]
    {
        let done = egui::Id::unique(("side-panel-restored", id));
        if !ctx.data(|d| d.get_temp::<bool>(done).unwrap_or(false)) {
            ctx.data_mut(|d| d.insert_temp(done, true));
            if let Some(s) = web_sys::window()
                .and_then(|w| w.local_storage().ok().flatten())
                .and_then(|s| s.get_item(&format!("starbase.side.{id}")).ok().flatten())
                .and_then(|t| starbase_design::ui::SideState::from_text(&t))
            {
                starbase_design::ui::set_side_state(ctx, id, s);
            }
        }
    }
    starbase_design::ui::side_state(ctx, id)
}

/// Saves a side panel's open state and width for the next visit (web: local storage).
pub fn remember_side(ctx: &egui::Context, id: &str) {
    #[cfg(target_arch = "wasm32")]
    if let Some(s) = web_sys::window().and_then(|w| w.local_storage().ok().flatten()) {
        let _ = s.set_item(&format!("starbase.side.{id}"), &starbase_design::ui::side_state(ctx, id).to_text());
    }
    #[cfg(not(target_arch = "wasm32"))]
    let _ = (ctx, id);
}

#[cfg(test)]
mod switch_tests {
    /// Card 84: a settings row has its label and hint on the left, the switch on the right, and
    /// the switch flips on a click.
    #[test]
    fn switch_row_puts_label_left_switch_right_and_flips() {
        use egui_kittest::Harness;
        use egui_kittest::kittest::Queryable;
        let on = std::cell::Cell::new(false);
        let mut h = Harness::builder().with_size(egui::vec2(520.0, 200.0)).build_ui(|ui| {
            let mut v = on.get();
            super::switch_row(ui, "t:switch", "Dark appearance", "A grey hint.", &mut v, true);
            on.set(v);
        });
        h.run();
        let label = h.get_by_label("Dark appearance").rect();
        let hint = h.get_by_label("A grey hint.").rect();
        assert!(hint.top() >= label.bottom(), "hint sits below the label: {label:?} {hint:?}");
        let sw = h.get_by_role(egui::Role::CheckBox).rect();
        assert!(sw.left() > label.right() + 100.0, "switch on the right: {sw:?}");
        assert!((sw.width() - 40.0).abs() < 1.0 && (sw.height() - 22.0).abs() < 1.0, "{sw:?}");
        h.get_by_role(egui::Role::CheckBox).click();
        h.run();
        drop(h);
        assert!(on.get(), "one click turns it on");
    }

    #[test]
    fn disabled_switch_does_not_flip() {
        use egui_kittest::Harness;
        let on = std::cell::Cell::new(false);
        let mut h = Harness::builder().with_size(egui::vec2(520.0, 200.0)).build_ui(|ui| {
            let mut v = on.get();
            super::switch_row(ui, "t:switch", "Face recognition", "", &mut v, false);
            on.set(v);
        });
        h.run();
        use egui_kittest::kittest::Queryable;
        h.get_by_role(egui::Role::CheckBox).click();
        h.run();
        drop(h);
        assert!(!on.get());
    }
}

#[cfg(test)]
mod made_bar_tests {
    use egui::{Color32, Shape};

    fn rects(s: &Shape, out: &mut Vec<(Color32, f32)>) {
        match s {
            Shape::Rect(r) => out.push((r.fill, r.rect.width())),
            Shape::Vec(v) => v.iter().for_each(|s| rects(s, out)),
            _ => {}
        }
    }

    /// Card 293 S8: in Sheets' dark mode the "Made ... Open" bar has the same dark panel fill as in
    /// Docs and Slides (it went mid grey: the tooltip restyle caught it).
    #[test]
    fn made_bar_in_dark_mode_is_the_dark_panel_colour() {
        let want = starbase_design::ui::message_bar::editor_fill();
        let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(1280.0, 800.0)).allow_missing_glyphs().build_ui(|ui| {
            let ctx = ui.ctx().clone();
            if starbase_design::ui::message_bar::current(&ctx).is_none() {
                starbase_design::ui::editor_new::say_made(&ctx, "Untitled spreadsheet");
            }
            super::show_message(&ctx);
            super::style_tooltips(&ctx);
        });
        crate::theme::set_photo_dark(true);
        crate::theme::sync_dark(&h.ctx, true);
        let mut seen = Vec::new();
        let mut filled = false;
        for _ in 0..40 {
            h.step();
            let mut now = Vec::new();
            for cs in &h.output().shapes {
                rects(&cs.shape, &mut now);
            }
            filled |= now.iter().any(|(f, w)| *f == want && *w > 300.0);
            seen = now;
        }
        drop(h);
        crate::theme::set_photo_dark(false);
        assert!(filled, "a bar-wide rect filled {want:?}; rects in the last frame: {seen:?}");
    }
}
