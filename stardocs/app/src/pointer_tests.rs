//! Card 559 (James, 24 Dec 2026): over a comment card, a suggestion card, a comment's icon and the
//! grey around the page the pointer is an arrow, and pressing there never reaches the page. The
//! page keeps its own text cursor and its drag selection.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, reason = "tests")]

use egui::{CursorIcon, Event, Modifiers, PointerButton, Pos2, Rect, accesskit::Role, pos2, vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::{By, Queryable};
use serde_json::json;

use crate::pointer_check::{not_arrow, pointer_at, pointer_check};
use crate::shell_tests::{Win, body_text, run, steps, type_text, window};

type H = Harness<'static, Win>;

/// The whole page fits, with no room for a card or an icon beside it: both lie over the page.
const NARROW: f32 = 885.0;

const WORDS: &str = "The hall is free on the third of May";
const LONG: &str = "First we ask the hall whether the third of May is still free, then we ask the band, then the \
    caterer, and only when all three have said yes do we write to the guests, who will want to know about parking, \
    trains, where to sleep and what to wear, so that needs a page of its own as well, with a map and a telephone number.";

/// A page with [`WORDS`], and a comment saying `text` on its second word, which has its card open.
fn commented(width: f32, text: &str) -> H {
    let mut h = window(width);
    type_text(&mut h, WORDS);
    run(&mut h, "select.range", json!({"anchor": {"block": 0, "off": 4}, "focus": {"block": 0, "off": 8}}));
    run(&mut h, "review.newComment", json!({ "text": text }));
    steps(&mut h, 6);
    h
}

/// Puts the caret at the end of the page and closes any open card.
fn close(h: &mut H) {
    wordcraft_ui_egui::canvas::deselect_balloon(&mut h.state_mut().app);
    let end = WORDS.len();
    run(h, "select.range", json!({"anchor": {"block": 0, "off": end}, "focus": {"block": 0, "off": end}}));
    steps(h, 4);
}

fn page(h: &H) -> Rect {
    h.state().app.canvas.page_rects[0]
}

fn card(h: &H) -> Rect {
    h.state().app.canvas.balloon_rects.first().expect("a card beside the page").1
}

/// Where the fields on `area` are: the only places on a card with a text cursor.
fn fields(h: &H, area: Rect) -> Vec<Rect> {
    h.query_all(By::new().predicate(|n| matches!(n.role(), Role::TextInput | Role::MultilineTextInput)))
        .map(|n| n.rect())
        .filter(|r| area.intersects(*r))
        .collect()
}

fn assert_arrow(h: &mut H, area: Rect, what: &str) {
    let fields = fields(h, area);
    let wrong = not_arrow(h, area, &fields, 9.0);
    assert!(wrong.is_empty(), "{what} {area:?}: not an arrow at {} points, first {:?}", wrong.len(), wrong[0]);
}

/// The middle of the letter gap at `off` on the page.
fn on_text(h: &mut H, off: usize) -> Pos2 {
    let sel = h.state().app.session.sel.clone();
    run(h, "select.range", json!({"anchor": {"block": 0, "off": off}, "focus": {"block": 0, "off": off}}));
    steps(h, 2);
    let (p, height) = wordcraft_ui_egui::canvas::caret_screen(&mut h.state_mut().app).expect("the caret is on a page");
    h.state_mut().app.session.sel = sel;
    steps(h, 2);
    pos2(p.x, p.y + height / 2.0)
}

fn button(h: &mut H, pos: Pos2, pressed: bool) {
    h.input_mut().events.push(Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE });
    steps(h, 1);
}

fn click_at(h: &mut H, pos: Pos2) {
    h.input_mut().events.push(Event::PointerMoved(pos));
    steps(h, 1);
    button(h, pos, true);
    button(h, pos, false);
    steps(h, 3);
}

/// Presses at `from`, moves to `to` in small steps and leaves the button down.
fn drag(h: &mut H, from: Pos2, to: Pos2) {
    h.input_mut().events.push(Event::PointerMoved(from));
    steps(h, 2);
    button(h, from, true);
    for i in 1..=10 {
        h.input_mut().events.push(Event::PointerMoved(from + (to - from) * (i as f32 / 10.0)));
        steps(h, 1);
    }
}

#[test]
fn s559_writing_a_comment_shows_the_arrow_but_in_its_field() {
    let mut h = commented(1400.0, "");
    type_text(&mut h, "Is it?");
    let area = card(&h);
    let seen = pointer_check(&mut h, area, &[]);
    for name in ["Comment", "Cancel", "Resolve", "More options"] {
        assert!(seen.iter().any(|s| s == name), "{name} was looked at: {seen:?}");
    }
    assert_arrow(&mut h, area, "the card being written");
    let field = *fields(&h, area).first().expect("the field to write in");
    assert_eq!(pointer_at(&mut h, field.center()), CursorIcon::Text, "the field itself");
    // The ⋯ menu, which hangs over the page.
    let more = h.get(By::new().label("More options")).rect().center();
    click_at(&mut h, more);
    let menu = h.get(By::new().label("Go to")).rect().union(h.get(By::new().label("Delete")).rect());
    assert_eq!(pointer_check(&mut h, menu, &[]), ["Go to", "Delete"]);
}

#[test]
fn s559_a_saved_comment_shows_the_arrow_short_long_and_opened() {
    for text in ["Is it?", LONG] {
        let mut h = commented(1400.0, text);
        close(&mut h);
        let area = card(&h);
        assert_eq!(h.state().app.canvas.balloon, None, "the card is closed");
        assert_arrow(&mut h, area, "the short card");
        // A click on the person's name opens it, as anywhere on the card.
        click_at(&mut h, area.left_top() + vec2(60.0, 20.0));
        assert!(h.state().app.canvas.balloon.is_some(), "a click opened the card");
        steps(&mut h, 3);
        let area = card(&h);
        assert_arrow(&mut h, area, "the opened card");
        if text == LONG {
            let less = h.get(By::new().label("Show less")).rect().center();
            assert_eq!(pointer_at(&mut h, less), CursorIcon::Default, "Show less");
            click_at(&mut h, less);
            assert_eq!(h.state().app.canvas.balloon, None, "Show less closed it");
        }
    }
}

/// Over the page itself, where only the card keeps the page's text cursor out (over the grey the
/// arrow is there anyway): with comments minimised in a narrow window the icon sits in the page's
/// margin and its card opens over the page. Its height was not remembered there, so only the top of
/// a tall card counted.
#[test]
fn s559_a_minimised_comment_shows_the_arrow_on_its_icon_and_its_card() {
    let mut h = commented(NARROW, LONG);
    h.state_mut().app.set_comments_beside(wordcraft_ui_egui::CommentsBeside::Icons);
    close(&mut h);
    let icon = card(&h);
    assert!(icon.width() < 40.0, "an icon, not a card: {icon:?}");
    assert!(page(&h).contains_rect(icon), "over the page: {icon:?} {:?}", page(&h));
    assert_eq!(pointer_at(&mut h, icon.center()), CursorIcon::Default, "the icon");
    click_at(&mut h, icon.center());
    let canvas = &h.state().app.canvas;
    let open = canvas.balloon_rects.iter().map(|b| b.1).find(|r| r.width() > 100.0);
    let area =
        open.unwrap_or_else(|| panic!("no card opened from {icon:?}: {:?}, chosen {:?}, page {:?}", canvas.balloon_rects, canvas.balloon, page(&h)));
    assert!(area.height() > 110.0, "tall enough to tell: {area:?}");
    assert!(page(&h).contains(area.center()), "over the page: {area:?} {:?}", page(&h));
    assert_arrow(&mut h, area, "the card from an icon");
}

#[test]
fn s559_a_suggestion_card_shows_the_arrow() {
    for width in [1400.0, NARROW] {
        let mut h = window(width);
        type_text(&mut h, WORDS);
        run(&mut h, "review.trackChanges", json!({"value": true}));
        run(&mut h, "select.range", json!({"anchor": {"block": 0, "off": 4}, "focus": {"block": 0, "off": 8}}));
        type_text(&mut h, "room");
        let word = on_text(&mut h, 6);
        click_at(&mut h, word + vec2(2.0, 0.0));
        let area = h.state().app.canvas.suggestion.as_ref().expect("the suggestion's card is open").rect;
        assert_eq!(page(&h).contains(area.center()), width == NARROW, "beside the page, or over it: {area:?} {:?}", page(&h));
        let seen = pointer_check(&mut h, area, &[]);
        for name in ["Accept", "Reject"] {
            assert!(seen.iter().any(|s| s == name), "{name} was looked at: {seen:?}");
        }
        assert_arrow(&mut h, area, "the suggestion card");
        // Pressing on it and dragging selects nothing on the page.
        let sel = h.state().app.session.sel.clone();
        drag(&mut h, area.left_bottom() + vec2(12.0, -6.0), word);
        button(&mut h, word, false);
        assert_eq!(h.state().app.session.sel, sel, "a drag from the card left the page alone");
    }
}

#[test]
fn s559_the_grey_around_the_page_shows_the_arrow_and_the_page_its_text_cursor() {
    let mut h = window(1400.0);
    type_text(&mut h, WORDS);
    let page = h.state().app.canvas.page_rects[0];
    let y = page.top() + 200.0;
    for (at, what) in [(pos2(page.left() - 12.0, y), "left of the page"), (pos2(page.right() + 12.0, y), "right of the page")] {
        assert_eq!(pointer_at(&mut h, at), CursorIcon::Default, "{what}");
    }
    let (from, to) = (on_text(&mut h, 4), on_text(&mut h, 8));
    assert_eq!(pointer_at(&mut h, from), CursorIcon::Text, "over the words");
    assert_eq!(pointer_at(&mut h, pos2(page.center().x, y + 100.0)), CursorIcon::Text, "over the empty part of the page");
    // Selecting by dragging works as before, and keeps the text cursor out over the grey.
    drag(&mut h, from, to);
    assert_eq!(h.state().app.session.selected_text(), "hall");
    h.input_mut().events.push(Event::PointerMoved(pos2(page.right() + 12.0, to.y)));
    steps(&mut h, 2);
    assert_eq!(h.output().platform_output.cursor_icon, CursorIcon::Text, "while selecting, over the grey");
    assert_eq!(h.state().app.session.selected_text(), &WORDS[4..], "the selection follows the pointer");
    button(&mut h, pos2(page.right() + 12.0, to.y), false);
}

#[test]
fn s559_pressing_on_a_card_and_dragging_selects_no_page_text() {
    let mut h = commented(1400.0, "Is it?");
    let word = on_text(&mut h, 20);
    for open in [true, false] {
        if !open {
            close(&mut h);
        }
        let area = card(&h);
        let sel = h.state().app.session.sel.clone();
        // From an empty part of the card, and from the person's name.
        for from in [area.left_bottom() + vec2(6.0, -4.0), area.left_top() + vec2(60.0, 20.0)] {
            drag(&mut h, from, word);
            button(&mut h, word, false);
            steps(&mut h, 2);
            assert_eq!(h.state().app.session.sel, sel, "open {open}: a drag from {from:?} left the page's selection alone");
            if open {
                // Nor does it hand the page the keyboard: the next letter replaced the selected word.
                type_text(&mut h, "x");
                assert_eq!(body_text(&mut h), WORDS, "typing after a drag from {from:?} stays out of the page");
            }
        }
    }
}

#[test]
fn s559_typing_and_copying_in_a_card_still_work() {
    let mut h = commented(1400.0, "Is it?");
    let area = card(&h);
    // A click on an empty part of the open card gives the page neither the caret nor the keyboard.
    let before = h.state().app.session.sel.clone();
    click_at(&mut h, area.left_bottom() + vec2(6.0, -4.0));
    type_text(&mut h, "x");
    assert_eq!(body_text(&mut h), WORDS, "typing after a click on the card stays out of the page");
    assert_eq!(h.state().app.session.sel, before, "the page's caret did not move");
    let field = *fields(&h, area).first().expect("the comment's field");
    click_at(&mut h, field.center());
    h.input_mut().events.push(Event::Key { key: egui::Key::A, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::COMMAND });
    steps(&mut h, 2);
    type_text(&mut h, "Yes it is");
    assert_eq!(body_text(&mut h), WORDS, "the page's words are untouched");
    h.input_mut().events.push(Event::Key { key: egui::Key::A, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::COMMAND });
    steps(&mut h, 1);
    h.input_mut().events.push(Event::Copy);
    steps(&mut h, 1);
    let copied: Vec<_> = h
        .output()
        .platform_output
        .commands
        .iter()
        .filter_map(|c| if let egui::OutputCommand::CopyText(t) = c { Some(t.clone()) } else { None })
        .collect();
    assert_eq!(copied, ["Yes it is"], "Ctrl+C copies the comment's words");
}
