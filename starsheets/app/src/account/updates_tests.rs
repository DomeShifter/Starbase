//! Card 713: "New versions" in the real Settings window, on the answers the server gives (`updatecheck.rs`, `view`).

use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use serde_json::{Value as Json, json};

use super::{ASKING, ASKS, Act, LOOK, LOST, MOST_FAILED, PAGE, Reply, SWITCH, TITLE, UNREADABLE, Updates, last_words};
use crate::busyrule::{Answer, is_background};
use crate::{house, theme};
use starbase_design::ui::version_client::{civil, now};

const RELEASE: &str = "https://github.com/DomeShifter/Starbase/releases/tag/v0.7.0";
/// 30 December 2026, 12:00 UTC.
const NOON: i64 = 1_798_632_000;
const HOUR: i64 = 3_600;

fn answer(on: Option<bool>, asked: Option<i64>, how: Option<&str>, newer: bool) -> Json {
    let newer = newer.then(|| json!({ "version": "0.7.0", "page": RELEASE }));
    json!({ "version": "0.6.0", "readable": true, "on": on, "ask": false, "asked": asked, "answer": how, "newer": newer, "tell": false })
}

fn unreadable() -> Json {
    json!({ "version": "0.6.0", "readable": false, "on": null, "ask": false, "asked": null, "answer": null, "newer": null, "tell": false })
}

/// What the tests hold: the section's own state, what was clicked and what was opened.
#[derive(Default)]
struct Page {
    u: Updates,
    hidden: bool,
    dark: bool,
    acts: Vec<Act>,
    opened: Vec<(String, bool)>,
}

fn page(state: Option<Json>, change: impl FnOnce(&mut Page)) -> Harness<'static, Page> {
    sized(egui::vec2(1200.0, 800.0), state, change)
}

fn sized(size: egui::Vec2, state: Option<Json>, change: impl FnOnce(&mut Page)) -> Harness<'static, Page> {
    let mut p = Page { u: Updates { state, ..Default::default() }, ..Default::default() };
    change(&mut p);
    let mut h = Harness::builder().with_size(size).build_ui_state(
        |ui, p: &mut Page| {
            let ctx = ui.ctx().clone();
            ctx.set_missing_glyph_policy(egui::MissingGlyphPolicy::Tofu);
            theme::sync_dark(&ctx, p.dark);
            let shown = !p.hidden;
            let out = starbase_design::ui::settings_window(&ctx, theme::look(), "starbase_settings", true, |ui| {
                house::form_style(ui);
                p.u.ui(ui, shown)
            });
            p.acts.extend(out.inner);
            ctx.output(|o| {
                for c in &o.commands {
                    if let egui::OutputCommand::OpenUrl(o) = c {
                        p.opened.push((o.url.clone(), o.new_tab));
                    }
                }
            });
        },
        p,
    );
    h.run_steps(3);
    h
}

/// The words really painted, each with whether it was cut and whether all of it is inside what may be seen.
fn painted(h: &Harness<'static, Page>) -> Vec<(String, bool, bool)> {
    fn walk(clip: egui::Rect, s: &egui::Shape, out: &mut Vec<(String, bool, bool)>) {
        match s {
            egui::Shape::Vec(v) => v.iter().for_each(|s| walk(clip, s, out)),
            egui::Shape::Text(t) => {
                out.push((t.galley.job.text.clone(), t.galley.elided, clip.expand(1.0).contains_rect(t.galley.rect.translate(t.pos.to_vec2()))))
            }
            _ => {}
        }
    }
    let mut out = Vec::new();
    h.output().shapes.iter().for_each(|c| walk(c.clip_rect, &c.shape, &mut out));
    out
}

fn says(h: &Harness<'static, Page>, words: &str) -> bool {
    painted(h).iter().any(|(t, ..)| t.contains(words))
}

fn switch_is_on(h: &Harness<'static, Page>) -> bool {
    h.get_by_label(&format!("{SWITCH} switch")).accesskit_node().toggled() == Some(egui::accesskit::Toggled::True)
}

fn disabled(h: &Harness<'static, Page>, label: &str) -> bool {
    h.get_by_label(label).accesskit_node().is_disabled()
}

#[test]
fn it_says_which_version_this_server_has_and_whether_it_asks() {
    for on in [None, Some(true), Some(false)] {
        let h = page(Some(answer(on, None, None, false)), |_| ());
        assert!(says(&h, TITLE) && says(&h, "This server has 0.6.0"), "{on:?}");
        assert_eq!(switch_is_on(&h), on == Some(true), "{on:?}");
        assert!(painted(&h).iter().any(|(t, ..)| t == ASKS), "one text in every state: {on:?}");
        assert!(says(&h, "Not asked yet."), "{on:?}");
        assert!(!disabled(&h, LOOK), "Look now works in every state: {on:?}");
    }
}

#[test]
fn a_setting_that_cant_be_read_offers_nothing_to_press() {
    let h = page(Some(unreadable()), |_| ());
    assert!(says(&h, "This server has 0.6.0") && says(&h, UNREADABLE));
    assert!(h.query_by_label(LOOK).is_none());
    assert!(h.query_by_label(&format!("{SWITCH} switch")).is_none());
    assert!(!says(&h, ASKS));
}

#[test]
fn nothing_is_drawn_for_others_or_without_an_answer() {
    let state = || Some(answer(Some(true), None, None, false));
    assert!(says(&page(state(), |_| ()), TITLE), "positive control");
    assert!(!says(&page(state(), |p| p.hidden = true), TITLE), "not the owner, or a server without accounts");
    assert!(!says(&page(None, |_| ()), TITLE), "no answer");
    assert!(!says(&page(Some(json!({})), |_| ()), TITLE), "an answer that isn't this one");
}

#[test]
fn the_last_answer_is_told_with_its_time() {
    let said = |asked: i64, how: &str, newer: bool| last_words(&answer(Some(true), Some(asked), Some(how), newer), NOON, civil);
    assert_eq!(said(NOON - 9 * HOUR, "ok", false), "Last asked: today, 03:00. This is the newest version.");
    assert_eq!(said(NOON - 24 * HOUR, "ok", true), "Last asked: yesterday, 12:00. Starbase 0.7.0 is out.");
    assert_eq!(said(NOON - 72 * HOUR, "unreached", false), "Last asked: 27 December, 12:00. GitHub couldn't be reached.");
    assert_eq!(said(NOON - HOUR, "unusable", false), "Last asked: today, 11:00. GitHub gave no usable answer.");
    let earlier = "An earlier answer said that Starbase 0.7.0 is out.";
    assert_eq!(said(NOON - HOUR, "unreached", true), format!("Last asked: today, 11:00. GitHub couldn't be reached. {earlier}"));
    assert_eq!(said(NOON - HOUR, "unusable", true), format!("Last asked: today, 11:00. GitHub gave no usable answer. {earlier}"));
    assert_eq!(last_words(&answer(None, None, None, false), NOON, civil), "Not asked yet.");
}

/// While it is off nobody asks again, so an old "newest" may be wrong by now.
#[test]
fn an_old_answer_is_told_as_what_it_was() {
    let said = |ago: i64| last_words(&answer(Some(false), Some(NOON - ago), Some("ok"), false), NOON, civil);
    assert!(said(47 * HOUR).ends_with("This is the newest version."));
    assert!(said(49 * HOUR).ends_with("This was the newest version then."));
}

#[test]
fn a_newer_version_leads_to_its_page_in_a_new_tab() {
    let mut h = page(Some(answer(Some(true), Some(now()), Some("ok"), true)), |_| ());
    assert!(says(&h, "Starbase 0.7.0 is out."));
    assert!(h.state().opened.is_empty(), "nothing opens by itself");
    h.get_by_label(PAGE).click();
    h.run_steps(3);
    let mut opened = h.state().opened.clone();
    opened.dedup();
    assert_eq!(opened, [(RELEASE.to_string(), true)]);
    let h = page(Some(answer(Some(true), Some(now()), Some("ok"), false)), |_| ());
    assert!(h.query_by_label(PAGE).is_none(), "no newer one, no link");
}

#[test]
fn the_switch_and_look_now_ask_for_what_they_say() {
    for (on, to) in [(None, true), (Some(false), true), (Some(true), false)] {
        let mut h = page(Some(answer(on, None, None, false)), |_| ());
        h.get_by_label(&format!("{SWITCH} switch")).click();
        h.run_steps(3);
        assert_eq!(h.state().acts, [Act::Switch(to)], "{on:?}");
    }
    let mut h = page(Some(answer(Some(false), None, None, false)), |_| ());
    h.get_by_label(LOOK).click();
    h.run_steps(3);
    assert_eq!(h.state().acts, [Act::Look]);
}

#[test]
fn nothing_can_be_pressed_twice_while_it_is_on_its_way() {
    let state = || Some(answer(Some(false), None, None, false));
    let h = page(state(), |p| p.u.sends(Act::Switch(true)));
    assert!(switch_is_on(&h), "it shows what was chosen");
    assert!(disabled(&h, LOOK) && disabled(&h, &format!("{SWITCH} switch")));
    let h = page(state(), |p| p.u.sends(Act::Look));
    assert!(says(&h, ASKING) && !switch_is_on(&h));
    assert!(disabled(&h, LOOK) && disabled(&h, &format!("{SWITCH} switch")));
    // The server is asking GitHub by itself: the switch stays free.
    let h = page(Some(answer(Some(true), Some(now()), None, false)), |_| ());
    assert!(says(&h, ASKING) && disabled(&h, LOOK));
    assert!(!disabled(&h, &format!("{SWITCH} switch")));
}

#[test]
fn an_answer_from_before_a_click_changes_nothing() {
    let (off, on) = (answer(Some(false), None, None, false), answer(Some(true), None, None, false));
    let mut u = Updates::default();
    let first = u.changes;
    assert!(!u.take(Reply::State(first, off.clone())));
    assert_eq!(u.state, Some(off.clone()), "positive control");
    u.sends(Act::Switch(true));
    let during = u.changes;
    u.take(Reply::State(first, off.clone()));
    u.take(Reply::State(during, off.clone()));
    assert_eq!(u.sending, Some(Act::Switch(true)));
    assert!(!u.take(Reply::Sent(on.clone())));
    u.take(Reply::State(first, off.clone()));
    u.take(Reply::State(during, off));
    assert_eq!((u.sending, u.state), (None, Some(on)));
}

#[test]
fn a_refusal_is_said_and_the_state_read_again() {
    let words = "The setting for new versions couldn't be saved: No space left on device (os error 28)";
    let mut u = Updates { state: Some(answer(Some(false), None, None, false)), ..Default::default() };
    u.sends(Act::Switch(true));
    assert!(u.take(Reply::SendFailed(words.into())), "ask again: nobody knows what the server kept");
    let h = page(None, |p| p.u = u);
    assert!(says(&h, words) && !switch_is_on(&h) && !disabled(&h, LOOK));
}

#[test]
fn opening_settings_reads_afresh_but_not_over_something_sent() {
    let old = answer(Some(false), None, None, false);
    let mut u = Updates { state: Some(old.clone()), error: Some("x".into()), ..Default::default() };
    let before = u.changes;
    u.opened();
    assert!(u.state.is_none() && u.error.is_none());
    u.take(Reply::State(before, old.clone()));
    assert!(u.state.is_none(), "asked for before it was closed");
    u.take(Reply::State(u.changes, old));
    u.sends(Act::Look);
    u.opened();
    assert!(u.state.is_some() && u.sending == Some(Act::Look));
}

#[test]
fn it_looks_again_only_while_the_server_is_asking() {
    let polls = |v: Json, t: f64| Updates { state: Some(v), ..Default::default() }.poll(t);
    assert!(polls(answer(Some(true), Some(NOON), None, false), 10.0));
    assert!(!polls(answer(Some(true), Some(NOON), Some("ok"), false), 10.0), "answered");
    assert!(!polls(answer(Some(true), None, None, false), 10.0), "never asked");
    assert!(!polls(unreadable(), 10.0));
    let mut u = Updates { state: Some(answer(Some(true), Some(NOON), None, false)), ..Default::default() };
    assert_eq!([10.0, 11.0, 12.5].map(|t| u.poll(t)), [true, false, true]);
    u.sends(Act::Look);
    assert!(!u.poll(20.0), "its own answer is coming");
}

/// The server went away while it was asking GitHub: the page may not wait for ever.
#[test]
fn it_stops_asking_a_server_that_doesnt_answer_and_gives_look_now_back() {
    let waiting = || answer(Some(true), Some(NOON), None, false);
    let mut u = Updates { state: Some(waiting()), ..Default::default() };
    let n = u.changes;
    let fail = |u: &mut Updates, times: u32| (0..times).for_each(|_| assert!(!u.take(Reply::StateFailed(n))));
    fail(&mut u, MOST_FAILED - 1);
    assert!(u.waits(), "a few failures don't end it");
    u.take(Reply::State(n, waiting()));
    fail(&mut u, MOST_FAILED - 1);
    assert!(u.poll(10.0), "a good answer in between starts the count again");
    fail(&mut u, 1);
    assert!(!u.waits() && !u.poll(1000.0));
    let mut h = page(None, |p| p.u = u);
    assert!(says(&h, LOST) && !says(&h, ASKING));
    h.get_by_label(LOOK).click();
    h.run_steps(3);
    assert_eq!(h.state().acts, [Act::Look]);
    // The server is back.
    let u = &mut h.state_mut().u;
    u.sends(Act::Look);
    u.take(Reply::Sent(answer(Some(true), Some(now()), Some("ok"), false)));
    h.run_steps(2);
    assert!(says(&h, "This is the newest version.") && !says(&h, LOST));
}

#[test]
fn it_is_gone_for_somebody_who_is_no_longer_an_owner() {
    let state = || Some(answer(Some(true), Some(NOON), None, false));
    let mut u = Updates { state: state(), ..Default::default() };
    u.take(Reply::NotOwner(u.changes));
    assert!(u.state.is_none() && !u.waits());
    assert!(!says(&page(None, |p| p.u = u), TITLE));
    // A press that is refused reads the state again, and that answer takes the section away.
    let mut u = Updates { state: state(), ..Default::default() };
    u.sends(Act::Look);
    assert!(u.take(Reply::SendFailed("Only the owner can do this.".into())));
    u.take(Reply::NotOwner(u.changes));
    assert!(u.state.is_none() && u.error.is_none());
}

/// It has a `sending` of its own: another tab's save must stay busy when one of these arrives.
#[test]
fn no_answer_of_it_ends_another_save() {
    for r in [Reply::State(0, json!({})), Reply::StateFailed(0), Reply::NotOwner(0), Reply::Sent(json!({})), Reply::SendFailed("x".into())] {
        assert_eq!(r.answer(), Answer::Updates);
        assert!(is_background(r.answer()));
    }
}

#[test]
fn all_of_it_can_be_read_wide_narrow_light_and_dark() {
    let long = answer(None, Some(now() - 72 * HOUR), Some("unusable"), true);
    let refused = |p: &mut Page| p.u.error = Some("The setting for new versions couldn't be saved: No space left on device (os error 28)".into());
    for size in [egui::vec2(1200.0, 800.0), egui::vec2(700.0, 640.0)] {
        for dark in [false, true] {
            for (state, words) in [(long.clone(), "An earlier answer said that Starbase 0.7.0 is out."), (unreadable(), UNREADABLE)] {
                let h = sized(size, Some(state), |p| {
                    p.dark = dark;
                    refused(p);
                });
                assert!(says(&h, words), "{size:?} dark {dark}");
                for (text, cut, inside) in painted(&h) {
                    assert!(!cut && inside, "{size:?} dark {dark}: {text:?} cut {cut} inside {inside}");
                }
            }
        }
    }
}
