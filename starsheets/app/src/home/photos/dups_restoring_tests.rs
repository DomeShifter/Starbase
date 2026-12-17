//! Card 332 S6c: while the server puts back People choices (its replies say `"restoring": true`),
//! People, Duplicates > Exact copies and Duplicates > Look-alikes each show one notice line; the
//! next reply without the flag takes it away. Replies are shaped like the server's (`restoring`
//! sits beside the fields each route always sent); the page is read by label.
use super::super::PhotoMode;
use super::{ALL, tests::base};
use crate::store::Backend;
use egui_kittest::kittest::Queryable;
use serde_json::{Value as Json, json};

const NOTICE: &str = "Putting back your People choices…";

/// The People reply: the owner's list as the server sends it (state fields, then the lists).
fn people_reply(restoring: bool) -> Json {
    json!({"on": true, "can_toggle": true, "can_download": true, "missing": [], "download": {"busy": false},
        "progress": {"done": 3, "all": 3, "faces": 2, "recheck": {"done": 3, "all": 3}},
        "people": [{"id": "p1", "name": "Xan", "count": 2, "cover": {"face": 1, "id": "f1", "v": "t1", "box": [0.1, 0.1, 0.2, 0.2]}}],
        "groups": [], "groups_total": 0, "questions": [], "questions_total": 0, "ignored": [], "notfaces": [],
        "ignored_count": 0, "notfaces_count": 0, "restoring": restoring})
}

fn people_page(p: PhotoMode) -> egui_kittest::Harness<'static, PhotoMode> {
    let store = Backend::default();
    let mut h = egui_kittest::Harness::builder()
        .with_size(egui::vec2(900.0, 700.0))
        .with_accessibility_check(false)
        .build_ui_state(move |ui, p: &mut PhotoMode| p.people_ui(ui, &store), p);
    crate::fonts::install();
    h.ctx.set_fonts(gridcraft_ui_egui::theme::font_definitions());
    crate::theme::install(&h.ctx);
    h.run_steps(3);
    h
}

#[test]
fn kittest_people_shows_the_notice_while_restoring_and_not_after() {
    let mut p = PhotoMode::default();
    p.alb.ppl.asked = true;
    p.alb.ppl.take(&people_reply(true));
    let mut h = people_page(p);
    assert!(h.query_by_label(NOTICE).is_some(), "flag set: the notice shows");
    assert_eq!(h.state().alb.ppl.state["restoring"], true);
    h.state_mut().alb.ppl.take(&people_reply(false));
    h.run_steps(3);
    assert!(h.query_by_label(NOTICE).is_none(), "next reply without the flag: gone");
    assert_eq!(h.state().alb.ppl.state["restoring"], false);
    assert!(h.query_by_label_contains("1 person").is_some(), "control: the page itself still shows");
}

#[test]
fn kittest_exact_copies_show_the_notice_while_restoring_and_not_after() {
    let mut r = super::exact_tests::page_at(0, &["Holiday", "Backup"], |_, _| {});
    r["restoring"] = true.into();
    let mut p = base(0);
    p.dups.take(ALL, &r);
    let mut h = super::tests::harness(p);
    h.run_steps(3);
    assert!(h.query_by_label(NOTICE).is_some(), "flag set: the notice shows");
    assert!(h.state().dups.restoring && !h.state().dups.look.restoring);
    r["restoring"] = false.into();
    h.state_mut().dups.take(ALL, &r);
    h.run_steps(3);
    assert!(h.query_by_label(NOTICE).is_none(), "next reply without the flag: gone");
    assert!(h.query_all_by_label_contains("IMG_1.jpg").next().is_some(), "control: the groups still show");
}

#[test]
fn kittest_look_alikes_show_the_notice_while_restoring_and_not_after() {
    let mut r = super::header_tests::reply(|_| {});
    r["restoring"] = true.into();
    let mut p = base(1);
    p.dups.look.take(ALL, &r);
    let mut h = super::tests::harness(p);
    h.run_steps(3);
    assert!(h.query_by_label(NOTICE).is_some(), "flag set: the notice shows");
    assert!(h.state().dups.look.restoring && !h.state().dups.restoring);
    r["restoring"] = false.into();
    h.state_mut().dups.look.take(ALL, &r);
    h.run_steps(3);
    assert!(h.query_by_label(NOTICE).is_none(), "next reply without the flag: gone");
    assert!(h.query_by_label("3 versions").is_some(), "control: the group still shows");
}

/// One page's flag never shows on the other tab: Look-alikes restoring, Exact copies not.
#[test]
fn kittest_the_notice_belongs_to_the_open_tab_only() {
    let exact = super::exact_tests::page_at(0, &["Holiday", "Backup"], |_, _| {});
    let mut looks = super::header_tests::reply(|_| {});
    looks["restoring"] = true.into();
    let mut p = base(0);
    p.dups.take(ALL, &exact);
    p.dups.look.take(ALL, &looks);
    let mut h = super::tests::harness(p);
    h.run_steps(3);
    assert!(h.query_by_label(NOTICE).is_none(), "Exact copies is not restoring");
}
