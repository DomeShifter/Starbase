use super::*;

fn cmds() -> Vec<Command> {
    vec![
        Command::new("a", "File › Open", "Ctrl+O"),
        Command::new("b", "Format › Bold", "Ctrl+B"),
        Command::new("c", "Format › Italic", "Ctrl+I"),
        Command::new("d", "View › Full screen", ""),
    ]
}

fn labels(v: Vec<&Command>) -> Vec<&str> {
    v.into_iter().map(|c| c.label.as_str()).collect()
}

#[test]
fn empty_query_lists_everything_recent_first() {
    let c = cmds();
    assert_eq!(labels(filter(&c, &[], "", Mode::Search)).len(), 4);
    let r = vec!["d".to_owned(), "b".to_owned()];
    assert_eq!(labels(filter(&c, &r, "", Mode::Search)), ["View › Full screen", "Format › Bold", "File › Open", "Format › Italic"]);
}

#[test]
fn typing_filters_by_words_or_keys() {
    let c = cmds();
    assert_eq!(labels(filter(&c, &[], "bold", Mode::Search)), ["Format › Bold"]);
    assert_eq!(labels(filter(&c, &[], "format", Mode::Search)).len(), 2);
    assert_eq!(labels(filter(&c, &[], "ctrl i", Mode::Search)), ["Format › Italic"]);
    assert!(filter(&c, &[], "zzz", Mode::Search).is_empty());
}

#[test]
fn shortcut_list_holds_only_commands_with_keys() {
    let c = cmds();
    assert_eq!(filter(&c, &[], "", Mode::Shortcuts).len(), 3);
}

#[test]
fn running_a_command_makes_it_the_newest_recent_and_the_list_is_capped() {
    let mut p = Palette::default();
    for i in 0..12 {
        p.note_run(&format!("x{i}"));
    }
    p.note_run("x5");
    assert_eq!(p.recents()[0], "x5");
    assert_eq!(p.recents().len(), KEEP_RECENT);
    assert_eq!(p.recents().iter().filter(|r| *r == "x5").count(), 1);
}

#[test]
fn keys_read_spaced() {
    assert_eq!(spaced("Ctrl+Shift+V"), "Ctrl + Shift + V");
    assert_eq!(spaced("Ctrl++"), "Ctrl + +");
    assert_eq!(spaced(""), "");
}

#[test]
fn state_reports_what_is_listed() {
    let c = cmds();
    let mut p = Palette::default();
    assert!(!p.state(&c).open);
    p.open(Mode::Search);
    p.note_run("c");
    let s = p.state(&c);
    assert!(s.open && s.results[0] == "Format › Italic" && s.mode == "search");
}

fn hinted() -> Vec<Command> {
    vec![
        Command::new("a", "Insert › Pivot table", "").hint("Sums a table up by group, with totals for each group."),
        Command::new("b", "Insert › Function › SUM", "").hint("Adds up the numbers you pick, for row or column totals."),
        Command::new("c", "Format › Bold", "Ctrl+B"),
        Command::new("d", "Edit › Totals", "").hint("Shows a line of totals."),
    ]
}

#[test]
fn a_word_only_in_the_sentence_finds_the_command_and_shows_it() {
    let c = hinted();
    let ids: Vec<&str> = filter(&c, &[], "totals", Mode::Search).iter().map(|c| c.id.as_str()).collect();
    // The name match (d) comes before the sentence matches (a, b); those keep the app's order.
    assert_eq!(ids, ["d", "a", "b"]);
    assert_eq!(shown_hint(&c[0], "totals", Mode::Search), c[0].hint);
    assert_eq!(shown_hint(&c[3], "totals", Mode::Search), "", "the name matched: no sentence");
    assert_eq!(shown_hint(&c[2], "totals", Mode::Search), "", "no sentence at all");
}

#[test]
fn words_may_be_split_between_the_name_and_the_sentence() {
    let c = hinted();
    assert_eq!(labels(filter(&c, &[], "sum numbers", Mode::Search)), ["Insert › Function › SUM"]);
    assert!(filter(&c, &[], "sum zebra", Mode::Search).is_empty());
}

#[test]
fn no_sentence_is_shown_without_a_query_or_in_the_shortcut_list() {
    let c = hinted();
    assert_eq!(shown_hint(&c[0], "", Mode::Search), "");
    assert_eq!(shown_hint(&c[0], "   ", Mode::Search), "");
    assert_eq!(shown_hint(&c[0], "totals", Mode::Shortcuts), "");
    assert!(filter(&c, &[], "adds", Mode::Shortcuts).is_empty(), "the shortcut list searches names and keys only");
}

#[test]
fn a_recent_command_still_comes_first_and_commands_without_sentences_keep_their_order() {
    let c = hinted();
    let r = vec!["b".to_owned()];
    assert_eq!(filter(&c, &r, "totals", Mode::Search)[0].id, "b");
    let plain = cmds();
    assert_eq!(labels(filter(&plain, &[], "format", Mode::Search)), ["Format › Bold", "Format › Italic"]);
    assert_eq!(shown_hint(&plain[0], "open", Mode::Search), "");
}

#[test]
fn state_lists_the_sentence_shown_for_each_result() {
    let c = hinted();
    let mut p = Palette::default();
    p.open(Mode::Search);
    p.query = "totals".into();
    let s = p.state(&c);
    assert_eq!(s.results.len(), s.hints.len());
    assert_eq!(s.hints[0], "", "the name match shows no sentence");
    assert_eq!(s.hints[1], c[0].hint);
}

fn key_event(key: Key) -> egui::Event {
    egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::NONE }
}

/// One frame that carries the given key events, run through the box.
fn frame_with(p: &mut Palette, ctx: &Context, c: &[Command], keys: &[Key]) {
    let raw = egui::RawInput { events: keys.iter().map(|k| key_event(*k)).collect(), ..Default::default() };
    let look = Look { card: Color32::BLACK, text: Color32::WHITE, dim: Color32::GRAY, hover: Color32::DARK_GRAY, radius: 4 };
    let mut out = ctx.run_ui(raw, |ui| {
        p.ui(&ui.ctx().clone(), &look, c);
    });
    // No painter in a unit test: drop the font texture upload on purpose (epaint panics otherwise).
    out.textures_delta.clear();
}

#[test]
fn two_down_keys_in_one_frame_move_two_rows() {
    let c = cmds();
    let ctx = Context::default();
    let mut p = Palette::default();
    p.open(Mode::Search);
    frame_with(&mut p, &ctx, &c, &[]);
    frame_with(&mut p, &ctx, &c, &[Key::ArrowDown, Key::ArrowDown]);
    assert_eq!(p.pick, 2, "a fast typist's two Down keys inside one frame must both count");
    frame_with(&mut p, &ctx, &c, &[Key::ArrowUp, Key::ArrowDown, Key::ArrowDown, Key::ArrowDown]);
    assert_eq!(p.pick, 0, "up, down, down, down from row 3 of 4 wraps to row 1");
    frame_with(&mut p, &ctx, &c, &[Key::ArrowUp]);
    assert_eq!(p.pick, 3, "Up at row 1 wraps to the last row (row 4 of 4)");
}

#[test]
fn the_search_box_gets_the_keyboard_back_when_the_window_above_closes() {
    let look = Look { card: Color32::BLACK, text: Color32::WHITE, dim: Color32::GRAY, hover: Color32::DARK_GRAY, radius: 4 };
    let ctx = Context::default();
    let mut p = Palette::default();
    p.open(Mode::Search);
    let c = cmds();
    let (mut above, mut asked) = (String::new(), false);
    let mut seen = Vec::new();
    for i in 0..24 {
        let events = if i % 8 > 4 { vec![egui::Event::Text("x".into())] } else { vec![] };
        let raw = egui::RawInput { events, ..Default::default() };
        let mut out = ctx.run_ui(raw, |ui| {
            p.ui(&ui.ctx().clone(), &look, &c);
            if (8..16).contains(&i) {
                egui::Modal::new(Id::unique("above")).show(ui.ctx(), |ui| {
                    let r = ui.text_edit_singleline(&mut above);
                    if !asked {
                        asked = r.has_focus();
                        r.request_focus();
                    }
                });
            }
        });
        out.textures_delta.clear();
        if i % 8 == 7 {
            seen.push((p.query.clone(), above.clone()));
        }
    }
    let s = |a: &str, b: &str| (a.to_string(), b.to_string());
    assert_eq!(seen, [s("xxx", ""), s("xxx", "xxx"), s("xxxxxx", "xxx")], "last pair: does it come back");
}

/// The search opened (Alt+/) while a dialog with a focused text box is open; drawn before or after that dialog.
#[test]
fn the_search_over_a_dialog_gets_the_keyboard() {
    let look = Look { card: Color32::BLACK, text: Color32::WHITE, dim: Color32::GRAY, hover: Color32::DARK_GRAY, radius: 4 };
    let mut got = Vec::new();
    for first in [true, false] {
        for kept in [false, true] {
            let ctx = Context::default();
            let (mut p, c, mut under) = (Palette::default(), cmds(), String::new());
            for i in 0..18 {
                let events = if [5, 15, 16].contains(&i) { vec![egui::Event::Text("x".into())] } else { vec![] };
                let raw = egui::RawInput { events, ..Default::default() };
                let mut out = ctx.run_ui(raw, |ui| {
                    if i == 8 {
                        p.open(Mode::Search);
                    }
                    if first {
                        p.ui(&ui.ctx().clone(), &look, &c);
                    }
                    egui::Modal::new(Id::unique("under")).show(ui.ctx(), |ui| {
                        let r = ui.text_edit_singleline(&mut under);
                        if kept {
                            starbase_design::ui::keep_keys(ui, &r, egui::Rect::EVERYTHING, false);
                        } else if i == 2 {
                            r.request_focus();
                        }
                    });
                    if !first {
                        p.ui(&ui.ctx().clone(), &look, &c);
                    }
                });
                out.textures_delta.clear();
            }
            got.push((first, kept, under, p.query.clone()));
        }
    }
    assert!(got.iter().all(|g| g.2 == "x" && g.3 == "xx"), "(search drawn first, dialog's box uses keep_keys, dialog, search): {got:?}");
}
