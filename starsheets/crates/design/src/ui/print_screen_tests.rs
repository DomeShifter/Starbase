//! The print screen with a made-up document: what it asks for, says and answers.
#![allow(clippy::unwrap_used, clippy::indexing_slicing, reason = "tests")]

use super::*;
use egui::Key;
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};

#[derive(Clone, Copy, PartialEq, Debug)]
enum Which {
    All,
    Some,
}

struct Doc {
    screen: PrintScreen,
    dark: bool,
    which: Which,
    typed: String,
    paper: bool,
    tick: bool,
    /// Rows of choices below the first ones.
    more: usize,
    changed: bool,
    asked: Vec<(usize, f32)>,
    painted: Vec<(usize, Rect, Rect)>,
    acts: Vec<PrintAct>,
}

struct Source<'a>(&'a mut Doc);

impl PrintSource for Source<'_> {
    fn settings(&mut self, ui: &mut Ui, look: &Look) {
        let d = &mut *self.0;
        let now = print_choice(ui, look, "Pages", &[(Which::All, "All pages"), (Which::Some, "Some")], &mut d.which);
        if d.which == Which::Some {
            print_range(ui, look, &mut d.typed, now);
        }
        let (paper, tick) = (&mut d.paper, &mut d.tick);
        print_pair(
            ui,
            |ui| {
                print_choice(ui, look, "Paper", &[(true, "Letter"), (false, "A4")], paper);
            },
            |ui| {
                print_choice(ui, look, "Direction", &[(0, "Portrait")], &mut 0);
            },
        );
        print_tick(ui, look, "Page colour", tick);
        for i in 0..d.more {
            print_tick(ui, look, &format!("Choice {i}"), &mut false);
        }
        print_note(ui, look, "A line about it.");
    }
    fn pages(&mut self) -> Result<usize, String> {
        match self.0.which {
            Which::All => Ok(5),
            Which::Some => crate::page_range::read(&self.0.typed, 5, "page", "pages").map(|v| v.len()),
        }
    }
    fn size(&mut self, _: usize) -> Vec2 {
        if self.0.paper { vec2(612.0, 792.0) } else { vec2(595.0, 842.0) }
    }
    fn picture(&mut self, _: &egui::Context, page: usize, scale: f32) -> Option<TextureId> {
        self.0.asked.push((page, scale));
        None
    }
    fn paint(&mut self, painter: &egui::Painter, page: usize, at: Rect) {
        self.0.painted.push((page, at, painter.clip_rect()));
    }
    fn changed(&self) -> Option<&'static str> {
        self.0.changed.then_some("letter")
    }
}

fn screen(size: Vec2) -> Harness<'static, Doc> {
    let doc = Doc {
        screen: PrintScreen::default(),
        dark: false,
        which: Which::All,
        typed: String::new(),
        paper: false,
        tick: false,
        more: 0,
        changed: false,
        asked: Vec::new(),
        painted: Vec::new(),
        acts: Vec::new(),
    };
    let mut h = Harness::builder().with_size(size).build_ui_state(
        |ui, d: &mut Doc| {
            let ctx = ui.ctx();
            crate::ui::keep_scroll_bars(ctx);
            let mut s = std::mem::take(&mut d.screen);
            let act = s.show(ctx, d.dark, |_, _| None, &mut Source(d));
            d.screen = s;
            d.acts.extend(act);
        },
        doc,
    );
    h.run_steps(4);
    h
}

fn pick(h: &mut Harness<'_, Doc>, field: &str, choice: &str) {
    h.get_by_label(field).click();
    h.run_steps(3);
    h.get_by_label(choice).click();
    h.run_steps(3);
}

fn says(h: &Harness<'_, Doc>, words: &str) -> bool {
    h.query_by_label(words).is_some()
}

#[test]
fn the_pager_stops_at_both_ends_and_only_the_page_in_view_is_drawn() {
    let mut h = screen(vec2(1200.0, 800.0));
    assert!(says(&h, "5 pages will print") && says(&h, "Page 1 of 5"));
    h.get_by_label("Previous page").click();
    h.run_steps(2);
    assert!(says(&h, "Page 1 of 5"));
    h.state_mut().asked.clear();
    for n in 2..=5 {
        h.get_by_label("Next page").click();
        h.run_steps(2);
        assert!(says(&h, &format!("Page {n} of 5")));
    }
    h.get_by_label("Next page").click();
    h.run_steps(2);
    assert!(says(&h, "Page 5 of 5"));
    let mut seen: Vec<usize> = h.state().asked.iter().map(|a| a.0).collect();
    seen.dedup();
    assert_eq!(seen, [0, 1, 2, 3, 4]);
}

/// An app that paints the page itself gets the page in view and the paper's place, cut off at the bar below.
#[test]
fn an_app_can_paint_the_page_itself() {
    let mut h = screen(vec2(1200.0, 800.0));
    h.get_by_label("Next page").click();
    h.run_steps(2);
    let place = |h: &Harness<'_, Doc>| h.state().screen.rects().iter().find(|r| r.0 == "print:sheet").unwrap().1;
    let (page, at, clip) = *h.state().painted.last().unwrap();
    assert_eq!((page, at), (1, place(&h)));
    assert!(clip.contains_rect(at), "all of the page shows");
    for _ in 0..4 {
        h.get_by_label("Zoom in").click();
        h.run_steps(2);
    }
    let (_, large, clip) = *h.state().painted.last().unwrap();
    assert!(large.height() > at.height() && !clip.contains_rect(large) && clip.bottom() <= 800.0 - BAR, "{large} {clip}");
    assert_eq!(large, place(&h));
}

#[test]
fn fewer_pages_bring_the_view_back_to_a_page_that_is_there() {
    let mut h = screen(vec2(1200.0, 800.0));
    for _ in 0..4 {
        h.get_by_label("Next page").click();
        h.run_steps(2);
    }
    pick(&mut h, "Pages: All pages", "Some");
    assert!(says(&h, "Type which pages to print, like 1-3, 5"));
    assert!(h.query_by_label("Next page").is_none(), "no page, no pager");
    let asked = h.state().asked.len();
    h.run_steps(2);
    assert_eq!(h.state().asked.len(), asked);
    // Typing starts in the box at once.
    h.event(egui::Event::Text("2-3".into()));
    h.run_steps(3);
    assert_eq!(h.state().typed, "2-3");
    assert!(says(&h, "2 pages will print") && says(&h, "Page 2 of 2"));
}

#[test]
fn print_and_save_first_say_making_the_pdf_and_are_told_once() {
    for (button, act) in [("Print", PrintAct::Print), ("Save as PDF", PrintAct::Save)] {
        let mut h = screen(vec2(1200.0, 800.0));
        let button = h.query_all_by_label(button).find(|n| n.accesskit_node().role() == egui::accesskit::Role::Button).unwrap();
        button.click();
        h.step();
        h.step();
        assert!(h.state().acts.is_empty() && h.state().screen.is_making());
        assert!(says(&h, "Making the PDF"), "{act:?}: seen before the work starts");
        // Pressed again meanwhile: the same press.
        h.key_press(Key::Enter);
        h.run_steps(6);
        assert_eq!(h.state().acts, [act]);
        assert!(says(&h, "5 pages will print"));
    }
}

#[test]
fn enter_prints_but_not_a_wrong_range_and_not_the_enter_that_opened_the_screen() {
    let mut h = screen(vec2(1200.0, 800.0));
    h.state_mut().screen = PrintScreen::default();
    h.key_press(Key::Enter);
    h.run_steps(6);
    assert!(h.state().acts.is_empty(), "that Enter chose Print in the menu");
    pick(&mut h, "Pages: All pages", "Some");
    h.event(egui::Event::Text("9".into()));
    h.run_steps(2);
    h.key_press(Key::Enter);
    h.run_steps(6);
    assert!(h.state().acts.is_empty() && says(&h, "There are only 5 pages"));
    h.state_mut().typed = "2-4".into();
    h.run_steps(2);
    h.key_press(Key::Enter);
    h.run_steps(6);
    assert_eq!(h.state().acts, [PrintAct::Print]);
}

#[test]
fn enter_from_the_box_with_the_range_prints() {
    let mut h = screen(vec2(1200.0, 800.0));
    pick(&mut h, "Pages: All pages", "Some");
    h.event(egui::Event::Text("2-4".into()));
    h.run_steps(2);
    h.key_press(Key::Enter);
    h.run_steps(6);
    assert_eq!(h.state().acts, [PrintAct::Print]);
}

#[test]
fn escape_closes_the_list_then_leaves_the_box_then_goes_back() {
    let mut h = screen(vec2(1200.0, 800.0));
    h.get_by_label("Pages: All pages").click();
    h.run_steps(3);
    h.key_press(Key::Escape);
    h.run_steps(3);
    assert!(h.state().acts.is_empty() && h.query_by_label("Some").is_none());
    pick(&mut h, "Pages: All pages", "Some");
    h.key_press(Key::Escape);
    h.run_steps(3);
    assert!(h.state().acts.is_empty());
    h.key_press(Key::Escape);
    h.run_steps(3);
    assert_eq!(h.state().acts, [PrintAct::Back]);
    h.get_by_label("Back").click();
    h.run_steps(3);
    assert_eq!(h.state().acts, [PrintAct::Back, PrintAct::Back]);
}

/// The narrowest and lowest window we draw for, with more choices than fit: Print stays, and a bar shows.
#[test]
fn print_stays_in_sight_and_the_choices_get_a_bar_only_when_they_do_not_fit() {
    for dark in [false, true] {
        for (more, bar) in [(0, false), (30, true)] {
            let mut h = screen(vec2(1200.0, 620.0));
            h.state_mut().more = more;
            h.state_mut().dark = dark;
            h.run_steps(40);
            let handle = crate::ui::dialog_scroll_handle(h.ctx.global_style().visuals.dark_mode);
            let drawn = h.output().shapes.iter().any(|c| matches!(&c.shape, egui::Shape::Rect(r) if r.fill == handle && r.rect.width() == 10.0));
            assert_eq!(drawn, bar, "{more} more, dark {dark}");
            h.event(egui::Event::PointerMoved(pos2(200.0, 400.0)));
            h.event(egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: vec2(0.0, -3000.0),
                phase: egui::TouchPhase::Move,
                source: egui::MouseWheelSource::Unknown,
                modifiers: egui::Modifiers::NONE,
            });
            h.run_steps(30);
            let print = h.query_all_by_label("Print").find(|n| n.accesskit_node().role() == egui::accesskit::Role::Button).unwrap().rect();
            assert!(print.top() > 40.0 && print.bottom() < 120.0, "{print:?}");
            assert_eq!(print.left(), h.get_by_label_contains("Paper: ").rect().left(), "one edge for the buttons and the fields");
            let note = h.get_by_label("A line about it.").rect();
            assert!(note.bottom() < 620.0, "the last line can be reached: {note:?}");
        }
    }
}

#[test]
fn the_page_keeps_its_shape_fits_whole_and_zooms() {
    let mut h = screen(vec2(1200.0, 800.0));
    let sheet = |h: &Harness<'_, Doc>| h.state().screen.rects().iter().find(|r| r.0 == "print:sheet").unwrap().1;
    let a4 = sheet(&h);
    assert!((a4.width() / a4.height() - 595.0 / 842.0).abs() < 0.002);
    assert!(a4.top() >= AROUND - 1.0 && a4.bottom() <= 800.0 - BAR - AROUND + 1.0, "{a4:?}");
    pick(&mut h, "Paper: A4", "Letter");
    let letter = sheet(&h);
    assert!((letter.width() / letter.height() - 612.0 / 792.0).abs() < 0.002);
    for _ in 0..3 {
        h.get_by_label("Zoom in").click();
        h.run_steps(3);
    }
    let big = sheet(&h);
    assert!(big.width() > letter.width() * 1.3, "{big:?}");
    assert!((h.state().asked.last().unwrap().1 - big.width() / 612.0).abs() < 0.01, "drawn sharp at that size");
    h.get_by_label("Whole page").click();
    h.run_steps(3);
    assert_eq!(sheet(&h), letter);
}

#[test]
fn a_document_that_changed_is_offered_and_not_taken() {
    let mut h = screen(vec2(1200.0, 800.0));
    assert!(h.query_by_label("Refresh").is_none());
    h.state_mut().changed = true;
    h.run_steps(3);
    assert!(says(&h, "The letter has changed.") && says(&h, "5 pages will print"));
    assert!(h.state().acts.is_empty());
    h.get_by_label("Refresh").click();
    h.run_steps(3);
    assert_eq!(h.state().acts, [PrintAct::Refresh]);
}
