use super::*;
use crate::ui::Look;
use crate::ui::share_dialog::{Kind, ShareDialog, ShareOut};
use egui::vec2;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;

/// The server's answer for an owner, copied from a real `GET api/files/<id>/sharing`
/// (`sharing.rs`, `public_json`): the owner sees the token, expiry, password and View-only flags.
fn owner_reply() -> Json {
    json!({
        "people": [
            {"username": "ada", "name": "Ada", "colour": "#336699", "role": "owner"},
            {"username": "bo", "name": "Bo", "colour": "#5F6368", "role": "comment", "since": 1760000000.0}
        ],
        "link": "none", "link_since": null, "you": "owner", "folder": false,
        "public": {"on": true, "token": "tok123", "expires": "2027-01-31", "since": 1760000000.0, "no_download": true, "has_password": true}
    })
}

/// A co-editor (Can change) sees the token too (`may_share`), but is never the owner.
fn editor_reply() -> Json {
    let mut v = owner_reply();
    v["you"] = json!("edit");
    v
}

fn users() -> Vec<SharePerson> {
    ["ada", "bo", "cy"].iter().map(|u| share_person(&json!({"username": u, "name": u, "colour": ""}), "ada")).collect()
}

fn dialog(kind: Kind, v: &Json) -> ShareDialog {
    let l = ShareLoaded::from_reply(v, "ada", "https://starbase.test", false);
    let mut d = ShareDialog::new(kind, "Plan");
    d.load(l.people, users(), l.link, l.you);
    d.load_extras(l.public);
    d
}

fn harness(d: ShareDialog) -> Harness<'static, (ShareDialog, ShareOut)> {
    let mut h = Harness::builder().with_size(vec2(1280.0, 900.0)).build_ui_state(
        |ui, st: &mut (ShareDialog, ShareOut)| {
            let ctx = ui.ctx().clone();
            st.1 = st.0.show(&ctx, &Look::LIGHT, "w");
        },
        (d, ShareOut::default()),
    );
    h.run_steps(12);
    h
}

#[test]
fn the_reply_is_read_the_way_the_server_sends_it() {
    let l = ShareLoaded::from_reply(&owner_reply(), "ada", "https://starbase.test", false);
    assert_eq!(l.you, Role::Owner);
    assert_eq!(l.people.len(), 2);
    assert!(l.people[0].you && !l.people[1].you);
    let p = l.public.expect("a file has a public part");
    assert_eq!((p.on, p.expires.as_str(), p.no_download, p.has_password), (true, "2027-01-31", true, true));
    assert_eq!(p.url, "https://starbase.test/api/public/tok123");
}

#[test]
fn a_broken_or_empty_reply_fails_closed() {
    let l = ShareLoaded::from_reply(&json!({}), "ada", "o", false);
    assert_eq!(l.you, Role::Viewer, "no `you` reads as the weakest role");
    assert!(l.people.is_empty() && l.link.is_none());
    let p = l.public.unwrap();
    assert!(!p.on && p.url.is_empty());
    assert!(ShareLoaded::from_reply(&owner_reply(), "ada", "o", true).public.is_none(), "a folder has no public part");
}

#[test]
fn an_owner_sees_the_public_part_in_docs_and_slides_and_save_sends_the_public_body() {
    for kind in [Kind::Doc, Kind::Slides] {
        let mut h = harness(dialog(kind, &owner_reply()));
        let x = h.state().1.extras.clone();
        assert!(x.public_switch.is_some() && x.copy_public.is_some(), "{kind:?}: the owner sees the switch and Copy public link");
        assert!(x.expires.is_some() && x.view_only.is_some() && x.password.is_some());
        // Turn it off, then Save: the body carries `public` with what changed.
        let sw = x.public_switch.unwrap().center();
        h.event(egui::Event::PointerMoved(sw));
        h.event(egui::Event::PointerButton { pos: sw, button: egui::PointerButton::Primary, pressed: true, modifiers: Default::default() });
        h.event(egui::Event::PointerButton { pos: sw, button: egui::PointerButton::Primary, pressed: false, modifiers: Default::default() });
        h.run_steps(12);
        let d = &h.state().0;
        let change = d.public_change().expect("the switch is a change");
        let b = ShareEvent::Save { people: vec![], link: None }.to_body(Some(change), false).unwrap();
        assert_eq!(b["public"], json!({"on": false, "expires": "2027-01-31", "no_download": true}), "{kind:?}");
        assert!(b.get("quiet").is_none(), "a normal save is not quiet");
    }
}

#[test]
fn a_non_owner_has_no_public_controls_and_sends_no_public_part() {
    for kind in [Kind::Doc, Kind::Slides] {
        let h = harness(dialog(kind, &editor_reply()));
        let x = h.state().1.extras.clone();
        assert!(x.public_switch.is_none() && x.copy_public.is_none() && x.expires.is_none(), "{kind:?}: no controls for a co-editor");
        assert!(h.query_by_label("Public link").is_none());
        assert!(h.state().0.public_change().is_none(), "nothing to send");
        assert!(!h.state().0.may_set_extras());
    }
    // The reply of a viewer carries only `on`: still no controls, no address.
    let v = json!({"people": [{"username": "ada", "name": "Ada", "colour": "", "role": "owner"}], "link": "none", "you": "view", "folder": false, "public": {"on": true}});
    let h = harness(dialog(Kind::Doc, &v));
    assert!(h.state().1.extras.public_switch.is_none() && h.state().1.extras.copy_public.is_none());
}

#[test]
fn every_undo_body_is_quiet_and_a_normal_save_is_not() {
    let ev = ShareEvent::Save { people: vec![("bo".into(), "view")], link: Some("none") };
    let undo = ev.to_body(None, true).unwrap();
    assert_eq!(undo["quiet"], json!(true));
    assert_eq!(undo["people"]["bo"], "view");
    let normal = ev.to_body(None, false).unwrap();
    assert!(normal.get("quiet").is_none(), "only Undo is quiet: a real share still tells the person");
    assert!(ShareEvent::Close.to_body(None, true).is_none(), "only a Save has a body");
}

#[test]
fn undo_of_a_public_link_change_is_quiet_and_turns_it_back() {
    let mut d = dialog(Kind::Doc, &owner_reply());
    d.public.as_mut().unwrap().now.on = false;
    let undo = d.extras_undo();
    let (_, e) = d.saved();
    let b = e.to_body(undo, true).unwrap();
    assert_eq!(b["quiet"], json!(true));
    assert_eq!(b["public"]["on"], json!(true), "Undo turns the link back on");
}
