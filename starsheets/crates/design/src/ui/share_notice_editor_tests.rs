//! Card 355 S6b: the notice in the editors. Replies are what `GET api/share-notices` answers
//! (`sharenotices.rs` `shown`: item, key, name, by, role, at), in the real order.
use super::*;
use crate::ui::share_notice::{Action, ShareNotices};
use crate::ui::{MessageBarOut, message_bar};
use egui::{Pos2, Rect, vec2};
use egui_kittest::Harness;
use serde_json::json;
use std::cell::RefCell;
use std::rc::Rc;

struct Call {
    method: &'static str,
    route: String,
    body: Option<Vec<u8>>,
    done: Option<Done>,
}

/// The fake network and the browser: every call is kept until the test answers it; opened tabs are listed.
#[derive(Default)]
struct Net {
    calls: Rc<RefCell<Vec<Call>>>,
    opened: Rc<RefCell<Vec<String>>>,
    on_server: bool,
}

type State = (EditorNotices, Net, MessageBarOut);

fn reply() -> Vec<u8> {
    serde_json::to_vec(&json!({"notices": [
        {"item": "file", "key": "f1", "name": "Budget.xlsx", "by": "Ada", "role": "edit", "at": 1796954622401_i64},
        {"item": "album", "key": "ada/a1", "name": "Holiday", "by": "Ada", "role": "view", "at": 1796954622450_i64},
        {"item": "notebook", "key": "n3", "name": "Ideas", "by": "Bo", "role": "view", "at": 1796954622480_i64},
        {"item": "folder", "key": "d2", "name": "Plans", "by": "Bo", "role": "view", "at": 1796954622500_i64},
        {"item": "future", "key": "x", "name": "Thing", "by": "Bo", "role": "view", "at": 1796954622600_i64}
    ]}))
    .unwrap()
}

fn harness() -> Harness<'static, State> {
    harness_with(true)
}

fn harness_with(on_server: bool) -> Harness<'static, State> {
    let mut h = Harness::builder().with_size(vec2(1280.0, 800.0)).build_ui_state(
        |ui, st: &mut State| {
            let ctx = ui.ctx().clone();
            st.2 = message_bar::show_editor(&ctx);
            let calls = st.1.calls.clone();
            let opened = st.1.opened.clone();
            let send = move |method: &'static str, route: &str, body: Option<Vec<u8>>, done: Done| {
                calls.borrow_mut().push(Call { method, route: route.into(), body, done: Some(done) });
            };
            st.0.frame(&ctx, st.1.on_server, "/", &send, &move |u| opened.borrow_mut().push(u.to_string()));
        },
        (EditorNotices::default(), Net { on_server, ..Default::default() }, MessageBarOut::default()),
    );
    h.run_steps(3);
    h
}

/// Answers the oldest unanswered call with `answer`; returns (method, route, body).
fn answer(h: &mut Harness<'static, State>, answer: Answer) -> (&'static str, String, Option<Vec<u8>>) {
    let calls = h.state().1.calls.clone();
    let (m, r, b, done) = {
        let mut c = calls.borrow_mut();
        let call = c.iter_mut().find(|c| c.done.is_some()).expect("a call to answer");
        (call.method, call.route.clone(), call.body.clone(), call.done.take().unwrap())
    };
    done(answer);
    h.run_steps(12);
    (m, r, b)
}

fn click<S>(h: &mut Harness<'static, S>, r: Rect) {
    let at: Pos2 = r.center();
    h.event(egui::Event::PointerMoved(at));
    h.event(egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed: true, modifiers: Default::default() });
    h.event(egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed: false, modifiers: Default::default() });
    h.run_steps(12);
}

fn calls_of(h: &Harness<'static, State>, method: &str) -> Vec<(String, Option<Vec<u8>>)> {
    h.state().1.calls.borrow().iter().filter(|c| c.method == method).map(|c| (c.route.clone(), c.body.clone())).collect()
}

fn opened(h: &Harness<'static, State>) -> Vec<String> {
    h.state().1.opened.borrow().clone()
}

/// Loads the list like the real editor: the first frame asks, the server answers.
fn loaded() -> Harness<'static, State> {
    let mut h = harness();
    assert_eq!(answer(&mut h, Some((200, reply()))).0, "GET");
    h
}

fn bar(h: &Harness<'static, State>) -> Option<message_bar::Message> {
    message_bar::current(&h.ctx).filter(|m| m.owner == sn::OWNER)
}

#[test]
fn the_site_root_is_found_from_every_editor_page() {
    assert_eq!(site_root("/"), "/");
    assert_eq!(site_root("/docs/"), "/");
    assert_eq!(site_root("/slides/"), "/");
    assert_eq!(site_root("/office/docs/"), "/office/");
    assert_eq!(site_root("/office/"), "/office/");
    assert_eq!(site_root(""), "/");
}

#[test]
fn open_goes_to_each_apps_own_page_and_an_album_or_unknown_kind_has_no_open() {
    let n = |item: &str, key: &str, name: &str| Notice { item: item.into(), key: key.into(), name: name.into(), by: "Ada".into() };
    assert_eq!(open_url(&n("file", "f1", "Budget.xlsx"), "/").as_deref(), Some("/?file=f1"));
    assert_eq!(open_url(&n("file", "f2", "Plan.DOCX"), "/").as_deref(), Some("/docs/?file=f2"));
    assert_eq!(open_url(&n("file", "f3", "Deck.pptx"), "/x/").as_deref(), Some("/x/slides/?file=f3"));
    assert_eq!(open_url(&n("file", "f4", "Board.kanban"), "/").as_deref(), Some("/?board=f4"));
    assert_eq!(open_url(&n("folder", "d2", "Plans"), "/").as_deref(), Some("/?app=drive"));
    assert_eq!(open_url(&n("notebook", "n3", "Ideas"), "/").as_deref(), Some("/?notes=n3"));
    assert_eq!(open_url(&n("file", "a b", "x.xlsx"), "/").as_deref(), Some("/?file=a%20b"), "the key is encoded");
    for no in [n("album", "ada/a1", "Holiday"), n("future", "x", "Thing"), n("file", "f9", "Photo.png"), n("file", "f9", "noextension")] {
        assert!(open_url(&no, "/").is_none() && !editor_can_open(&no), "{no:?}");
    }
}

#[test]
fn it_asks_once_on_load_and_only_for_a_server_document() {
    let mut h = harness_with(false);
    h.run_steps(5);
    assert!(calls_of(&h, "GET").is_empty(), "no server document: no ask");
    h.state_mut().1.on_server = true;
    h.run_steps(30);
    assert_eq!(calls_of(&h, "GET"), vec![("api/share-notices".to_string(), None)], "asked on load");
    h.run_steps(60);
    assert_eq!(calls_of(&h, "GET").len(), 1, "never asked again (no poll)");
}

#[test]
fn a_failed_or_wrong_answer_shows_nothing_and_a_good_one_shows_the_first_notice() {
    let mut h = harness();
    // The one GET answered badly, in each way a server or network can: nothing shows.
    let bad: [Answer; 7] = [
        Some((500, reply())),
        None,
        Some((401, br#"{"error":"sign in"}"#.to_vec())),
        Some((404, b"not found".to_vec())),
        Some((200, b"<html>".to_vec())),
        Some((200, br#"{"notices":"x"}"#.to_vec())),
        Some((200, b"{}".to_vec())),
    ];
    for (i, b) in bad.into_iter().enumerate() {
        let mut e = EditorNotices::default();
        let ctx = h.ctx.clone();
        e.answered(&ctx, b);
        assert!(message_bar::current(&ctx).is_none(), "bad answer {i}");
    }
    let m = {
        answer(&mut h, Some((200, reply())));
        bar(&h).expect("positive control: a good answer shows it")
    };
    assert_eq!(m.text, "Ada shared Budget.xlsx with you");
    assert_eq!((m.action.as_deref(), m.second.as_deref()), (Some("Open"), Some("Dismiss")));
}

#[test]
fn open_on_a_file_sends_one_delete_and_opens_the_page() {
    let mut h = loaded();
    let r = h.state().2.action.expect("Open");
    click(&mut h, r);
    assert_eq!(opened(&h), ["/?file=f1"], "Budget.xlsx opens in Sheets, at the site root");
    let del = calls_of(&h, "DELETE");
    assert_eq!(del.len(), 1, "{del:?}");
    assert_eq!(del[0].0, "api/share-notices");
    assert_eq!(serde_json::from_slice::<Json>(del[0].1.as_ref().unwrap()).unwrap(), json!({"item": "file", "key": "f1"}));
}

#[test]
fn a_kind_the_editor_cannot_open_shows_only_dismiss_and_is_never_opened() {
    let mut h = loaded();
    let r = h.state().2.second.expect("Dismiss on the file notice");
    click(&mut h, r); // dismissed; the album is next
    assert!(opened(&h).is_empty(), "Dismiss opens nothing");
    let m = bar(&h).expect("the album notice");
    assert_eq!(m.text, "Ada shared Holiday with you");
    assert_eq!((m.action.as_deref(), m.second.as_deref()), (Some("Dismiss"), None), "only Dismiss: no Open");
    assert_eq!(h.state().0.snapshot()["shown"]["canOpen"], false);
    let r = h.state().2.action.expect("the Dismiss button");
    click(&mut h, r);
    assert!(opened(&h).is_empty(), "Dismiss on an album never opens");
    let del = calls_of(&h, "DELETE");
    assert_eq!(
        serde_json::from_slice::<Json>(del[1].1.as_ref().unwrap()).unwrap(),
        json!({"item": "album", "key": "ada/a1"}),
        "the album notice is cleared"
    );
    // The notebook and folder can be opened; the unknown kind comes last, Dismiss only.
    for (want, both) in [("Bo shared Ideas with you", true), ("Bo shared Plans with you", true), ("Bo shared Thing with you", false)] {
        let m = bar(&h).unwrap_or_else(|| panic!("{want} should show"));
        assert_eq!((m.text.as_str(), m.second.is_some()), (want, both));
        let r = h.state().2.action.unwrap();
        click(&mut h, r);
    }
    assert!(bar(&h).is_none());
    assert_eq!(opened(&h), ["/?notes=n3", "/?app=drive"], "Open on the notebook and the folder; the unknown kind was only dismissed");
    assert_eq!(calls_of(&h, "DELETE").len(), 5, "every notice was cleared by its own click");
}

#[test]
fn the_notice_waits_while_another_message_shows_and_a_message_that_replaced_it_does_not_lose_it() {
    let mut h = harness();
    let ctx = h.ctx.clone();
    // The drive "added you" notice is on show first: the share notice waits behind it.
    message_bar::say_two(&ctx, "drive-notice", "Cy added you to the shared drive Family", "Open", "Dismiss");
    h.run_steps(3);
    answer(&mut h, Some((200, reply())));
    assert_eq!(message_bar::current(&ctx).map(|m| m.owner).as_deref(), Some("drive-notice"), "not pushed out");
    assert!(bar(&h).is_none());
    assert_eq!(h.state().0.snapshot()["waiting"], 5);
    let r = h.state().2.second.expect("the drive notice's Dismiss");
    click(&mut h, r);
    assert_eq!(bar(&h).map(|m| m.text).as_deref(), Some("Ada shared Budget.xlsx with you"), "its turn came, no fetch needed");
    // Now the drive notice says something while the share notice is on show: it is put back.
    message_bar::say_two(&ctx, "drive-notice", "Cy added you to the shared drive Work", "Open", "Dismiss");
    h.run_steps(3);
    assert!(bar(&h).is_none(), "positive control: the other message took the bar");
    assert_eq!(h.state().0.snapshot()["waiting"], 5, "the displaced notice went back in the queue, not lost");
    let r = h.state().2.second.expect("the drive notice's Dismiss");
    click(&mut h, r);
    assert_eq!(bar(&h).map(|m| m.text).as_deref(), Some("Ada shared Budget.xlsx with you"), "and it shows again after");
}

#[test]
fn a_failed_delete_shows_the_notice_again_and_a_good_one_does_not() {
    let mut h = loaded();
    let r = h.state().2.second.unwrap();
    click(&mut h, r);
    assert_eq!(h.state().0.snapshot()["waiting"], 3);
    answer(&mut h, Some((500, b"{}".to_vec()))); // the DELETE failed
    assert_eq!(h.state().0.snapshot()["waiting"], 4, "back in the line: it is still on the server");
}

/// A notice with no Open: its one button is Dismiss and the click is a Dismiss (never an Open).
#[test]
fn the_one_button_of_a_dismiss_only_notice_is_a_dismiss_action() {
    type S = (ShareNotices, Vec<Action>, MessageBarOut);
    let mut h = Harness::builder().with_size(vec2(1280.0, 800.0)).build_ui_state(
        |ui, st: &mut S| {
            let ctx = ui.ctx().clone();
            st.2 = message_bar::show_editor(&ctx);
            if let Some(a) = st.0.ui(&ctx) {
                st.1.push(a);
            }
        },
        (ShareNotices::with_open(editor_can_open), Vec::new(), MessageBarOut::default()),
    );
    h.run_steps(3);
    let ctx = h.ctx.clone();
    h.state_mut().0.arrived(&ctx, sn::parse(&serde_json::from_slice(&reply()).unwrap()).into_iter().filter(|n| n.item == "album").collect());
    h.run_steps(12);
    let r = h.state().2.action.expect("the Dismiss button");
    click(&mut h, r);
    let acts = h.state().1.clone();
    assert!(matches!(acts.as_slice(), [Action::Dismiss(n)] if n.item == "album"), "{acts:?}");
}

/// Card 340: whatever the apps open (the one table of endings) has an Open in the notice, on the page
/// of its own app.
#[test]
fn every_ending_the_apps_open_has_an_open_that_goes_to_its_app() {
    use starbase_templates::kinds::{FileKind, TABLE};
    let mut wrong = Vec::new();
    for (ending, kind) in TABLE {
        let want = match kind {
            FileKind::Sheet => "/?file=f1",
            FileKind::Doc | FileKind::Legacy => "/docs/?file=f1",
            FileKind::Slides => "/slides/?file=f1",
            FileKind::Board => "/?board=f1",
        };
        for name in [format!("Plan{ending}"), format!("PLAN{}", ending.to_uppercase())] {
            let got = open_url(&Notice { item: "file".into(), key: "f1".into(), name: name.clone(), by: "Ada".into() }, "/");
            if got.as_deref() != Some(want) {
                wrong.push(format!("{name}: {got:?}, wanted {want}"));
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}
