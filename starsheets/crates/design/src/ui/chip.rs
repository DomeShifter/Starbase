//! Chips (card 124): the small rounded tags on a card face and in a field. A label chip is a
//! tinted pill with a dot in one of 12 automatic colours, picked from the label's name so the same
//! name always looks the same on every card, in every app, without storing anything. "Change
//! colour" ([`label_colour_swatches`]) lets the label menu pick one of the 12 instead (the app
//! stores that choice). An info chip ([`icon_chip`]) is an outlined pill with a small icon: a due
//! date, a checklist count.

use super::{Look, rgb};
use crate::current::text;
use egui::{Align2, Color32, CornerRadius, FontId, Response, Sense, Stroke, StrokeKind, Ui, pos2, vec2};

/// Chip height.
pub const CHIP_HEIGHT: f32 = 24.0;
/// Widest a label chip gets before its name is cut with "…" (the full name is in the tooltip).
pub const LABEL_MAX_W: f32 = 160.0;
const PAD: f32 = 10.0;
const DOT: f32 = 3.5;
const GAP: f32 = 6.0;
const ICON: f32 = 14.0;

/// One of the 12 label colours: its name (for the "Change colour" swatches), and text/dot + fill
/// on a light page, then on a dark page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LabelColour {
    pub name: &'static str,
    pub light: (crate::Hex, crate::Hex),
    pub dark: (crate::Hex, crate::Hex),
}

const fn c(name: &'static str, light: (crate::Hex, crate::Hex), dark: (crate::Hex, crate::Hex)) -> LabelColour {
    LabelColour { name, light, dark }
}

/// The 12 automatic label colours. Text on fill reads at 4.5:1 or better in both themes, and no two
/// are close (tests below).
pub const LABEL_COLOURS: [LabelColour; 12] = [
    c("Red", (0xC5221F, 0xFCE8E6), (0xF6AEA9, 0x4A2422)),
    c("Orange", (0xA94D06, 0xFDEBD9), (0xFDBA74, 0x4A3018)),
    c("Yellow", (0x7A5F00, 0xFBF1C7), (0xFDE047, 0x433A12)),
    c("Olive", (0x4A6B00, 0xEEF2D3), (0xC6D77A, 0x363D17)),
    c("Green", (0x137333, 0xE2F3E6), (0x81C995, 0x1E3A26)),
    c("Teal", (0x00695C, 0xDDF2EF), (0x7FD3C6, 0x173A36)),
    c("Cyan", (0x006D88, 0xDDF1F7), (0x6FDCF5, 0x15363F)),
    c("Blue", (0x1A5FD0, 0xE3EDFD), (0x8AB4F8, 0x1E3354)),
    c("Indigo", (0x3949AB, 0xE8EAF6), (0xB4BDF5, 0x2A2F55)),
    c("Purple", (0x7B1FA2, 0xF3E5F5), (0xDDA8F5, 0x3A2447)),
    c("Pink", (0xAD1457, 0xFCE4F0), (0xF48FD8, 0x47213A)),
    c("Brown", (0x6D4C41, 0xEFE7E3), (0xC4A28C, 0x3D2F29)),
];

/// The automatic colour of a label: a stable hash (FNV-1a) of its trimmed, lower-case name, so
/// "Mockup" and "mockup" match and every app agrees.
pub fn auto_label_colour(name: &str) -> usize {
    let mut h: u32 = 0x811C_9DC5;
    for b in name.trim().to_lowercase().bytes() {
        h ^= u32::from(b);
        h = h.wrapping_mul(0x0100_0193);
    }
    (h % LABEL_COLOURS.len() as u32) as usize
}

/// The colour a label shows: `chosen` (from "Change colour", out-of-range ignored), else automatic.
pub fn label_colour_index(name: &str, chosen: Option<usize>) -> usize {
    chosen.filter(|i| *i < LABEL_COLOURS.len()).unwrap_or_else(|| auto_label_colour(name))
}

/// (text/dot, fill) of a label in the light or dark theme.
pub fn label_colours(name: &str, chosen: Option<usize>, dark: bool) -> (Color32, Color32) {
    let c = LABEL_COLOURS[label_colour_index(name, chosen)];
    let (fg, bg) = if dark { c.dark } else { c.light };
    (rgb(fg), rgb(bg))
}

/// A label chip: tinted pill, coloured dot, the name (cut at [`LABEL_MAX_W`] with a tooltip).
/// `chosen` is the label's "Change colour" pick, if any. Clickable (for a label menu); a viewer can
/// ignore the click.
pub fn label_chip(ui: &mut Ui, name: &str, chosen: Option<usize>) -> Response {
    chip_body(ui, name, chosen, false).0
}

/// A label chip with a ✕ at its end, for a label field: `(chip, cleared)`.
pub fn label_chip_removable(ui: &mut Ui, name: &str, chosen: Option<usize>) -> (Response, bool) {
    chip_body(ui, name, chosen, true)
}

/// A label chip as it is painted: its colours and its text, cut to fit.
struct Laid {
    text: Color32,
    fill: Color32,
    /// The outline of a tag without a colour.
    edge: Option<Color32>,
    dot: bool,
    galley: std::sync::Arc<egui::Galley>,
    cut: bool,
    width: f32,
}

fn lay(ui: &Ui, name: &str, (text, fill): (Color32, Color32), edge: Option<Color32>, bold: bool, removable: bool, most: f32) -> Laid {
    let font = if bold { crate::header::bold(ui.ctx(), text::CHIP) } else { FontId::proportional(text::CHIP) };
    let x_w = if removable { GAP + ICON } else { 0.0 };
    let dot = edge.is_none();
    let dot_w = if dot { DOT * 2.0 + GAP } else { 0.0 };
    let (galley, cut) = super::one_line(ui.painter(), name, font, text, most.min(LABEL_MAX_W) - PAD * 2.0 - dot_w - x_w);
    let width = PAD * 2.0 + dot_w + galley.size().x + x_w;
    Laid { text, fill, edge, dot, galley, cut, width }
}

fn paint(p: &egui::Painter, rect: egui::Rect, laid: &Laid) {
    let round = CornerRadius::same((CHIP_HEIGHT / 2.0) as u8);
    match laid.edge {
        Some(edge) => p.rect(rect.shrink(0.5), round, laid.fill, Stroke::new(1.0, edge), StrokeKind::Inside),
        None => p.rect_filled(rect, round, laid.fill),
    };
    let mut x = rect.left() + PAD;
    if laid.dot {
        p.circle_filled(pos2(x + DOT, rect.center().y), DOT, laid.text);
        x += DOT * 2.0 + GAP;
    }
    p.galley(pos2(x, rect.center().y - laid.galley.size().y / 2.0), laid.galley.clone(), laid.text);
}

fn chip_body(ui: &mut Ui, name: &str, chosen: Option<usize>, removable: bool) -> (Response, bool) {
    let laid = lay(ui, name, label_colours(name, chosen, ui.visuals().dark_mode), None, false, removable, LABEL_MAX_W);
    chip_response(ui, name, &laid, removable.then_some("Clear label"))
}

/// `remove`: what the ✕ at the end says; without it there is none.
fn chip_response(ui: &mut Ui, name: &str, laid: &Laid, remove: Option<&str>) -> (Response, bool) {
    let (rect, response) = ui.allocate_exact_size(vec2(laid.width, CHIP_HEIGHT), Sense::click());
    let mut cleared = false;
    if ui.is_rect_visible(rect) {
        let p = ui.painter();
        paint(p, rect, laid);
        if let Some(tip) = remove {
            let x = egui::Rect::from_center_size(pos2(rect.right() - PAD - ICON / 2.0 + 2.0, rect.center().y), vec2(ICON, ICON));
            let hit = ui.interact(x, response.id.with("clear"), Sense::click());
            let s = Stroke::new(1.5, laid.text);
            let r = x.shrink(3.5);
            p.line_segment([r.left_top(), r.right_bottom()], s);
            p.line_segment([r.right_top(), r.left_bottom()], s);
            cleared = hit.on_hover_text(tip).clicked();
        }
    }
    let response = if laid.cut { response.on_hover_text(name) } else { response };
    (response, cleared)
}

/// How a tag of a field is coloured (card 595).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TagColour {
    /// From its name, as a label.
    Automatic,
    /// Outlined, dim words, no dot.
    #[default]
    Plain,
    /// One of [`LABEL_COLOURS`].
    Chosen(usize),
}

/// A tag of a field on a card: its name and how it looks.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Tag {
    pub name: String,
    pub colour: TagColour,
    /// Filled with its strong colour and in bold, so nobody misses it.
    pub stand_out: bool,
}

/// (text, fill, outline) of a tag.
fn tag_colours(look: &Look, tag: &Tag, dark: bool) -> (Color32, Color32, Option<Color32>) {
    let (strong, tint) = match tag.colour {
        TagColour::Plain if !tag.stand_out => return (look.dim, Color32::TRANSPARENT, Some(look.edge.gamma_multiply(0.45))),
        TagColour::Plain => (look.dim, look.card),
        TagColour::Automatic => label_colours(&tag.name, None, dark),
        TagColour::Chosen(i) => label_colours(&tag.name, Some(i), dark),
    };
    if tag.stand_out { (look.card, strong, None) } else { (strong, tint, None) }
}

fn lay_tag(ui: &Ui, look: &Look, tag: &Tag, removable: bool, most: f32) -> Laid {
    let (text, fill, edge) = tag_colours(look, tag, ui.visuals().dark_mode);
    lay(ui, &tag.name, (text, fill), edge, tag.stand_out, removable, most)
}

/// A tag's chip. `remove`: what the ✕ at its end says ("Take off"); `None` = no ✕. Returns the chip
/// and whether the ✕ was clicked.
pub fn tag_chip(ui: &mut Ui, look: &Look, tag: &Tag, remove: Option<&str>) -> (Response, bool) {
    let laid = lay_tag(ui, look, tag, remove.is_some(), LABEL_MAX_W);
    chip_response(ui, &tag.name, &laid, remove)
}

/// How wide [`tag_chip`] will be.
pub fn tag_width(ui: &Ui, look: &Look, tag: &Tag, removable: bool) -> f32 {
    lay_tag(ui, look, tag, removable, LABEL_MAX_W).width
}

/// A tag painted in a row that is itself the button (a list), at most `most` wide.
pub(super) fn paint_tag(ui: &Ui, look: &Look, left: egui::Pos2, tag: &Tag, most: f32) {
    let laid = lay_tag(ui, look, tag, false, most);
    paint(ui.painter(), egui::Rect::from_min_size(left - vec2(0.0, CHIP_HEIGHT / 2.0), vec2(laid.width, CHIP_HEIGHT)), &laid);
}

/// The round button with a tag's colour in the list of tags: 20 px, ringed in its strong colour and
/// filled as the tag is.
pub fn tag_colour_button(ui: &mut Ui, look: &Look, tag: &Tag) -> Response {
    let (rect, r) = ui.allocate_exact_size(vec2(24.0, 24.0), Sense::click());
    let (text, fill, edge) = tag_colours(look, tag, ui.visuals().dark_mode);
    let p = ui.painter();
    if r.hovered() {
        p.circle_filled(rect.center(), 12.0, look.hover);
    }
    let ring = if tag.stand_out { fill } else { edge.map_or(text, |_| look.edge) };
    p.circle(rect.center(), 9.0, fill, Stroke::new(2.0, ring));
    r.on_hover_text("Colour")
}

/// The small icon an [`icon_chip`] starts with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChipIcon {
    None,
    /// A due date.
    Calendar,
    /// A checklist count.
    Check,
}

/// How an [`icon_chip`] is coloured.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChipTone {
    /// Outline, dim text: an ordinary date or count.
    Plain,
    /// Accent fill: "Today".
    Accent,
    /// Error red fill: overdue (the chip's words say so too).
    Danger,
}

/// The width of an [`icon_chip`] without an icon.
pub fn chip_width(ui: &Ui, words: &str) -> f32 {
    ui.painter().layout_no_wrap(words.to_string(), FontId::proportional(text::CHIP), Color32::PLACEHOLDER).size().x + PAD * 2.0
}

/// An outlined info chip: icon + words, e.g. a due date or "1/3".
pub fn icon_chip(ui: &mut Ui, look: &Look, icon: ChipIcon, words: &str, tone: ChipTone) -> Response {
    let dark = ui.visuals().dark_mode;
    let error = if dark { look.danger } else { rgb(crate::current::house::ERROR) };
    let (fg, fill, edge) = match tone {
        ChipTone::Plain => (look.dim, Color32::TRANSPARENT, look.edge.gamma_multiply(0.45)),
        ChipTone::Accent => (look.accent, look.selected, look.selected),
        ChipTone::Danger => (error, error.gamma_multiply(if dark { 0.22 } else { 0.12 }), Color32::TRANSPARENT),
    };
    // In dark mode the accent fill is dark: lift the accent text so it reads.
    let fg = if dark && tone == ChipTone::Accent { look.text } else { fg };
    let font = FontId::proportional(text::CHIP);
    let galley = ui.painter().layout_no_wrap(words.to_string(), font, fg);
    let icon_w = if icon == ChipIcon::None { 0.0 } else { ICON + GAP };
    let w = PAD * 2.0 + icon_w + galley.size().x;
    let (rect, response) = ui.allocate_exact_size(vec2(w, CHIP_HEIGHT), Sense::hover());
    if ui.is_rect_visible(rect) {
        let p = ui.painter();
        let round = CornerRadius::same((CHIP_HEIGHT / 2.0) as u8);
        p.rect(rect.shrink(0.5), round, fill, Stroke::new(1.0, edge), StrokeKind::Inside);
        let ic = egui::Rect::from_center_size(pos2(rect.left() + PAD + ICON / 2.0, rect.center().y), vec2(ICON, ICON));
        let s = Stroke::new(1.3, fg);
        match icon {
            ChipIcon::None => {}
            ChipIcon::Calendar => {
                let r = ic.shrink2(vec2(1.0, 2.0));
                p.rect_stroke(r, CornerRadius::same(2), s, StrokeKind::Inside);
                let y = r.top() + 3.5;
                p.line_segment([pos2(r.left(), y), pos2(r.right(), y)], s);
            }
            ChipIcon::Check => {
                let r = ic.shrink(1.0);
                p.rect_stroke(r, CornerRadius::same(2), s, StrokeKind::Inside);
                let a = pos2(r.left() + 3.0, r.center().y);
                let b = pos2(r.left() + 5.5, r.bottom() - 3.5);
                let e = pos2(r.right() - 3.0, r.top() + 3.5);
                p.line_segment([a, b], s);
                p.line_segment([b, e], s);
            }
        }
        p.galley(pos2(rect.left() + PAD + icon_w, rect.center().y - galley.size().y / 2.0), galley, fg);
    }
    response
}

/// The due-date chip for a stored due text (see [`crate::days::due`]); `None` draws nothing.
pub fn due_chip(ui: &mut Ui, look: &Look, due: Option<&crate::days::Due>) -> Option<Response> {
    let due = due?;
    let tone = match due {
        crate::days::Due::Today => ChipTone::Accent,
        crate::days::Due::Overdue(_) => ChipTone::Danger,
        _ => ChipTone::Plain,
    };
    Some(icon_chip(ui, look, ChipIcon::Calendar, &due.words(), tone))
}

/// "Change colour" for a label menu: an "Automatic" circle (the name's own colour, ringed) then the
/// 12 colours as 20 px filled circles. Returns each circle's response (Automatic first) and sets
/// `chosen` on a click. Name the circles for tests as `<prefix>:auto` / `<prefix>:<colour name>`.
pub fn label_colour_swatches(ui: &mut Ui, look: &Look, name: &str, chosen: &mut Option<usize>) -> Vec<Response> {
    let mut out = Vec::with_capacity(LABEL_COLOURS.len() + 1);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(GAP, GAP);
        for i in std::iter::once(None).chain((0..LABEL_COLOURS.len()).map(Some)) {
            let r = swatch(ui, look, name, i, *chosen == i);
            if r.clicked() {
                *chosen = i;
            }
            out.push(r);
        }
    });
    out
}

/// One colour circle; `i` = `None` is "Automatic".
fn swatch(ui: &mut Ui, look: &Look, name: &str, i: Option<usize>, on: bool) -> Response {
    let dark = ui.visuals().dark_mode;
    let c = LABEL_COLOURS[i.unwrap_or_else(|| auto_label_colour(name))];
    let fill = rgb(if dark { c.dark.0 } else { c.light.0 });
    let (rect, r) = ui.allocate_exact_size(vec2(24.0, 24.0), Sense::click());
    let p = ui.painter();
    if r.hovered() {
        p.circle_filled(rect.center(), 12.0, look.hover);
    }
    p.circle_filled(rect.center(), 10.0, fill);
    if i.is_none() {
        p.text(rect.center(), Align2::CENTER_CENTER, "A", FontId::proportional(11.0), if dark { look.card } else { Color32::WHITE });
    }
    if on {
        p.circle_stroke(rect.center(), 11.5, Stroke::new(2.0, look.text));
    }
    r.on_hover_text(i.map_or("Automatic", |i| LABEL_COLOURS[i].name))
}

/// What [`tag_look`] drew: the 12 circles, "No colour" and the tick.
pub struct TagLookOut {
    pub colours: Vec<Response>,
    pub plain: Response,
    pub stand_out: Response,
    pub changed: bool,
}

/// How one tag looks, to be chosen: the tag itself on top, six colours to a row, "No colour" and
/// "Stand out".
pub fn tag_look(ui: &mut Ui, look: &Look, tag: &mut Tag) -> TagLookOut {
    let before = tag.clone();
    tag_chip(ui, look, tag, None);
    ui.add_space(crate::current::space::S);
    ui.label(egui::RichText::new("Colour").size(text::BODY).color(look.text));
    let mut colours = Vec::with_capacity(LABEL_COLOURS.len());
    for row in 0..2 {
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 12.0;
            for i in row * 6..row * 6 + 6 {
                let r = swatch(ui, look, &tag.name, Some(i), tag.colour == TagColour::Chosen(i));
                if r.clicked() {
                    tag.colour = TagColour::Chosen(i);
                }
                colours.push(r);
            }
        });
    }
    let (plain, _) = tag_chip(ui, look, &Tag { name: "No colour".into(), ..Tag::default() }, None);
    if tag.colour == TagColour::Plain {
        ui.painter().rect_stroke(plain.rect.expand(2.0), CornerRadius::same(14), Stroke::new(2.0, look.text), StrokeKind::Inside);
    }
    if plain.clicked() {
        tag.colour = TagColour::Plain;
    }
    ui.add_space(crate::current::space::S);
    let stand_out = super::tick_box(ui, look, &mut tag.stand_out, "Stand out");
    ui.horizontal(|ui| {
        ui.add_space(stand_out.rect.height().max(20.0) + crate::current::space::S - ui.spacing().item_spacing.x);
        ui.label(egui::RichText::new("Fills the tag, so you can't miss it").size(text::NOTE).color(look.dim));
    });
    TagLookOut { colours, plain, stand_out, changed: *tag != before }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lum(hex: crate::Hex) -> f64 {
        let ch = |v: u32| {
            let s = f64::from(v) / 255.0;
            if s <= 0.03928 { s / 12.92 } else { ((s + 0.055) / 1.055).powf(2.4) }
        };
        0.2126 * ch(hex >> 16 & 255) + 0.7152 * ch(hex >> 8 & 255) + 0.0722 * ch(hex & 255)
    }

    fn contrast(a: crate::Hex, b: crate::Hex) -> f64 {
        let (x, y) = (lum(a), lum(b));
        (x.max(y) + 0.05) / (x.min(y) + 0.05)
    }

    #[test]
    fn label_colours_read_in_light_and_dark() {
        for c in LABEL_COLOURS {
            assert!(contrast(c.light.0, c.light.1) >= 4.5, "{} light {:.2}", c.name, contrast(c.light.0, c.light.1));
            assert!(contrast(c.dark.0, c.dark.1) >= 4.5, "{} dark {:.2}", c.name, contrast(c.dark.0, c.dark.1));
            // The chip stands off the page in both themes.
            assert!(contrast(c.light.0, 0xFFFFFF) >= 4.5, "{} text on a white card", c.name);
        }
    }

    #[test]
    fn label_colours_differ_at_a_glance() {
        let rgb3 = |h: crate::Hex| [f64::from(h >> 16 & 255), f64::from(h >> 8 & 255), f64::from(h & 255)];
        for (i, a) in LABEL_COLOURS.iter().enumerate() {
            for b in &LABEL_COLOURS[i + 1..] {
                for (x, y) in [(a.light.0, b.light.0), (a.dark.0, b.dark.0)] {
                    let (x, y) = (rgb3(x), rgb3(y));
                    let d = ((x[0] - y[0]).powi(2) + (x[1] - y[1]).powi(2) + (x[2] - y[2]).powi(2)).sqrt();
                    assert!(d >= 40.0, "{} vs {} only {d:.0} apart", a.name, b.name);
                }
            }
        }
    }

    #[test]
    fn automatic_colour_is_stable_and_ignores_case() {
        assert_eq!(auto_label_colour("Mockup"), auto_label_colour(" mockup "));
        // Fixed values: changing the hash would recolour every board's labels.
        assert_eq!(auto_label_colour(""), 0x811C_9DC5 % 12);
        let names = ["design", "idea", "code", "bug", "docs", "Mockup", "urgent", "later", "ops", "ux", "test", "web"];
        let used: std::collections::BTreeSet<usize> = names.iter().map(|n| auto_label_colour(n)).collect();
        assert!(used.len() >= 6, "a dozen everyday names spread over the palette: {used:?}");
        assert_eq!(label_colour_index("design", Some(3)), 3);
        assert_eq!(label_colour_index("design", Some(99)), auto_label_colour("design"));
    }

    fn harness(dark: bool, f: impl FnMut(&mut Ui) + 'static) -> egui_kittest::Harness<'static> {
        let mut h = egui_kittest::Harness::builder().with_size(vec2(400.0, 120.0)).build_ui(f);
        h.ctx.set_visuals(if dark { egui::Visuals::dark() } else { egui::Visuals::light() });
        h.run();
        h
    }

    #[test]
    fn long_label_is_cut_and_the_chips_keep_their_height() {
        let sizes = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
        for dark in [false, true] {
            let s = sizes.clone();
            harness(dark, move |ui| {
                let look = Look::pick(ui.visuals().dark_mode);
                ui.horizontal(|ui| {
                    let a = label_chip(ui, "design", None);
                    let b = label_chip(ui, &"very long label ".repeat(10), None);
                    let (c, _) = label_chip_removable(ui, "code", None);
                    let d = due_chip(ui, look, Some(&crate::days::Due::Overdue("28 Nov".into()))).unwrap();
                    let e = icon_chip(ui, look, ChipIcon::Check, "1/3", ChipTone::Plain);
                    s.borrow_mut().push([a.rect, b.rect, c.rect, d.rect, e.rect]);
                });
            });
        }
        for row in sizes.borrow().iter() {
            for r in row {
                assert_eq!(r.height(), CHIP_HEIGHT);
            }
            assert!(row[1].width() <= LABEL_MAX_W + 0.5, "cut at 160 px: {}", row[1].width());
            assert!(row[2].width() > row[0].width() - 20.0, "the ✕ adds room");
        }
    }

    /// Card 595: a filled tag reads as well as a tinted one, in every colour and both looks.
    #[test]
    fn a_tag_that_stands_out_is_readable() {
        for (look, dark) in [(Look::LIGHT, false), (Look::DARK, true)] {
            for colour in (0..12).map(TagColour::Chosen).chain([TagColour::Plain]) {
                let tag = Tag { name: "Waiting".into(), colour, stand_out: true };
                let (text, fill, edge) = tag_colours(&look, &tag, dark);
                let hex = |c: Color32| u32::from(c.r()) << 16 | u32::from(c.g()) << 8 | u32::from(c.b());
                assert!(contrast(hex(text), hex(fill)) >= 4.5, "{colour:?} dark {dark}: {:.2}", contrast(hex(text), hex(fill)));
                assert!(edge.is_none());
            }
        }
    }

    /// Card 595: a tag without a colour looks like the outlined chips beside it: no dot, no fill.
    #[test]
    fn a_tag_without_a_colour_is_as_wide_as_an_info_chip() {
        harness(false, |ui| {
            let look = Look::LIGHT;
            let (tag, _) = tag_chip(ui, &look, &Tag { name: "Small".into(), ..Tag::default() }, None);
            let chip = icon_chip(ui, &look, ChipIcon::None, "Small", ChipTone::Plain);
            assert!((tag.rect.width() - chip.rect.width()).abs() < 0.5 && tag.rect.height() == chip.rect.height());
            let coloured = Tag { name: "Small".into(), colour: TagColour::Chosen(7), stand_out: false };
            assert!((tag_width(ui, &look, &coloured, false) - tag.rect.width() - DOT * 2.0 - GAP).abs() < 0.5);
        });
    }

    #[test]
    fn change_colour_swatches_pick_and_reset() {
        let chosen = std::rc::Rc::new(std::cell::RefCell::new(None::<usize>));
        let rects = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
        let (c, r) = (chosen.clone(), rects.clone());
        let mut h = egui_kittest::Harness::builder().with_size(vec2(400.0, 120.0)).build_ui(move |ui| {
            let mut pick = *c.borrow();
            let out = label_colour_swatches(ui, &Look::LIGHT, "design", &mut pick);
            *c.borrow_mut() = pick;
            *r.borrow_mut() = out.iter().map(|x| x.rect).collect::<Vec<_>>();
        });
        h.run();
        assert_eq!(rects.borrow().len(), 13, "Automatic + 12");
        let blue = rects.borrow()[8].center();
        h.input_mut().events.push(egui::Event::PointerMoved(blue));
        h.run();
        for pressed in [true, false] {
            h.input_mut().events.push(egui::Event::PointerButton {
                pos: blue,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: Default::default(),
            });
            h.run();
        }
        assert_eq!(*chosen.borrow(), Some(7), "Blue");
        let auto = rects.borrow()[0].center();
        h.input_mut().events.push(egui::Event::PointerMoved(auto));
        h.run();
        for pressed in [true, false] {
            h.input_mut().events.push(egui::Event::PointerButton {
                pos: auto,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: Default::default(),
            });
            h.run();
        }
        assert_eq!(*chosen.borrow(), None, "back to automatic");
    }
}
