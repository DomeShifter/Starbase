use super::*;
use egui_kittest::Harness;

fn note(src: &str) -> Note {
    let mut n = Note::parse(src);
    ensure_block(&mut n);
    n
}

/// Notes as written on cards, every block kind included.
const CORPUS: &[&str] = &[
    "",
    "Call Ben about the van",
    "line one\nline two\n\nafter a blank\n\n\n",
    "# Plan\n\nSome *soft* text and **bold**.\n\n- one\n- two\n  - nested\n\n1. first\n2. second\n\n- [ ] open\n- [x] done\n",
    "> quoted\n\n```rust\nfn main() {}\n```\n\n---\n\n| a | b |\n|---|---|\n| 1 | 2 |\n\nCafé ☕ and 🎉 done",
    "Mixed __under__ and _it_ marks [link](https://example.com) <b>html</b>\n",
];

#[test]
fn typing_goes_where_the_caret_is_multibyte_included() {
    let mut n = note("Café");
    let p = insert(&mut n, Pos::new(0, 3), "é🎉");
    assert_eq!(plain(&n), "Café🎉é");
    assert_eq!(p, Pos::new(0, 5));
    let e = end(&n);
    let p = insert(&mut n, e, " ok");
    assert_eq!(plain(&n), "Café🎉é ok");
    assert_eq!(p, Pos::new(0, 9));
    let p = backspace(&mut n, Pos::new(0, 5));
    assert_eq!((plain(&n), p), ("Caféé ok".to_string(), Pos::new(0, 4)));
}

#[test]
fn backspace_and_delete_remove_one_character_each() {
    let mut n = note("a🎉é");
    let p = backspace(&mut n, Pos::new(0, 2));
    assert_eq!((plain(&n), p), ("aé".to_string(), Pos::new(0, 1)));
    let p = delete_forward(&mut n, Pos::new(0, 1));
    assert_eq!((plain(&n), p), ("a".to_string(), Pos::new(0, 1)));
    let p = delete_forward(&mut n, p);
    assert_eq!((plain(&n), p), ("a".to_string(), Pos::new(0, 1)));
    let p = backspace(&mut n, Pos::new(0, 0));
    assert_eq!((plain(&n), p), ("a".to_string(), Pos::new(0, 0)));
}

#[test]
fn enter_in_a_paragraph_is_a_new_line_and_in_a_list_a_new_item() {
    let mut n = note("hello world");
    let p = enter(&mut n, Pos::new(0, 5));
    assert_eq!(plain(&n), "hello\n world");
    assert_eq!(p, Pos::new(0, 6));
    assert_eq!(n.to_markdown(), "hello\n world");

    // A split keeps every character: the space stays with the part it was in.
    let mut n = note("- onetwo\n- three\n");
    let p = enter(&mut n, Pos::new(0, 3));
    assert_eq!(p, Pos::new(1, 0));
    assert_eq!(n.to_markdown(), "- one\n- two\n- three\n");

    let mut n = note("1. a\n2. b\n");
    enter(&mut n, Pos::new(0, 1));
    assert!(matches!(n.blocks()[1].kind, Kind::Numbered { number: 2, .. }));

    let mut n = note("- [x] done item\n");
    enter(&mut n, Pos::new(0, 4));
    assert!(matches!(n.blocks()[1].kind, Kind::Tick { done: false, .. }));
    assert_eq!(plain(&n), "done\n item");

    let mut n = note("# Title here\n");
    enter(&mut n, Pos::new(0, 5));
    assert_eq!(n.blocks()[1].kind, Kind::Paragraph);
    assert_eq!(plain(&n), "Title\n here");
}

#[test]
fn backspace_at_a_block_start_joins_it_to_the_one_above() {
    let mut n = note("- one\n- two\n");
    let p = backspace(&mut n, Pos::new(1, 0));
    assert_eq!(p, Pos::new(0, 3));
    assert_eq!(n.to_markdown(), "- onetwo\n");
    // Delete at the end does the same join.
    let mut n = note("- one\n- two\n");
    let p = delete_forward(&mut n, Pos::new(0, 3));
    assert_eq!((p, n.to_markdown()), (Pos::new(0, 3), "- onetwo\n".to_string()));
}

#[test]
fn a_blank_line_or_rule_above_goes_and_the_block_keeps_its_bytes() {
    let src = "para\n\n__kept__ *style*\n";
    let mut n = note(src);
    assert_eq!(n.blocks()[1].kind, Kind::Blank);
    let p = backspace(&mut n, Pos::new(2, 0));
    assert_eq!(p, Pos::new(1, 0));
    assert_eq!(n.to_markdown(), "para\n__kept__ *style*\n");
    let mut n = note("a\n\n---\n\nb\n");
    let rule = n.blocks().iter().position(|b| b.kind == Kind::Rule).unwrap();
    backspace(&mut n, Pos::new(rule + 1, 0));
    assert!(n.blocks().iter().all(|b| b.kind != Kind::Rule) || n.blocks().len() < 5);
}

#[test]
fn a_selection_across_blocks_is_deleted_and_the_ends_join() {
    let mut n = note("# Head line\n\nmiddle\n\n- item text\n");
    let a = Pos::new(0, 4);
    // "item" is 4 chars: cutting from after "Head" to after "item" leaves "Head" + " text".
    let b = Pos::new(4, 4);
    let p = delete_range(&mut n, a, b);
    assert_eq!(p, a);
    assert_eq!(plain(&n), "Head text");
    assert_eq!(n.blocks().len(), 1);
    // Either order, same result.
    let mut m = note("# Head line\n\nmiddle\n\n- item text\n");
    delete_range(&mut m, b, a);
    assert_eq!(plain(&m), plain(&n));
    assert_eq!(text_between(&note("ab\ncd\n\nef"), Pos::new(0, 1), Pos::new(2, 1)), "b\ncd\n\ne");
}

#[test]
fn deleting_from_a_blank_line_takes_the_next_block_kind() {
    let mut n = note("\n\n- x y\n");
    let first = n.blocks().iter().position(|b| b.kind == Kind::Blank).unwrap();
    // One Blank block per empty line, so the list item is found, not assumed to be first + 1.
    let item = n.blocks().iter().position(|b| matches!(b.kind, Kind::Bullet { .. })).unwrap();
    let p = delete_range(&mut n, Pos::new(first, 0), Pos::new(item, 2));
    assert_eq!(p.block, first);
    assert!(matches!(n.blocks()[first].kind, Kind::Bullet { .. }));
    assert_eq!(plain(&n).trim_start(), "y");
}

#[test]
fn typing_into_a_blank_line_or_after_a_rule_makes_a_paragraph() {
    let mut n = note("a\n\nb");
    let p = insert(&mut n, Pos::new(1, 0), "mid");
    assert_eq!(p, Pos::new(1, 3));
    assert_eq!(n.blocks()[1].kind, Kind::Paragraph);
    let mut n = note("---\n");
    let p = insert(&mut n, Pos::new(0, 0), "after");
    assert_eq!(p, Pos::new(1, 5));
    assert_eq!(plain(&n), "\nafter");
}

#[test]
fn styles_survive_typing_inside_them() {
    let mut n = note("some **bold** text");
    insert(&mut n, Pos::new(0, 7), "X");
    assert_eq!(n.to_markdown(), "some **boXld** text");
    // Joining keeps both sides' marks.
    let mut n = note("- *a*\n- **b**\n");
    backspace(&mut n, Pos::new(1, 0));
    assert_eq!(n.to_markdown(), "- *a***b**\n");
}

#[test]
fn untouched_blocks_save_back_byte_for_byte() {
    for src in CORPUS {
        let n0 = note(src);
        for k in 0..n0.blocks().len() {
            if matches!(n0.blocks()[k].kind, Kind::Rule) {
                continue;
            }
            let mut n = n0.clone();
            insert(&mut n, Pos::new(k, 0), "Z");
            let out = n.to_markdown();
            let mut rest = out.as_str();
            for (i, b) in n0.blocks().iter().enumerate() {
                let Some(raw) = b.raw() else { continue };
                if i == k {
                    continue;
                }
                let raw = raw.trim_end_matches('\n');
                let at = rest.find(raw).unwrap_or_else(|| panic!("block {i} of {src:?} changed after typing in block {k}: {out:?}"));
                rest = &rest[at + raw.len()..];
            }
            // What was typed is there after a reload.
            let again = Note::parse(&out);
            assert!(plain(&again).contains('Z'), "{src:?} block {k}: {out:?}");
        }
        // Nothing typed: the stored text is not rewritten at all.
        assert_eq!(n0.to_markdown(), *src, "untouched note changed");
    }
}

#[test]
fn what_is_typed_reads_back_the_same_after_saving() {
    let mut n = note("");
    let mut p = Pos::default();
    for piece in ["Café plan 🎉", "\n", "second line", "\n", "\n", "after a gap é"] {
        p = insert(&mut n, p, piece);
    }
    let typed = plain(&n);
    assert_eq!(typed, "Café plan 🎉\nsecond line\n\nafter a gap é");
    assert_eq!(plain(&Note::parse(&n.to_markdown())), typed);
    // Characters that mean something in Markdown stay literal.
    let mut n = note("");
    insert(&mut n, Pos::default(), "# not a heading *nor bold* - [ ] 1. x");
    assert_eq!(plain(&Note::parse(&n.to_markdown())), "# not a heading *nor bold* - [ ] 1. x");
}

#[test]
fn undo_and_redo_step_through_changes_and_group_typing() {
    let mut n = note("start");
    let (mut caret, mut anchor) = (end(&n), end(&n));
    let mut h = History::default();
    for c in [" a", "b", "c"] {
        h.record(&n, caret, anchor, true);
        caret = insert(&mut n, caret, c);
        anchor = caret;
    }
    h.record(&n, caret, anchor, false);
    caret = enter(&mut n, caret);
    anchor = caret;
    assert_eq!(plain(&n), "start abc\n");
    assert!(h.undo(&mut n, &mut caret, &mut anchor));
    assert_eq!(plain(&n), "start abc");
    assert!(h.undo(&mut n, &mut caret, &mut anchor));
    assert_eq!((plain(&n).as_str(), caret), ("start", Pos::new(0, 5)));
    assert!(!h.undo(&mut n, &mut caret, &mut anchor));
    assert!(h.redo(&mut n, &mut caret, &mut anchor));
    assert!(h.redo(&mut n, &mut caret, &mut anchor));
    assert_eq!(plain(&n), "start abc\n");
    assert!(!h.redo(&mut n, &mut caret, &mut anchor));
    assert_eq!(h.counts(), (2, 0));
}

#[test]
fn steps_cross_block_ends() {
    let n = note("ab\n\n- c");
    assert_eq!(step(&n, Pos::new(0, 2), true), Pos::new(1, 0));
    assert_eq!(step(&n, Pos::new(1, 0), true), Pos::new(2, 0));
    assert_eq!(step(&n, Pos::new(2, 0), false), Pos::new(1, 0));
    assert_eq!(step(&n, Pos::new(1, 0), false), Pos::new(0, 2));
    assert_eq!(step(&n, Pos::new(0, 0), false), Pos::new(0, 0));
    assert_eq!(clamp(&n, Pos::new(9, 9)), end(&n));
}

struct Box_ {
    text: String,
    info: EditInfo,
}

fn editor(src: &str) -> Harness<'static, Box_> {
    // The house faces (bold/italic families) before the first frame, as the apps install them.
    let h = Harness::builder().with_size(egui::vec2(500.0, 400.0)).build_ui_state(
        |ui, b: &mut Box_| {
            b.info = rich_note_edit(ui, "t", &mut b.text, &Look::LIGHT, "Add notes…", 300.0);
        },
        Box_ { text: src.to_string(), info: EditInfo::default() },
    );
    crate::fonts::install_shared_faces(&h.ctx);
    // The test machine has no emoji face: draw a box for 🎉 instead of stopping (the apps ship one).
    h.ctx.set_missing_glyph_policy(egui::MissingGlyphPolicy::Tofu);
    h
}

fn press(h: &mut Harness<'static, Box_>, key: Key, modifiers: egui::Modifiers) {
    h.input_mut().events.push(egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers });
    h.input_mut().events.push(egui::Event::Key { key, physical_key: None, pressed: false, repeat: false, modifiers });
    h.run();
}

fn click(h: &mut Harness<'static, Box_>, pos: Pos2) {
    let m = egui::Modifiers::NONE;
    h.input_mut().events.push(egui::Event::PointerMoved(pos));
    h.input_mut().events.push(egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed: true, modifiers: m });
    h.run();
    h.input_mut().events.push(egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed: false, modifiers: m });
    h.run();
}

fn type_text(h: &mut Harness<'static, Box_>, s: &str) {
    h.input_mut().events.push(egui::Event::Text(s.to_string()));
    h.run();
}

#[test]
fn the_widget_types_selects_deletes_and_undoes() {
    let mut h = editor("first\n\n- item\n");
    h.run();
    assert_eq!(h.state().text, "first\n\n- item\n", "opening changes nothing");
    let r = h.state().info.rect.unwrap();
    // Click at the very end of the first line, then type.
    click(&mut h, Pos2::new(r.right() - 2.0, r.top() + 6.0));
    assert!(h.state().info.focused);
    assert_eq!(h.state().info.caret, Pos::new(0, 5));
    type_text(&mut h, " é🎉");
    assert_eq!(h.state().text, "first é🎉\n\n- item\n");
    // Shift+Down twice then delete: selection across blocks.
    press(&mut h, Key::ArrowDown, egui::Modifiers::SHIFT);
    press(&mut h, Key::ArrowDown, egui::Modifiers::SHIFT);
    assert_eq!(h.state().info.anchor, Pos::new(0, 8));
    assert_eq!(h.state().info.caret.block, 2);
    press(&mut h, Key::Backspace, egui::Modifiers::NONE);
    assert_eq!(h.state().info.blocks, 1);
    press(&mut h, Key::Z, egui::Modifiers::COMMAND);
    assert_eq!(h.state().text, "first é🎉\n\n- item\n");
    press(&mut h, Key::Z, egui::Modifiers::COMMAND);
    assert_eq!(h.state().text, "first\n\n- item\n");
    press(&mut h, Key::Y, egui::Modifiers::COMMAND);
    assert_eq!(h.state().text, "first é🎉\n\n- item\n");
    // Enter splits, Backspace joins again.
    press(&mut h, Key::Home, egui::Modifiers::NONE);
    press(&mut h, Key::ArrowDown, egui::Modifiers::NONE);
    press(&mut h, Key::ArrowDown, egui::Modifiers::NONE);
    assert_eq!(h.state().info.caret, Pos::new(2, 0));
    press(&mut h, Key::ArrowRight, egui::Modifiers::NONE);
    press(&mut h, Key::ArrowRight, egui::Modifiers::NONE);
    press(&mut h, Key::Enter, egui::Modifiers::NONE);
    assert_eq!(h.state().text, "first é🎉\n\n- it\n- em\n");
    // Slice 3: the first Backspace at an item's start takes the bullet off (as in Docs), the second joins.
    press(&mut h, Key::Backspace, egui::Modifiers::NONE);
    assert_eq!(h.state().text, "first é🎉\n\n- it\nem\n");
    press(&mut h, Key::Backspace, egui::Modifiers::NONE);
    assert_eq!(h.state().text, "first é🎉\n\n- item\n");
    // A text change from outside (another card) starts afresh: no undo into it.
    h.state_mut().text = "other card".into();
    h.run();
    press(&mut h, Key::Z, egui::Modifiers::COMMAND);
    assert_eq!(h.state().text, "other card");
    assert_eq!(h.state().info.undo, 0);
}

#[test]
fn an_empty_note_shows_the_hint_and_takes_text() {
    let mut h = editor("");
    h.run();
    let r = h.state().info.rect.unwrap();
    assert!(r.height() >= 300.0, "the whole box is clickable");
    click(&mut h, r.center());
    type_text(&mut h, "Hello");
    press(&mut h, Key::Enter, egui::Modifiers::NONE);
    type_text(&mut h, "World");
    assert_eq!(h.state().text, "Hello\nWorld");
    assert_eq!(h.state().info.plain, "Hello\nWorld");
}

#[test]
fn typing_at_a_links_edges_is_plain_text_and_inside_it_grows_the_link() {
    let mut n = note("See [now](https://example.org/now)\n");
    let p = insert(&mut n, Pos::new(0, 7), " wrngg");
    assert_eq!((p, n.to_markdown()), (Pos::new(0, 13), "See [now](https://example.org/now) wrngg\n".to_string()));
    let mut n = note("[now](https://example.org/now) end\n");
    insert(&mut n, Pos::new(0, 0), "x");
    insert(&mut n, Pos::new(0, 4), "y");
    assert_eq!(n.to_markdown(), "x[now](https://example.org/now)y end\n");
    let mut n = note("a [now](https://example.org/now)\n");
    insert(&mut n, Pos::new(0, 3), "k");
    assert_eq!(n.to_markdown(), "a [nkow](https://example.org/now)\n");
}

#[test]
fn backspace_at_a_bullet_start_first_drops_the_bullet_then_joins() {
    // Card 171 slice 3 behaviour (as in Google Docs): no text is lost by either press.
    let mut n = note("- one\n- two\n");
    assert!(crate::rich_note::edit::format::unformat_at_start(&mut n, Pos::new(1, 0)));
    assert_eq!((n.blocks().len(), n.blocks()[1].kind.clone()), (2, Kind::Paragraph));
    let p = backspace(&mut n, Pos::new(1, 0));
    assert_eq!((p, n.to_markdown()), (Pos::new(0, 3), "- onetwo\n".to_string()));
}

#[test]
fn pasted_html_keeps_its_look_and_plain_paste_goes_in_as_text() {
    let mut h = editor("");
    h.run();
    let r = h.state().info.rect.unwrap();
    click(&mut h, r.center());
    paste::offer_html("Title\nsome bold text", "<h1>Title</h1><p>some <b>bold</b> text</p>".to_string());
    h.input_mut().events.push(egui::Event::Paste("Title\nsome bold text".to_string()));
    h.run();
    let got = h.state().text.clone();
    assert!(got.contains("# Title") && got.contains("**bold**"), "panicked: formatted paste {got:?}");
    // No HTML offered (Ctrl+Shift+V): the text goes in exactly as it is.
    h.input_mut().events.push(egui::Event::Paste("<b>x</b>".to_string()));
    h.run();
    assert!(h.state().text.contains("\\<b>x\\</b>"), "panicked: plain paste {:?}", h.state().text);
    assert!(!h.state().text.contains("**x**"), "panicked: plain paste was formatted");
}

#[test]
fn paste_blocks_inline_multi_block_and_list_tail() {
    let b = |k: Kind, t: &str| Block::new(k, vec![Run::plain(t)]);
    let mut n = note("hello world");
    let p = paste::paste_blocks(&mut n, Pos::new(0, 5), vec![b(Kind::Paragraph, " big")]);
    assert_eq!((plain(&n), p), ("hello big world".to_string(), Pos::new(0, 9)), "panicked: inline");
    let mut n = note("ab");
    paste::paste_blocks(&mut n, Pos::new(0, 1), vec![b(Kind::Heading(1), "H"), b(Kind::Paragraph, "P")]);
    assert_eq!(n.to_markdown(), "a\n# H\nP\nb", "panicked: multi {:?}", n.to_markdown());
    let mut n = note("");
    paste::paste_blocks(&mut n, Pos::new(0, 0), vec![b(Kind::Bullet { indent: 0, marker: '-' }, "x"), b(Kind::Blank, "")]);
    assert_eq!(n.to_markdown().trim_end(), "- x", "panicked: list tail blank dropped {:?}", n.to_markdown());
}

#[test]
fn copy_forms_gives_markdown_and_html_only_when_formatted() {
    let n = note("plain words\n\n# Head **bold**\n");
    let all = paste::slice(&n, Pos::new(0, 0), end(&n));
    let (t, html) = paste::copy_forms(&all, "x");
    assert!(html.contains("<h1>") && html.contains("<b>") || html.contains("<strong>"), "panicked: html {html}");
    assert!(t.contains("# Head"), "panicked: text {t}");
    let one = paste::slice(&note("plain words"), Pos::new(0, 0), Pos::new(0, 5));
    assert_eq!(paste::copy_forms(&one, "plain"), ("plain".to_string(), String::new()), "panicked: plain stays plain");
}

/// Card 342: a long note with a full undo history, then idle frames.
fn long_history_editor() -> Harness<'static, Box_> {
    let src: String = (0..120).map(|i| format!("line {i} of the note\n\n")).collect();
    let mut h = editor(&src);
    h.run();
    let r = h.state().info.rect.unwrap();
    click(&mut h, Pos2::new(r.right() - 2.0, r.top() + 6.0));
    for i in 0..230 {
        press(&mut h, Key::Enter, egui::Modifiers::NONE);
        type_text(&mut h, &format!("x{}", i % 10));
    }
    assert_eq!(h.state().info.undo, UNDO_MAX, "the history is full");
    h
}

#[test]
fn idle_and_typing_frames_do_not_copy_the_undo_history() {
    let mut h = long_history_editor();
    let before = HISTORY_CLONES.with(|c| c.get());
    let t = std::time::Instant::now();
    for _ in 0..50 {
        h.run();
    }
    let idle = t.elapsed() / 50;
    let t = std::time::Instant::now();
    for _ in 0..50 {
        type_text(&mut h, "a");
    }
    let typing = t.elapsed() / 50;
    let copies = HISTORY_CLONES.with(|c| c.get()) - before;
    eprintln!("CARD342 per frame: idle {idle:?}, typing {typing:?}, history copies over 100 frames: {copies}");
    assert_eq!(copies, 0, "no copy of the undo history per frame");
}

#[test]
fn typing_undo_redo_typing_again_behaves_the_same() {
    let mut h = editor("start");
    h.run();
    let r = h.state().info.rect.unwrap();
    click(&mut h, Pos2::new(r.right() - 2.0, r.top() + 6.0));
    type_text(&mut h, " one");
    let typed = h.state().text.clone();
    assert_eq!(typed, "start one");
    press(&mut h, Key::Enter, egui::Modifiers::NONE);
    let split = h.state().text.clone();
    type_text(&mut h, "two");
    let two = h.state().text.clone();
    assert_ne!(split, two);
    press(&mut h, Key::Z, egui::Modifiers::COMMAND);
    assert_eq!(h.state().text, split);
    press(&mut h, Key::Z, egui::Modifiers::COMMAND);
    assert_eq!(h.state().text, typed);
    press(&mut h, Key::Y, egui::Modifiers::COMMAND);
    assert_eq!(h.state().text, split);
    assert_eq!(h.state().info.redo, 1);
    // New typing after an undo drops the redo steps and is itself undoable.
    type_text(&mut h, "three");
    let three = h.state().text.clone();
    assert_eq!(h.state().info.redo, 0);
    assert_ne!(three, two);
    press(&mut h, Key::Y, egui::Modifiers::COMMAND);
    assert_eq!(h.state().text, three, "nothing to redo");
    press(&mut h, Key::Z, egui::Modifiers::COMMAND);
    assert_eq!(h.state().text, split);
    press(&mut h, Key::Z, egui::Modifiers::COMMAND);
    assert_eq!(h.state().text, typed);
}

#[test]
fn undo_still_works_after_the_text_was_saved_and_handed_back() {
    let mut h = editor("start");
    h.run();
    let r = h.state().info.rect.unwrap();
    click(&mut h, Pos2::new(r.right() - 2.0, r.top() + 6.0));
    type_text(&mut h, " one");
    // The card saves: the host stores the text and passes the same text back on the next frames.
    let saved = h.state().text.clone();
    h.state_mut().text = saved.clone();
    h.run();
    h.run();
    assert_eq!(h.state().info.undo, 1, "a save with unchanged text keeps the history");
    press(&mut h, Key::Z, egui::Modifiers::COMMAND);
    assert_eq!(h.state().text, "start");
    press(&mut h, Key::Y, egui::Modifiers::COMMAND);
    assert_eq!(h.state().text, saved);
}
