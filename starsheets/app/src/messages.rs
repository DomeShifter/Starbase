//! GridCraft's alerts ("GridCraft: The cell or chart you're trying to change…") shown as house
//! dialogs with StarSheets' wording, one at a time. GridCraft's questions ("There's already data
//! here. Do you want to replace it?") too: its own prompt is off (`Chrome::questions`).

use gridcraft_ui_egui::SheetApp;

use crate::house;

/// Title of the box with what was typed in a cell that lost its place (card 528).
pub const NOT_ENTERED: &str = "Not entered";

#[derive(Default)]
pub struct Messages {
    showing: Option<(String, String)>,
    /// The frame it came up in. The key or click that closed the message before it can be seen a
    /// second time in that frame (a frame laid out twice): it must not close this one too, unread.
    since: u64,
    /// A GridCraft question was drawn as a house dialog (see `wake`).
    question_shown: bool,
}

/// What's wrong with a formula that can't be read, in plain words: the bracket or quotation
/// mark that doesn't match, with how to fix it.
pub fn formula_hint(formula: &str) -> String {
    let mut depth = 0i32;
    let mut in_string = false;
    let mut extra_close = false;
    for ch in formula.chars() {
        match ch {
            '"' => in_string = !in_string,
            '(' if !in_string => depth += 1,
            ')' if !in_string => {
                depth -= 1;
                if depth < 0 {
                    extra_close = true;
                    depth = 0;
                }
            }
            _ => {}
        }
    }
    let mut hint = if in_string {
        "A quotation mark is missing: text in a formula goes between two \" marks.".to_string()
    } else if extra_close {
        "It has a closing bracket \")\" with no opening bracket to match it: remove one \")\".".to_string()
    } else if depth > 0 {
        format!("A bracket is opened but not closed: add {} at the end.", "\")\"".repeat(depth as usize))
    } else {
        "Check its brackets, commas and quotation marks.".to_string()
    };
    let upper = formula.to_ascii_uppercase();
    if (upper.contains("ISEVEN(") || upper.contains("ISODD(")) && upper.contains(',') {
        hint.push_str(" ISEVEN and ISODD take just one value: for every other row, use =ISEVEN(ROW()).");
    }
    hint
}

/// GridCraft's "invalid … formula `X` — it does not parse; Excel would reject the saved file"
/// in plain words (StarSheets doesn't talk about Excel).
pub fn plain_error(text: &str) -> String {
    if text.contains("does not parse") {
        // Between "formula " and " — it does not parse", without its quotes (` or ").
        let start = text.find("formula ").map_or(0, |i| i + "formula ".len());
        let end = text.find("it does not parse").unwrap_or(text.len()).max(start);
        let formula = text[start..end].trim().trim_end_matches('—').trim().trim_matches(|c| c == '`' || c == '"');
        return format!("Starbase Sheets can't read the formula ={}. {}", formula.trim_start_matches('='), formula_hint(formula));
    }
    text.replace("GridCraft", "Starbase Sheets").replace("; Excel would reject the saved file", "")
}

/// Sheets' words for the messages people meet most.
fn reword(title: &str, text: &str) -> (String, String) {
    // Our own words around what the person typed: that is shown as it was typed.
    if title == NOT_ENTERED {
        return (title.into(), text.into());
    }
    // Menu Paste with nothing StarSheets knows of (after a reload, or copied in another app).
    if text.trim_end_matches('.') == "Nothing to paste" {
        return ("Copying and pasting in this browser".into(), crate::editmenu::PASTE_NOTE.into());
    }
    let title = if title == "GridCraft" || title.is_empty() { "Heads up".to_string() } else { title.to_string() };
    let text = if text.contains("protected sheet") {
        "You're trying to edit a protected cell. To change it, remove its protection in Data › Protect sheets and ranges.".to_string()
    } else {
        plain_error(text)
    };
    (title, text)
}

impl Messages {
    pub fn ui(&mut self, app: &mut SheetApp, ctx: &egui::Context) {
        if self.showing.is_none()
            && let Some((t, m)) = app.message.take()
        {
            self.showing = Some(reword(&t, &m));
            self.since = ctx.cumulative_frame_nr();
        }
        if self.showing.is_none() {
            self.question_ui(app, ctx);
        }
        let Some((title, text)) = self.showing.clone() else { return };
        let mut closed = false;
        let mut ok = false;
        house::dialog(ctx, "starsheets_message", 420.0, &title, Some(&mut closed), |ui| {
            house::text(ui, &text);
            ok = house::actions(ui, &["Close"]).is_some() || ui.input(|i| i.key_pressed(egui::Key::Enter) || i.key_pressed(egui::Key::Escape));
        });
        if (closed || ok) && self.since != ctx.cumulative_frame_nr() {
            self.showing = None;
        }
    }
}

impl Messages {
    /// After the grid: a question it asked this frame shows on the next one (this runs before
    /// GridCraft draws), so ask for that frame.
    pub fn wake(&mut self, app: &SheetApp, ctx: &egui::Context) {
        if app.macros.question.is_none() {
            self.question_shown = false;
        } else if !self.question_shown {
            ctx.request_repaint();
        }
    }

    /// GridCraft's question (replace data, run a macro…) with its choices and Cancel. Enter picks
    /// the first choice, Esc cancels.
    fn question_ui(&mut self, app: &mut SheetApp, ctx: &egui::Context) {
        let Some(q) = app.macros.question.clone() else {
            self.question_shown = false;
            return;
        };
        self.question_shown = true;
        let title =
            if q.title.is_empty() || q.title == "GridCraft" { "Heads up".to_string() } else { q.title.replace("GridCraft", "Starbase Sheets") };
        let mut labels = vec!["Cancel"];
        labels.extend(q.choices.iter().map(|(l, _)| l.as_str()));
        let mut closed = false;
        let mut pick = None;
        house::dialog(ctx, "starsheets_question", 420.0, &title, Some(&mut closed), |ui| {
            house::text(ui, &plain_error(&q.text));
            pick = house::actions(ui, &labels);
            // Consumed, so the grid (drawn after this) doesn't also take the key.
            if starbase_design::typing::consume_escape(ui.ctx()) {
                pick = Some(0);
            } else if labels.len() > 1 && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Enter)) {
                pick = Some(1);
            }
        });
        match (closed, pick) {
            (true, _) | (_, Some(0)) => gridcraft_ui_egui::macro_ui::answer(app, None),
            (_, Some(k)) => gridcraft_ui_egui::macro_ui::answer(app, Some(k - 1)),
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn formula_problems_in_plain_words() {
        let m =
            super::plain_error("Bad parameter: invalid rule formula `ISEVEN(ROW(),TRUE))` — it does not parse; Excel would reject the saved file");
        assert!(
            m.contains("=ISEVEN(ROW(),TRUE))") && m.contains("no opening bracket") && m.contains("=ISEVEN(ROW())") && !m.contains("Excel"),
            "{m}"
        );
        let m = super::plain_error("invalid rule formula \"ISEVEN(ROW(), TRUE))\" — it does not parse; Excel would reject the saved file");
        assert!(m.starts_with("Starbase Sheets can't read the formula =ISEVEN(ROW(), TRUE)). "), "{m}");
        assert!(super::formula_hint("SUM(A1:A3").contains("add \")\""));
        assert!(super::formula_hint("IF(A1=\"x,1)").contains("quotation mark"));
    }

    #[test]
    fn gridcraft_messages_are_reworded() {
        let (t, m) = super::reword("GridCraft", "The cell or chart you're trying to change is on a protected sheet.");
        assert_eq!(t, "Heads up");
        assert!(m.contains("Protect sheets and ranges"));
        assert_eq!(super::reword("Version history", "x").0, "Version history");
    }
}
