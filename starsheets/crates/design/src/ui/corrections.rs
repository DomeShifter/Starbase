//! Card 627: "Correct while I type" in the Settings window: the switch, its ticks with an example each,
//! the row of the person's own abbreviations, and the ticks under "More corrections".

use super::Look;
use crate::corrections::{Correction, FIRST, MORE, ON, Piece, choose, chosen, stuck};
use crate::current::{space, text};
use egui::text::{LayoutJob, TextFormat};
use egui::{Align, FontId, Layout, Rect, Sense, Stroke, Ui, UiBuilder, vec2};

/// From one tick to the next.
const TICK_ROW: f32 = 28.0;
/// Instead of the second line under the switch while a choice waits for the account: it comes by itself,
/// so nothing may move for it.
const WAITS: &str = "What you chose counts on this page, but could not be saved to your account yet.";
/// Where the examples start.
const EXAMPLES: f32 = 282.0;

#[derive(Default)]
pub struct CorrectionsOut {
    /// "Open" beside My abbreviations was clicked.
    pub open: bool,
    /// Where each part is, by name.
    pub parts: Vec<(String, Rect)>,
}

/// The whole row of the setting. `abbreviations`: the line under My abbreviations. `more`: whether
/// More corrections is open. A click is kept at once.
pub fn corrections_row(ui: &mut Ui, look: &Look, label: &str, sentence: &str, abbreviations: &str, more: &mut bool) -> CorrectionsOut {
    let mut out = CorrectionsOut::default();
    let mut on = chosen().ticked(ON);
    let waits = stuck();
    let sentence = match sentence.split_once('\n') {
        _ if !waits => sentence.to_string(),
        Some((first, _)) => format!("{first}\n{WAITS}"),
        None => format!("{sentence}\n{WAITS}"),
    };
    let switch = super::setting_row(ui, look, label, &sentence, |ui| super::switch(ui, look, &mut on, &format!("{label} switch")));
    if switch.changed() {
        choose(ON, on);
        ui.ctx().request_repaint();
    }
    out.parts.push((ON.into(), switch.rect));
    if waits {
        out.parts.push(("waits".into(), switch.rect));
    }
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        ui.add_space(space::XS);
        ticks(ui, look, &FIRST, on, &mut out);
        ui.add_space(space::M);
        let line = if on { abbreviations.to_string() } else { format!("{abbreviations}. Not used while the switch is off") };
        let r = super::setting_row(ui, look, "My abbreviations", &line, |ui| {
            let r = ui.add(super::secondary_button(look, "Open"));
            r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, "Open My abbreviations"));
            r
        });
        out.open = r.clicked();
        out.parts.push(("abbreviations".into(), r.rect));
        ui.add_space(space::M);
        out.parts.push(("more".into(), fold(ui, look, more)));
        if *more {
            ui.add_space(space::S);
            ticks(ui, look, &MORE, on, &mut out);
        }
    });
    out
}

/// "More corrections" with its arrow, down when closed.
fn fold(ui: &mut Ui, look: &Look, open: &mut bool) -> Rect {
    const TITLE: &str = "More corrections";
    let words = ui.painter().layout_no_wrap(TITLE.into(), FontId::proportional(text::BODY), look.accent);
    let (rect, r) = ui.allocate_exact_size(vec2(words.size().x + 20.0, TICK_ROW), Sense::click());
    if r.clicked() {
        *open = !*open;
    }
    let left = rect.left_center();
    if r.hovered() || r.has_focus() {
        let y = left.y + words.size().y / 2.0;
        ui.painter().hline(rect.left()..=rect.left() + words.size().x, y, Stroke::new(1.0, look.accent));
    }
    let tip = egui::pos2(rect.right() - 6.0, left.y);
    ui.painter().galley(left - vec2(0.0, words.size().y / 2.0), words, look.accent);
    let up = if *open { -1.0 } else { 1.0 };
    ui.painter().line(vec![tip + vec2(-4.0, -2.0 * up), tip + vec2(0.0, 2.0 * up), tip + vec2(4.0, -2.0 * up)], Stroke::new(1.6, look.accent));
    let state = *open;
    r.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, state, TITLE));
    rect
}

fn ticks(ui: &mut Ui, look: &Look, all: &[Correction], on: bool, out: &mut CorrectionsOut) {
    let now = chosen();
    let fade = |c: egui::Color32| if on { c } else { c.gamma_multiply(0.5) };
    for c in all {
        let (_, row) = ui.allocate_space(vec2(ui.available_width(), TICK_ROW));
        let part = |ui: &mut Ui, left: f32| {
            let place = Rect::from_min_max(egui::pos2(row.left() + left, row.top()), row.max);
            let mut ui = ui.new_child(UiBuilder::new().id_salt((c.name, left as i32)).max_rect(place).layout(Layout::left_to_right(Align::Center)));
            if !on {
                ui.disable();
                // Greyed once, by the colours below and by the tick itself.
                ui.set_opacity(1.0);
            }
            ui
        };
        let mut ticked = now.ticked(c.name);
        let words = egui::RichText::new(c.label).size(text::BODY).color(fade(look.text));
        let r = super::tick_box(&mut part(ui, 0.0), look, &mut ticked, words);
        if r.changed() {
            choose(c.name, ticked);
            ui.ctx().request_repaint();
        }
        out.parts.push((c.name.into(), r.rect));
        let mut job = LayoutJob::default();
        for (piece, words) in c.example {
            job.append(words, 0.0, format_of(ui, look, *piece, fade, on));
        }
        // In a narrow window the example is cut, the tick's own words never are.
        part(ui, EXAMPLES.min(row.width())).add(egui::Label::new(job).truncate().selectable(false));
    }
}

fn format_of(ui: &Ui, look: &Look, piece: Piece, fade: impl Fn(egui::Color32) -> egui::Color32, on: bool) -> TextFormat {
    let usual = TextFormat { font_id: FontId::proportional(text::CHIP), color: fade(look.dim), valign: Align::Center, ..Default::default() };
    match piece {
        Piece::Plain => usual,
        Piece::Bold => TextFormat { font_id: crate::header::bold(ui.ctx(), text::CHIP), ..usual },
        Piece::Italic => TextFormat { italics: true, ..usual },
        Piece::Raised => TextFormat { font_id: FontId::proportional(9.0), valign: Align::TOP, ..usual },
        Piece::Link if on => TextFormat { color: look.accent, underline: Stroke::new(1.0, look.accent), ..usual },
        Piece::Link => usual,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::Harness;
    use egui_kittest::kittest::{NodeT, Queryable};

    #[derive(Default)]
    struct State {
        more: bool,
        opened: usize,
    }

    fn row() -> Harness<'static, State> {
        let mut h = Harness::builder().with_size(vec2(680.0, 760.0)).with_accessibility_check(false).build_ui_state(
            |ui, s: &mut State| {
                let out = corrections_row(
                    ui,
                    Look::pick(false),
                    "Correct while I type",
                    "Only what you type.\nPress Ctrl+Z.",
                    "4 of your own",
                    &mut s.more,
                );
                s.opened += usize::from(out.open);
            },
            State::default(),
        );
        h.run_steps(3);
        h
    }

    fn state(h: &Harness<'static, State>, label: &str) -> (bool, bool) {
        let n = h.get_by_label(label);
        let n = n.accesskit_node();
        (format!("{:?}", n.toggled()) == "Some(True)", !n.is_disabled())
    }

    fn click(h: &mut Harness<'static, State>, label: &str) {
        h.get_by_label(label).click();
        h.run_steps(3);
    }

    /// Each tick changes its own name and no other.
    #[test]
    fn each_tick_is_its_own_choice() {
        let mut h = row();
        assert!(h.query_by_label("Two capitals").is_none(), "folded at first");
        click(&mut h, "More corrections");
        for c in FIRST.iter().chain(&MORE) {
            let before = chosen();
            assert_eq!(state(&h, c.label), (c.usual, true), "{}", c.label);
            click(&mut h, c.label);
            assert_eq!(state(&h, c.label), (!c.usual, true), "{}", c.label);
            for other in FIRST.iter().chain(&MORE) {
                assert_eq!(chosen().ticked(other.name) != before.ticked(other.name), other.name == c.name, "{} {}", c.name, other.name);
            }
        }
    }

    #[test]
    fn with_the_switch_off_the_ticks_are_grey_and_keep_their_state() {
        let mut h = row();
        click(&mut h, "Dashes");
        click(&mut h, "Correct while I type switch");
        assert!(!chosen().ticked(ON));
        assert_eq!((state(&h, "Curly quotes"), state(&h, "Dashes")), ((true, false), (false, false)));
        click(&mut h, "Curly quotes");
        assert!(chosen().ticked("quotes"), "a grey tick can't be clicked");
        assert!(h.query_by_label("4 of your own. Not used while the switch is off").is_some());
        click(&mut h, "Open My abbreviations");
        assert_eq!(h.state().opened, 1);
        click(&mut h, "More corrections");
        assert_eq!(state(&h, "Names of days"), (true, false));
        click(&mut h, "Correct while I type switch");
        assert_eq!((state(&h, "Curly quotes"), state(&h, "Dashes")), ((true, true), (false, true)));
    }

    /// The account's settings can't be read, or a save fails: said while a choice waits, and only then.
    #[test]
    fn a_choice_that_could_not_be_saved_is_said() {
        use crate::settings_sync::{Local, forget, stand_in};
        // Signed in, and the answer held no settings that could be read.
        stand_in::put(Some(Local::new("ann")));
        let mut h = row();
        let said = |h: &Harness<'static, State>| h.query_by_label_contains(WAITS).is_some();
        assert!(!said(&h), "nothing was chosen");
        let place = h.get_by_label("Dashes").rect();
        click(&mut h, "Dashes");
        assert!(!chosen().ticked("dashes"));
        assert!(said(&h));
        assert_eq!(h.get_by_label("Dashes").rect(), place, "it comes by itself, so no tick moves away under the pointer");
        // Now it can be read; the save is on its way as after every click.
        let with = |f: &dyn Fn(&mut Local)| stand_in::with(|l, _| f(l)).unwrap();
        with(&|l| l.fetched(&serde_json::json!({})).unwrap());
        h.run_steps(3);
        assert!(!said(&h));
        with(&|l| {
            l.save_due(10, true).unwrap();
            l.sent(503, None, 10);
        });
        h.run_steps(3);
        assert!(said(&h), "the save failed");
        with(&|l| {
            let changes = l.save_due(60_000, true).unwrap()["changes"].clone();
            l.sent(200, Some(&serde_json::json!({"settings": changes})), 60_000);
        });
        h.run_steps(3);
        assert!(!said(&h) && !chosen().ticked("dashes"));
        forget();
    }
}
