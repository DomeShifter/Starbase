//! Card 648: every press of Print has an answer, and nothing stays behind in the browser.

use super::*;
use crate::ui::message_bar;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable as _;
use std::collections::BTreeSet;

/// A pretend browser: does what the rules say and counts what is left.
#[derive(Default)]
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
    /// The message about the blocked tab is up.
    bar: bool,
}

impl Browser {
    fn run(&mut self, list: Vec<Do>) {
        for what in list {
            match what {
                Do::Frame(n, _) => {
                    assert_eq!(self.frame, None, "two frames at once");
                    self.frame = Some(n);
                }
                Do::RemoveFrame => assert!(self.frame.take().is_some(), "a frame that isn't there"),
                Do::Tab(n, url) => {
                    assert!(self.live.contains(&url), "a tab with an address that was given back");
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
                Do::Say => self.bar = true,
            }
        }
    }

    fn press(&mut self, framed: bool) {
        if self.rules.starts(self.now) {
            self.made += 1;
            let url = format!("blob:{}", self.made);
            self.live.insert(url.clone());
            let list = self.rules.start(url, self.now, framed);
            self.run(list);
        }
    }

    fn loaded(&mut self, n: u64, allowed: bool) {
        // The real one only calls for a frame that was there; an old one's late load comes too.
        self.prints += u32::from(allowed && self.frame == Some(n));
        let list = self.rules.framed(n, allowed);
        self.run(list);
    }

    fn frame(&mut self, open: bool) {
        if open {
            self.bar = false;
        }
        let list = self.rules.frame(self.now, open, self.bar);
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
    let mut b = Browser::default();
    b.press(true);
    b.now += 200.0;
    b.press(true); // the second of two quick presses
    b.loaded(1, true);
    assert_eq!((b.prints, b.tabs, b.made), (1, 0, 1));
    b.a_minute();
    assert!(b.live.is_empty(), "{:?}", b.live);
    // The next print: the frame before it goes.
    b.press(true);
    b.loaded(2, true);
    assert_eq!((b.prints, b.frame), (2, Some(2)));
}

#[test]
fn a_browser_that_refuses_to_print_opens_a_tab() {
    let mut b = Browser::default();
    b.press(true);
    b.loaded(1, false);
    assert_eq!((b.prints, b.tabs, b.frame, b.bar), (0, 1, None, false));
    b.a_minute();
    assert!(b.live.is_empty());
}

#[test]
fn a_blocked_tab_says_so_and_open_opens_the_same_pdf() {
    let mut b = Browser { tabs_blocked: true, ..Browser::default() };
    b.press(false);
    assert!(b.bar);
    b.a_minute();
    b.frame(false);
    assert_eq!(b.live.len(), 1, "the PDF waits as long as the message is up");
    // Blocked again: said again.
    b.frame(true);
    assert!(b.bar);
    b.tabs_blocked = false;
    b.frame(true);
    assert_eq!((b.tabs, b.made, b.bar), (1, 1, false));
    b.a_minute();
    assert!(b.live.is_empty());
}

#[test]
fn closing_the_message_gives_the_pdf_back() {
    let mut b = Browser { tabs_blocked: true, ..Browser::default() };
    b.press(true);
    b.loaded(1, false);
    assert!(b.bar && b.live.len() == 1);
    b.bar = false;
    b.frame(false);
    assert!(b.live.is_empty() && b.frame.is_none());
}

#[test]
fn a_frame_that_never_loads_does_not_swallow_the_next_press() {
    let mut b = Browser::default();
    b.press(true);
    b.now += LOADS;
    b.press(true);
    assert_eq!((b.made, b.frame, b.live.len()), (2, Some(2), 1));
    b.loaded(1, true); // the old one after all
    assert_eq!(b.prints, 0, "an old frame's load is dropped");
    b.loaded(2, false);
    assert_eq!((b.prints, b.tabs), (0, 1), "nor is it taken for the new one's");
}

/// Presses, loads that come late, never or refused, tabs blocked or not, the message closed or answered, in any
/// order: every press has an answer and at most one PDF is kept.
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
        let mut b = Browser::default();
        for _ in 0..roll(14) {
            b.now += [16.0, 300.0, 11_000.0][roll(3) as usize];
            match roll(7) {
                0 | 1 => b.press(roll(3) > 0),
                2 => b.loaded(roll(u64::from(b.made) + 1), roll(3) > 0),
                3 => b.tabs_blocked = !b.tabs_blocked,
                4 => {
                    b.bar = false;
                    b.frame(false);
                }
                5 if b.bar => b.frame(true),
                _ => b.a_minute(),
            }
            b.frame(false);
            let kept: Vec<_> = b.live.difference(&b.going).collect();
            assert!(kept.len() <= 1, "{kept:?}");
        }
        // One more press, long after: it is answered by a print, a tab or the message.
        b.now += LOADS;
        let before = (b.prints, b.tabs);
        b.bar = false;
        b.press(true);
        b.loaded(b.rules.count, roll(2) == 0);
        let answer = [b.prints > before.0, b.tabs > before.1, b.bar];
        assert_eq!(answer.iter().filter(|a| **a).count(), 1, "{answer:?}");
        for (all, one) in answers.iter_mut().zip(answer) {
            *all += u32::from(one);
        }
        b.bar = false;
        b.frame(false);
        b.a_minute();
        assert!(b.live.is_empty(), "{:?}", b.live);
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
    assert!(shown(&h.ctx));
    assert!(h.query_by_label(BLOCKED).is_some());
    h.get_by_label(OPEN).click();
    h.run_steps(2);
    assert!(message_bar::take_action(&h.ctx, OWNER) && !shown(&h.ctx));
}
