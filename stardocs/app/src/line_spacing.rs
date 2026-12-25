//! The line spacing choices (card 619): what the selected paragraphs have now, for the ticks and the Custom
//! field of [`crate::shell::LINE_SPACING`], and the field itself. Spacing fixed in points ("exactly", "at
//! least", from Word files) is no multiple: nothing is ticked, the field is empty and a line says what it is.

use serde_json::{Value, json};
use wordcraft_doc::props::LineSpacing;
use wordcraft_ui_egui::WordApp;

use starbase_design::ui::step_box::step_text;

/// The smallest and largest line spacing the Custom field takes, and one press of minus or plus.
const LIMITS: (f64, f64) = (0.5, 10.0);
const STEP: f64 = 0.05;

/// The line spacing of the selected paragraphs, or none when they differ.
fn present(app: &WordApp) -> Option<LineSpacing> {
    let s = &app.session;
    let story = s.sel.focus.story;
    let mut each = wordcraft_engine::cmd::selected_paths(s)
        .into_iter()
        .filter_map(|path| s.doc.para(story, &path))
        .map(|p| s.doc.styles.resolve_para(&p.props).line_spacing);
    let first = each.next().unwrap_or_else(|| crate::shell::selection_para(app).line_spacing);
    let same = |l: LineSpacing| match (l, first) {
        // As the menu writes them: a Word file rounds a multiple to 240ths.
        (LineSpacing::Multiple(a), LineSpacing::Multiple(b)) => step_text(a.into()) == step_text(b.into()),
        _ => l == first,
    };
    each.all(same).then_some(first)
}

/// [`now`], kept until the document or the selection changes: with everything selected it reads every
/// paragraph, and an open menu asks for each of its rows in every frame.
fn read(app: &WordApp, ctx: &egui::Context) -> Option<LineSpacing> {
    #[derive(Clone)]
    struct Kept {
        document: u64,
        rev: u64,
        sel: wordcraft_engine::Selection,
        is: Option<LineSpacing>,
    }
    let (s, id) = (&app.session, egui::Id::unique("stardocs_line_spacing"));
    let fits = |k: &Kept| k.document == s.document_id() && k.rev == s.rev() && k.sel == s.sel;
    if let Some(k) = ctx.data(|d| d.get_temp::<Kept>(id)).filter(fits) {
        return k.is;
    }
    let is = present(app);
    let kept = Kept { document: s.document_id(), rev: s.rev(), sel: s.sel.clone(), is };
    ctx.data_mut(|d| {
        d.insert_temp(id, kept);
    });
    is
}

fn multiple(l: Option<LineSpacing>) -> Option<f64> {
    match l {
        Some(LineSpacing::Multiple(m)) => Some(m.into()),
        _ => None,
    }
}

/// Whether the choice with these command parameters is the one all selected paragraphs have.
pub fn is_chosen(app: &WordApp, ctx: &egui::Context, params: &Value) -> bool {
    let choice = params.get("value").and_then(Value::as_f64);
    choice.is_some() && multiple(read(app, ctx)).map(step_text) == choice.map(step_text)
}

/// The Custom row: the field with minus and plus. The menu stays open and the field keeps the keyboard.
pub fn custom_row(app: &mut WordApp, ui: &mut egui::Ui, inset: f32) {
    use starbase_design::ui::{Look, StepBox, step_box};
    let spacing = read(app, ui.ctx());
    let points = |v: f32| step_text(v.into());
    let limits = format!("From {} to {}", step_text(LIMITS.0), step_text(LIMITS.1));
    let note = match spacing {
        Some(LineSpacing::Exactly(v)) => format!("Now exactly {} pt", points(v)),
        Some(LineSpacing::AtLeast(v)) => format!("Now at least {} pt", points(v)),
        Some(LineSpacing::Multiple(_)) => limits,
        None => "The paragraphs differ".to_string(),
    };
    let refused = format!("Type {} to {}", step_text(LIMITS.0), step_text(LIMITS.1));
    let b = StepBox {
        name: "Custom line spacing",
        steps: ["Decrease line spacing", "Increase line spacing"],
        value: multiple(spacing),
        min: LIMITS.0,
        max: LIMITS.1,
        step: STEP,
        note: &note,
        refused: &refused,
    };
    let look = Look::pick(crate::theme::is_dark());
    let enabled = !crate::shell::greyed(app, "para.lineSpacing");
    let id = ui.scope_id().with("stardocs_custom_spacing");
    let out = ui
        .horizontal_top(|ui| {
            ui.add_space(inset);
            ui.add_enabled_ui(enabled, |ui| {
                ui.horizontal_top(|ui| {
                    // In line with the names of the choices above it.
                    ui.allocate_ui_with_layout(egui::vec2(64.0, 28.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        ui.set_min_width(64.0);
                        ui.label(egui::RichText::new("Custom").size(starbase_design::current::text::BODY).color(look.text));
                    });
                    ui.vertical(|ui| step_box(ui, look, id, &b)).inner
                })
                .inner
            })
            .inner
        })
        .inner;
    if let Some([minus, field, plus]) = out.rects {
        for (name, rect) in [("minus", minus), ("field", field), ("plus", plus)] {
            crate::shell::target(ui.ctx(), &format!("line-spacing:{name}"), rect);
        }
    }
    let done = match (out.chosen, out.undo) {
        (Some(v), _) => Some(("para.lineSpacing", json!({ "value": v }))),
        (None, Some(redo)) => Some((if redo { "edit.redo" } else { "edit.undo" }, json!({}))),
        (None, None) => None,
    };
    if let Some((id, params)) = done {
        crate::shell::run(app, id, params);
        // The page doesn't take the keyboard while the menu is open.
        app.canvas.want_focus = false;
    }
    if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
        app.canvas.want_focus = true;
    }
}
