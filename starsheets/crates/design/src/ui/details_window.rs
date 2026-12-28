//! The window with what a file says about itself (card 628): fields that can be changed or only read, and a few
//! numbers. It knows no app: the caller says what the fields are and keeps what is typed.

use super::*;
use crate::half_written::WindowField;
use egui::text::CharIndex;
use egui::{Context, TextBuffer};

/// The window with its margins: 560 px.
const WIDTH: f32 = 560.0 - 2.0 * space::XL;
const GAP: f32 = space::L;
/// The numbers stand in this many columns.
const COLUMNS: usize = 3;
/// The most characters somebody can type in a field. A longer text that a file has already is kept.
pub const DETAIL_MOST: usize = 255;

/// Under a field in which somebody types while the file's own text for it changes.
pub const DETAIL_OVERTAKEN: &str = "This was changed meanwhile.";

/// One field.
pub struct DetailField<'a> {
    /// Its name for the tests and for [`DetailsOut::fields`].
    pub id: &'a str,
    pub name: &'a str,
    /// A dim line under it.
    pub hint: &'a str,
    /// What the file has.
    pub saved: &'a str,
    /// What stands in the box.
    pub typed: &'a mut String,
    /// A box to type in, else text to copy.
    pub editable: bool,
    /// Over the whole width; two others stand side by side.
    pub wide: bool,
    /// What to say when the file has a text here and the box is empty.
    pub emptied: &'a str,
    /// The file's text changed under what was typed.
    pub overtaken: bool,
}

impl DetailField<'_> {
    /// Whether Save would change it.
    fn differs(&self) -> bool {
        self.editable && self.typed != self.saved
    }

    fn is_emptied(&self) -> bool {
        self.editable && !self.emptied.is_empty() && !self.saved.trim().is_empty() && self.typed.trim().is_empty()
    }
}

pub struct DetailsWindow<'a> {
    pub title: &'a str,
    /// The dim line under the title.
    pub line: &'a str,
    /// Another number for each opening: the boxes start afresh, with nothing to undo from the last time.
    pub opening: u64,
    pub fields: Vec<DetailField<'a>>,
    /// A sentence under the fields; empty = none.
    pub note: &'a str,
    pub numbers: &'a [(&'a str, String)],
    /// Something changed that nobody has seen yet: the main button waits for the next frame.
    pub wait: bool,
}

pub struct DetailsOut {
    /// [`FormEnd::Main`] is Save when a field can be changed, else Close. A click outside does nothing.
    pub end: Option<FormEnd>,
    pub rect: Rect,
    /// Where the cross and the buttons are.
    pub places: Vec<(FormEnd, Rect)>,
    /// Where the fields' boxes and texts are.
    pub fields: Vec<(String, Rect)>,
}

/// Draws the window; `form` is kept by the caller, who also calls its `close` and `settle`.
pub fn details_window(ctx: &Context, look: &Look, form: &mut PickForm, mut w: DetailsWindow<'_>) -> DetailsOut {
    let options =
        FormOptions { id: "details", width: WIDTH, title: w.title, line: w.line, cross: true, outside_closes: false, enter: true, fill: None };
    let opening = form.is_opening();
    let out = form.show(
        ctx,
        look,
        &options,
        &mut w,
        |ui, w| w.body(ui, look, opening),
        |w| {
            if w.can_change() {
                FormButtons { main: Some(("Save", !w.wait && w.fields.iter().any(DetailField::differs))), others: vec![("Cancel", true)], left: None }
            } else {
                FormButtons { main: Some(("Close", !w.wait)), ..FormButtons::default() }
            }
        },
    );
    DetailsOut { end: out.end.filter(|e| *e != FormEnd::Outside), rect: out.rect, places: out.places, fields: out.inner }
}

impl DetailsWindow<'_> {
    fn can_change(&self) -> bool {
        self.fields.iter().any(|f| f.editable)
    }

    fn body(&mut self, ui: &mut Ui, look: &Look, opening: bool) -> Vec<(String, Rect)> {
        let mut places = Vec::new();
        let in_pairs = !self.can_change();
        let mut first = opening;
        let salt = self.opening;
        let mut rest = self.fields.as_mut_slice();
        while let Some(f) = rest.first() {
            let alone = (f.wide && !in_pairs) || rest.get(1).is_none_or(|next| next.wide && !in_pairs);
            let (row, after) = std::mem::take(&mut rest).split_at_mut(if alone { 1 } else { 2 });
            rest = after;
            let width = if row.iter().any(|f| f.wide) && !in_pairs { ui.available_width() } else { (ui.available_width() - GAP) / 2.0 };
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = GAP;
                for f in row.iter_mut() {
                    ui.vertical(|ui| {
                        ui.set_width(width);
                        let r = field(ui, look, f, salt);
                        if f.editable && std::mem::take(&mut first) {
                            r.request_focus();
                        }
                        places.push((f.id.to_string(), r.rect));
                    });
                }
            });
            // Under the row, over the whole width: half of it is too narrow for a sentence.
            for f in row.iter().filter(|f| f.is_emptied()) {
                ui.add_space(space::XS);
                sentence(ui, look, f.emptied);
            }
            ui.add_space(if in_pairs { space::M } else { space::S });
        }
        if !self.note.is_empty() {
            sentence(ui, look, self.note);
            ui.add_space(space::S);
        }
        ui.add_space(space::XS);
        let line = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover()).0;
        ui.painter().hline(line.x_range(), line.center().y, Stroke::new(1.0, look.edge.gamma_multiply(0.6)));
        ui.add_space(space::M);
        let width = (ui.available_width() - GAP * (COLUMNS - 1) as f32) / COLUMNS as f32;
        for row in self.numbers.chunks(COLUMNS) {
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = GAP;
                for (name, value) in row {
                    ui.vertical(|ui| {
                        ui.set_width(width);
                        ui.spacing_mut().item_spacing.y = space::XS;
                        ui.label(RichText::new(*name).size(text::NOTE).color(look.dim));
                        ui.add(copyable(RichText::new(value).size(text::BODY).color(look.text)).wrap());
                    });
                }
            });
            ui.add_space(space::S);
        }
        places
    }
}

/// The name, the box or the text, and the lines that belong to it alone.
fn field(ui: &mut Ui, look: &Look, f: &mut DetailField<'_>, salt: u64) -> Response {
    ui.spacing_mut().item_spacing.y = space::XS;
    let name = ui.label(RichText::new(f.name).size(text::BODY).color(look.text)).id;
    let r = if f.editable {
        text_field(ui, look, &format!("details_{salt}_{}", f.id), &mut WindowField(&mut OneLine(f.typed)), "").labelled_by(name)
    } else {
        let (words, ink) = if f.typed.is_empty() { ("None", look.dim) } else { (f.typed.as_str(), look.text) };
        ui.add(copyable(RichText::new(words).size(text::BODY).color(ink)).wrap())
    };
    if f.editable && !f.hint.is_empty() {
        ui.label(RichText::new(f.hint).size(text::NOTE).color(look.dim));
    }
    if f.editable && f.overtaken && f.typed != f.saved {
        ui.label(RichText::new(DETAIL_OVERTAKEN).size(text::NOTE).color(look.text));
    }
    r
}

/// The text of a box: one line, and nothing more goes in once it has [`DETAIL_MOST`] characters.
struct OneLine<'a>(&'a mut String);

impl TextBuffer for OneLine<'_> {
    fn is_mutable(&self) -> bool {
        true
    }

    fn as_str(&self) -> &str {
        self.0
    }

    fn insert_text(&mut self, text: &str, at: CharIndex) -> usize {
        let room = DETAIL_MOST.saturating_sub(self.0.chars().count());
        let line: String = one_line(text).chars().take(room).collect();
        self.0.insert_text(&line, at)
    }

    fn delete_char_range(&mut self, range: std::ops::Range<CharIndex>) {
        self.0.delete_char_range(range);
    }

    /// Undo in the box: what was there comes back whole, a long text of the file's too.
    fn replace_with(&mut self, text: &str) {
        *self.0 = text.to_owned();
    }

    fn type_id(&self) -> std::any::TypeId {
        std::any::TypeId::of::<OneLine<'static>>()
    }
}

/// Line breaks and tabs as one space each; other control characters have no place in a file's details.
fn one_line(text: &str) -> String {
    text.replace("\r\n", " ")
        .chars()
        .map(|c| if matches!(c, '\n' | '\r' | '\t' | '\u{2028}' | '\u{2029}') { ' ' } else { c })
        .filter(|c| !c.is_control())
        .collect()
}

#[cfg(test)]
#[path = "details_window_tests.rs"]
mod tests;
