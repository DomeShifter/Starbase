//! Google Sheets' calculation preview: while a formula is being typed, a small bubble over the
//! cell shows what it gives so far: of the whole formula, or of the selected part of it. An
//! unfinished formula is closed off first (open brackets and quotes closed, a dangling operator
//! dropped). The × hides it until the edit ends.

use egui::{Align2, Color32, RichText, vec2};
use gridcraft_engine::core::Value;
use gridcraft_ui_egui::SheetApp;

#[derive(Default)]
pub struct CalcPreview {
    /// (text evaluated, shown result) for the current edit.
    cache: Option<(String, Option<String>)>,
    hidden_for: Option<(u64, gridcraft_engine::core::CellRef)>,
}

impl CalcPreview {
    pub fn ui(&mut self, app: &SheetApp, ui: &mut egui::Ui) {
        let Some(ed) = app.editor.as_ref() else {
            self.cache = None;
            self.hidden_for = None;
            return;
        };
        if !ed.text.starts_with('=') || self.hidden_for == Some((ed.doc, ed.cell)) {
            return;
        }
        // The selected part, when there is one inside the formula; else everything after `=`.
        let chars: Vec<char> = ed.text.chars().collect();
        let (lo, hi) = (ed.caret.min(ed.anchor), ed.caret.max(ed.anchor).min(chars.len()));
        let part: String = if hi > lo && lo >= 1 { chars[lo..hi].iter().collect() } else { chars[1..].iter().collect() };
        if self.cache.as_ref().is_none_or(|(k, _)| *k != part) {
            let shown = app.session.active().and_then(|d| {
                let body = complete(&part)?;
                gridcraft_engine::formula::parse(&body).ok()?;
                let v = gridcraft_engine::calc::evaluate(&d.wb, ed.sheet, ed.cell, &body);
                // A half-typed name (`=SUM(` → `SUM`) gives #NAME?: Sheets shows nothing then.
                (v != Value::Error(gridcraft_engine::core::CellError::Name)).then(|| show(&v))
            });
            self.cache = Some((part, shown));
        }
        let Some((_, Some(text))) = self.cache.clone() else { return };
        let Some(cell) = crate::linkcard::cell_rect(app, ed.cell) else { return };
        let (at, pivot) =
            place(cell, editor_rect(ui.ctx()).filter(|r| (r.min - cell.min).length() < 2.0).unwrap_or(cell), bar_bottom(ui.ctx()), height(ui.ctx()));
        let mut close = false;
        egui::Area::new(egui::Id::unique("starsheets_calc_preview")).fixed_pos(at).pivot(pivot).order(egui::Order::Tooltip).show(ui.ctx(), |ui| {
            crate::house::bubble_frame().show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(&text).size(14.0).color(Color32::from_rgb(0x1A, 0x73, 0xE8)));
                    if ui.add(crate::house::quiet("×")).on_hover_text("Hide").clicked() {
                        close = true;
                    }
                });
            });
        });
        if close {
            self.hidden_for = Some((ed.doc, ed.cell));
        }
    }
}

/// The bubble's height last frame (a first guess before it has been shown).
fn height(ctx: &egui::Context) -> f32 {
    ctx.memory(|m| m.area_rect(egui::Id::unique("starsheets_calc_preview"))).map_or(30.0, |r| r.height())
}

/// The bottom of the formula bar: the bubble never covers it (card 307).
pub(crate) fn bar_bottom(ctx: &egui::Context) -> f32 {
    let bar = gridcraft_ui_egui::formula_bar::BarLayout::get(ctx);
    if bar.field.is_positive() { bar.field.bottom() + 3.0 } else { f32::NEG_INFINITY }
}

/// The in-cell editor (it widens as the formula grows), while an edit is shown in the cell.
fn editor_rect(ctx: &egui::Context) -> Option<egui::Rect> {
    ctx.data(|d| d.get_temp::<egui::Rect>(egui::Id::unique("gridcraft.cell_editor.rect")))
}

/// Where the bubble goes: above the cell as in Sheets; when that would reach the formula bar (a
/// cell in the top rows), beside the edited text instead, level with it, so it covers
/// neither the bar nor what is being typed (the argument hint sits under the cell).
pub(crate) fn place(cell: egui::Rect, editor: egui::Rect, bar_bottom: f32, height: f32) -> (egui::Pos2, Align2) {
    let above = cell.left_top() + vec2(cell.width().min(160.0) * 0.6, -4.0);
    if above.y - height >= bar_bottom {
        (above, Align2::LEFT_BOTTOM)
    } else {
        // Bottom level with the edited text's bottom, so it stays clear of the hint below it.
        (egui::pos2(editor.right().max(cell.right()) + 6.0, editor.bottom().max(bar_bottom + height)), Align2::LEFT_BOTTOM)
    }
}

/// An unfinished formula made whole enough to work out: a dangling operator or comma dropped,
/// an open quote and open brackets closed. None when there's nothing to work out yet.
pub fn complete(part: &str) -> Option<String> {
    let mut s = part.trim_end().to_string();
    while let Some(c) = s.chars().last() {
        if "+-*/^&=<>,(".contains(c) {
            s.pop();
            s = s.trim_end().to_string();
        } else {
            break;
        }
    }
    if s.trim().is_empty() {
        return None;
    }
    let mut depth = 0i32;
    let mut in_text = false;
    for c in s.chars() {
        match c {
            '"' => in_text = !in_text,
            '(' if !in_text => depth += 1,
            ')' if !in_text => depth -= 1,
            _ => {}
        }
    }
    if in_text {
        s.push('"');
    }
    if depth < 0 {
        return None;
    }
    s.push_str(&")".repeat(depth as usize));
    Some(s)
}

/// A result as the bubble shows it: the value, or the first value of an array with "…".
fn show(v: &Value) -> String {
    match v {
        Value::Array(a) => {
            let first = a.data.first().map(Value::display).unwrap_or_default();
            if a.data.len() > 1 { format!("{first} …") } else { first }
        }
        Value::Empty => "0".into(),
        v => v.display(),
    }
}

#[cfg(test)]
mod tests {
    use super::complete;

    #[test]
    fn unfinished_formulas_are_closed_off() {
        assert_eq!(complete("SUM(A1:A6)+(22+22)*").as_deref(), Some("SUM(A1:A6)+(22+22)"));
        assert_eq!(complete("(SUM(A1:A6").as_deref(), Some("(SUM(A1:A6))"));
        assert_eq!(complete("CONCAT(\"ab").as_deref(), Some("CONCAT(\"ab\")"));
        assert_eq!(complete("SUM(").as_deref(), Some("SUM"));
        assert_eq!(complete("  "), None);
    }
}

/// Card 307: while a formula is typed, the cell shows it, in step with the formula bar both ways,
/// and the argument hint and the result bubble cover neither the typed text nor the bar.
#[cfg(test)]
mod incell_echo_tests {
    use super::CalcPreview;
    use egui::{Id, Rect, vec2};
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;
    use gridcraft_engine::Session;
    use gridcraft_engine::core::CellRef;
    use gridcraft_ui_egui::{Services, SheetApp};
    use serde_json::json;

    type St = (SheetApp, CalcPreview);

    /// A sheet with £405 in K2 (as on the card), K2 selected.
    fn harness() -> Harness<'static, St> {
        let mut session = Session::new();
        session.new_workbook();
        session.execute("cell.set", json!({"cell": "K2", "input": "405"})).unwrap();
        session.execute("selection.set", json!({"cell": "K2"})).unwrap();
        let app = SheetApp::new(session, Services::default());
        let mut h = Harness::builder().with_size(vec2(1280.0, 800.0)).with_accessibility_check(false).build_ui_state(
            |ui, st: &mut St| {
                let ctx = ui.ctx().clone();
                st.0.logic(&ctx);
                st.0.ui(ui);
                st.1.ui(&st.0, ui);
            },
            (app, CalcPreview::default()),
        );
        h.run_steps(4);
        h
    }

    fn type_text(h: &mut Harness<'static, St>, text: &str) {
        for ch in text.chars() {
            h.input_mut().events.push(egui::Event::Text(ch.to_string()));
            h.run_steps(1);
        }
        h.run_steps(4);
    }

    fn shown(h: &Harness<'static, St>, label: &str) -> String {
        h.get_by_label(label).value().unwrap_or_default()
    }

    fn cell_k2(h: &Harness<'static, St>) -> Rect {
        crate::linkcard::cell_rect(&h.state().0, CellRef::parse("K2").unwrap()).expect("K2 on screen")
    }

    fn area(h: &Harness<'static, St>, id: Id) -> Option<Rect> {
        h.ctx.memory(|m| m.area_rect(id))
    }

    fn cell_editor(h: &Harness<'static, St>) -> Rect {
        h.ctx.data(|d| d.get_temp::<Rect>(Id::unique("gridcraft.cell_editor.rect"))).expect("in-cell editor drawn")
    }

    #[test]
    fn typing_in_the_formula_bar_shows_the_same_text_in_the_cell() {
        let mut h = harness();
        h.state_mut().0.begin_edit(None, true);
        h.run_steps(2);
        type_text(&mut h, "=IF(ROW(K:K");
        let typed = h.state().0.editor.as_ref().unwrap().text.clone();
        assert!(typed.ends_with("=IF(ROW(K:K"), "the bar took the typing: {typed:?}");
        assert_eq!(shown(&h, "Formula Bar"), typed);
        assert_eq!(shown(&h, "Cell Editor"), typed, "the cell shows what is typed in the bar, not its old value");
        assert!(cell_editor(&h).contains_rect(cell_k2(&h).shrink(1.0)), "the in-cell editor covers the old value");
    }

    #[test]
    fn typing_in_the_cell_shows_the_same_text_in_the_formula_bar() {
        let mut h = harness();
        h.state_mut().0.begin_edit(Some(String::new()), false);
        h.run_steps(2);
        type_text(&mut h, "=SUM(K2");
        assert_eq!(h.state().0.editor.as_ref().unwrap().text, "=SUM(K2");
        assert_eq!(shown(&h, "Cell Editor"), "=SUM(K2");
        assert_eq!(shown(&h, "Formula Bar"), "=SUM(K2");
    }

    #[test]
    fn the_argument_hint_sits_under_the_cell_not_over_it() {
        for from_bar in [true, false] {
            let mut h = harness();
            h.state_mut().0.begin_edit(Some(String::new()), from_bar);
            h.run_steps(2);
            type_text(&mut h, "=IF(ROW(");
            let ed = h.state().0.editor.as_ref().unwrap();
            assert!(ed.current_function().is_some(), "typing a function argument");
            let hint = area(&h, Id::unique("gridcraft.cell_editor").with("ac")).expect("argument hint shown by the cell");
            assert!(!hint.intersects(cell_k2(&h)), "from_bar={from_bar}: hint {hint:?} over the cell {:?}", cell_k2(&h));
            assert!(!hint.intersects(cell_editor(&h)), "from_bar={from_bar}: hint over the typed text");
            let bar = gridcraft_ui_egui::formula_bar::BarLayout::get(&h.ctx).field;
            assert!(!hint.intersects(bar), "from_bar={from_bar}: hint over the formula bar");
        }
    }

    #[test]
    fn the_result_preview_never_covers_the_formula_bar() {
        for from_bar in [true, false] {
            let mut h = harness();
            h.state_mut().0.begin_edit(Some(String::new()), from_bar);
            h.run_steps(2);
            type_text(&mut h, "=K2*2");
            let preview = area(&h, Id::unique("starsheets_calc_preview")).expect("result preview shown");
            let bar = gridcraft_ui_egui::formula_bar::BarLayout::get(&h.ctx).field;
            assert!(preview.top() >= bar.bottom(), "from_bar={from_bar}: preview {preview:?} over the bar {bar:?}");
            assert!(!preview.intersects(cell_editor(&h)), "from_bar={from_bar}: preview over the typed text");
            assert!(!preview.intersects(cell_k2(&h)), "from_bar={from_bar}: preview over the cell");
        }
    }
}
