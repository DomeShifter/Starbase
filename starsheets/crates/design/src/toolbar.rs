//! Card 646: the toolbar buttons that Docs, Sheets and Slides share, written once: name, icon, keys and
//! their order. As with [`crate::menus`], each app keeps its own list of buttons and its own commands; a
//! shared button in it is named from here, and [`check`] is what the app's test runs over its list. The
//! parts that look the same everywhere stand below: a row of the "..." menu, the zoom box, the font box.

use crate::menus::{self, Shared};
use crate::ui::{Dropdown, Look, menu_row_button, menu_sub_button, menu_words, tick_list};
use egui::{Color32, Image, Response, Ui, Vec2, vec2};

/// One toolbar button that means the same in every app.
#[derive(Debug, PartialEq, Eq)]
pub struct Tool {
    pub row: &'static Shared,
    /// The menu its row stands in: the keys can differ per app ([`menus::EXCEPTIONS`]).
    menu: &'static str,
    /// The words of its tip, where the menu's name alone says too little beside no other rows.
    words: &'static str,
}

impl Tool {
    /// The keys this app has for it.
    pub fn keys(&self, app: &str) -> &'static str {
        menus::keys(app, self.menu, self.row)
    }
    pub const fn words(&self) -> &'static str {
        if self.words.is_empty() { self.row.name } else { self.words }
    }
}

const fn tool(menu: &'static str, row: &'static Shared, words: &'static str) -> Tool {
    Tool { row, menu, words }
}

const fn only_here(name: &'static str, icon: &'static str, tip: &'static str) -> Shared {
    Shared { name, icon, keys: "", tip }
}

const TEXT: &str = "Format › Text";
const ALIGNING: &str = "Format › Align and indent";
const LISTS: &str = "Format › Bullets and numbering";

pub const UNDO: Tool = tool("Edit", &menus::UNDO, "");
pub const REDO: Tool = tool("Edit", &menus::REDO, "");
pub const PRINT: Tool = tool("File", &menus::PRINT, "");
pub const PAINT_FORMAT: Tool =
    tool("", &only_here("Paint format", "format_paint", "Copies the look of what is selected to what you click next."), "");
pub const ZOOM: Tool = tool("", &only_here("Zoom", "zoom_in", "How large everything is shown."), "");
pub const FONT: Tool = tool("", &only_here("Font", "text_fields", "The typeface of the selected text."), "Font family");
pub const SMALLER: Tool = tool("", &only_here("Decrease font size", "remove", "Makes the selected text a little smaller."), "");
pub const SIZE: Tool = tool("", &only_here("Font size", "format_size", "How large the selected text is."), "");
pub const LARGER: Tool = tool("", &only_here("Increase font size", "add", "Makes the selected text a little larger."), "");
pub const BOLD: Tool = tool(TEXT, &menus::BOLD, "");
pub const ITALIC: Tool = tool(TEXT, &menus::ITALIC, "");
pub const UNDERLINE: Tool = tool(TEXT, &menus::UNDERLINE, "");
pub const STRIKETHROUGH: Tool = tool(TEXT, &menus::STRIKETHROUGH, "");
pub const TEXT_COLOUR: Tool = tool("", &only_here("Text colour", "format_color_text", "The colour of the selected text."), "");
pub const HIGHLIGHT: Tool = tool("", &only_here("Highlight colour", "ink_highlighter", "The colour behind the selected text."), "");
pub const LINK: Tool = tool("Insert", &menus::LINK, "Insert link");
pub const COMMENT: Tool = tool("Insert", &menus::COMMENT, "Add comment");
pub const LEFT: Tool = tool(ALIGNING, &menus::LEFT, "Left align");
pub const CENTRE: Tool = tool(ALIGNING, &menus::CENTRE, "Centre align");
pub const RIGHT: Tool = tool(ALIGNING, &menus::RIGHT, "Right align");
pub const JUSTIFIED: Tool = tool(ALIGNING, &menus::JUSTIFIED, "");
pub const BULLETS: Tool = tool(LISTS, &menus::BULLETS, "");
pub const NUMBERS: Tool = tool(LISTS, &menus::NUMBERS, "");
pub const INDENT_LESS: Tool = tool(ALIGNING, &menus::INDENT_LESS, "");
pub const INDENT_MORE: Tool = tool(ALIGNING, &menus::INDENT_MORE, "");
pub const CLEAR_FORMATTING: Tool = tool("Format", &menus::CLEAR_FORMATTING, "");

/// The shared buttons in their order; a line stands before each group. An app's own buttons stand between
/// them (Slides' New slide even before Undo).
pub const GROUPS: &[&[&Tool]] = &[
    &[&UNDO, &REDO, &PRINT, &PAINT_FORMAT],
    &[&ZOOM],
    &[&FONT],
    &[&SMALLER, &SIZE, &LARGER],
    &[&BOLD, &ITALIC, &UNDERLINE, &STRIKETHROUGH, &TEXT_COLOUR, &HIGHLIGHT],
    &[&LINK, &COMMENT],
    &[&LEFT, &CENTRE, &RIGHT, &JUSTIFIED],
    &[&BULLETS, &NUMBERS, &INDENT_LESS, &INDENT_MORE, &CLEAR_FORMATTING],
];

/// One button of an app's toolbar, as that app shows it, for [`check`].
#[derive(Clone, Copy, Debug)]
pub struct Seen<'a> {
    pub name: &'a str,
    pub icon: &'a str,
    pub keys: &'a str,
    /// A line stands before it.
    pub line: bool,
}

/// What is wrong with `app`'s toolbar: a shared button with its own icon or keys, out of order, twice or
/// left out, or a line in the wrong place. `missing` holds the shared buttons this app has not got.
pub fn check(app: &str, seen: &[Seen], missing: &[&str]) -> Vec<String> {
    let mut bad = Vec::new();
    // Where each shared button stands, and in which group.
    let mut at: Vec<(usize, usize)> = Vec::new();
    for (g, t) in GROUPS.iter().enumerate().flat_map(|(g, tools)| tools.iter().map(move |t| (g, t))) {
        let name = t.row.name;
        let found: Vec<usize> = seen.iter().enumerate().filter(|(_, s)| s.name == name).map(|(i, _)| i).collect();
        match (found.as_slice(), missing.contains(&name)) {
            ([], false) => bad.push(format!("\"{name}\" is missing")),
            ([], true) => {}
            ([_, ..], true) => bad.push(format!("\"{name}\" is there, so take it off the list of missing buttons")),
            ([one], false) => at.push((*one, g)),
            ([_, _, ..], false) => bad.push(format!("\"{name}\" is there twice")),
        }
        for s in found.iter().filter_map(|i| seen.get(*i)) {
            if s.icon != t.row.icon {
                bad.push(format!("\"{name}\" has the icon {}, not {}", s.icon, t.row.icon));
            }
            if s.keys != t.keys(app) {
                bad.push(format!("\"{name}\" shows the keys \"{}\", not \"{}\"", s.keys, t.keys(app)));
            }
        }
    }
    for w in at.windows(2) {
        let [(a, ga), (b, gb)] = w else { continue };
        let (before, after) = (seen.get(*a).map_or("", |s| s.name), seen.get(*b).map_or("", |s| s.name));
        if a > b {
            bad.push(format!("\"{after}\" stands before \"{before}\""));
            continue;
        }
        let lines = seen.get(a + 1..=*b).unwrap_or_default().iter().filter(|s| s.line).count();
        if ga != gb && lines == 0 {
            bad.push(format!("no line between \"{before}\" and \"{after}\""));
        }
        if ga == gb && lines > 0 {
            bad.push(format!("a line between \"{before}\" and \"{after}\""));
        }
    }
    if seen.first().is_some_and(|s| s.line) {
        bad.push("a line stands first".into());
    }
    bad
}

/// How large a button is, its picture, and the space between two buttons.
pub const BUTTON: Vec2 = vec2(26.0, 28.0);
pub const PICTURE: f32 = 18.0;
pub const GAP: f32 = 2.0;

/// The round strip the buttons stand on, 36 high.
pub fn frame(fill: Color32) -> egui::Frame {
    egui::Frame::NONE.fill(fill).corner_radius(24.0).inner_margin(egui::Margin::symmetric(10, 4))
}

/// A button of the bar with a picture, filled with `on` while it is on. It is called `tip`.
pub fn tool_button(ui: &mut Ui, icon: Image<'static>, on: Option<Color32>, tip: &str) -> Response {
    ui.spacing_mut().button_padding = vec2(4.0, 2.0);
    let b = egui::Button::image(icon.fit_to_exact_size(vec2(PICTURE, PICTURE))).corner_radius(crate::current::radius::BUTTON).min_size(BUTTON);
    let r = ui.add(if let Some(c) = on { b.fill(c) } else { b });
    let enabled = ui.is_enabled();
    r.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, enabled, on.is_some(), tip));
    r.on_hover_text(tip)
}

/// The line before a group of buttons.
pub fn divider(ui: &mut Ui, colour: Color32) {
    ui.add_space(4.0);
    let (r, _) = ui.allocate_exact_size(vec2(1.0, 20.0), egui::Sense::hover());
    ui.painter().rect_filled(r, 0.0, colour);
    ui.add_space(4.0);
}

/// A button that didn't fit, as a row of the "..." menu: icon, name and keys, filled while it is on. With
/// `opens` it has an arrow and opens its own list beside it ([`crate::ui::menu_below`]).
pub fn more_row(ui: &mut Ui, look: &Look, icon: Option<Image<'static>>, name: &str, keys: &str, lit: bool, opens: bool) -> Response {
    let width = ui.available_width();
    let ink = if ui.is_enabled() { look.text } else { look.dim };
    let words = menu_words(ui, name, crate::current::text::BODY, ink);
    let b = if opens { menu_sub_button(icon, words, None, ink, width) } else { menu_row_button(icon, words, keys, ink) };
    let b = b.min_size(vec2(width, crate::ui::MENU_ROW_HEIGHT));
    let r = ui.add(if lit { b.fill(look.selected).frame_when_inactive(true) } else { b });
    let enabled = ui.is_enabled();
    r.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, enabled, lit, name));
    r
}

/// The percentages of the zoom list.
pub const ZOOMS: [u32; 7] = [50, 75, 90, 100, 125, 150, 200];
/// How wide the zoom box is, whatever it says.
pub const ZOOM_WIDTH: f32 = 66.0;
/// How wide the font box is: a longer name is cut short, and its tip has all of it.
pub const FONT_WIDTH: f32 = 96.0;

/// How large a page or slide is shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Zoom {
    /// As large as the window lets it be.
    Fit,
    Percent(u32),
}

impl Zoom {
    pub fn words(self) -> String {
        match self {
            Zoom::Fit => "Fit".into(),
            Zoom::Percent(p) => format!("{p}%"),
        }
    }
}

/// The zoom box itself; [`zoom_list`] is what it opens.
pub fn zoom_box(ui: &mut Ui, look: &Look, now: Zoom) -> Response {
    ui.add(Dropdown::quiet(look, now.words()).name(ZOOM.words()).width(ZOOM_WIDTH).height(28.0)).on_hover_text(ZOOM.words())
}

/// The rows of the zoom list, with a tick at the present one; what was chosen. `fit`: this app can fit the
/// page to the window.
pub fn zoom_list(ui: &mut Ui, look: &Look, now: Zoom, fit: bool) -> Option<Zoom> {
    let all = fit.then_some(Zoom::Fit).into_iter().chain(ZOOMS.map(Zoom::Percent));
    tick_list(ui, look, 110.0, all.map(|z| (z, z.words(), z == now)))
}

/// The font box showing `font`; the app opens its list from it.
pub fn font_box(ui: &mut Ui, look: &Look, font: &str) -> Response {
    let r = ui.add(Dropdown::quiet(look, if font.is_empty() { FONT.row.name } else { font }).name(FONT.words()).width(FONT_WIDTH).height(28.0));
    r.on_hover_text(if font.is_empty() { FONT.row.name.to_string() } else { format!("{}: {font}", FONT.row.name) })
}

#[cfg(test)]
#[path = "toolbar_tests.rs"]
mod tests;
