//! Card 648: every press of Print has an answer, and nothing stays behind in the browser.

use super::*;
use crate::ui::message_bar;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable as _;
use std::collections::BTreeSet;

/// A pretend browser: does what the rules say and counts what is left.
struct Browser {
    rules: Rules,
    now: f64,
    made: u32,
    /// PDF addresses not given back; those that go by themselves in a minute.
    live: BTreeSet<String>,
    going: BTreeSet<String>,
    /// The frame that is loading or printing.
    frame: Option<u64>,
    tabs_blocked: bool,
    prints: u32,
    tabs: u32,
    bar: Bar,
    /// How often the message was said.
    said: u32,
}

impl Browser {
    fn new() -> Browser {
        let (live, going) = Default::default();
        Browser {
            rules: Rules::default(),
            now: 0.0,
            made: 0,
            live,
            going,
            frame: None,
            tabs_blocked: false,
            prints: 0,
            tabs: 0,
            bar: Bar::Free,
            said: 0,
        }
    }

    fn blocking() -> Browser {
        Browser { tabs_blocked: true, ..Browser::new() }
    }

    fn run(&mut self, list: Vec<Do>) {
        for what in list {
            match what {
                Do::Frame(n, _) => {
                    assert_eq!(self.frame, None, "two frames at once");
                    self.frame = Some(n);
                }
                Do::RemoveFrame => assert!(self.frame.take().is_some(), "a frame that isn't there"),
                Do::Tab(n, url) => {
                    assert!(self.live.contains(&url) && !self.going.contains(&url), "a tab with an address that was given back");
                    self.tabs += u32::from(!self.tabs_blocked);
                    let next = self.rules.tabbed(n, !self.tabs_blocked);
                    self.run(next);
                }
                Do::GiveBack(url) => {
                    self.live.remove(&url);
                    self.going.remove(&url);
                }
                Do::GiveBackLater(url) => {
                    self.going.insert(url);
                }
                Do::Wake => {}
                Do::Say => {
                    assert_ne!(self.bar, Bar::Stays, "it took the place of what was not saved");
                    self.bar = Bar::Ours;
                    self.said += 1;
                }
                Do::Unsay => {
                    if self.bar == Bar::Ours {
                        self.bar = Bar::Free;
                    }
                }
            }
        }
    }

    fn press_for(&mut self, pages: u64, framed: bool) {
        if self.rules.starts(pages, self.now) {
            self.made += 1;
            let url = format!("blob:{}", self.made);
            self.live.insert(url.clone());
            let list = self.rules.start(url, pages, self.now, framed);
            self.run(list);
        }
        self.frame(false);
    }

    fn press(&mut self, framed: bool) {
        self.press_for(1, framed);
    }

    fn loaded(&mut self, n: u64, allowed: bool) {
        // The real one only calls for a frame that was there; an old one's late load comes too.
        self.prints += u32::from(allowed && self.frame == Some(n));
        let list = self.rules.framed(n, allowed);
        self.run(list);
        self.frame(false);
    }

    fn frame(&mut self, open: bool) {
        if open {
            self.bar = Bar::Free;
        }
        let list = self.rules.frame(self.now, open, self.bar);
        self.run(list);
        // Drawn: the next frame sees what was said.
        let list = self.rules.frame(self.now, false, self.bar);
        self.run(list);
    }

    fn a_minute(&mut self) {
        self.now += 60_000.0;
        for u in std::mem::take(&mut self.going) {
            self.live.remove(&u);
        }
    }
}

#[test]
fn a_print_asks_the_browser_once_and_gives_the_pdf_back() {
    let mut b = Browser::new();
    b.press(true);
    b.now += 200.0;
    b.press(true); // the second of two quick presses, before and after the frame has loaded
    b.loaded(1, true);
    b.press(true);
    assert_eq!((b.prints, b.tabs, b.made), (1, 0, 1));
    b.a_minute();
    assert!(b.live.is_empty(), "{:?}", b.live);
    // The next print: the frame before it goes.
    b.press(true);
    b.loaded(2, true);
    assert_eq!((b.prints, b.frame), (2, Some(2)));
}

#[test]
fn other_pages_take_the_place_of_those_still_loading() {
    let mut b = Browser::new();
    b.press_for(1, true);
    b.now += 100.0;
    b.press_for(2, true); // another sheet, or a correction
    assert_eq!((b.made, b.frame, b.live.len()), (2, Some(2), 1), "the new pages are the ones that print");
    b.loaded(1, true);
    b.loaded(2, true);
    assert_eq!(b.prints, 1);
}

#[test]
fn a_browser_that_refuses_to_print_opens_a_tab() {
    let mut b = Browser::new();
    b.press(true);
    b.loaded(1, false);
    assert_eq!((b.prints, b.tabs, b.frame, b.bar), (0, 1, None, Bar::Free));
}

/// The tab can be loaded again, and its viewer can save the PDF, for as long as the address is there.
#[test]
fn a_tab_keeps_its_pdf_until_the_next_print() {
    let mut b = Browser::new();
    b.press(false);
    b.a_minute();
    b.a_minute();
    assert_eq!((b.live.len(), b.going.len()), (1, 0), "the tab's PDF is still there");
    b.press_for(2, false);
    assert_eq!(b.live.len(), 1, "never more than one");
    // The next one soon after: the first tab may still be reading.
    b.now += 2_000.0;
    b.press_for(3, false);
    assert_eq!((b.live.len(), b.going.len()), (2, 1));
    b.a_minute();
    assert_eq!(b.live.len(), 1);
}

#[test]
fn a_blocked_tab_says_so_and_open_opens_the_same_pdf() {
    let mut b = Browser::blocking();
    b.press(false);
    assert_eq!(b.bar, Bar::Ours);
    b.a_minute();
    b.frame(false);
    assert_eq!(b.live.len(), 1, "the PDF waits as long as the message is up");
    // Blocked again: said again.
    b.frame(true);
    assert_eq!((b.bar, b.said), (Bar::Ours, 2));
    b.tabs_blocked = false;
    b.frame(true);
    assert_eq!((b.tabs, b.made, b.bar), (1, 1, Bar::Free));
}

/// Its Open would have nothing to open any more.
#[test]
fn the_next_print_takes_the_message_of_the_one_before_away() {
    let mut b = Browser::blocking();
    b.press_for(1, false);
    assert_eq!(b.bar, Bar::Ours);
    b.tabs_blocked = false;
    b.press_for(2, true);
    b.loaded(2, true);
    assert_eq!((b.prints, b.bar), (1, Bar::Free));
}

#[test]
fn closing_the_message_gives_the_pdf_back() {
    let mut b = Browser::blocking();
    b.press(true);
    b.loaded(1, false);
    assert!(b.bar == Bar::Ours && b.live.len() == 1);
    b.bar = Bar::Free;
    b.frame(false);
    assert!(b.live.is_empty() && b.frame.is_none() && b.bar == Bar::Free);
}

#[test]
fn a_message_about_something_not_saved_stays_and_ours_comes_after_it() {
    let mut b = Browser::blocking();
    b.bar = Bar::Stays;
    b.press(false);
    b.a_minute();
    b.frame(false);
    assert_eq!((b.bar, b.said), (Bar::Stays, 0));
    b.bar = Bar::Free;
    b.frame(false);
    assert_eq!((b.bar, b.live.len()), (Bar::Ours, 1));
}

#[test]
fn a_small_message_that_comes_by_does_not_take_open_away() {
    let mut b = Browser::blocking();
    b.bar = Bar::Passing;
    b.press(false);
    assert_eq!(b.bar, Bar::Ours, "the answer to the press comes at once");
    b.bar = Bar::Passing;
    b.frame(false);
    assert_eq!((b.bar, b.live.len()), (Bar::Passing, 1), "the newer one is read first");
    b.bar = Bar::Free;
    b.frame(false);
    assert_eq!((b.bar, b.live.len()), (Bar::Ours, 1), "and then ours is back");
}

#[test]
fn a_frame_that_never_loads_is_answered_with_a_tab() {
    // By itself.
    let mut b = Browser::blocking();
    b.press(true);
    b.now += LOADS;
    b.frame(false);
    assert_eq!((b.frame, b.bar, b.live.len()), (None, Bar::Ours, 1));
    // And at once when Print is pressed again.
    let mut b = Browser::new();
    b.press(true);
    b.now += AGAIN;
    b.press(true);
    assert_eq!((b.made, b.tabs, b.frame, b.live.len()), (2, 1, None, 1));
    b.loaded(1, true); // the old one after all
    assert_eq!((b.prints, b.tabs), (0, 1));
}

#[test]
fn an_old_frames_answer_is_not_taken_for_the_new_ones() {
    let mut b = Browser::new();
    b.press_for(1, true);
    b.press_for(2, true);
    b.loaded(1, true);
    b.loaded(2, false);
    assert_eq!((b.prints, b.tabs), (0, 1));
}

/// Presses for the same or other pages, loads that come late, never or refused, tabs blocked or not, messages that
/// come, go, are closed or answered, in any order: every press has an answer and at most one PDF is kept.
#[test]
fn any_order_answers_every_press_and_keeps_at_most_one_pdf() {
    let mut seed = 648_u64;
    let mut roll = move |n: u64| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed % n
    };
    let mut answers = [0_u32; 3];
    for _ in 0..3000 {
        let mut b = Browser::new();
        for _ in 0..roll(14) {
            b.now += [16.0, 300.0, 11_000.0][roll(3) as usize];
            match roll(8) {
                0 | 1 => b.press_for(roll(2), roll(3) > 0),
                2 => b.loaded(roll(u64::from(b.made) + 1), roll(3) > 0),
                3 => b.tabs_blocked = !b.tabs_blocked,
                4 => b.bar = Bar::Free,
                5 if b.bar == Bar::Ours => b.frame(true),
                6 => b.bar = [Bar::Passing, Bar::Stays][roll(2) as usize],
                _ => b.a_minute(),
            }
            b.frame(false);
            let kept: Vec<_> = b.live.difference(&b.going).collect();
            assert!(kept.len() <= 1, "{kept:?}");
        }
        // One more press, for other pages: it is answered by a print, a tab or the message.
        b.now += 16.0;
        b.bar = Bar::Free;
        b.frame(false);
        let before = (b.prints, b.tabs, b.said);
        b.press_for(9, true);
        b.loaded(b.rules.count, roll(2) == 0);
        let answer = [b.prints > before.0, b.tabs > before.1, b.said > before.2];
        assert_eq!(answer.iter().filter(|a| **a).count(), 1, "{answer:?}");
        for (all, one) in answers.iter_mut().zip(answer) {
            *all += u32::from(one);
        }
    }
    assert!(answers.iter().all(|n| *n > 100), "each answer was seen: {answers:?}");
}

#[test]
fn the_message_stays_until_it_is_answered_and_its_button_says_open() {
    let mut h = Harness::builder().with_size(egui::vec2(1200.0, 800.0)).with_step_dt(0.5).build_ui(|ui| {
        message_bar::show_editor(&ui.ctx().clone());
    });
    say_blocked(&h.ctx);
    h.run_steps(130);
    assert_eq!(bar(&h.ctx), Bar::Ours);
    assert!(h.query_by_label(BLOCKED).is_some());
    h.get_by_label(OPEN).click();
    h.run_steps(2);
    assert!(message_bar::take_action(&h.ctx, OWNER) && bar(&h.ctx) == Bar::Free);
}

#[test]
fn a_message_that_stays_is_told_from_one_that_goes() {
    let ctx = egui::Context::default();
    assert_eq!(bar(&ctx), Bar::Free);
    message_bar::say(&ctx, "drive", "Moved to the bin", Some("Undo"));
    assert_eq!(bar(&ctx), Bar::Passing);
    message_bar::say_until_closed(&ctx, "save", "Not saved");
    assert_eq!(bar(&ctx), Bar::Stays);
}

/// Docs writes the time in its PDF: a double press over the turn of a second is still one press.
#[test]
fn the_same_pages_made_a_second_later_are_the_same_pages() {
    let pdf = |time: &str, id: &str, words: &str| {
        let xmp =
            format!("<xmp:CreateDate>{time}</xmp:CreateDate><xmpMM:InstanceID>{id}</xmpMM:InstanceID><xmpMM:DocumentID>{id}</xmpMM:DocumentID>");
        format!("%PDF-1.7\n{words}\n/CreationDate(D:{time}Z)\n{xmp}\n/ID[({id})({id})]\n%%EOF").into_bytes()
    };
    let first = pages(&pdf("20261227080159", "aaaa", "Budget"));
    assert_eq!(first, pages(&pdf("20261227080200", "bbbb", "Budget")));
    assert_ne!(first, pages(&pdf("20261227080159", "aaaa", "Budgets")));
    // Something that only looks like a time, and goes on: every byte of it counts.
    let long = |end: &str| format!("(D:{}{end})", "x".repeat(400)).into_bytes();
    assert_ne!(pages(&long("1")), pages(&long("2")));
}
