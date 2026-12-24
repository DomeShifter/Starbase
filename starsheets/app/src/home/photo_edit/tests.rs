#![allow(clippy::unwrap_used, clippy::expect_used, reason = "tests")]

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};

use super::*;
use crate::store::{Answer, Done, Store};

/// One call to the fake server: method, address, If-Match, body.
type Call = (Method, String, Option<String>, Option<Json>);

/// A server that answers from a script and remembers what it was asked.
#[derive(Default)]
struct Fake {
    calls: RefCell<Vec<Call>>,
    get: RefCell<Option<Answer>>,
    put: RefCell<Vec<Answer>>,
    /// Picture fetches go unanswered (a slow network), so a test can hand over the decoded
    /// picture itself.
    hold_raw: Cell<bool>,
}

impl Store for Fake {
    fn call(&self, ctx: &egui::Context, method: Method, url: &str, body: Option<Vec<u8>>, done: Done) {
        self.call_if(ctx, method, url, body, None, done);
    }
    fn call_if(&self, _ctx: &egui::Context, method: Method, url: &str, body: Option<Vec<u8>>, if_match: Option<String>, done: Done) {
        let body = body.and_then(|b| serde_json::from_slice(&b).ok());
        self.calls.borrow_mut().push((method, url.to_string(), if_match, body));
        let a = match method {
            Method::Get if url.contains("/raw") && self.hold_raw.get() => return,
            Method::Get if url.contains("/raw") => Ok((404, Vec::new())),
            Method::Get => self.get.borrow().clone().unwrap_or(Ok((404, Vec::new()))),
            Method::Put => self.put.borrow_mut().pop().unwrap_or(Ok((500, Vec::new()))),
            _ => Ok((200, br#"{"path":"ada/Pics/pic (edited).jpg","id":"x2"}"#.to_vec())),
        };
        done(a);
    }
    fn open(&self, _: &str, _: &str) -> Result<(), String> {
        Ok(())
    }
    fn new_file(&self, _: &str, _: bool) -> Result<(), String> {
        Ok(())
    }
    fn pick_files(&self, _: crate::store::GotFile) {}
    fn download(&self, _: &str, _: &[u8]) -> Result<(), String> {
        Ok(())
    }
    fn setting(&self, _: &str) -> Option<String> {
        None
    }
    fn set_setting(&self, _: &str, _: &str) {}
    fn has_photos(&self) -> bool {
        true
    }
}

struct St {
    ed: Editor,
    store: Backend,
    fake: Rc<Fake>,
    out: Vec<Outcome>,
}

fn reply(writable: bool, foreign: &[&str]) -> Answer {
    Ok((200, json!({ "edits": {"exposure": 0.5}, "etag": "e1", "writable": writable, "foreign": foreign }).to_string().into_bytes()))
}

fn harness(get: Answer) -> Harness<'static, St> {
    let fake = Rc::new(Fake::default());
    *fake.get.borrow_mut() = Some(get);
    let store = Backend(fake.clone());
    let ctx = egui::Context::default();
    let mut ed = Editor::open(&ctx, &store, "p1", "pic.jpg");
    ed.set_source(&egui::ColorImage::new([64, 48], vec![Color32::from_rgb(120, 90, 60); 64 * 48]));
    // 1/60 s a frame, so two quick clicks fit egui's 0.3 s double-click window (the default
    // step is 0.5 s a frame).
    let mut h = Harness::builder().with_size(vec2(1280.0, 800.0)).with_step_dt(1.0 / 60.0).build_ui_state(
        |ui, st: &mut St| {
            let o = st.ed.ui(ui.ctx(), &st.store);
            if o != Outcome::Open {
                st.out.push(o);
            }
        },
        St { ed, store, fake, out: Vec::new() },
    );
    h.run();
    h
}

#[test]
fn opens_with_the_saved_edits_and_closes_clean() {
    let mut h = harness(reply(true, &[]));
    let st = h.state();
    assert!(st.ed.loaded && st.ed.writable);
    assert_eq!(st.ed.edits.exposure, 0.5);
    assert!(!st.ed.dirty());
    assert_eq!(st.ed.test_state()["preview"], "full");
    let calls = st.fake.calls.borrow().iter().map(|c| c.1.clone()).collect::<Vec<_>>();
    assert_eq!(calls, vec!["api/photos/edits/p1", "api/files/p1/raw"]);
    h.get_by_label("Close (Esc)").click();
    h.run();
    assert_eq!(h.state().out, vec![Outcome::Closed], "nothing changed: closes without asking");
}

#[test]
fn a_slider_changes_the_edits_and_a_drag_is_one_undo_step() {
    let mut h = harness(reply(true, &[]));
    let c = egui::Context::default();
    let store = h.state().store.clone();
    h.state_mut().ed.test_run(&c, &store, "slider", &json!({"key": "contrast", "value": 30})).unwrap();
    h.state_mut().ed.test_run(&c, &store, "slider", &json!({"key": "temperature", "value": -20})).unwrap();
    h.run();
    let ed = &h.state().ed;
    assert_eq!((ed.edits.contrast, ed.edits.temperature), (30, -20));
    assert!(ed.dirty() && ed.can_undo());
    // A drag (pointer held) settles once, when let go.
    let ed = &mut h.state_mut().ed;
    ed.edits.shadows = 10;
    ed.settle(true);
    ed.edits.shadows = 40;
    ed.settle(true);
    ed.settle(false);
    assert_eq!(ed.undo.len(), 3, "two slider commands and one drag");
    ed.do_undo();
    assert_eq!(ed.edits.shadows, 0);
    assert!(ed.test_run(&c, &store, "slider", &json!({"key": "nope", "value": 1})).is_err());
}

#[test]
fn the_shared_slider_takes_shift_arrows_and_a_double_click_resets_it() {
    use egui::accesskit::Role;
    let mut h = harness(reply(true, &[]));
    h.state_mut().ed.tab = Tool::Light;
    h.run();
    let at = h.get_by_role_and_label(Role::Slider, "Contrast").rect().center();
    // A press focuses it (and sets the value under the pointer); then the arrows nudge it.
    press(&mut h, at, true);
    press(&mut h, at, false);
    let v0 = h.state().ed.edits.contrast;
    h.key_press(Key::ArrowRight);
    h.run();
    let v1 = h.state().ed.edits.contrast;
    assert_eq!(v1 - v0, 1, "{v0} -> {v1}");
    h.key_press_modifiers(Modifiers::SHIFT, Key::ArrowLeft);
    h.run();
    let v2 = h.state().ed.edits.contrast;
    assert_eq!(v1 - v2, 10, "Shift = ten steps: {v1} -> {v2}");
    // Move it away from 0, then a double click puts it back.
    for _ in 0..3 {
        h.key_press_modifiers(Modifiers::SHIFT, Key::ArrowRight);
        h.run();
    }
    assert_ne!(h.state().ed.edits.contrast, 0);
    let off = at + egui::vec2(40.0, 0.0);
    // One frame per event (see `click_step`): a press held over many frames is not a click.
    for _ in 0..2 {
        click_step(&mut h, off, true);
        click_step(&mut h, off, false);
    }
    h.run();
    assert_eq!(h.state().ed.edits.contrast, 0, "double click resets");
}

/// Like `press` but one frame only: `run()` keeps stepping while the hover tip repaints, and
/// a double click must fit in egui's 0.3 s window.
fn click_step(h: &mut Harness<'static, St>, at: egui::Pos2, down: bool) {
    h.event(egui::Event::PointerMoved(at));
    h.event(egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed: down, modifiers: Modifiers::NONE });
    h.step();
}

fn press(h: &mut Harness<'static, St>, at: egui::Pos2, down: bool) {
    h.event(egui::Event::PointerMoved(at));
    h.event(egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed: down, modifiers: Modifiers::NONE });
    h.run();
}

#[test]
fn holding_the_picture_compares_except_in_crop() {
    let mut h = harness(reply(true, &[]));
    h.run();
    let at = h.state().ed.hits[2].expect("the picture is drawn").center();
    for tab in [Tool::Light, Tool::Filters] {
        h.state_mut().ed.tab = tab;
        h.run();
        let at = h.state().ed.hits[2].map_or(at, |r| r.center());
        press(&mut h, at, true);
        h.run();
        assert!(h.state().ed.comparing && h.state().ed.picture_hold, "{tab:?}: held");
        press(&mut h, at, false);
        h.run();
        assert!(!h.state().ed.comparing, "{tab:?}: let go");
    }
    h.state_mut().ed.tab = Tool::Crop;
    h.run();
    let at = h.state().ed.hits[2].map_or(at, |r| r.center());
    press(&mut h, at, true);
    h.run();
    assert!(!h.state().ed.comparing, "no hold-compare in Crop");
    press(&mut h, at, false);
}

#[test]
fn question_mark_lists_the_shortcuts_and_esc_closes() {
    let mut h = harness(reply(true, &[]));
    h.run();
    h.key_press(Key::Questionmark);
    h.run();
    assert_eq!(h.state().ed.ask, Some(Ask::Shortcuts));
    h.run();
    h.key_press(Key::Escape);
    h.run();
    assert_eq!(h.state().ed.ask, None);
    assert!(h.state().out.is_empty(), "Esc closed the list, not the editor");
}

#[test]
fn undo_and_redo_keys_belong_to_the_editor() {
    let mut h = harness(reply(true, &[]));
    let c = egui::Context::default();
    let store = h.state().store.clone();
    h.state_mut().ed.test_run(&c, &store, "set", &json!({"saturation": 25, "rot90": 1})).unwrap();
    h.run();
    h.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    h.run();
    assert_eq!((h.state().ed.edits.saturation, h.state().ed.edits.rot90), (0, 0));
    assert!(h.state().ed.can_redo());
    h.key_press_modifiers(Modifiers::COMMAND | Modifiers::SHIFT, Key::Z);
    h.run();
    assert_eq!(h.state().ed.edits.saturation, 25);
    // Keys never reach what is behind the editor.
    h.key_press(Key::ArrowRight);
    h.run();
    assert!(h.ctx.input(|i| i.events.iter().all(|e| !matches!(e, egui::Event::Key { .. }))));
    // Hold \ to compare.
    h.key_down(Key::Backslash);
    h.run();
    assert!(h.state().ed.comparing);
    h.key_up(Key::Backslash);
    h.run();
    assert!(!h.state().ed.comparing);
}

#[test]
fn sliders_share_one_scale_and_a_double_click_resets() {
    let mut h = harness(reply(true, &[]));
    let c = egui::Context::default();
    let store = h.state().store.clone();
    h.state_mut().ed.test_run(&c, &store, "slider", &json!({"key": "exposure", "value": 0.8})).unwrap();
    h.state_mut().ed.test_run(&c, &store, "slider", &json!({"key": "contrast", "value": 40})).unwrap();
    h.run();
    assert_eq!(shown(true, 0.8), "+16");
    assert_eq!(shown(true, -5.0), "-100");
    assert_eq!(shown(false, 40.0), "+40");
    assert!(h.query_by_label("+0.80").is_none(), "no stops shown");
    assert!(h.query_by_label("+16").is_some());
    let s = h.get_all_by_role(egui::accesskit::Role::Slider).nth(1).unwrap();
    s.click();
    s.click();
    h.run();
    assert_eq!(h.state().ed.edits.contrast, 0, "double click resets");
}

#[test]
fn a_group_reset_puts_back_only_its_group() {
    let mut h = harness(reply(true, &[]));
    let c = egui::Context::default();
    let store = h.state().store.clone();
    for (k, v) in [("contrast", 30), ("shadows", -10), ("saturation", 25), ("tint", 5)] {
        h.state_mut().ed.test_run(&c, &store, "slider", &json!({"key": k, "value": v})).unwrap();
    }
    h.run();
    let before = h.state().ed.undo.len();
    let snap = h.state().ed.test_state();
    let light: Vec<&str> = snap["rail"][2]["changes"].as_array().unwrap().iter().filter_map(serde_json::Value::as_str).collect();
    assert!(light.ends_with(&["Contrast +30", "Shadows -10"]), "the Light dot lists its changes (after any saved ones): {light:?}");
    assert_eq!(snap["rail"][3]["changes"], json!(["Saturation +25", "Tint +5"]));
    assert_eq!(snap["rail"][5]["changes"], json!([]), "no dot on Filters");
    h.get_by_label("Reset Light").click();
    h.run();
    let e = &h.state().ed.edits;
    assert_eq!((e.contrast, e.shadows, e.exposure), (0, 0, 0.0), "Light is back");
    assert_eq!((e.saturation, e.tint), (25, 5), "Colour untouched");
    assert_eq!(h.state().ed.undo.len(), before + 1, "one undo step");
    assert!(h.state().ed.test_state()["adjust"]["groups"][0]["changed"] == false);
    assert_eq!(h.state().ed.message.as_deref(), Some("Light put back to the original."));
    // Undo in the strip brings Light back and the message goes.
    h.get_by_label("Undo").click();
    h.run();
    assert_eq!((h.state().ed.edits.contrast, h.state().ed.edits.shadows), (30, -10), "Undo in the strip");
    assert!(h.state().ed.message.is_none());
    // Ctrl+Z after a reset does the same.
    h.state_mut().ed.reset_tool(Tool::Colour);
    h.run();
    h.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    h.run();
    assert_eq!(h.state().ed.edits.saturation, 25, "Ctrl+Z undoes a tool reset");
    // Reset all edits lives in the panel's menu, not as a loose button.
    assert!(h.query_by_label("Reset all edits").is_none());
}

#[test]
fn an_arrow_key_nudges_the_focused_slider() {
    let mut h = harness(reply(true, &[]));
    h.run();
    let s = h.get_all_by_role(egui::accesskit::Role::Slider).nth(1).unwrap();
    s.focus();
    h.run();
    h.key_press(Key::ArrowRight);
    h.run();
    assert_eq!(h.state().ed.edits.contrast, 1, "one step right");
    h.key_press(Key::ArrowLeft);
    h.key_press(Key::ArrowLeft);
    h.run();
    assert_eq!(h.state().ed.edits.contrast, -1);
}

#[test]
fn cancel_with_changes_asks_first() {
    let mut h = harness(reply(true, &[]));
    let c = egui::Context::default();
    let store = h.state().store.clone();
    h.state_mut().ed.test_run(&c, &store, "slider", &json!({"key": "exposure", "value": 1.0})).unwrap();
    h.run();
    h.get_by_label("Close (Esc)").click();
    h.run();
    assert_eq!(h.state().ed.ask, Some(Ask::Discard));
    assert!(h.state().out.is_empty());
    h.get_by_label("Keep editing").click();
    h.run();
    assert_eq!(h.state().ed.ask, None);
    h.key_press(Key::Escape);
    h.run();
    assert_eq!(h.state().ed.ask, Some(Ask::Discard), "Esc is Cancel too");
    h.get_by_label("Discard").click();
    h.run();
    assert_eq!(h.state().out, vec![Outcome::Closed]);
}

#[test]
fn save_sends_if_match_and_a_conflict_offers_reload() {
    let mut h = harness(reply(true, &[]));
    let c = egui::Context::default();
    let store = h.state().store.clone();
    h.state().fake.put.borrow_mut().push(Ok((409, br#"{"error":"changed"}"#.to_vec())));
    h.state_mut().ed.test_run(&c, &store, "slider", &json!({"key": "vibrance", "value": 15})).unwrap();
    h.run();
    h.get_by_label("Save").click();
    h.run();
    h.run();
    {
        let calls = h.state().fake.calls.borrow();
        let put = calls.iter().find(|c| c.0 == Method::Put).unwrap();
        assert_eq!(put.1, "api/photos/edits/p1");
        assert_eq!(put.2.as_deref(), Some("e1"));
        assert_eq!(put.3.as_ref().unwrap()["vibrance"], 15);
    }
    assert_eq!(h.state().ed.ask, Some(Ask::Conflict));
    assert!(h.state().out.is_empty() && h.state().ed.dirty());
    h.get_by_label("Reload").click();
    h.run();
    h.run();
    assert_eq!(h.state().ed.edits.vibrance, 0, "their edits are back");
    assert!(!h.state().ed.dirty());
    // Saving again goes through and closes, with the new thumbnail version.
    h.state().fake.put.borrow_mut().push(Ok((200, br#"{"etag":"e2","thumb_v":"t2"}"#.to_vec())));
    h.state_mut().ed.test_run(&c, &store, "slider", &json!({"key": "tint", "value": 5})).unwrap();
    h.state_mut().ed.test_run(&c, &store, "save", &json!({})).unwrap();
    h.run();
    assert_eq!(h.state().out, vec![Outcome::Saved(Some("t2".into()))]);
}

#[test]
fn read_only_pictures_cannot_be_saved_and_say_why() {
    let mut h = harness(reply(false, &[]));
    let c = egui::Context::default();
    let store = h.state().store.clone();
    h.state_mut().ed.test_run(&c, &store, "slider", &json!({"key": "contrast", "value": 10})).unwrap();
    h.run();
    assert!(!h.state().ed.writable);
    h.get_by_label_contains("can't be changed");
    h.state_mut().ed.test_run(&c, &store, "save", &json!({})).unwrap();
    h.run();
    assert!(h.state().fake.calls.borrow().iter().all(|c| c.0 != Method::Put), "never sent");
    // No server support at all: the same, with its own reason.
    let h = harness(Ok((404, Vec::new())));
    assert!(!h.state().ed.writable && h.state().ed.why_not.as_deref().unwrap_or("").contains("can't keep"));
}

#[test]
fn in_photo_modes_dark_look_the_editor_paints_no_light_area() {
    let was = crate::theme::photo_dark();
    crate::theme::set_photo_dark(true);
    let c = super::paint::snapshot();
    crate::theme::set_photo_dark(was);
    assert_eq!(c["dark"], true);
    for k in ["page", "bars", "stage", "panel"] {
        let h = c[k].as_str().unwrap();
        let v = u32::from_str_radix(&h[1..], 16).unwrap();
        let brightest = [v >> 16, (v >> 8) & 0xFF, v & 0xFF].into_iter().max().unwrap();
        assert!(brightest < 0x40, "{k} is {h}: too light for the dark editor");
    }
    assert_eq!(c["stage"], "#0A0B0D", "the mockup's stage");
    assert_eq!(c["accent"], "#8AB4F8", "the mockup's accent");
}

#[test]
fn save_a_copy_sends_the_edits_and_never_saves_the_original() {
    let mut h = harness(reply(true, &[]));
    let c = egui::Context::default();
    let store = h.state().store.clone();
    h.state_mut().ed.test_run(&c, &store, "slider", &json!({"key": "contrast", "value": 30})).unwrap();
    h.state_mut().ed.test_run(&c, &store, "copy", &json!({})).unwrap();
    h.run();
    let calls = h.state().fake.calls.borrow().clone();
    assert!(calls.iter().all(|c| c.0 != Method::Put), "the original's edits are not saved");
    let post = calls.iter().find(|c| c.0 == Method::Post).expect("export asked");
    assert_eq!(post.1, "api/photos/export/p1");
    let body = post.3.clone().unwrap();
    assert_eq!(body["edits"]["contrast"], json!(h.state().ed.edits.contrast), "{body}");
    assert_eq!(body["edits"]["exposure"], 0.5);
}

#[test]
fn open_link_after_a_copy_closes_and_hands_over_the_copy() {
    let mut h = harness(reply(true, &[]));
    {
        let ed = &mut h.state_mut().ed;
        ed.message = Some("Saved a copy as \u{201C}x.jpg\u{201D}".into());
        ed.copy_id = Some("c9".into());
    }
    h.run();
    assert_eq!(h.state().ed.test_state()["openCopyLink"], true);
    h.get_by_label("Open").click();
    h.run();
    assert_eq!(h.state().ed.open_copy.as_deref(), Some("c9"));
    assert_eq!(h.state().out, vec![Outcome::Closed]);
}

#[test]
fn the_location_box_is_ticked_by_default() {
    let mut h = harness(reply(true, &[]));
    assert!(h.state().ed.strip_location, "ticked by default");
    h.state_mut().ed.ask_copy();
    assert_eq!(h.state().ed.test_state()["stripLocation"], true);
}

#[test]
fn after_save_a_copy_the_original_is_clean_until_edited_again() {
    let mut h = harness(reply(true, &[]));
    let c = egui::Context::default();
    let store = h.state().store.clone();
    h.run(); // the saved edits arrive first
    h.state_mut().ed.rotate();
    assert!(h.state().ed.dirty(), "rotated, not yet copied");
    h.state_mut().ed.copy(&c, &store);
    let ed = &mut h.state_mut().ed;
    ed.logic(&c, &store); // takes the server's answer, as the next frame would
    assert!(ed.message.as_deref().unwrap_or("").contains("Saved a copy"));
    assert!(!ed.dirty(), "the copy has the rotation; the original is unchanged");
    assert!(ed.unsaved(), "Save would still write it to the original");
    ed.cancel();
    assert!(ed.ask.is_none() && matches!(ed.outcome, Some(Outcome::Closed)), "leaving asks nothing");
    // Another change after the copy is a change again.
    ed.outcome = None;
    ed.rotate();
    assert!(ed.dirty());
    ed.cancel();
    assert_eq!(ed.ask, Some(Ask::Discard));
}

#[test]
fn a_failed_copy_leaves_the_edits_dirty() {
    let mut h = harness(reply(true, &[]));
    let c = egui::Context::default();
    let store = h.state().store.clone();
    h.state_mut().ed.rotate();
    h.state_mut().ed.copy(&c, &store);
    // The fake answers 200 to every POST, so make the failure by hand.
    h.state_mut().ed.copied = None;
    assert!(h.state().ed.dirty());
}

#[test]
fn darktable_edits_are_mentioned_once_before_the_first_save() {
    let mut h = harness(reply(true, &["darktable"]));
    let c = egui::Context::default();
    let store = h.state().store.clone();
    h.state().fake.put.borrow_mut().push(Ok((200, br#"{"etag":"e2","thumb_v":"t2"}"#.to_vec())));
    h.state_mut().ed.test_run(&c, &store, "slider", &json!({"key": "contrast", "value": 10})).unwrap();
    h.state_mut().ed.test_run(&c, &store, "save", &json!({})).unwrap();
    h.run();
    assert_eq!(h.state().ed.ask, Some(Ask::Foreign));
    h.get_by_label_contains("darktable");
    h.get_by_label("Save anyway").click();
    h.run();
    h.run();
    assert_eq!(h.state().out, vec![Outcome::Saved(Some("t2".into()))]);
}

#[test]
fn tabs_and_the_crop_tools() {
    let mut h = harness(reply(true, &[]));
    h.get_by_label("Filters").click();
    h.run();
    assert_eq!(h.state().ed.tab, Tool::Filters);
    assert_eq!(h.state().ed.filter_tex.len(), 6);
    h.get_by_label("Sepia").click();
    h.run();
    assert_eq!(h.state().ed.edits.filter.map(|f| f.name), Some(FilterName::Sepia));
    h.get_by_label("Crop").click();
    h.run();
    h.get_by_label("Square").click();
    h.run();
    let c = h.state().ed.edits.crop;
    // 64 × 48: a square is 0.75 of the width, all of the height, in the middle.
    assert!((c.r - c.l - 0.75).abs() < 1e-4 && (c.b - c.t - 1.0).abs() < 1e-4 && (c.l - 0.125).abs() < 1e-4, "{c:?}");
    h.get_by_label("Rotate left (R)").click();
    h.run();
    assert_eq!(h.state().ed.edits.rot90, 3, "a quarter to the left");
    h.get_by_label("Flip (H)").click();
    h.run();
    assert!(h.state().ed.edits.flip_h);
    h.get_by_label("More").click();
    h.run();
    h.get_by_label("Reset all edits").click();
    h.run();
    assert!(h.state().ed.edits.is_identity());
    let renders = h.state().ed.renders;
    h.run();
    h.run();
    assert_eq!(h.state().ed.renders, renders, "nothing rendered again when nothing changed");
}

#[test]
fn the_rail_tools_have_icons_and_keys_and_compare_toggles() {
    let mut h = harness(reply(true, &[]));
    for (key, tab) in
        [(Key::C, Tool::Crop), (Key::F, Tool::Filters), (Key::A, Tool::Light), (Key::Q, Tool::Quick), (Key::O, Tool::Colour), (Key::L, Tool::Light)]
    {
        h.key_press(key);
        h.run();
        assert_eq!(h.state().ed.tab, tab, "{key:?}");
    }
    assert!(["auto_awesome", "crop", "light_mode", "palette", "photo_filter"].iter().all(|n| crate::icons::has(n)));
    // The rail: one item per tool (Detail since card 98 slice 2).
    let labels: Vec<String> =
        h.state().ed.test_state()["rail"].as_array().unwrap().iter().map(|t| t["label"].as_str().unwrap().to_string()).collect();
    assert_eq!(labels, ["Quick fix", "Crop", "Light", "Colour", "Detail", "Filters"]);
    h.get_by_label("Quick fix").click();
    h.run();
    assert_eq!(h.state().ed.tab, Tool::Quick, "a click on the rail opens the tool");
    // One click on Compare keeps the original on screen; the next click goes back.
    h.get_by_label("Compare").click();
    h.run();
    h.run();
    assert!(h.state().ed.compare_on && h.state().ed.comparing, "clicked on");
    h.get_by_label("Compare").click();
    h.run();
    h.run();
    assert!(!h.state().ed.comparing, "clicked off");
}

#[test]
fn crop_mode_ratios_wide_tall_reset_keys_and_ruler() {
    let mut h = harness(reply(true, &[]));
    h.get_by_label("Crop").click();
    h.run();
    // The ratio list is one row each, with Wide / Tall that turns 4:3 on its side.
    assert_eq!(h.state().ed.test_state()["crop"]["ratios"].as_array().map(Vec::len), Some(7));
    h.get_by_label("4:3").click();
    h.run();
    let ratio = |h: &Harness<'_, St>| {
        let c = h.state().ed.edits.crop;
        let (w, hh) = h.state().ed.src.as_ref().map_or((64, 48), |s| s.dimensions());
        ((c.r - c.l) * w as f32) / ((c.b - c.t) * hh as f32)
    };
    assert!((ratio(&h) - 4.0 / 3.0).abs() < 1e-3, "wide 4:3: {}", ratio(&h));
    h.get_by_label("Tall").click();
    h.run();
    assert!((ratio(&h) - 3.0 / 4.0).abs() < 1e-3, "tall 4:3: {}", ratio(&h));
    h.get_by_label("Wide").click();
    h.run();
    assert!((ratio(&h) - 4.0 / 3.0).abs() < 1e-3);
    // Arrow keys nudge the box; Shift = five times as far; it stays inside the picture.
    h.get_by_label("Tall").click();
    h.run();
    let l0 = h.state().ed.edits.crop.l;
    h.key_press(Key::ArrowRight);
    h.run();
    let l1 = h.state().ed.edits.crop.l;
    assert!((l1 - l0 - NUDGE).abs() < 1e-5, "{l0} -> {l1}");
    h.key_press_modifiers(Modifiers::SHIFT, Key::ArrowRight);
    h.run();
    let l2 = h.state().ed.edits.crop.l;
    assert!((l2 - l1 - 5.0 * NUDGE).abs() < 1e-5, "{l1} -> {l2}");
    for _ in 0..40 {
        h.key_press_modifiers(Modifiers::SHIFT, Key::ArrowRight);
        h.run();
    }
    assert!((h.state().ed.edits.crop.r - 1.0).abs() < 1e-5, "stopped at the edge");
    // R turns left, H flips.
    h.key_press(Key::R);
    h.run();
    assert_eq!(h.state().ed.edits.rot90, 3);
    h.key_press(Key::H);
    h.run();
    assert!(h.state().ed.edits.flip_h);
    // Reset crop: the full picture, and nothing else.
    h.state_mut().ed.edits.angle = 3.0;
    h.state_mut().ed.edits.contrast = 20;
    let before = h.state().ed.edits.clone();
    assert!(!before.crop.is_full());
    h.get_by_label("Reset crop").click();
    h.run();
    let after = h.state().ed.edits.clone();
    assert!(after.crop.is_full());
    // Reset crop is the Crop tool's named Reset: it puts back every Crop change (box, straighten, turn, flip), and nothing else.
    assert_eq!((after.rot90 % 4, after.flip_h, after.angle, after.contrast), (0, false, 0.0, before.contrast));
    // The ruler is a slider named Straighten; its end stops are +-45.
    h.get_by_label("Straighten").click();
    h.run();
    let (a0, l0) = (h.state().ed.edits.angle, h.state().ed.edits.crop.l);
    h.key_press(Key::ArrowRight);
    h.run();
    assert!((h.state().ed.edits.angle - (a0.round() + 1.0)).abs() < 1e-4, "ruler Right = +1 degree");
    assert_eq!(h.state().ed.edits.crop.l, l0, "and the box does not move");
    h.key_press(Key::ArrowLeft);
    h.run();
    let back = h.state().ed.edits.angle;
    assert!((back - a0.round()).abs() < 1e-4, "ruler Left = -1 degree: {back} from {a0}");
}

#[test]
fn straightening_turns_the_preview_and_the_box_stays_inside() {
    let mut h = harness(reply(true, &[]));
    h.get_by_label("Crop").click();
    h.run();
    let flat = h.state().ed.preview.as_ref().map(|t| t.size()).unwrap();
    h.state_mut().ed.edits.angle = -27.0;
    h.run();
    h.run();
    let st = h.state();
    assert_eq!(st.ed.shown.as_ref().map(|(e, _)| e.angle), Some(0.0), "the Crop preview is not straightened by the renderer");
    let tilted = st.ed.preview.as_ref().map(|t| t.size()).unwrap();
    // Card 105: while straightening the whole picture shows (turned on the stage), not the
    // auto-cropped result; the frame the crop box lives in is the smaller straightened one.
    assert_eq!(tilted, flat, "the Crop preview is the whole picture, not the auto-crop");
    let frame = st.ed.hits[2].unwrap();
    let mut g = super::flat(&st.ed.edits);
    g.angle = -27.0;
    let (sw, sh) = output_size(flat[0] as u32, flat[1] as u32, &g);
    let want = sw as f32 / sh as f32;
    assert!((frame.width() / frame.height() - want).abs() < 0.05, "the box frame is the straightened part: {frame:?} vs {want}");
    let c = st.ed.edits.crop;
    assert!(c.l >= 0.0 && c.t >= 0.0 && c.r <= 1.0 && c.b <= 1.0, "box inside the straightened picture");
}

#[test]
fn ruler_maths_nudge_and_reset_crop_in_code() {
    let mut e = Editor::empty("x", "x.jpg");
    e.edits.crop = Crop { l: 0.1, t: 0.1, r: 0.5, b: 0.5 };
    e.nudge(-0.5, 0.0);
    assert_eq!((e.edits.crop.l, e.edits.crop.r), (0.0, 0.4), "size kept, stops at the edge");
    e.edits.aspect = Some(Aspect::Square);
    e.set_tall(true);
    assert!(!e.can_turn(), "a square has no other way round");
    e.reset_crop();
    assert!(e.edits.crop.is_full());
}

#[test]
fn crop_maths() {
    let full = Crop::default();
    let sq = fit_aspect(full, 1.0, 2.0);
    assert!((sq.r - sq.l - 0.5).abs() < 1e-6 && (sq.b - sq.t - 1.0).abs() < 1e-6);
    let moved = drag_crop(sq, Grab::Move, 0.9, 0.0, Some(1.0), 2.0);
    assert!((moved.r - 1.0).abs() < 1e-6, "stays inside");
    let smaller = drag_crop(sq, Grab::Edges(false, false, true, false), -0.1, 0.0, Some(1.0), 2.0);
    assert!(((smaller.r - smaller.l) * 2.0 - (smaller.b - smaller.t)).abs() < 1e-5, "keeps square: {smaller:?}");
    let free = drag_crop(full, Grab::Edges(true, true, false, false), 0.2, 0.3, None, 2.0);
    assert_eq!((free.l, free.t, free.r, free.b), (0.2, 0.3, 1.0, 1.0));
    let tiny = drag_crop(full, Grab::Edges(true, false, false, false), 2.0, 0.0, None, 1.0);
    assert!(tiny.r - tiny.l >= MIN_CROP - 1e-6);
}

#[test]
fn the_top_bar_and_the_panel_head_hold_every_action_with_its_keys() {
    let mut h = harness(reply(true, &[]));
    // The copy question's Size drop-down draws "\u{25BE}", which the app's own fonts have but the
    // test harness's default fonts don't.
    h.ctx.set_missing_glyph_policy(egui::MissingGlyphPolicy::Tofu);
    let c = egui::Context::default();
    let store = h.state().store.clone();
    // One way out, no bottom bar: no Cancel, no "Save a copy…" button.
    assert!(h.query_by_label("Cancel").is_none() && h.query_by_label("Save a copy…").is_none());
    for l in ["Close (Esc)", "Undo (Ctrl+Z)", "Redo (Ctrl+Shift+Z)", "Compare", "Save copy", "Save"] {
        h.get_by_label(l);
    }
    assert!(h.query_by_label_contains("Unsaved").is_none(), "nothing changed yet");
    assert_eq!(h.state().ed.test_state()["bar"]["unsavedDot"], false);
    // Saving sits in the top bar (Undo, Redo and Compare: see the panel head's own tests).
    let bar_bottom = h.get_by_label("Close (Esc)").rect().max.y + 16.0;
    for l in ["Save copy", "Save"] {
        assert!(h.get_by_label(l).rect().max.y <= bar_bottom, "{l} is in the top bar");
    }
    // Save is right of Save copy, at the right edge.
    assert!(h.get_by_label("Save").rect().min.x > h.get_by_label("Save copy").rect().max.x);
    h.state_mut().ed.test_run(&c, &store, "slider", &json!({"key": "tint", "value": 10})).unwrap();
    h.run();
    h.get_by_label_contains("Unsaved");
    h.get_by_label("Undo (Ctrl+Z)").click();
    h.run();
    assert_eq!(h.state().ed.edits.tint, 0, "the panel's Undo");
    h.get_by_label("Redo (Ctrl+Shift+Z)").click();
    h.run();
    assert_eq!(h.state().ed.edits.tint, 10, "the panel's Redo");
    // Ctrl+Shift+S: the copy's options; Esc puts the question away.
    h.key_press_modifiers(Modifiers::COMMAND | Modifiers::SHIFT, Key::S);
    h.run();
    assert_eq!(h.state().ed.ask, Some(Ask::Copy));
    assert!(h.state().fake.calls.borrow().iter().all(|c| c.0 != Method::Put), "Ctrl+Shift+S doesn't save");
    h.key_press(Key::Escape);
    h.run();
    assert_eq!(h.state().ed.ask, None);
    // Esc with edits asks first.
    h.key_press(Key::Escape);
    h.run();
    assert_eq!(h.state().ed.ask, Some(Ask::Discard));
    h.get_by_label("Keep editing").click();
    h.run();
    // A result shows in the strip under the bar, and can be put away.
    h.state_mut().ed.message = Some("Saved a copy as \u{201C}x.jpg\u{201D}".into());
    h.run();
    let strip = h.get_by_label_contains("Saved a copy as").rect();
    assert!(strip.min.y >= bar_bottom - 16.0 && strip.max.y < bar_bottom + 48.0, "just under the bar");
    h.get_by_label("Dismiss").click();
    h.run();
    assert!(h.state().ed.message.is_none());
    // Ctrl+S saves and closes.
    h.state().fake.put.borrow_mut().push(Ok((200, br#"{"etag":"e2","thumb_v":"t2"}"#.to_vec())));
    h.key_press_modifiers(Modifiers::COMMAND, Key::S);
    h.run();
    h.run();
    assert!(h.state().fake.calls.borrow().iter().any(|c| c.0 == Method::Put), "Ctrl+S saves");
    assert_eq!(h.state().out, vec![Outcome::Saved(Some("t2".into()))]);
}

#[test]
fn esc_without_edits_closes_at_once() {
    let mut h = harness(reply(true, &[]));
    h.key_press(Key::Escape);
    h.run();
    assert_eq!(h.state().ed.ask, None);
    assert_eq!(h.state().out, vec![Outcome::Closed]);
}

#[test]
fn pick_from_photo_finds_the_sky_switches_off_and_a_band_reset_can_be_undone() {
    let mut h = harness(reply(true, &[]));
    let (w, hgt) = (64usize, 48usize);
    // Top half sky blue, bottom half a skin tone.
    let px: Vec<u8> = (0..w * hgt).flat_map(|i| if i / w < hgt / 2 { [90, 150, 230] } else { [224, 172, 140] }).collect();
    let ed = &mut h.state_mut().ed;
    ed.set_source(&egui::ColorImage::from_rgb([w, hgt], &px));
    ed.picking = true;
    assert_eq!(ed.pick_at(0.5, 0.2), Some(5), "the sky picks Blue");
    assert!(!ed.picking, "one pick switches picking off");
    assert_eq!(ed.test_state()["mixBand"], "blue");
    assert_eq!(ed.pick_at(0.5, 0.8).map(|i| starbase_photo_edit::BANDS[i].key), Some("orange"), "skin picks Orange");
    ed.mix_band = 5;
    ed.edits.mix.0[5].hue = 40;
    ed.settle(false);
    let before = ed.undo.len();
    ed.reset_band(5);
    assert!(ed.edits.mix.0[5].is_zero());
    assert_eq!(ed.undo.len(), before + 1, "the reset is one undo step");
    assert!(ed.message.as_deref().unwrap_or("").contains("Blue"));
    ed.do_undo();
    assert_eq!(ed.edits.mix.0[5].hue, 40, "Undo brings the blue change back");
    // Resetting an untouched band does nothing.
    let n = ed.undo.len();
    ed.reset_band(0);
    assert_eq!(ed.undo.len(), n);
}

#[test]
fn detail_reset_puts_back_only_detail_and_undoes() {
    let mut h = harness(reply(true, &[]));
    let c = egui::Context::default();
    let store = h.state().store.clone();
    for (k, v) in [("sharpen", 40), ("grain", 10), ("contrast", 20)] {
        h.state_mut().ed.test_run(&c, &store, "slider", &json!({"key": k, "value": v})).unwrap();
    }
    h.key_press(Key::D);
    h.run();
    assert_eq!(h.state().ed.tab, Tool::Detail);
    let snap = h.state().ed.test_state();
    let changes: Vec<&str> = snap["rail"][4]["changes"].as_array().unwrap().iter().filter_map(serde_json::Value::as_str).collect();
    assert!(changes.len() >= 2, "the Detail dot lists its changes: {changes:?}");
    h.get_by_label("Reset Detail").click();
    h.run();
    let e = &h.state().ed.edits;
    assert_eq!((e.sharpen, e.grain, e.contrast), (0, 0, 20), "Detail is back, Light untouched");
    h.get_by_label("Undo").click();
    h.run();
    assert_eq!((h.state().ed.edits.sharpen, h.state().ed.edits.grain), (40, 10), "Undo in the strip");
}

#[test]
fn the_zoom_switch_and_header_sizes() {
    let mut h = harness(reply(true, &[]));
    h.state().fake.hold_raw.set(true);
    h.run();
    assert_eq!(h.state().ed.test_state()["zoom"], "fit");
    h.get_by_label("100 %").click();
    h.step();
    assert_eq!(h.state().ed.test_state()["zoom"], "100", "the switch picks 100 %");
    let raw_calls = |h: &Harness<'static, St>| h.state().fake.calls.borrow().iter().filter(|c| c.1 == "api/files/p1/raw").count();
    h.run();
    assert_eq!(raw_calls(&h), 2, "100 % asks for the full-size picture");
    // The full-size picture arrives, decoded, the way the decoder hands it over.
    let ctx = h.ctx.clone();
    Editor::push(&h.state().ed.inbox, &ctx, Got::Full(Some(egui::ColorImage::new([200, 150], vec![Color32::GRAY; 200 * 150]))));
    h.run();
    let snap = h.state().ed.test_state();
    assert_eq!((snap["zoom"].as_str(), snap["fullLoaded"].as_bool()), (Some("100"), Some(true)), "shown at 100 %: {snap}");
    h.get_by_label("Fit").click();
    h.step();
    assert_eq!(h.state().ed.test_state()["zoom"], "fit", "and Fit goes back");
    h.get_by_label("100 %").click();
    h.run();
    assert_eq!((h.state().ed.test_state()["zoom"].as_str(), raw_calls(&h)), (Some("100"), 2), "back at 100 % with no second fetch");
    // No full-size picture (the server says 404): the editor says so and goes back to Fit.
    let mut h = harness(reply(true, &[]));
    h.get_by_label("100 %").click();
    h.run();
    assert_eq!(h.state().ed.test_state()["zoom"], "fit", "no full-size picture: back to Fit");
    assert!(h.state().ed.error.as_deref().is_some_and(|e| e.contains("full-size")), "and says why");
    // The real size from a file header: PNG and a baseline JPEG.
    let mut png = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".to_vec();
    png.extend(3000u32.to_be_bytes());
    png.extend(2000u32.to_be_bytes());
    png.extend([8, 6, 0, 0, 0]);
    assert_eq!(super::zoom::header_dims(&png), Some((3000, 2000)));
    let jpg = [0xFF, 0xD8, 0xFF, 0xE0, 0, 4, 0, 0, 0xFF, 0xC0, 0, 17, 8, 0x0F, 0xA0, 0x17, 0x70, 3, 0, 0, 0];
    assert_eq!(super::zoom::header_dims(&jpg), Some((6000, 4000)));
    assert_eq!(super::zoom::header_dims(b"GIF89a"), None);
}

/// Undo, Redo and Compare as they lie on the screen.
fn head(h: &Harness<'static, St>) -> [Rect; 3] {
    ["Undo (Ctrl+Z)", "Redo (Ctrl+Shift+Z)", "Compare"].map(|l| h.get_by_label(l).rect())
}

/// Where the panel is drawn: right of the picture, left of the tool rail, under the top bar.
fn panel_rect(h: &Harness<'static, St>) -> Rect {
    let screen = h.ctx.content_rect();
    let rail = starbase_design::ui::tool_rail_width(screen.width());
    let w = starbase_design::ui::side_width(&h.ctx, PANEL_ID, screen.width() - rail);
    Rect::from_min_max(pos2(screen.right() - rail - w, screen.top() + TOP), pos2(screen.right() - rail, screen.bottom()))
}

#[test]
fn undo_redo_and_compare_are_the_panels_first_row_for_every_tool_and_work_there() {
    let mut h = harness(reply(true, &[]));
    let c = egui::Context::default();
    let store = h.state().store.clone();
    let panel = panel_rect(&h);
    let at = head(&h);
    for tool in Tool::ALL {
        h.state_mut().ed.tab = tool;
        h.run();
        for (r, l) in head(&h).iter().zip(["Undo", "Redo", "Compare"]) {
            assert!(panel.contains_rect(*r), "{l} is inside the panel ({tool:?}): {r:?} in {panel:?}");
            assert!((r.center().y - at[0].center().y).abs() < 0.5, "{l} is on the one row");
            assert_eq!(r.height(), house::BUTTON_HEIGHT, "{l} is as high as the panel's other rows");
        }
        assert_eq!(head(&h), at, "the row doesn't move with the tool ({tool:?})");
        // Above the open tool: its Reset is on the title row.
        assert!(h.get_by_label(tool.reset_label()).rect().top() >= at[0].bottom() + house::S, "above the tool's title ({tool:?})");
        assert!(at[2].left() > at[1].right() && at[1].left() >= at[0].right(), "Undo, Redo, Compare from left to right");
    }
    // 100 %: the panel stays, and so does the row.
    h.state_mut().ed.tab = Tool::Light;
    h.state().fake.hold_raw.set(true);
    h.get_by_label("100 %").click();
    h.run();
    assert_eq!((h.state().ed.test_state()["zoom"].as_str(), head(&h)), (Some("100"), at), "there at 100 % too");
    h.get_by_label("Fit").click();
    h.run();
    // Greyed with nothing to undo; then a click on each does its work.
    assert!(h.get_by_label("Undo (Ctrl+Z)").accesskit_node().is_disabled() && h.get_by_label("Redo (Ctrl+Shift+Z)").accesskit_node().is_disabled());
    h.state_mut().ed.test_run(&c, &store, "slider", &json!({"key": "tint", "value": 10})).unwrap();
    h.run();
    h.get_by_label("Undo (Ctrl+Z)").click();
    h.run();
    assert_eq!(h.state().ed.edits.tint, 0, "Undo");
    h.get_by_label("Redo (Ctrl+Shift+Z)").click();
    h.run();
    assert_eq!(h.state().ed.edits.tint, 10, "Redo");
    // Holding Compare shows the original only while held.
    press(&mut h, at[2].center(), true);
    h.run();
    assert!(h.state().ed.comparing, "held");
    // Longer than a click, so letting go is not one.
    for _ in 0..90 {
        h.step();
    }
    press(&mut h, at[2].center(), false);
    h.run();
    assert!(!h.state().ed.comparing && !h.state().ed.compare_on, "let go");
}

#[test]
fn the_panel_head_lines_up_with_the_title_row_and_the_controls() {
    use egui::accesskit::Role;
    for width in [960.0, 1280.0, 1920.0] {
        let mut h = harness(reply(true, &[]));
        h.set_size(vec2(width, 800.0));
        h.state_mut().ed.tab = Tool::Light;
        h.run();
        let slider = h.get_by_role_and_label(Role::Slider, "Contrast").rect();
        let [undo, _, compare] = head(&h);
        let reset = h.get_by_label("Reset Light").rect();
        // The icon and the word stand on those edges; the button's shape reaches out by its padding.
        // The arrow is drawn a little inside its icon, so its button stands that much further out.
        assert!((undo.left() + house::S + 2.0 - slider.left()).abs() < 0.5, "left edge at {width}: {undo:?} over {slider:?}");
        assert!((compare.right() - house::S - reset.right()).abs() < 1.0, "right edge at {width}: {compare:?} over {reset:?}");
        // The same room above the row, under it (to the line) and at its right end.
        let panel = panel_rect(&h);
        // The head reaches from the panel's top to its line, so its middle says where the line is.
        let line = 2.0 * house::targets(&h.ctx)["photo_edit:head"][1].as_f64().unwrap() as f32 - panel.top();
        for (room, side) in [(undo.top() - panel.top(), "above"), (line - undo.bottom(), "under"), (panel.right() - compare.right(), "right")] {
            assert!((room - house::S).abs() < 1.0, "room {side} at {width}: {room}");
        }
        assert!(reset.top() >= line + house::S - 0.5, "the title row starts under the line: {reset:?}");
    }
}

#[test]
fn the_panel_head_stays_when_the_panel_scrolls() {
    use egui::accesskit::Role;
    let mut h = harness(reply(true, &[]));
    h.set_size(vec2(1280.0, 420.0));
    h.state_mut().ed.tab = Tool::Light;
    h.run();
    assert!(h.state().ed.panel_overflow > 50.0, "this window makes Light scroll: {}", h.state().ed.panel_overflow);
    let before = (head(&h), h.get_by_role_and_label(Role::Slider, "Contrast").rect());
    h.event(egui::Event::PointerMoved(before.1.center()));
    h.event(egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: vec2(0.0, -200.0),
        phase: egui::TouchPhase::Move,
        source: egui::MouseWheelSource::Unknown,
        modifiers: Modifiers::NONE,
    });
    h.run_steps(30); // the wheel glides to its end
    assert!(h.get_by_role_and_label(Role::Slider, "Contrast").rect().top() < before.1.top() - 20.0, "the sliders scrolled");
    assert_eq!(head(&h), before.0, "the row stayed");
    h.get_by_label("Compare").click();
    h.run();
    assert!(h.state().ed.compare_on, "and still works");
}

#[test]
fn the_top_bar_has_no_undo_redo_or_compare() {
    let h = harness(reply(true, &[]));
    for l in ["Undo (Ctrl+Z)", "Redo (Ctrl+Shift+Z)", "Compare"] {
        let all: Vec<Rect> = h.get_all_by_label(l).map(|n| n.rect()).collect();
        assert_eq!(all.len(), 1, "one {l}");
        assert!(all[0].top() >= TOP, "{l} is under the top bar: {:?}", all[0]);
    }
}

/// A named control as it lies on the screen (the names the browser checks use).
fn target(h: &Harness<'static, St>, name: &str) -> Rect {
    let (at, size) = (house::targets(&h.ctx), house::target_sizes(&h.ctx));
    let pair = |v: &Json| {
        let v = v.get(name).unwrap_or_else(|| panic!("{name} was not drawn"));
        vec2(v[0].as_f64().unwrap() as f32, v[1].as_f64().unwrap() as f32)
    };
    Rect::from_center_size(pair(&at).to_pos2(), pair(&size))
}

#[test]
fn every_tool_has_one_right_edge_and_the_scroll_bar_lies_outside_it() {
    // What reaches across the panel in each tool.
    let across: [(Tool, &[&str]); 5] = [
        (Tool::Crop, &["tall", "ratio:free"]),
        (Tool::Light, &["histogram", "light_mode:curve", "slider:contrast"]),
        (Tool::Colour, &["slider:saturation", "mix_pick", "mix_reset", "mix_slider:hue"]),
        (Tool::Detail, &["detail_note", "slider:sharpen", "slider:sharpen_radius"]),
        (Tool::Filters, &[]),
    ];
    for width in [960.0, 1280.0, 1920.0] {
        let mut h = harness(reply(true, &[]));
        // The app's own scroll bars (the harness starts with egui's thin ones).
        house::install(&h.ctx);
        h.state_mut().ed.edits.contrast = 30;
        for (tool, names) in across {
            h.state_mut().ed.tab = tool;
            let mut seen: Vec<Vec<Rect>> = Vec::new();
            for height in [900.0, 330.0] {
                h.set_size(vec2(width, height));
                h.run();
                assert_eq!(h.state().ed.panel_overflow > 0.0, height < 400.0, "{tool:?} scrolls only in the low window ({height})");
                let edge = head(&h)[2].right() - house::S;
                assert!((h.get_by_label(tool.reset_label()).rect().right() - edge).abs() < 0.6, "{tool:?}: Reset ends under Compare");
                let mut rects: Vec<Rect> = names.iter().map(|n| target(&h, &format!("photo_edit:{n}"))).collect();
                match tool {
                    Tool::Light => rects.push(h.get_by_label("+30").rect()),
                    Tool::Filters => rects.push(h.get_by_label("Warm").rect()),
                    _ => {}
                }
                for (i, r) in rects.iter().enumerate() {
                    assert!((r.right() - edge).abs() < 1.0, "{tool:?} at {width}x{height}, item {i}: ends at {} not at {edge}", r.right());
                }
                // The bar takes its room right of what scrolls, and that reaches the edge with or without it.
                let scrolls = target(&h, "photo_edit:scroll");
                assert!(scrolls.right() >= edge, "{tool:?} at {width}x{height}: the bar lies over the content: {scrolls:?}, edge {edge}");
                assert!(scrolls.right() < panel_rect(&h).right() || height > 400.0, "{tool:?}: the bar is there in the low window");
                seen.push(rects);
            }
            for (a, b) in seen[0].iter().zip(&seen[1]) {
                assert_eq!((a.left(), a.right()), (b.left(), b.right()), "{tool:?} at {width}: nothing moves sideways when the bar comes");
            }
        }
        // Quick fix has only centred buttons: their middle is the panel's.
        h.set_size(vec2(width, 900.0));
        h.state_mut().ed.tab = Tool::Quick;
        h.run();
        assert!((target(&h, "photo_edit:auto").center().x - panel_rect(&h).center().x).abs() < 1.0, "Auto fix is in the panel's middle");
    }
}

#[test]
fn a_long_picture_name_is_cut_before_the_buttons_and_its_tip_has_all_of_it() {
    let long = format!("{}.jpg", "A very long picture name ".repeat(12));
    for (width, writable) in [(960.0, true), (1280.0, true), (1920.0, true), (1280.0, false)] {
        let mut h = harness(reply(writable, &[]));
        h.set_size(vec2(width, 800.0));
        let short = target(&h, "photo_edit:title");
        h.state_mut().ed.name = long.clone();
        h.state_mut().ed.edits.contrast = 30;
        h.run();
        let name = target(&h, "photo_edit:title");
        assert_eq!(name.left(), short.left(), "it starts where a short one does");
        let next = if writable { target(&h, "photo_edit:unsaved") } else { h.get_by_label_contains("can't be changed").rect() };
        assert!(name.right() + house::M <= next.left(), "{width}, writable {writable}: {name:?} ends before {next:?}");
        assert!(next.right() <= target(&h, "photo_edit:copy").left(), "and that before Save copy");
        assert!(name.width() > 80.0, "some of the name stays: {name:?}");
        assert_eq!(h.get_all_by_label(&long).count(), 1, "no tip yet");
        h.event(egui::Event::PointerMoved(name.center()));
        h.run_steps(60);
        assert_eq!(h.get_all_by_label(&long).count(), 2, "the tip has the full name");
    }
}

/// Card 578: what went wrong in the editor can be marked and copied; no other key gets past the editor.
#[test]
fn s578_the_editors_error_can_be_copied() {
    use crate::home::pointer_tests::{mark, press_copy};
    const WORDS: &str = "The server said 500";
    let mut h = harness(reply(true, &[]));
    h.state_mut().ed.error = Some(WORDS.into());
    h.run_steps(3);
    assert_eq!(press_copy(&mut h, egui::Key::C), None);
    mark(&mut h, WORDS);
    assert_eq!(press_copy(&mut h, egui::Key::C).as_deref(), Some(WORDS));
}
