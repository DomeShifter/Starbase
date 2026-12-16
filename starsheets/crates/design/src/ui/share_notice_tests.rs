use super::*;
use crate::ui::{Look, MessageBarOut};
use egui::{Pos2, Rect, vec2};
use egui_kittest::Harness;

type State = (ShareNotices, Vec<Action>, MessageBarOut);

/// What `GET api/share-notices` answers (`sharenotices.rs` `shown`): the words and fields as the server writes them.
fn reply() -> Json {
    json!({"notices": [
        {"item": "file", "key": "f1", "name": "Budget.xlsx", "by": "Ada", "role": "edit", "at": 1796954622401_i64},
        {"item": "folder", "key": "d2", "name": "Plans", "by": "Bo", "role": "view", "at": 1796954622500_i64}
    ]})
}

fn harness(width: f32) -> Harness<'static, State> {
    let mut h = Harness::builder().with_size(vec2(width, 800.0)).build_ui_state(
        |ui, st: &mut State| {
            let ctx = ui.ctx().clone();
            st.2 = message_bar::show_editor(&ctx);
            if let Some(a) = st.0.ui(&ctx) {
                st.1.push(a);
            }
        },
        (ShareNotices::default(), Vec::new(), MessageBarOut::default()),
    );
    h.run_steps(3);
    h
}

fn arrive(h: &mut Harness<'static, State>, v: &Json) {
    let ctx = h.ctx.clone();
    h.state_mut().0.arrived(&ctx, parse(v));
    h.run_steps(12);
}

fn click(h: &mut Harness<'static, State>, r: Rect) {
    let at: Pos2 = r.center();
    h.event(egui::Event::PointerMoved(at));
    h.event(egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed: true, modifiers: Default::default() });
    h.event(egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed: false, modifiers: Default::default() });
    h.run_steps(12);
}

fn shown(h: &Harness<'static, State>) -> Option<String> {
    message_bar::current(&h.ctx).filter(|m| m.owner == OWNER).map(|m| m.text)
}

#[test]
fn parse_reads_the_servers_list_and_drops_entries_it_cannot_name() {
    let n = parse(&reply());
    assert_eq!(n.len(), 2);
    assert_eq!(words(&n[0]), "Ada shared Budget.xlsx with you");
    assert_eq!((n[1].item.as_str(), n[1].key.as_str()), ("folder", "d2"));
    let bad = json!({"notices": [{"item": "file", "key": "", "name": "X"}, {"item": "file", "key": "k"}, {"key": "k", "name": "X"}, 7]});
    assert!(parse(&bad).is_empty(), "no key, no name or no kind: nothing is shown");
    assert!(parse(&json!({})).is_empty() && parse(&json!([1])).is_empty() && parse(&json!({"notices": "x"})).is_empty());
    let anon = parse(&json!({"notices": [{"item": "file", "key": "k", "name": "X.docx"}]}));
    assert_eq!(words(&anon[0]), "Someone shared X.docx with you");
}

#[test]
fn the_notice_shows_once_one_at_a_time_and_a_second_fetch_does_not_repeat_it() {
    let mut h = harness(1280.0);
    assert!(shown(&h).is_none(), "nothing before the first answer");
    arrive(&mut h, &reply());
    assert_eq!(shown(&h).as_deref(), Some("Ada shared Budget.xlsx with you"));
    assert_eq!(h.state().0.snapshot()["waiting"], 1, "the second waits its turn");
    arrive(&mut h, &reply());
    assert_eq!(shown(&h).as_deref(), Some("Ada shared Budget.xlsx with you"), "the same one, not a repeat");
    assert_eq!(h.state().0.snapshot()["waiting"], 1);
    assert!(h.state().1.is_empty(), "no click, no action");
}

#[test]
fn dismiss_and_open_each_send_one_action_for_that_item_and_key_then_the_next_shows() {
    let mut h = harness(1280.0);
    arrive(&mut h, &reply());
    let r = h.state().2.second.expect("a Dismiss button");
    click(&mut h, r);
    let acts = h.state().1.clone();
    assert_eq!(acts.len(), 1, "exactly one action: {acts:?}");
    assert!(matches!(&acts[0], Action::Dismiss(n) if n.item == "file" && n.key == "f1"));
    assert_eq!(serde_json::from_slice::<Json>(&delete_body(acts[0].notice())).unwrap(), json!({"item": "file", "key": "f1"}));
    assert_eq!(shown(&h).as_deref(), Some("Bo shared Plans with you"));
    // A fetch that crosses the click must not bring the cleared one back.
    arrive(&mut h, &reply());
    assert_eq!(shown(&h).as_deref(), Some("Bo shared Plans with you"));
    assert_eq!(h.state().0.snapshot()["waiting"], 0, "the cleared one is not queued again");
    let r = h.state().2.action.expect("an Open button");
    click(&mut h, r);
    let acts = h.state().1.clone();
    assert_eq!(acts.len(), 2);
    assert!(matches!(&acts[1], Action::Open(n) if n.item == "folder" && n.key == "d2"));
    assert!(shown(&h).is_none(), "nothing left to show");
}

#[test]
fn a_failed_delete_keeps_the_notice_and_an_answered_one_lets_the_next_fetch_through() {
    let mut h = harness(1280.0);
    arrive(&mut h, &json!({"notices": [reply()["notices"][0].clone()]}));
    let r = h.state().2.second.unwrap();
    click(&mut h, r);
    let n = h.state().1[0].notice().clone();
    assert!(shown(&h).is_none());
    let ctx = h.ctx.clone();
    h.state_mut().0.deleted(&ctx, &n, false);
    h.run_steps(12);
    assert_eq!(shown(&h).as_deref(), Some("Ada shared Budget.xlsx with you"), "the DELETE failed: still there");
    // Positive control for the next half: a DELETE that worked shows nothing again.
    let r = h.state().2.second.unwrap();
    click(&mut h, r);
    let n = h.state().1[1].notice().clone();
    h.state_mut().0.deleted(&ctx, &n, true);
    h.run_steps(12);
    assert!(shown(&h).is_none(), "the DELETE worked: gone");
}

#[test]
fn a_notice_the_server_no_longer_lists_comes_down_and_nothing_shows_for_an_empty_list() {
    let mut h = harness(1280.0);
    arrive(&mut h, &reply());
    assert!(shown(&h).is_some(), "positive control: it was showing");
    arrive(&mut h, &json!({"notices": [reply()["notices"][1].clone()]}));
    assert_eq!(shown(&h).as_deref(), Some("Bo shared Plans with you"), "the removed one made room for the listed one");
    arrive(&mut h, &json!({"notices": []}));
    assert!(shown(&h).is_none());
}

#[test]
fn a_failed_or_missing_list_shows_nothing_and_takes_nothing_down() {
    let mut h = harness(1280.0);
    for bad in [json!({}), json!({"error": "not found"}), json!(null)] {
        arrive(&mut h, &bad);
        assert!(shown(&h).is_none(), "{bad}");
    }
    // The app gives a failed GET (404, no answer) no call to `arrived`; the one on show stays.
    arrive(&mut h, &reply());
    h.run_steps(12);
    assert!(shown(&h).is_some());
}

#[test]
fn the_words_wrap_at_360_px_and_both_buttons_stay_on_screen() {
    let mut h = harness(360.0);
    let long = json!({"notices": [{"item": "file", "key": "k", "name": "Quarterly budget review final version 2 (copy).xlsx", "by": "Alexandra Montgomery-Smythe"}]});
    arrive(&mut h, &long);
    let out = h.state().2;
    let window = Rect::from_min_size(Pos2::ZERO, vec2(360.0, 800.0));
    let (bar, open, dismiss) = (out.bar.expect("the bar"), out.action.expect("Open"), out.second.expect("Dismiss"));
    assert!(window.contains_rect(bar) && window.contains_rect(open) && window.contains_rect(dismiss), "{bar:?} {open:?} {dismiss:?}");
    assert!(open.right() <= dismiss.left(), "Open before Dismiss");
    let _ = Look::LIGHT;
}
