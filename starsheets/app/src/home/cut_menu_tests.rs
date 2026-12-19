//! Card 323: right-click a file in Drive, choose Cut: the file is on Starbase's clipboard as a cut,
//! and "Paste into folder" on a folder then asks the server to move it.

use serde_json::json;

use super::driver::{Driver, FakeServer, Reply};
use crate::store::Method;

fn drive() -> (std::rc::Rc<FakeServer>, Driver) {
    let s = FakeServer::new();
    s.on(
        Method::Get,
        "api/files",
        json!({
            "space": "ada", "admin": false,
            "files": [{"id": "f1", "name": "plan.txt", "folder": "ada", "owner": "ada", "size": 4, "modified": 1, "version": "1-1"}],
            "folders": ["ada", "ada/Archive"],
            "folder_info": {"ada": {"id": "d0", "owner": "ada"}, "ada/Archive": {"id": "d1", "owner": "ada"}},
            "shared": {"folders": [], "files": [], "roles": {}},
            "people": [{"username": "ada", "name": "Ada"}],
        }),
    );
    s.on_fn(Method::Post, "api/files/move", |_| Reply::Json(200, json!({})));
    let mut d = Driver::drive(&s);
    d.home_mut().go_folder("ada");
    d.frames(4);
    (s, d)
}

fn right_click(d: &mut Driver, target: &str) {
    let c = crate::house::targets(&d.h.ctx)[target].clone();
    let at = egui::pos2(c[0].as_f64().expect("x") as f32, c[1].as_f64().expect("y") as f32);
    d.h.event(egui::Event::PointerMoved(at));
    d.frames(2);
    for pressed in [true, false] {
        d.h.event(egui::Event::PointerButton { pos: at, button: egui::PointerButton::Secondary, pressed, modifiers: egui::Modifiers::NONE });
        d.frames(3);
    }
}

/// Real pointer click on a menu row, found by its rect from the app's test state.
fn pick(d: &mut Driver, label: &str) {
    let r = d.home().menu_rects.iter().find(|(l, _)| l == label).map(|(_, r)| *r).unwrap_or_else(|| panic!("no {label} in the menu"));
    d.h.event(egui::Event::PointerMoved(r.center()));
    d.frames(2);
    for pressed in [true, false] {
        d.h.event(egui::Event::PointerButton { pos: r.center(), button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE });
        d.frames(3);
    }
}

#[test]
fn cut_from_the_right_click_menu_puts_the_file_on_the_clipboard() {
    let (_s, mut d) = drive();
    right_click(&mut d, "item:plan.txt");
    // The menu opened low in the window is whole: the Cut row is in the menu, not on the page behind it.
    let cut = d.home().menu_rects.iter().find(|(l, _)| l == "Cut").map(|(_, r)| *r).expect("Cut row");
    d.h.event(egui::Event::PointerMoved(cut.center()));
    d.frames(2);
    let layer = d.h.ctx.layer_id_at(cut.center()).expect("a layer under the Cut row");
    assert_ne!(layer.order, egui::Order::Background, "the Cut row {cut:?} is on the menu, not behind it");
    assert!(d.home().menu_rects.iter().any(|(l, _)| l == "Cut"), "the menu has Cut: {:?}", d.home().menu_rects);
    pick(&mut d, "Cut");
    d.frames(3);
    let clip = d.home().clipboard.clone();
    assert_eq!(clip.map(|(items, cut)| (items.len(), cut)), Some((1, true)), "one file, as a cut");
}

#[test]
fn cut_then_paste_into_folder_moves_the_file() {
    let (s, mut d) = drive();
    right_click(&mut d, "item:plan.txt");
    pick(&mut d, "Cut");
    d.frames(3);
    right_click(&mut d, "item:Archive");
    pick(&mut d, "Paste into folder");
    d.frames(5);
    assert!(!s.writes().is_empty(), "a move is sent: {:?}", s.requests().iter().map(|r| r.path().to_string()).collect::<Vec<_>>());
}
