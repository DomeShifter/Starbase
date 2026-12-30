//! The Share window opened for one file and then for another, with the answers coming in any order.
use super::*;
use crate::Role;
use crate::ui::share_dialog::ShareOut;
use crate::ui::share_wire::share_person;
use crate::ui::{Look, share_public::PublicSave};
use egui::{PointerButton, vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use serde_json::json;
use std::collections::BTreeMap;

const PLAN: &str = "api/files/plan/sharing";
const BUDGET: &str = "api/files/budget/sharing";

/// The server: who has each item (its owner is ada) and the token of its public link. It answers
/// `GET …/sharing` and takes `POST …/sharing` in the words of `sharing.rs` (`shared`, `update`).
struct Server {
    people: BTreeMap<String, BTreeMap<String, String>>,
    public: BTreeMap<String, String>,
}

impl Server {
    /// Bo and Cy have the plan, which has a public link; only Cy has the budget.
    fn new() -> Server {
        let who = |l: &[(&str, &str)]| l.iter().map(|(u, r)| (u.to_string(), r.to_string())).collect();
        Server {
            people: [(PLAN.to_string(), who(&[("bo", "edit"), ("cy", "view")])), (BUDGET.to_string(), who(&[("cy", "edit")]))].into(),
            public: [(PLAN.to_string(), "plantoken".to_string())].into(),
        }
    }
    fn sharing(&self, url: &str) -> ShareLoaded {
        let mut people = vec![json!({"username": "ada", "name": "Ada", "colour": "#336699", "role": "owner"})];
        people.extend(self.people[url].iter().map(|(u, r)| json!({"username": u, "name": u, "colour": "#5F6368", "role": r, "since": 1760000000.0})));
        let public = match self.public.get(url) {
            Some(t) => json!({"on": true, "token": t, "expires": "", "since": 1760000000.0, "no_download": false, "has_password": false}),
            None => json!({"on": false, "expires": "", "no_download": false, "has_password": false}),
        };
        let v = json!({"people": people, "link": "none", "link_since": null, "you": "owner", "folder": false, "public": public});
        ShareLoaded::from_reply(&v, "ada", "https://starbase.test", false)
    }
    fn post(&mut self, url: &str, body: &Json) {
        let people = self.people.get_mut(url).expect("an item of this server");
        for (u, r) in body["people"].as_object().expect("people") {
            match r.as_str().expect("a role") {
                "remove" => people.remove(u),
                r => people.insert(u.clone(), r.to_string()),
            };
        }
    }
    fn who(&self, url: &str) -> Vec<String> {
        self.people[url].iter().map(|(u, r)| format!("{u}:{r}")).collect()
    }
}

fn accounts() -> Vec<SharePerson> {
    ["ada", "bo", "cy", "dee"].iter().map(|u| share_person(&json!({"role": null, "username": u, "name": u, "colour": "#5F6368"}), "ada")).collect()
}

/// Opens the window on an item; the two answers it asked for, still on their way.
fn open(w: &mut ShareOpening, s: &Server, url: &str, name: &str) -> [ShareAnswer; 2] {
    w.open(url, Kind::File, name, &format!("https://starbase.test/?file={name}"));
    [ShareAnswer::Read(w.asked().0, s.sharing(url)), ShareAnswer::Accounts(w.asked().0, accounts())]
}

/// Opens the window and lets both answers in.
fn opened(s: &Server, url: &str, name: &str) -> ShareOpening {
    let mut w = ShareOpening::default();
    for a in open(&mut w, s, url, name) {
        w.take(a);
    }
    assert!(w.dialog.as_ref().is_some_and(|d| d.loaded), "both answers are in");
    w
}

/// Presses Save: what was sent, already done by the server; its answer is still on its way.
fn save(w: &mut ShareOpening, s: &mut Server) -> ShareSent {
    let ev = w.dialog.as_ref().expect("a window").changes().expect("something to save");
    let (sent, body) = w.save(&ev).expect("a request");
    s.post(&sent.url, &body);
    sent
}

fn press_undo(s: &mut Server, say: &ShareSay) -> String {
    let u = say.undo.as_ref().expect("Undo is offered");
    s.post(&u.url, &u.body);
    u.name.clone()
}

fn undo_of(name: &str) -> ShareUndo {
    ShareUndo { url: PLAN.into(), name: name.into(), body: json!({"people": {"bo": "edit"}}) }
}

fn roles(w: &ShareOpening) -> Vec<(String, Option<Role>)> {
    let d = w.dialog.as_ref().expect("a window");
    d.people.iter().map(|p| (p.username.clone(), p.role)).collect()
}

fn orders(n: usize) -> Vec<Vec<usize>> {
    if n == 0 {
        return vec![vec![]];
    }
    let less = orders(n - 1);
    less.iter()
        .flat_map(|o| {
            (0..n).map(move |i| {
                let mut o = o.clone();
                o.insert(i, n - 1);
                o
            })
        })
        .collect()
}

#[test]
fn share_answers_the_window_shows_its_own_file_in_every_order() {
    let s = Server::new();
    let right = roles(&opened(&s, BUDGET, "Budget.xlsx"));
    let all = orders(4);
    assert_eq!(all.len(), 24);
    for order in all {
        let mut w = ShareOpening::default();
        let [a, b] = open(&mut w, &s, PLAN, "Plan.xlsx");
        let [c, d] = open(&mut w, &s, BUDGET, "Budget.xlsx");
        let answers = [a, b, c, d];
        for (i, k) in order.iter().enumerate() {
            assert_eq!(w.take(answers[*k].clone()), None, "nothing to say");
            let own = order[..=i].iter().filter(|k| **k > 1).count();
            assert_eq!(w.dialog.as_ref().unwrap().loaded, own == 2, "{order:?}: only its own two answers fill the window ({i})");
        }
        let d = w.dialog.as_ref().unwrap();
        assert_eq!((d.name.as_str(), &roles(&w)), ("Budget.xlsx", &right), "{order:?}");
        assert_eq!(d.public.as_ref().map(|p| p.now.url.as_str()), Some(""), "{order:?}: the budget has no public link");
        assert_eq!(d.link_url, "https://starbase.test/?file=Budget.xlsx");
    }
}

#[test]
fn share_answers_a_late_saved_leaves_the_other_window_and_its_changes() {
    let mut s = Server::new();
    let mut w = opened(&s, PLAN, "Plan.xlsx");
    w.dialog.as_mut().unwrap().set("bo", None);
    let sent = save(&mut w, &mut s);
    let [read, all] = open(&mut w, &s, BUDGET, "Budget.xlsx");
    w.take(read);
    w.take(all);
    w.dialog.as_mut().unwrap().set("cy", None);
    let say = w.take(ShareAnswer::Saved(sent)).expect("the plan's Save is said");
    assert_eq!(say.words, "Sharing saved for \"Plan.xlsx\": 1 removed");
    let d = w.dialog.as_ref().expect("the budget's window stays open");
    assert_eq!((d.name.as_str(), d.summary().as_str()), ("Budget.xlsx", "Removing 1"), "its change still waits for Save");
    assert_eq!((s.who(PLAN), s.who(BUDGET)), (vec!["cy:view".into()], vec!["cy:edit".to_string()]));
    // Undo is the plan's, whatever window is open.
    let name = press_undo(&mut s, &say);
    assert_eq!((s.who(PLAN), s.who(BUDGET)), (vec!["bo:edit".into(), "cy:view".into()], vec!["cy:edit".to_string()]));
    let said = w.take(ShareAnswer::Undone(name)).expect("said");
    assert_eq!((said.words.as_str(), said.undo), ("Sharing restored for \"Plan.xlsx\"", None));
    // And the budget's own Save still goes, to the budget.
    let sent = save(&mut w, &mut s);
    assert_eq!((sent.url.as_str(), s.who(BUDGET)), (BUDGET, vec![]));
    let say = w.take(ShareAnswer::Saved(sent)).expect("said");
    assert_eq!(say.words, "1 removed");
    assert!(w.dialog.is_none(), "its own answer closes it");
}

#[test]
fn share_answers_a_late_error_goes_to_the_bar_or_nowhere() {
    let mut s = Server::new();
    let mut w = opened(&s, PLAN, "Plan.xlsx");
    w.dialog.as_mut().unwrap().set("bo", None);
    let sent = save(&mut w, &mut s);
    let no = w.asked().0;
    let own = open(&mut w, &s, BUDGET, "Budget.xlsx");
    let error = |w: &ShareOpening| w.dialog.as_ref().unwrap().error.clone();
    assert_eq!(w.take(ShareAnswer::NotRead(no, "Not found.".into())), None, "nobody looks at the plan any more");
    assert_eq!(error(&w), None);
    let say = w.take(ShareAnswer::NotSaved(sent, "Storage is away.".into())).expect("a Save that failed is said");
    assert_eq!((say.words.as_str(), say.undo), ("Sharing \"Plan.xlsx\": Storage is away.", None));
    assert_eq!(error(&w), None);
    let say = w.take(ShareAnswer::NotUndone(undo_of("Plan.xlsx"), "Storage is away.".into())).expect("said");
    assert_eq!((say.words.as_str(), error(&w)), ("Sharing \"Plan.xlsx\": Storage is away.", None));
    for a in own {
        w.take(a);
    }
    assert!(w.dialog.as_ref().unwrap().loaded, "the budget loads as if nothing had happened");
}

#[test]
fn share_answers_its_own_errors_stay_in_the_window_and_try_again_works() {
    let mut s = Server::new();
    let mut w = ShareOpening::default();
    let [read, _] = open(&mut w, &s, PLAN, "Plan.xlsx");
    let first = w.asked().0;
    assert_eq!(w.take(ShareAnswer::NotRead(first, "Storage is away.".into())), None);
    assert_eq!(w.dialog.as_ref().unwrap().error.as_deref(), Some("Storage is away."));
    w.again();
    let d = w.dialog.as_ref().unwrap();
    assert_eq!((d.name.as_str(), d.link_url.as_str(), d.kind), ("Plan.xlsx", "https://starbase.test/?file=Plan.xlsx", Kind::File));
    assert!(d.error.is_none() && !d.loaded);
    let (no, url) = w.asked();
    assert_eq!(url, PLAN);
    // The first try's list and a second error of it come late: they are not this try's.
    w.take(ShareAnswer::Accounts(no, accounts()));
    w.take(read);
    w.take(ShareAnswer::NotRead(first, "Storage is away.".into()));
    assert!(!w.dialog.as_ref().unwrap().loaded && w.dialog.as_ref().unwrap().error.is_none());
    w.take(ShareAnswer::Read(no, s.sharing(PLAN)));
    assert!(w.dialog.as_ref().unwrap().loaded);
    // A Save that is refused keeps the window and its picks, and the next one goes.
    w.dialog.as_mut().unwrap().set("bo", None);
    let sent = save(&mut w, &mut s);
    assert_eq!(w.take(ShareAnswer::NotSaved(sent, "Storage is away.".into())), None);
    let d = w.dialog.as_ref().unwrap();
    assert_eq!((d.error.as_deref(), d.busy, d.summary().as_str()), (Some("Storage is away."), false, "Removing 1"));
    let sent = save(&mut w, &mut s);
    assert!(w.take(ShareAnswer::Saved(sent)).is_some() && w.dialog.is_none());
}

#[test]
fn share_answers_a_closed_window_stays_closed_and_its_save_is_still_said() {
    let mut s = Server::new();
    let mut w = opened(&s, PLAN, "Plan.xlsx");
    let no = w.asked().0;
    w.dialog.as_mut().unwrap().set("dee", Some(Role::Viewer));
    let sent = save(&mut w, &mut s);
    w.dialog = None;
    assert_eq!(w.take(ShareAnswer::Read(no, s.sharing(PLAN))), None);
    assert_eq!(w.take(ShareAnswer::NotRead(no, "Storage is away.".into())), None);
    let say = w.take(ShareAnswer::Saved(sent)).expect("said");
    assert_eq!(say.words, "Sharing saved for \"Plan.xlsx\": Shared with 1 person");
    press_undo(&mut s, &say);
    assert_eq!(s.who(PLAN), ["bo:edit", "cy:view"], "Undo takes back what was given, no more");
    assert!(w.dialog.is_none());
}

#[test]
fn share_answers_the_words_and_undo_are_what_was_sent() {
    let mut s = Server::new();
    let mut w = opened(&s, PLAN, "Plan.xlsx");
    w.dialog.as_mut().unwrap().set("bo", None);
    let sent = save(&mut w, &mut s);
    // Whatever the window holds by the time the answer comes was not sent.
    w.dialog.as_mut().unwrap().set("cy", None);
    w.dialog.as_mut().unwrap().set("dee", Some(Role::Editor));
    let say = w.take(ShareAnswer::Saved(sent)).expect("said");
    assert_eq!(say.words, "1 removed");
    press_undo(&mut s, &say);
    assert_eq!(s.who(PLAN), ["bo:edit", "cy:view"]);
}

#[test]
fn share_answers_the_same_file_opened_twice() {
    let mut s = Server::new();
    let mut w = opened(&s, PLAN, "Plan.xlsx");
    w.dialog.as_mut().unwrap().set("bo", None);
    let first = save(&mut w, &mut s);
    let old = ShareAnswer::Read(w.asked().0, Server::new().sharing(PLAN));
    let [read, all] = open(&mut w, &s, PLAN, "Plan.xlsx");
    w.take(old);
    w.take(all);
    assert!(!w.dialog.as_ref().unwrap().loaded, "the first opening's list is an old one");
    w.take(read);
    assert_eq!(roles(&w).iter().find(|(u, _)| u == "bo"), Some(&("bo".to_string(), None)), "bo is out");
    w.dialog.as_mut().unwrap().set("bo", Some(Role::Viewer));
    let second = save(&mut w, &mut s);
    assert_eq!(w.take(ShareAnswer::Saved(second)).unwrap().words, "Shared with 1 person");
    // The first Save's answer comes last: its Undo would undo the second one as well.
    let say = w.take(ShareAnswer::Saved(first)).expect("said");
    assert_eq!((say.words.as_str(), say.undo), ("Sharing saved for \"Plan.xlsx\": 1 removed", None));
}

#[test]
fn share_answers_a_public_link_change_is_undone_on_its_own_file() {
    let mut s = Server::new();
    let mut w = opened(&s, PLAN, "Plan.xlsx");
    w.dialog.as_mut().unwrap().public.as_mut().unwrap().now.on = false;
    let sent = save(&mut w, &mut s);
    for a in open(&mut w, &s, BUDGET, "Budget.xlsx") {
        w.take(a);
    }
    let undo = w.take(ShareAnswer::Saved(sent)).and_then(|s| s.undo).expect("Undo is offered");
    let back = PublicSave { on: true, expires: String::new(), no_download: false, password: None };
    assert_eq!((undo.url.as_str(), &undo.body["public"]), (PLAN, &back.to_json()));
}

/// While a Save is under way nothing in the window can be changed: it would be lost with the window.
#[test]
fn share_answers_kittest_nothing_can_be_picked_while_saving() {
    let s = Server::new();
    for busy in [false, true] {
        let mut d = opened(&s, PLAN, "Plan.xlsx").dialog.unwrap();
        d.busy = busy;
        let mut h = Harness::builder().with_size(vec2(1280.0, 900.0)).build_ui_state(
            |ui, st: &mut (ShareDialog, ShareOut)| {
                let ctx = ui.ctx().clone();
                st.1 = st.0.show(&ctx, &Look::LIGHT, "w");
            },
            (d, ShareOut::default()),
        );
        h.run_steps(12);
        let at = h.state().1.rows.iter().find(|r| r.0 == "bo").expect("bo's row").2.center();
        h.event(egui::Event::PointerMoved(at));
        for pressed in [true, false] {
            h.event(egui::Event::PointerButton { pos: at, button: PointerButton::Primary, pressed, modifiers: Default::default() });
        }
        h.run_steps(12);
        assert_eq!(h.state().1.options.is_empty(), busy, "bo's menu opens unless a Save is under way ({busy})");
        assert!(h.query_by_label_contains("Share \"Plan.xlsx\"").is_some());
    }
}

/// What somebody picks in the window.
type Pick = fn(&mut ShareDialog);

/// Card 349: a page before the server answered a Save: nothing was changed. The window stays with what was picked,
/// says so, and Save sends the same again.
#[test]
fn s349j_share_answers_a_save_a_page_answered_changes_nothing() {
    let picks: [(&str, Pick); 3] = [
        ("removed", |d| d.set("bo", None)),
        ("another role", |d| d.set("bo", Some(Role::Viewer))),
        ("link off", |d| d.public.as_mut().unwrap().now.on = false),
    ];
    for (what, pick) in picks {
        let s = Server::new();
        let mut w = opened(&s, PLAN, "Plan.xlsx");
        pick(w.dialog.as_mut().unwrap());
        let ev = w.dialog.as_ref().unwrap().changes().expect("something to save");
        let (sent, body) = w.save(&ev).expect("a request");
        assert_eq!(w.take(ShareAnswer::NotSaved(sent, FOREIGN.into())), None, "{what}: the window says it");
        let d = w.dialog.as_ref().expect("the window stays");
        let said = d.error.clone().unwrap_or_default();
        assert!(said.starts_with("Not saved: something other than Starbase answered") && said.ends_with('.'), "{what}: {said}");
        assert!(!d.busy, "{what}: Save can be pressed again");
        let ev = d.changes().expect("what was picked is still there");
        assert_eq!(w.save(&ev).expect("a request").1, body, "{what}: the same again");
    }
}

/// The same for its Undo: it isn't called restored, and is offered again. Not when the server itself said no.
#[test]
fn s349j_share_answers_an_undo_a_page_answered_is_offered_again() {
    let mut w = ShareOpening::default();
    let say = w.take(ShareAnswer::NotUndone(undo_of("Plan.xlsx"), FOREIGN.into())).expect("said");
    assert!(say.words.starts_with("Sharing \"Plan.xlsx\": something other than Starbase answered"), "{}", say.words);
    assert_eq!(say.undo, Some(undo_of("Plan.xlsx")));
    assert_eq!(w.take(ShareAnswer::NotUndone(undo_of("Plan.xlsx"), "Not allowed.".into())).expect("said").undo, None);
}
