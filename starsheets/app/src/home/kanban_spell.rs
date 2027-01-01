//! Spell check for the Kanban card dialog (title, description, checklist items). The same shared
//! checker, language/On-Off setting and account word list as Sheets (`crate::spelling`); every word
//! is checked, Capitalised ones too (as in Docs). Misspelt words get a red wavy underline; a right
//! click on one opens suggestions, "Ignore all" and the dictionary's rows; on any other word only those rows.
//!
//! The checker runs once per text version (cached per field), not every frame.

#![cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]

use std::{cell::RefCell, collections::HashMap, ops::Range};

use starbase_design::half_written::{SavedAsTyped, edit_lines};
use starbase_design::ui::word_menu::{WORD_MENU_WIDTH, WordHere};

use egui::{Pos2, Rect, Ui, text::CCursor, vec2};

use crate::{house, spelling};

/// Gives the notes editor the shared checker and the person's dictionary.
pub(super) fn lend_spelling() {
    starbase_design::rich_note::edit::link::set_spell(starbase_design::rich_note::edit::link::SpellHook {
        generation: spelling::generation,
        check: spelling::check_ranges,
        suggest: spelling::suggestions,
        ignore: spelling::ignore_word,
        ignore_icon: || crate::icons::icon("close"),
        rows: |ui, word, marked| {
            let here = WordHere { word: word.into(), marked };
            spelling::menu_rows(ui, &here, "kanban:spell:")
        },
        act: spelling::word_act,
    });
}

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
    marked: bool,
    list: Vec<String>,
    rect: Option<Rect>,
}

#[derive(Default)]
struct State {
    /// Per field: (checker generation, the text, its misspelt byte ranges).
    cache: HashMap<String, (u64, String, Vec<Range<usize>>)>,
    marks: Vec<Mark>,
    menu: Option<Menu>,
    /// Per box: the text as the person left it there ([`own_undo`]).
    left: HashMap<String, String>,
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
    #[cfg_attr(not(test), allow(dead_code))]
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

/// The notes editor's underlined words, kept like the plain boxes' marks (test hook).
pub fn set_marks(field: &str, words: &[(String, Rect)]) {
    with(|s| {
        s.marks.retain(|m| m.field != field);
        s.marks.extend(words.iter().map(|(w, r)| Mark { field: field.to_string(), word: w.clone(), rect: *r }));
    });
}

/// Call when the card dialog is not open: forgets marks, the menu and the boxes' undo steps.
pub fn clear() {
    with(|s| {
        s.marks.clear();
        s.menu = None;
        s.cache.clear();
        s.left.retain(|name, _| [COLUMN, RENAME].contains(&name.as_str()));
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

fn field_id(name: &str) -> egui::Id {
    egui::Id::NULL.with(("kanban_field", name))
}

/// The boxes outside the card window, for [`own_undo`].
pub(super) const COLUMN: &str = "column";
pub(super) const RENAME: &str = "rename";

/// The boxes whose name starts with `name` are about something else from now on.
pub(super) fn forget_undo(name: &str) {
    with(|s| s.left.retain(|n, _| !n.starts_with(name)));
}

/// Every card uses the same boxes, and egui keeps the undo steps with the box. So they go when the box is
/// opened anew ([`clear`], [`forget_undo`]) and when its text is not what the person left in it: another
/// line moved into it, or somebody else's newer text came in (the cursor stays then).
pub(super) fn own_undo<R>(ctx: &egui::Context, id: egui::Id, name: &str, text: &mut String, draw: impl FnOnce(&mut String) -> R) -> R {
    let left = with(|s| s.left.remove(name));
    if left.as_ref() != Some(text)
        && let Some(mut state) = egui::TextEdit::load_state(ctx, id)
    {
        if left.is_none() {
            state = Default::default();
        }
        state.clear_undoer();
        state.store(ctx, id);
    }
    let out = draw(text);
    with(|s| s.left.insert(name.to_string(), text.clone()));
    out
}

/// The house's one-line box with [`own_undo`], without spell checking.
pub(super) fn text_box(ui: &mut Ui, name: &str, salt: &str, text: &mut String, hint: &str) -> egui::Response {
    let id = starbase_design::ui::text_field_id(ui, salt);
    own_undo(&ui.ctx().clone(), id, name, text, |text| house::text_box(ui, salt, &mut SavedAsTyped(text), hint))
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
    own_undo(&ui.ctx().clone(), field_id(name), name, text, |text| spelled(ui, name, text, kind))
}

fn spelled(ui: &mut Ui, name: &str, text: &mut String, kind: Kind) -> egui::Response {
    spelling::ensure_loaded();
    let before = text.clone();
    // A fixed id per field: with a position-based id, the "changed by someone else" banner that a
    // poll can add above the fields moved them to a new id mid-typing and the rest was lost (#112).
    let id = field_id(name);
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
        Kind::Line => house::field(&mut SavedAsTyped(text), house::BODY).id(id).desired_width(f32::INFINITY).show(ui),
        Kind::Title => house::field(&mut SavedAsTyped(text), 20.0).id(id).desired_width(f32::INFINITY).show(ui),
        Kind::Fill(fill) => edit_lines(&mut SavedAsTyped(text))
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
        starbase_design::ui::wavy_underline(&ui.painter_at(clip), rect, starbase_design::ui::WAVE_SPELLING);
        seen.push(Mark { field: name.to_string(), word: text[r.clone()].to_string(), rect: visible });
        house::target(ui.ctx(), &format!("kanban:spell:{name}:{}", seen.len() - 1), visible);
    }
    if response.secondary_clicked()
        && !changed
        && let Some(pos) = response.interact_pointer_pos()
    {
        let at = galley.cursor_from_pos(pos - output.galley_pos).index.0;
        let mark = mark_at(&spans, at);
        let over = |&(a, b): &(usize, usize)| starbase_design::rich_note::edit::link::over_word(galley, a, b, pos - output.galley_pos);
        if let Some((a, b)) = mark.or_else(|| starbase_spell::word_at(text, at).filter(over)) {
            let word: String = text.chars().skip(a).take(b - a).collect();
            let list = if mark.is_some() { spelling::suggestions(&word) } else { Vec::new() };
            with(|s| s.menu = Some(Menu { field: name.to_string(), pos, a, b, word, marked: mark.is_some(), list, rect: None }));
        }
    }
    with(|s| {
        s.marks.retain(|m| m.field != name);
        s.marks.extend(seen);
    });
    menu(ui.ctx(), name, text);
    response
}

/// One menu row that is also a test target.
fn row(ui: &mut Ui, target: &str, icon: Option<&str>, label: &str) -> bool {
    let top = ui.next_widget_position();
    let hit = house::menu_row(ui, icon, label, "", true);
    let bottom = ui.next_widget_position();
    house::target(ui.ctx(), target, Rect::from_min_max(top, Pos2::new(top.x + WORD_MENU_WIDTH, bottom.y)));
    hit
}

/// The right-click menu for the field `name`, when it is open for that field.
fn menu(ctx: &egui::Context, name: &str, text: &mut String) {
    let Some(open) =
        with(|s| s.menu.as_ref().filter(|m| m.field == name).map(|m| (m.pos, m.a, m.b, m.word.clone(), m.marked, m.list.clone(), m.rect)))
    else {
        return;
    };
    let (pos, a, b, word, marked, list, last) = open;
    // Esc closes the menu only (not the card); a click outside closes it too.
    let esc = starbase_design::typing::consume_escape_over_text(ctx);
    let outside = ctx.input(|i| i.pointer.any_pressed()) && ctx.input(|i| i.pointer.interact_pos()).zip(last).is_some_and(|(p, r)| !r.contains(p));
    let mut pick: Option<String> = None;
    let mut ignore = false;
    let mut act = None;
    let shown = egui::Area::new(egui::Id::NULL.with(("kanban_spell_menu", name)))
        .fixed_pos(pos + vec2(0.0, 4.0))
        .order(egui::Order::Foreground)
        .show(ctx, |ui| {
            egui::Frame::popup(ui.style()).inner_margin(egui::Margin::symmetric(0, house::S as i8)).show(ui, |ui| {
                house::menu(ui, WORD_MENU_WIDTH);
                if marked && list.is_empty() {
                    house::menu_inset(ui, |ui| house::note(ui, "No suggestions"));
                }
                for (i, s) in list.iter().enumerate() {
                    if row(ui, &format!("kanban:spell:suggest:{i}"), None, s) {
                        pick = Some(s.clone());
                    }
                }
                if marked {
                    house::menu_sep(ui);
                    ignore = row(ui, "kanban:spell:ignore-all", Some("close"), "Ignore all");
                }
                act = spelling::menu_rows(ui, &WordHere { word: word.clone(), marked }, "kanban:spell:");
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
    if let Some(act) = act {
        spelling::word_act(ctx, &act);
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

    /// Card 634: the person's dictionary from a word in a card; the text of the card stays as it is.
    #[test]
    fn s634_the_dictionary_from_a_word_of_a_card() {
        use egui_kittest::Harness;
        use egui_kittest::kittest::Queryable;
        const REMOVE: &str = "Remove \u{201c}Qzcard\u{201d} from dictionary";
        const OPEN: &str = "My dictionary\u{2026}";
        spelling::install_for_tests();
        spelling::add_word("Qzcard");
        let mut h = Harness::builder().with_size(egui::vec2(900.0, 700.0)).with_accessibility_check(false).build_ui_state(
            |ui, text: &mut String| {
                egui_extras::install_image_loaders(ui.ctx());
                spelling::from_text(ui.ctx());
                edit(ui, "title", text, Kind::Line);
                house::show_message(ui.ctx());
            },
            String::from("house Qzcards qzwrld"),
        );
        h.run_steps(3);
        // Right-click over the middle of the letters `a..b`.
        let menu = |h: &mut Harness<'_, String>, a: usize, b: usize| {
            let field = h.get_by_role(egui::accesskit::Role::TextInput).rect();
            let st = egui::TextEdit::load_state(&h.ctx, egui::Id::NULL.with(("kanban_field", "title")));
            assert!(st.is_some(), "the field is there");
            let text = h.state().clone();
            let font = egui::TextStyle::Body.resolve(&h.ctx.global_style());
            let wide = |n: usize| h.ctx.fonts_mut(|f| f.layout_no_wrap(text.chars().take(n).collect(), font.clone(), egui::Color32::BLACK).size().x);
            let pos = Pos2::new(field.left() + 8.0 + (wide(a) + wide(b)) / 2.0, field.center().y);
            h.event(egui::Event::PointerMoved(pos));
            for pressed in [true, false] {
                h.event(egui::Event::PointerButton { pos, button: egui::PointerButton::Secondary, pressed, modifiers: Default::default() });
                h.run_steps(1);
            }
            h.run_steps(3);
        };
        // A row is named by its words and its (empty) shortcut, hence the space at the end.
        let has = |h: &Harness<'_, String>, l: &str| h.query_by(|n| n.label().is_some_and(|x| x.trim_end() == l)).is_some();
        let click = |h: &mut Harness<'_, String>, l: &str| {
            h.get_by(|n| n.label().is_some_and(|x| x.trim_end() == l)).click();
            h.run_steps(4);
        };
        // Typing goes on in the field at once.
        let goes_on = |h: &mut Harness<'_, String>, after: &str| {
            let before = h.state().clone();
            h.event(egui::Event::Text("!".into()));
            h.run_steps(2);
            assert!(*h.state() != before && h.state().replace('!', "") == before, "after {after}: {:?}", h.state());
            h.key_press(egui::Key::Backspace);
            h.run_steps(2);
            assert_eq!(*h.state(), before);
        };
        menu(&mut h, 0, 5);
        assert!(has(&h, OPEN) && !has(&h, REMOVE) && !has(&h, "Ignore all") && !has(&h, "No suggestions"));
        h.key_press(egui::Key::Escape);
        h.run_steps(3);
        assert!(!has(&h, OPEN));
        menu(&mut h, 6, 13);
        assert!(has(&h, OPEN) && !has(&h, "Add to dictionary"));
        click(&mut h, REMOVE);
        assert!(!has(&h, OPEN) && !spelling::check_ranges("Qzcards").is_empty());
        goes_on(&mut h, "Remove");
        click(&mut h, "Undo");
        assert!(spelling::check_ranges("Qzcards").is_empty());
        goes_on(&mut h, "Undo");
        menu(&mut h, 14, 20);
        assert!(has(&h, "Ignore all") && has(&h, OPEN) && !has(&h, REMOVE));
        click(&mut h, "Add to dictionary");
        assert!(
            spelling::known("qzwrld") && starbase_design::ui::message_bar::current(&h.ctx).is_some_and(|m| m.text == "\u{201c}qzwrld\u{201d} added")
        );
        click(&mut h, "My dictionary");
        assert!(spelling::dictionary_open());
        // Out of the search box, then out of the window.
        for _ in 0..2 {
            h.key_press(egui::Key::Escape);
            h.run_steps(3);
        }
        assert!(!spelling::dictionary_open());
        goes_on(&mut h, "the window");
        assert_eq!(h.state(), "house Qzcards qzwrld");
    }

    /// Card 634: "My dictionary" opened from the notes has the keyboard, and gives it back to them.
    #[test]
    fn s634_the_dictionary_from_the_notes_of_a_card() {
        use egui_kittest::Harness;
        use egui_kittest::kittest::Queryable;
        spelling::install_for_tests();
        let mut h = Harness::builder().with_size(egui::vec2(900.0, 700.0)).with_accessibility_check(false).build_ui_state(
            |ui, (text, at): &mut (String, Option<Rect>)| {
                egui_extras::install_image_loaders(ui.ctx());
                spelling::from_text(ui.ctx());
                lend_spelling();
                *at = starbase_design::rich_note::edit::rich_note_edit(ui, "s634", text, crate::theme::look(), "", 300.0).rect;
                house::show_message(ui.ctx());
            },
            (String::from("house two"), None),
        );
        h.run_steps(3);
        let pos = h.state().1.expect("the notes").left_top() + vec2(14.0, 10.0);
        for button in [egui::PointerButton::Primary, egui::PointerButton::Secondary] {
            h.event(egui::Event::PointerMoved(pos));
            for pressed in [true, false] {
                h.event(egui::Event::PointerButton { pos, button, pressed, modifiers: Default::default() });
                h.run_steps(1);
            }
            h.run_steps(3);
        }
        h.get_by(|n| n.label().is_some_and(|x| x.trim_end() == "My dictionary\u{2026}")).click();
        h.run_steps(5);
        assert!(spelling::dictionary_open());
        h.event(egui::Event::Text("qzs".into()));
        h.run_steps(3);
        assert_eq!((spelling::dictionary_find().as_str(), h.state().0.as_str()), ("qzs", "house two"));
        // Out of the search box, then the window closes. One more would leave the notes.
        for _ in 0..2 {
            h.key_press(egui::Key::Escape);
            h.run_steps(4);
        }
        assert!(!spelling::dictionary_open());
        h.event(egui::Event::Text("!".into()));
        h.run_steps(3);
        assert_eq!(h.state().0.replace('!', ""), "house two");
        assert!(h.state().0.contains('!'), "typing goes on in the notes");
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
