//! Card 348 H7: the details panel's own state (`DetailsPanel`) starts over for each item, and an
//! answer that comes late never lands on another file.

use serde_json::{Value, json};

use super::driver::{Driver, FakeServer, Reply};
use super::panel::{TAB_ACTIVITY, TAB_DETAILS, TAB_VERSIONS};
use super::{Item, activity, history};
use crate::store::Method;

fn file(id: &str, name: &str) -> Value {
    json!({"changed_by": "bob", "folder": "bob", "id": id, "modified": 1796921719, "name": name, "owner": "bob", "shared": false, "size": 4, "starred": false, "version": "18eff2c8a4eef00b-4"})
}

/// `GET api/files/<id>/activity`, as the server's activity.rs `list` sends it.
fn activity_of(who: &str) -> Value {
    json!({"activity": [{"at": 1_796_921_719, "by": "bob", "kind": "edited", "detail": "", "name": who}]})
}

/// `GET api/files/<id>/history`.
fn history_of(who: &str) -> Value {
    json!({"can_restore": true, "more": false, "current": {"author": who, "saved": 1_796_921_719, "size": 4}, "versions": []})
}

/// Bob's Drive with two files; what the panel asks for gets no answer until the test gives one.
fn world() -> (std::rc::Rc<FakeServer>, Driver) {
    let s = FakeServer::new();
    s.on(
        Method::Get,
        "api/files",
        json!({"admin": false, "extra_folders": [], "files": [file("a1", "One.txt"), file("b1", "Two.txt")], "folder_info": {},
            "folders": ["bob", "bob/Trips"], "moving": {}, "people": [{"colour": "#188038", "name": "bob", "username": "bob"}],
            "shared": {"files": [], "folders": [], "roles": {}}, "space": "bob"}),
    );
    s.on_fn(Method::Get, "api/files/*", |_| Reply::Hold);
    let d = Driver::at_folder(&s, "bob");
    assert!(d.home().accounts, "the list says whose space it is");
    (s, d)
}

fn open(d: &mut Driver, item: Item, tab: usize) {
    let ctx = d.h.ctx.clone();
    d.home_mut().open_panel(&ctx, item, tab);
    d.frames(3);
}

fn a1() -> Item {
    Item::File("a1".into())
}

fn b1() -> Item {
    Item::File("b1".into())
}

/// Whose names the Activity and Versions lists hold now.
fn lists(d: &Driver) -> (Vec<String>, Vec<String>) {
    let p = &d.home().panel;
    (p.activity.iter().flat_map(|(_, v)| activity::rows(v)).collect(), p.versions.iter().flat_map(|(_, c)| history::rows(c)).collect())
}

#[test]
fn panel_late_answers_for_another_file_are_dropped() {
    let (s, mut d) = world();
    open(&mut d, a1(), TAB_ACTIVITY);
    open(&mut d, b1(), TAB_ACTIVITY);
    assert_eq!(s.answer_held("api/files/a1/activity", |_| Reply::Json(200, activity_of("Late"))), 1);
    assert_eq!(s.answer_held("api/files/a1/history", |_| Reply::Json(200, history_of("late"))), 1);
    d.frames(3);
    assert_eq!(lists(&d), (vec![], vec![]), "One.txt's answers are not Two.txt's");
    // Control: the same answers for the file on show do land.
    assert_eq!(s.answer_held("api/files/b1/activity", |_| Reply::Json(200, activity_of("Own"))), 1);
    assert_eq!(s.answer_held("api/files/b1/history", |_| Reply::Json(200, history_of("own"))), 1);
    d.frames(3);
    let (acts, vers) = lists(&d);
    assert!(acts.len() == 1 && acts[0].starts_with("Own edited"), "{acts:?}");
    assert!(vers.len() == 1 && vers[0].contains("own"), "{vers:?}");
}

#[test]
fn panel_opening_another_file_forgets_the_lists_and_the_same_file_keeps_them() {
    let (s, mut d) = world();
    open(&mut d, a1(), TAB_ACTIVITY);
    s.answer_held("api/files/a1/activity", |_| Reply::Json(200, activity_of("Own")));
    s.answer_held("api/files/a1/history", |_| Reply::Json(200, history_of("own")));
    d.frames(3);
    open(&mut d, a1(), TAB_VERSIONS);
    let (acts, vers) = lists(&d);
    assert_eq!((acts.len(), vers.len(), d.home().panel.tab), (1, 1, TAB_VERSIONS), "the same file: only the tab changes");
    let ctx = d.h.ctx.clone();
    d.home_mut().show_details(&ctx, b1());
    assert_eq!(lists(&d), (vec![], vec![]));
    assert_eq!(d.home().panel.tab, TAB_DETAILS);
}

#[test]
fn panel_a_folder_has_no_versions_tab() {
    let (_s, mut d) = world();
    open(&mut d, b1(), TAB_VERSIONS);
    assert_eq!(d.home().panel.tab, TAB_VERSIONS, "a file has one");
    open(&mut d, Item::Folder("bob/Trips".into()), TAB_VERSIONS);
    assert_eq!(d.home().panel.tab, TAB_DETAILS);
}

#[test]
fn panel_closing_it_closes_the_public_link_question() {
    let (_s, mut d) = world();
    open(&mut d, b1(), TAB_DETAILS);
    d.home_mut().panel.confirm_public = Some(b1());
    d.frames(3);
    d.expect_text("Turn off the public link?");
    d.home_mut().details = None;
    d.frames(3);
    d.expect_no_text("Turn off the public link?");
    assert!(d.home().panel.confirm_public.is_none(), "it does not wait for the next file");
}
