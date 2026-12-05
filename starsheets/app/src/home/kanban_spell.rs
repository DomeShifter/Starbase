//! Spell check for the Kanban card dialog (title, description, checklist items). The same shared
//! checker, language/On-Off setting and account word list as Sheets (`crate::spelling`); every word
//! is checked, Capitalised ones too (as in Docs). Misspelt words get a red wavy underline; a right
//! click on one opens suggestions, "Ignore All" and "Add to Dictionary".
//!
//! The checker runs once per text version (cached per field), not every frame.

#![cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]

use std::{cell::RefCell, collections::HashMap, ops::Range};

use egui::{Color32, Pos2, Rect, Stroke, Ui, text::CCursor, vec2};

use crate::{house, spelling};

/// One underlined word of the field being edited (for the test hook).
struct Mark {
    field: String,
    word: String,
    rect: Rect,
}

/// The open right-click menu.
struct Menu {
    field: String,
    pos: Pos2,
    a: usize,
    b: usize,
    word: String,
    list: Vec<String>,
    rect: Option<Rect>,
}

#[derive(Default)]
struct State {
    /// Per field: (checker generation, the text, its misspelt byte ranges).
    cache: HashMap<String, (u64, String, Vec<Range<usize>>)>,
    marks: Vec<Mark>,
    menu: Option<Menu>,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::new(State::default());
}

fn with<R>(f: impl FnOnce(&mut State) -> R) -> R {
    STATE.with(|s| f(&mut s.borrow_mut()))
}

/// The kind of text box.
#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    Line,
    /// One line in the title size (the card window's header, card 171).
    Title,
    /// A multi-line box at least this tall (points): it fills the room it is given.
    Fill(f32),
}

/// Byte ranges to char ranges (the text box counts chars).
pub fn char_ranges(text: &str, ranges: &[Range<usize>]) -> Vec<(usize, usize)> {
    ranges.iter().map(|r| (text[..r.start].chars().count(), text[..r.end].chars().count())).collect()
}

/// `text` with the chars `a..b` replaced by `with`.
pub fn replace_chars(text: &str, a: usize, b: usize, with: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let b = b.min(chars.len());
    let a = a.min(b);
    chars[..a].iter().collect::<String>() + with + &chars[b..].iter().collect::<String>()
}

/// The marked range (in chars) that contains char position `at`, if any.
pub fn mark_at(marks: &[(usize, usize)], at: usize) -> Option<(usize, usize)> {
    marks.iter().copied().find(|&(a, b)| a <= at && at <= b)
}

/// The misspelt byte ranges of `text` for field `name`, checked again only when the text or the
/// checker changed.
fn ranges(name: &str, text: &str) -> Vec<Range<usize>> {
    let generation = spelling::generation();
    if let Some((g, t, r)) = with(|s| s.cache.get(name).cloned())
        && g == generation
        && t == text
    {
        return r;
    }
    let found = spelling::check_ranges(text);
    with(|s| s.cache.insert(name.to_string(), (generation, text.to_string(), found.clone())));
    found
}

/// Call when the card dialog is not open: forgets marks and the menu.
pub fn clear() {
    with(|s| {
        s.marks.clear();
        s.menu = None;
        s.cache.clear();
    });
}

/// The state for the test hook (app/TESTING.md): checker state, the underlined words of the open
/// card (with their screen rects) and the right-click menu.
pub fn test_state() -> serde_json::Value {
    let mut v = spelling::test_state(None);
    with(|s| {
        v["marks"] = s
            .marks
            .iter()
            .map(|m| serde_json::json!({ "field": m.field, "word": m.word, "rect": [m.rect.min.x, m.rect.min.y, m.rect.max.x, m.rect.max.y] }))
            .collect();
        v["menu"] = match &s.menu {
            Some(m) => serde_json::json!({ "field": m.field, "word": m.word, "suggestions": m.list }),
            None => serde_json::Value::Null,
        };
    });
    v
}

/// Draws a text box with spell checking. `name` is a stable field name (`title`, `description`,
/// `checklist:3`); the underlines are targets `kanban:spell:<name>:<n>`.
/// A one-line field inside a horizontal row that must also fit something of `reserve` points after it
/// (the unbounded `Kind::Line` field would take the whole row and push that control out of view).
pub fn edit_in_row(ui: &mut Ui, name: &str, text: &mut String, reserve: f32) -> egui::Response {
    let room = (ui.available_width() - reserve).max(80.0);
    ui.scope(|ui| {
        ui.set_max_width(room);
        edit(ui, name, text, Kind::Line)
    })
    .inner
}

pub fn edit(ui: &mut Ui, name: &str, text: &mut String, kind: Kind) -> egui::Response {
    spelling::ensure_loaded();
    let before = text.clone();
    // A fixed id per field: with a position-based id, the "changed by someone else" banner that a
    // poll can add above the fields moved them to a new id mid-typing and the rest was lost (#112).
    let id = egui::Id::NULL.with(("kanban_field", name));
    // Card 94: a merge can swap this field's text while the user is typing in it (someone else's
    // newer card arrived). The cursor is a character index, so without this the next keys landed
    // somewhere else in the new text and split the word being typed ("peop|c|le", 2026-12-05).
    let shown_id = id.with("shown");
    if let Some(old) = ui.ctx().data(|d| d.get_temp::<String>(shown_id))
        && old != *text
        && let Some(mut state) = egui::TextEdit::load_state(ui.ctx(), id)
        && let Some(range) = state.cursor.char_range()
    {
        let map = |c: CCursor| CCursor::new(map_cursor(&old, text, c.index.0));
        state.cursor.set_char_range(Some(egui::text::CCursorRange::two(map(range.secondary), map(range.primary))));
        state.store(ui.ctx(), id);
    }
    let output = match kind {
        Kind::Line => house::field(text, house::BODY).id(id).desired_width(f32::INFINITY).show(ui),
        Kind::Title => house::field(text, 20.0).id(id).desired_width(f32::INFINITY).show(ui),
        Kind::Fill(fill) => egui::TextEdit::multiline(text)
            .id(id)
            .font(egui::FontId::proportional(house::BODY))
            .margin(vec2(house::S, house::XS))
            .desired_rows(4)
            .min_size(vec2(0.0, fill))
            .desired_width(f32::INFINITY)
            .show(ui),
    };
    ui.ctx().data_mut(|d| d.insert_temp(shown_id, text.clone()));
    let response = output.response.response.clone();
    let changed = *text != before;
    let byte_ranges = ranges(name, text);
    let spans = char_ranges(text, &byte_ranges);
    let galley = &output.galley;
    let clip = ui.clip_rect();
    let mut seen = Vec::new();
    for (&(a, b), r) in spans.iter().zip(&byte_ranges) {
        let r0 = galley.pos_from_cursor(CCursor::new(a));
        let r1 = galley.pos_from_cursor(CCursor::new(b));
        // A word wrapped over two lines is underlined on its first line only.
        let end_x = if (r0.min.y - r1.min.y).abs() < 1.0 { r1.min.x } else { galley.rect.max.x };
        let rect = Rect::from_min_max(output.galley_pos + r0.min.to_vec2(), output.galley_pos + vec2(end_x, r0.max.y));
        let visible = rect.intersect(clip);
        if visible.width() <= 0.0 || visible.height() <= 0.0 {
            continue;
        }
        wavy(&ui.painter_at(clip), rect);
        seen.push(Mark { field: name.to_string(), word: text[r.clone()].to_string(), rect: visible });
        house::target(ui.ctx(), &format!("kanban:spell:{name}:{}", seen.len() - 1), visible);
    }
    if response.secondary_clicked()
        && !changed
        && let Some(pos) = response.interact_pointer_pos()
    {
        let at = galley.cursor_from_pos(pos - output.galley_pos).index.0;
        if let Some((a, b)) = mark_at(&spans, at) {
            let word: String = text.chars().skip(a).take(b - a).collect();
            let list = spelling::suggestions(&word);
            with(|s| s.menu = Some(Menu { field: name.to_string(), pos, a, b, word, list, rect: None }));
        }
    }
    with(|s| {
        s.marks.retain(|m| m.field != name);
        s.marks.extend(seen);
    });
    menu(ui.ctx(), name, text);
    response
}

/// A red wavy line under `rect` (the same red as Sheets' underline).
fn wavy(painter: &egui::Painter, rect: Rect) {
    let y = rect.max.y - 1.0;
    let step = 2.5;
    let mut points = Vec::new();
    let mut x = rect.min.x;
    let mut up = false;
    while x < rect.max.x {
        points.push(Pos2::new(x, if up { y - 1.5 } else { y }));
        x += step;
        up = !up;
    }
    points.push(Pos2::new(rect.max.x, if up { y - 1.5 } else { y }));
    if points.len() >= 2 {
        painter.add(egui::Shape::line(points, Stroke::new(1.2, Color32::from_rgb(217, 48, 37))));
    }
}

/// One menu row that is also a test target.
fn row(ui: &mut Ui, target: &str, label: &str) -> bool {
    let top = ui.next_widget_position();
    let hit = house::menu_row(ui, None, label, "", true);
    let bottom = ui.next_widget_position();
    house::target(ui.ctx(), target, Rect::from_min_max(top, Pos2::new(top.x + 220.0, bottom.y)));
    hit
}

/// The right-click menu for the field `name`, when it is open for that field.
fn menu(ctx: &egui::Context, name: &str, text: &mut String) {
    let Some(open) = with(|s| s.menu.as_ref().filter(|m| m.field == name).map(|m| (m.pos, m.a, m.b, m.word.clone(), m.list.clone(), m.rect))) else {
        return;
    };
    let (pos, a, b, word, list, last) = open;
    // Esc closes the menu only (not the card); a click outside closes it too.
    let esc = starbase_design::typing::consume_escape(ctx);
    let outside = ctx.input(|i| i.pointer.any_pressed()) && ctx.input(|i| i.pointer.interact_pos()).zip(last).is_some_and(|(p, r)| !r.contains(p));
    let mut pick: Option<String> = None;
    let mut ignore = false;
    let mut add = false;
    let shown = egui::Area::new(egui::Id::NULL.with(("kanban_spell_menu", name)))
        .fixed_pos(pos + vec2(0.0, 4.0))
        .order(egui::Order::Foreground)
        .show(ctx, |ui| {
            egui::Frame::popup(ui.style()).inner_margin(egui::Margin::symmetric(0, house::S as i8)).show(ui, |ui| {
                house::menu(ui, 220.0);
                if list.is_empty() {
                    house::menu_inset(ui, |ui| house::note(ui, "No suggestions"));
                }
                for (i, s) in list.iter().enumerate() {
                    if row(ui, &format!("kanban:spell:suggest:{i}"), s) {
                        pick = Some(s.clone());
                    }
                }
                house::menu_sep(ui);
                ignore = row(ui, "kanban:spell:ignore-all", "Ignore All");
                add = row(ui, "kanban:spell:add", "Add to Dictionary");
            });
        });
    let mut close = esc || outside;
    if let Some(s) = pick {
        *text = replace_chars(text, a, b, &s);
        close = true;
    }
    if ignore {
        spelling::ignore_word(&word);
        close = true;
    }
    if add {
        spelling::add_word(&word);
        close = true;
    }
    with(|s| {
        if close {
            s.menu = None;
        } else if let Some(m) = s.menu.as_mut() {
            m.rect = Some(shown.response.rect);
        }
    });
}

/// Where a cursor at character `c` of `old` belongs once the field shows `new` instead: after the
/// same words it followed on its line (nearest match), else kept as far from the end as it was
/// when only text before it changed, else at the same index.
pub(super) fn map_cursor(old: &str, new: &str, c: usize) -> usize {
    let (o, n): (Vec<char>, Vec<char>) = (old.chars().collect(), new.chars().collect());
    let c = c.min(o.len());
    let same_start = o.iter().zip(&n).take_while(|(a, b)| a == b).count();
    if c <= same_start {
        return c;
    }
    let same_end = o.iter().rev().zip(n.iter().rev()).take_while(|(a, b)| a == b).count();
    let from_end = o.len() - c;
    let by_end = n.len().saturating_sub(from_end);
    let line_start = o[..c].iter().rposition(|&ch| ch == '\n').map_or(0, |i| i + 1);
    let before = &o[line_start.max(c.saturating_sub(80))..c];
    if !before.is_empty() {
        let best = (before.len()..=n.len()).filter(|&end| n[end - before.len()..end] == *before).min_by_key(|&end| end.abs_diff(by_end));
        if let Some(end) = best {
            return end;
        }
    }
    if from_end <= same_end { by_end } else { c.min(n.len()) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn row_field_leaves_room_for_the_button_after_it() {
        let ctx = egui::Context::default();
        let mut text = "Verify the layout".to_string();
        let mut button_right = 0.0;
        let panel = 340.0;
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
            ui.set_max_width(panel);
            ui.horizontal(|ui| {
                ui.checkbox(&mut true, "");
                edit_in_row(ui, "checklist:0", &mut text, 80.0);
                button_right = ui.add(crate::house::quiet("Remove")).rect.right();
            });
        });
        out.textures_delta.clear();
        assert!(button_right <= panel + 20.0, "Remove ends at {button_right}, panel is {panel} wide");
    }

    #[test]
    fn byte_ranges_become_char_ranges() {
        let text = "café wrld";
        let r = 6..10; // "wrld" after the two-byte é
        assert_eq!(&text[r.clone()], "wrld");
        assert_eq!(char_ranges(text, &[r]), vec![(5, 9)]);
    }

    #[test]
    fn replace_and_find_by_chars() {
        assert_eq!(replace_chars("teh wrld", 0, 3, "the"), "the wrld");
        assert_eq!(replace_chars("café wrld", 5, 9, "world"), "café world");
        assert_eq!(replace_chars("ab", 1, 99, "xyz"), "axyz");
        let marks = [(0, 3), (4, 8)];
        assert_eq!(mark_at(&marks, 2), Some((0, 3)));
        assert_eq!(mark_at(&marks, 4), Some((4, 8)));
        assert_eq!(mark_at(&[(0, 3)], 5), None);
    }

    /// Card #112 (S2 flake): typing in the card panel keeps going when a poll brings someone else's
    /// change mid-word and the "changed by someone else" banner appears above the fields. Before the
    /// fix the fields had position-based ids, so the banner moved them to a new id and focus was lost.
    #[test]
    fn typing_survives_banner_above() {
        use egui_kittest::Harness;
        use egui_kittest::kittest::Queryable;
        let mut h = Harness::builder().with_size(egui::vec2(800.0, 400.0)).with_accessibility_check(false).build_ui_state(
            |ui, (banner, title): &mut (bool, String)| {
                if *banner {
                    ui.label("Board changed by someone else.");
                    ui.label("Reload");
                }
                edit(ui, "title", title, Kind::Line);
            },
            (false, String::from("Card")),
        );
        h.run_steps(2);
        h.get_by_role(egui::accesskit::Role::TextInput).click();
        h.run_steps(2);
        h.input_mut().events.push(egui::Event::Key {
            key: egui::Key::End,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Default::default(),
        });
        h.input_mut().events.push(egui::Event::Text(" b".into()));
        h.run_steps(2);
        h.state_mut().0 = true;
        h.run_steps(2);
        h.input_mut().events.push(egui::Event::Text("y ada".into()));
        h.run_steps(2);
        assert_eq!(h.state().1, "Card by ada");
    }

    /// Card 94 (2026-12-05 full run, chromium 1280): Bob is typing on line 10 when Ada's change to
    /// the same line is merged into his open card. His next keys must finish his own word inside
    /// the clash note, not land wherever the old character index now points.
    #[test]
    fn typing_continues_after_a_merge_swaps_the_text() {
        use egui_kittest::Harness;
        use egui_kittest::kittest::Queryable;
        let base: String = (0..20).map(|i| format!("line {i}")).collect::<Vec<_>>().join("\n");
        let mut h = Harness::builder().with_size(egui::vec2(800.0, 600.0)).with_accessibility_check(false).build_ui_state(
            |ui, text: &mut String| {
                edit(ui, "description", text, Kind::Fill(400.0));
            },
            base.clone(),
        );
        h.run_steps(2);
        h.get_by_role(egui::accesskit::Role::MultilineTextInput).click();
        h.run_steps(2);
        // Caret at the end of "line 10" (set directly: key navigation in a headless harness is not reliable).
        let at = base.find("line 10\n").expect("line 10") + "line 10".len();
        let id = egui::Id::NULL.with(("kanban_field", "description"));
        let mut st = egui::TextEdit::load_state(&h.ctx, id).expect("field state");
        st.cursor.set_char_range(Some(egui::text::CCursorRange::one(egui::text::CCursor::new(at))));
        st.store(&h.ctx, id);
        h.run_steps(1);
        h.input_mut().events.push(egui::Event::Text(" bob12".into()));
        h.run_steps(2);
        assert!(h.state().contains("line 10 bob12\n"), "{}", h.state());
        // Ada's save of the same line arrives and is merged in: the window's text is replaced.
        let theirs = base.replace("line 10\n", "line 10 ada9\n");
        let (merged, clashes) = starsheets_sync::textmerge::merge_lines(&base, h.state(), &theirs);
        assert_eq!(clashes, 1);
        *h.state_mut() = merged;
        h.run_steps(2);
        h.input_mut().events.push(egui::Event::Text("34".into()));
        h.run_steps(2);
        let text = h.state();
        assert!(text.contains("line 10 bob1234\n") && text.contains("line 10 ada9\n"), "{text}");
        assert!(text.contains(starsheets_sync::textmerge::CLASH_START), "{text}");
    }

    #[test]
    fn cursor_follows_its_words() {
        // Text added above the cursor: it stays after the same words.
        assert_eq!(map_cursor("a\nbc", "x\na\nbc", 3), 5);
        // Text changed after the cursor only: same index.
        assert_eq!(map_cursor("ab\ncd", "ab\nXY", 1), 1);
        // The cursor's line changed by someone else too: falls back to its distance from the end.
        assert_eq!(map_cursor("ab\nq\ncd", "ab\nZ\ncd", 4), 4);
        // Text inserted before the cursor on its own line: still after "Two peop".
        assert_eq!(map_cursor("Two people", "[Clash] Two people", 8), 16);
        // The user's own line deleted by the other user: lands at the end of the line above.
        assert_eq!(map_cursor("a\nhello\nb", "a\nb", 7), 1);
        // Multi-byte characters count as one character each (egui's cursor is a char index).
        assert_eq!(map_cursor("café ok", "Xé café ok", 4), 7);
        assert_eq!(map_cursor("🙂ab", "é🙂ab", 2), 3);
        assert_eq!(map_cursor("a 👩‍💻 b", "zz\na 👩‍💻 b", 5), 8);
        // Never past the end, whatever the old index.
        assert_eq!(map_cursor("abc", "x", 99), 1);
    }

    #[test]
    fn a_selection_follows_its_words_when_the_text_is_swapped() {
        use egui::text::{CCursor, CCursorRange};
        use egui_kittest::Harness;
        use egui_kittest::kittest::Queryable;
        let mut h = Harness::builder().with_size(egui::vec2(800.0, 600.0)).with_accessibility_check(false).build_ui_state(
            |ui, text: &mut String| {
                edit(ui, "description", text, Kind::Fill(400.0));
            },
            "alpha béta gamma".to_string(),
        );
        h.run_steps(2);
        h.get_by_role(egui::accesskit::Role::MultilineTextInput).click();
        h.run_steps(2);
        let id = egui::Id::NULL.with(("kanban_field", "description"));
        let mut st = egui::TextEdit::load_state(&h.ctx, id).expect("field state");
        st.cursor.set_char_range(Some(CCursorRange::two(CCursor::new(6), CCursor::new(10))));
        st.store(&h.ctx, id);
        *h.state_mut() = "NEW ü€\nalpha béta gamma".to_string();
        h.run_steps(2);
        h.input_mut().events.push(egui::Event::Text("X".into()));
        h.run_steps(2);
        assert_eq!(h.state(), "NEW ü€\nalpha X gamma");
    }
}
