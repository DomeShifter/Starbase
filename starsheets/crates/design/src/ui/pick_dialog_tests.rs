//! The whole form (card 645) over a page with a text box, which gets whatever the window lets through.

use super::*;
use egui::{Pos2, pos2};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;

const LONG: &str = "A title that is far too long for a window as narrow as this one is, and goes on";

struct Page {
    // The window, as its caller sets it up.
    title: &'static str,
    cross: bool,
    outside: bool,
    enter: bool,
    main_on: bool,
    buttons: bool,
    tall: f32,
    /// The caller keeps the window open whatever is pressed.
    stays: bool,
    several_lines: bool,
    list: bool,
    /// Another box above the word's.
    two: bool,
    // What came of it.
    form: PickForm,
    open: bool,
    ends: Vec<FormEnd>,
    places: Vec<(FormEnd, Rect)>,
    rect: Rect,
    word: String,
    text: String,
    list_shown: bool,
    first: String,
    /// Clicks that reached the page beside its box.
    on_page: usize,
    /// Presses that a page would see that reads the mouse itself, as a canvas does.
    presses: usize,
}

type Win = Harness<'static, Page>;

fn page_box() -> Id {
    Id::unique("the page")
}

fn word_box() -> Id {
    Id::unique("the word")
}

fn page(set: impl FnOnce(&mut Page)) -> Win {
    let mut p = Page {
        title: "Link",
        cross: true,
        outside: false,
        enter: true,
        main_on: true,
        buttons: true,
        tall: 0.0,
        stays: false,
        several_lines: false,
        list: false,
        two: false,
        form: PickForm::default(),
        open: false,
        ends: Vec::new(),
        places: Vec::new(),
        rect: Rect::NOTHING,
        word: String::new(),
        text: String::new(),
        list_shown: false,
        first: String::new(),
        on_page: 0,
        presses: 0,
    };
    set(&mut p);
    let mut h = Harness::builder().with_size(vec2(1200.0, 600.0)).build_ui_state(draw, p);
    h.ctx.memory_mut(|m| m.request_focus(page_box()));
    h.step();
    h
}

fn draw(ui: &mut Ui, p: &mut Page) {
    let ctx = ui.ctx().clone();
    if !p.open && ctx.input(|i| i.pointer.any_pressed()) {
        p.presses += 1;
    }
    if p.open {
        let mut form = std::mem::take(&mut p.form);
        let o = FormOptions {
            id: "t:form",
            width: 420.0,
            title: p.title,
            line: "",
            cross: p.cross,
            outside_closes: p.outside,
            enter: p.enter,
            fill: None,
        };
        let opening = form.is_opening();
        let out = form.show(
            &ctx,
            &Look::LIGHT,
            &o,
            p,
            |ui, p| {
                if opening {
                    ui.memory_mut(|m| m.request_focus(word_box()));
                }
                if p.two {
                    let name = ui.label("First").id;
                    ui.add(egui::TextEdit::singleline(&mut p.first)).labelled_by(name);
                }
                let edit = if p.several_lines { egui::TextEdit::multiline(&mut p.word) } else { egui::TextEdit::singleline(&mut p.word) };
                let name = ui.label("Word").id;
                ui.add(edit.id(word_box())).labelled_by(name);
                if p.list {
                    let list = ui.button("List");
                    p.list_shown = egui::Popup::menu(&list).show(|ui| ui.label("One")).is_some();
                }
                ui.add_space(p.tall);
            },
            |p| match p.buttons {
                true => FormButtons {
                    main: Some(("Insert", p.main_on && p.word != "bad")),
                    others: vec![("Cancel", true)],
                    left: Some(("Remove", Ok(()))),
                },
                false => FormButtons::default(),
            },
        );
        p.form = form;
        (p.places, p.rect) = (out.places, out.rect);
        if let Some(end) = out.end {
            p.ends.push(end);
            if !p.stays {
                p.open = false;
                p.form.close(&ctx);
            }
        }
    } else {
        p.form.settle(&ctx);
    }
    if ui.interact(ctx.content_rect(), Id::unique("the rest of the page"), Sense::click()).clicked() {
        p.on_page += 1;
    }
    let name = ui.label("Page").id;
    ui.add(egui::TextEdit::singleline(&mut p.text).id(page_box())).labelled_by(name);
}

fn steps(h: &mut Win, n: usize) {
    (0..n).for_each(|_| h.step());
}

/// Open, drawn and settled.
fn opened(set: impl FnOnce(&mut Page)) -> Win {
    let mut h = page(set);
    h.state_mut().open = true;
    steps(&mut h, 3);
    h
}

fn key(key: Key, pressed: bool) -> Event {
    Event::Key { key, physical_key: None, pressed, repeat: false, modifiers: Modifiers::NONE }
}

fn text(t: &str) -> Event {
    Event::Text(t.into())
}

fn button(at: Pos2, pressed: bool) -> Event {
    Event::PointerButton { pos: at, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE }
}

/// All of them in one frame, then two frames more.
fn at_once(h: &mut Win, events: impl IntoIterator<Item = Event>) {
    h.input_mut().events.extend(events);
    steps(h, 3);
}

fn press(h: &mut Win, k: Key) {
    at_once(h, [key(k, true)]);
    at_once(h, [key(k, false)]);
}

fn place(h: &Win, end: FormEnd) -> Pos2 {
    h.state().places.iter().find(|p| p.0 == end).unwrap_or_else(|| panic!("no {end:?}")).1.center()
}

fn click(h: &mut Win, at: Pos2) {
    at_once(h, [Event::PointerMoved(at)]);
    at_once(h, [button(at, true)]);
    at_once(h, [button(at, false)]);
}

fn ends(h: &Win) -> &[FormEnd] {
    &h.state().ends
}

const BESIDE: Pos2 = pos2(8.0, 590.0);

#[test]
fn each_way_of_closing_is_told_apart_and_gives_the_keyboard_back() {
    for want in [FormEnd::Cross, FormEnd::Esc, FormEnd::Outside, FormEnd::Main, FormEnd::Other(0), FormEnd::Left] {
        let mut h = opened(|p| p.outside = true);
        match want {
            FormEnd::Esc => press(&mut h, Key::Escape),
            FormEnd::Outside => click(&mut h, BESIDE),
            end => {
                let at = place(&h, end);
                click(&mut h, at);
            }
        }
        assert_eq!(ends(&h), [want]);
        steps(&mut h, 4);
        at_once(&mut h, [text("x")]);
        assert_eq!((h.state().text.as_str(), h.state().word.as_str()), ("x", ""), "{want:?}: typing goes to the page again");
    }
}

#[test]
fn without_a_cross_there_is_none() {
    let h = opened(|p| p.cross = false);
    assert!(h.state().places.iter().all(|p| p.0 != FormEnd::Cross));
    assert_eq!(h.state().places.len(), 3);
}

#[test]
fn a_click_beside_it_closes_only_if_asked_and_keeps_the_box_ready() {
    let mut h = opened(|_| ());
    click(&mut h, BESIDE);
    assert_eq!(ends(&h), []);
    at_once(&mut h, [text("x")]);
    assert_eq!((h.state().word.as_str(), h.state().text.as_str()), ("x", ""));
}

#[test]
fn enter_presses_the_main_button_only_if_asked() {
    for (enter, want) in [(true, &[FormEnd::Main][..]), (false, &[])] {
        let mut h = opened(|p| p.enter = enter);
        press(&mut h, Key::Enter);
        assert_eq!(ends(&h), want, "enter: {enter}");
    }
}

#[test]
fn enter_that_opened_the_window_or_is_held_does_nothing() {
    let mut h = page(|_| ());
    h.state_mut().open = true;
    at_once(&mut h, [key(Key::Enter, true)]);
    assert_eq!(ends(&h), [], "in the frame it opens");
    // Not let go of in between: egui itself marks these as repeats.
    for _ in 0..5 {
        at_once(&mut h, [key(Key::Enter, true)]);
    }
    assert_eq!(ends(&h), [], "held");
    at_once(&mut h, [key(Key::Enter, false)]);
    press(&mut h, Key::Enter);
    assert_eq!(ends(&h), [FormEnd::Main], "pressed again");
}

#[test]
fn enter_does_nothing_with_a_grey_button_a_list_open_or_in_several_lines() {
    let mut h = opened(|p| p.main_on = false);
    press(&mut h, Key::Enter);
    assert_eq!(ends(&h), [], "grey");
    at_once(&mut h, [text("x")]);
    assert_eq!(h.state().word, "x", "the box is still ready");

    let mut h = opened(|p| p.several_lines = true);
    press(&mut h, Key::Enter);
    assert_eq!((ends(&h), h.state().word.as_str()), (&[][..], "\n"), "several lines");

    let mut h = opened(|p| p.list = true);
    let list = h.get_by_label("List").rect().center();
    click(&mut h, list);
    assert!(h.state().list_shown);
    press(&mut h, Key::Enter);
    assert!(!ends(&h).contains(&FormEnd::Main), "a list is open");
}

#[test]
fn enter_on_another_button_is_that_button() {
    let mut h = opened(|_| ());
    // Tab: from the box to the next thing until Cancel has the keyboard.
    for _ in 0..8 {
        if h.get_by_label("Cancel").is_focused() {
            break;
        }
        press(&mut h, Key::Tab);
    }
    assert!(h.get_by_label("Cancel").is_focused());
    press(&mut h, Key::Enter);
    assert_eq!(ends(&h), [FormEnd::Other(0)]);
}

#[test]
fn the_button_knows_what_was_typed_in_the_same_frame() {
    let mut h = opened(|_| ());
    assert!(h.ctx.memory(|m| m.has_focus(word_box())));
    at_once(&mut h, [text("bad"), key(Key::Enter, true)]);
    assert_eq!((ends(&h), h.state().word.as_str()), (&[][..], "bad"));
}

#[test]
fn escape_closes_an_open_list_first() {
    let mut h = opened(|p| p.list = true);
    let list = h.get_by_label("List").rect().center();
    click(&mut h, list);
    assert!(h.state().list_shown);
    press(&mut h, Key::Escape);
    assert_eq!((ends(&h), h.state().list_shown), (&[][..], false));
    press(&mut h, Key::Escape);
    assert_eq!(ends(&h), [FormEnd::Esc]);
}

#[test]
fn two_in_one_frame_count_once_and_the_first_wins() {
    let mut h = opened(|_| ());
    at_once(&mut h, [key(Key::Enter, true), key(Key::Enter, false), key(Key::Enter, true)]);
    assert_eq!(ends(&h), [FormEnd::Main], "Enter twice");

    let mut h = opened(|_| ());
    at_once(&mut h, [key(Key::Escape, true), key(Key::Enter, true)]);
    assert_eq!(ends(&h), [FormEnd::Esc], "Escape first");

    let mut h = opened(|_| ());
    at_once(&mut h, [key(Key::Enter, true), key(Key::Escape, true)]);
    assert_eq!(ends(&h), [FormEnd::Main], "Enter first");

    let mut h = opened(|_| ());
    let at = place(&h, FormEnd::Main);
    at_once(&mut h, [Event::PointerMoved(at)]);
    at_once(&mut h, [button(at, true), button(at, false), button(at, true), button(at, false)]);
    assert_eq!(ends(&h), [FormEnd::Main], "a double click");

    let mut h = opened(|_| ());
    let at = place(&h, FormEnd::Other(0));
    at_once(&mut h, [Event::PointerMoved(at)]);
    at_once(&mut h, [button(at, true), button(at, false), key(Key::Enter, true)]);
    assert_eq!(ends(&h), [FormEnd::Other(0)], "Cancel, then Enter");

    for (first, wins, then) in [(Key::Escape, FormEnd::Esc, FormEnd::Main), (Key::Enter, FormEnd::Main, FormEnd::Other(0))] {
        let mut h = opened(|_| ());
        let at = place(&h, then);
        at_once(&mut h, [Event::PointerMoved(at)]);
        at_once(&mut h, [key(first, true), button(at, true), button(at, false)]);
        assert_eq!(ends(&h), [wins], "{first:?}, then a click on {then:?}");
    }
}

#[test]
fn letters_around_the_window_arrive_once() {
    let mut h = page(|_| ());
    h.state_mut().open = true;
    at_once(&mut h, [text("ab")]);
    assert_eq!((h.state().word.as_str(), h.state().text.as_str()), ("ab", ""), "typed while it opened");
    at_once(&mut h, [text("c"), key(Key::Enter, true), text("d")]);
    steps(&mut h, 4);
    assert_eq!((h.state().word.as_str(), h.state().text.as_str()), ("abc", "d"), "typed right after Enter");

    let mut h = opened(|p| p.stays = true);
    at_once(&mut h, [text("a"), key(Key::Enter, true), text("b"), key(Key::Escape, true), text("c")]);
    steps(&mut h, 4);
    assert_eq!((h.state().word.as_str(), h.state().text.as_str()), ("abc", ""), "the window stayed");
    assert_eq!(ends(&h), [FormEnd::Main, FormEnd::Esc]);
}

/// The mouse goes to `at` and clicks there.
fn clicks(at: Pos2) -> [Event; 3] {
    [Event::PointerMoved(at), button(at, true), button(at, false)]
}

/// Clicks and letters of one slow frame come one after the other, each where it was meant.
#[test]
fn clicks_and_letters_of_one_frame_keep_their_order() {
    let open = || {
        let h = opened(|p| p.two = true);
        let at = |name: &str| h.get_by_role_and_label(egui::accesskit::Role::TextInput, name).rect().center();
        let (first, word, save, cancel) = (at("First"), at("Word"), place(&h, FormEnd::Main), place(&h, FormEnd::Other(0)));
        (h, first, word, save, cancel)
    };
    let has = |h: &Win| (h.state().first.clone(), h.state().word.clone(), h.state().text.clone());
    let is = |a: &str, b: &str, c: &str| (a.to_string(), b.to_string(), c.to_string());

    let (mut h, first, _, save, _) = open();
    at_once(&mut h, [&clicks(first)[..], &[text("a")], &clicks(save)].concat());
    steps(&mut h, 6);
    assert_eq!((has(&h), ends(&h)), (is("a", "", ""), &[FormEnd::Main][..]), "a box, a letter, Insert");

    let (mut h, first, word, save, _) = open();
    at_once(&mut h, [&clicks(first)[..], &[text("a")], &clicks(word), &[text("b")], &clicks(save), &[text("c")]].concat());
    steps(&mut h, 8);
    assert_eq!((has(&h), ends(&h)), (is("a", "b", "c"), &[FormEnd::Main][..]), "both boxes, Insert, and on");

    // The letter still waits when the other box is clicked, which is drawn before the one it is for.
    let (mut h, first, word, ..) = open();
    at_once(&mut h, [&clicks(word)[..], &[text("a")], &clicks(first), &[text("b")]].concat());
    steps(&mut h, 8);
    assert_eq!((has(&h), ends(&h)), (is("b", "a", ""), &[][..]), "the lower box, then the upper one");

    let (mut h, first, ..) = open();
    at_once(&mut h, [&[text("a")][..], &clicks(first), &[text("b")]].concat());
    steps(&mut h, 6);
    assert_eq!((has(&h), ends(&h)), (is("b", "a", ""), &[][..]), "a letter, another box, a letter");

    let (mut h, _, _, save, _) = open();
    at_once(&mut h, [Event::PointerMoved(save), button(save, true), text("a"), button(save, false)]);
    steps(&mut h, 6);
    assert_eq!((has(&h), ends(&h)), (is("", "a", ""), &[FormEnd::Main][..]), "a letter while the button is down");
    assert!(!h.ctx.input(|i| i.pointer.any_down()));

    // The window is gone: a click that was meant for it doesn't reach what is behind it.
    for end in [FormEnd::Main, FormEnd::Other(0)] {
        let (mut h, _, _, save, cancel) = open();
        let (one, other) = if end == FormEnd::Main { (save, cancel) } else { (cancel, save) };
        at_once(&mut h, [&clicks(one)[..], &[text("a")], &clicks(other), &[text("b")]].concat());
        steps(&mut h, 8);
        assert_eq!((has(&h), ends(&h)), (is("", "", "ab"), &[end][..]), "{end:?}, letters, another button");
        assert_eq!((h.state().on_page, h.state().presses), (0, 0), "{end:?}");
        assert!(!h.ctx.input(|i| i.pointer.any_down()), "{end:?}: no button is left down");
        click(&mut h, other);
        assert_eq!(h.state().on_page, 1, "the page has the mouse again");
    }
}

#[test]
fn opened_again_at_once_the_keyboard_still_finds_its_way_back() {
    let mut h = opened(|_| ());
    h.input_mut().events.push(key(Key::Escape, true));
    h.step();
    assert!(!h.state().open);
    h.input_mut().events.push(key(Key::Escape, false));
    h.state_mut().open = true;
    steps(&mut h, 3);
    press(&mut h, Key::Escape);
    steps(&mut h, 4);
    at_once(&mut h, [text("x")]);
    assert_eq!((h.state().word.as_str(), h.state().text.as_str()), ("", "x"));
}

#[test]
fn a_long_title_stops_before_the_cross() {
    let h = opened(|p| p.title = LONG);
    let title = h.get_by_label_contains("A title that is").rect();
    let cross = h.state().places.iter().find(|p| p.0 == FormEnd::Cross).expect("a cross").1;
    assert!(title.right() <= cross.left() && title.height() < 40.0, "{title:?} {cross:?}");
    assert!(h.state().rect.width() < 480.0, "{:?}", h.state().rect);
}

#[test]
fn a_tall_body_scrolls_and_the_buttons_stay_in_view() {
    let short = opened(|_| ()).state().rect.height();
    let h = opened(|p| p.tall = 2000.0);
    let page = Rect::from_min_size(Pos2::ZERO, vec2(1200.0, 600.0));
    assert!(short < 300.0 && page.contains_rect(h.state().rect), "{short} {:?}", h.state().rect);
    assert_eq!(h.state().places.len(), 4);
    assert!(h.state().places.iter().all(|(_, r)| h.state().rect.contains_rect(*r)));
}

/// `house::dialog` is to be drawn by this one day: no cross, no click outside, a note's colour, no buttons.
#[test]
fn a_plain_note_without_cross_or_buttons_closes_by_escape() {
    let mut h = opened(|p| (p.cross, p.buttons, p.enter) = (false, false, false));
    assert!(h.state().places.is_empty());
    click(&mut h, BESIDE);
    press(&mut h, Key::Enter);
    assert_eq!(ends(&h), []);
    press(&mut h, Key::Escape);
    assert_eq!(ends(&h), [FormEnd::Esc]);
}

#[test]
fn a_note_has_its_own_colour() {
    let ctx = Context::default();
    let own = Color32::from_rgb(1, 2, 3);
    let mut found = false;
    let mut form = PickForm::default();
    // The window fades in.
    for _ in 0..60 {
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
            let o = FormOptions {
                id: "t:note",
                width: 300.0,
                title: "Note",
                line: "",
                cross: false,
                outside_closes: false,
                enter: false,
                fill: Some(own),
            };
            form.show(ui.ctx(), &Look::LIGHT, &o, &mut (), |_, ()| (), |()| FormButtons::default());
        });
        out.textures_delta.clear();
        found |= format!("{:?}", out.shapes).contains(&format!("{own:?}"));
    }
    assert!(found);
}
