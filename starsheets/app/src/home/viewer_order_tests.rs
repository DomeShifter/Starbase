//! Card 561: Delete, F or R straight before or after an arrow acts on the picture that was open at
//! that moment, also when both keys arrive in one drawn frame or the list changes underneath.
use super::super::photos::{Out, Pic};
use super::*;
use crate::store::{Done, Method, Store};
use std::cell::RefCell;
use std::rc::Rc;

/// Answers nothing; keeps which pictures it was asked to turn.
#[derive(Default)]
struct Rec {
    turned: RefCell<Vec<String>>,
}

impl Store for Rec {
    fn call(&self, ctx: &egui::Context, m: Method, url: &str, body: Option<Vec<u8>>, done: Done) {
        self.call_if(ctx, m, url, body, None, done);
    }
    fn call_if(&self, _: &egui::Context, _: Method, url: &str, _: Option<Vec<u8>>, _: Option<String>, _: Done) {
        if let Some(rest) = url.strip_prefix("api/photos/rotate/") {
            self.turned.borrow_mut().push(rest.split(['/', '?']).next().unwrap_or_default().to_string());
        }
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

fn pic(id: &str) -> Pic {
    Pic { id: id.into(), name: format!("{id}.jpg"), media: "image/jpeg".into(), width: 300, height: 200, ..Default::default() }
}

struct T {
    h: egui_kittest::Harness<'static, (PhotoMode, Backend)>,
    rec: Rc<Rec>,
}

/// `n` pictures p0, p1, .. with number `at` open.
fn viewer(n: usize, at: usize) -> T {
    let rec = Rc::new(Rec::default());
    let mut pm = PhotoMode::default();
    pm.on = true;
    pm.pics = (0..n).map(|i| pic(&format!("p{i}"))).collect();
    pm.viewer = Some(Viewer::new(at, n));
    let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(1280.0, 800.0)).with_step_dt(0.05).build_ui_state(
        |u, (pm, store): &mut (PhotoMode, Backend)| {
            ui(pm, &u.ctx().clone(), store);
        },
        (pm, Backend(rec.clone())),
    );
    h.run_steps(3);
    T { h, rec }
}

fn press(key: Key, shift: bool) -> [egui::Event; 2] {
    let modifiers = if shift { Modifiers::SHIFT } else { Modifiers::NONE };
    [true, false].map(|pressed| egui::Event::Key { key, physical_key: None, pressed, repeat: false, modifiers })
}

impl T {
    fn pm(&mut self) -> &mut PhotoMode {
        &mut self.h.state_mut().0
    }
    fn send(&mut self, e: impl IntoIterator<Item = egui::Event>) {
        self.h.input_mut().events.extend(e);
    }
    /// The keys, all in one frame or each in its own.
    fn keys(&mut self, keys: &[Key], one_frame: bool) {
        for k in keys {
            self.send(press(*k, false));
            if !one_frame {
                self.h.step();
            }
        }
        self.h.run_steps(3);
    }
    /// The pointer over `at`, then pressed and let go within the frame that comes next.
    fn click(&mut self, at: egui::Pos2) {
        self.send([true, false].map(|pressed| egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        }));
    }
    fn hover(&mut self, at: egui::Pos2) {
        self.send([egui::Event::PointerMoved(at)]);
        self.h.run_steps(2);
    }
    fn target(&self, name: &str) -> egui::Pos2 {
        let c = &house::targets(&self.h.ctx)[name];
        pos2(c[0].as_f64().expect("the button is drawn") as f32, c[1].as_f64().expect("the button is drawn") as f32)
    }
    /// What was asked for, in order: "bin p1", "star p2"; then the turned ones.
    fn asked(&self) -> Vec<String> {
        let out = self.h.state().0.out.iter().filter_map(|o| match o {
            Out::Delete(ids, _) => Some(format!("bin {}", ids.join("+"))),
            Out::Star(ids) => Some(format!("star {}", ids.join("+"))),
            _ => None,
        });
        out.chain(self.rec.turned.borrow().iter().map(|id| format!("turn {id}"))).collect()
    }
    /// The picture open now; None when the viewer is closed.
    fn open(&self) -> Option<String> {
        let pm = &self.h.state().0;
        pm.viewer.as_ref().and_then(|v| pm.pics.get(v.index())).map(|p| p.id.clone())
    }
}

/// Looking at p`at` of `n`: `keys` ask for `asked` and end on `open`, in one frame and in several.
fn check(n: usize, at: usize, keys: &[Key], asked: &[&str], open: Option<&str>) {
    for one_frame in [false, true] {
        let mut t = viewer(n, at);
        t.keys(keys, one_frame);
        let what = format!("p{at} of {n}, {keys:?}, one frame: {one_frame}");
        assert_eq!(t.asked(), asked, "{what}");
        assert_eq!(t.open().as_deref(), open, "{what}: the picture open afterwards");
    }
}

#[test]
fn card561_delete_then_right_bins_the_picture_looked_at() {
    check(5, 1, &[Key::Delete, Key::ArrowRight], &["bin p1"], Some("p3"));
    check(5, 1, &[Key::Delete, Key::ArrowLeft], &["bin p1"], Some("p0"));
    check(5, 1, &[Key::Delete, Key::End], &["bin p1"], Some("p4"));
}

#[test]
fn card561_right_then_delete_bins_the_next_one() {
    check(5, 1, &[Key::ArrowRight, Key::Delete], &["bin p2"], Some("p3"));
    check(5, 1, &[Key::Home, Key::Delete], &["bin p0"], Some("p1"));
}

#[test]
fn card561_favourite_and_an_arrow() {
    check(5, 1, &[Key::F, Key::ArrowRight], &["star p1"], Some("p2"));
    check(5, 1, &[Key::ArrowRight, Key::F, Key::ArrowLeft, Key::F], &["star p2", "star p1"], Some("p1"));
}

#[test]
fn card561_rotate_and_an_arrow() {
    check(5, 1, &[Key::R, Key::ArrowLeft], &["turn p1"], Some("p0"));
    let mut t = viewer(5, 1);
    t.send(press(Key::R, true));
    t.send(press(Key::ArrowRight, false));
    t.h.run_steps(3);
    assert_eq!((t.asked(), t.open().as_deref()), (vec!["turn p1".to_string()], Some("p2")), "Shift+R");
}

#[test]
fn card561_delete_twice_bins_two_pictures() {
    check(5, 1, &[Key::Delete, Key::Delete], &["bin p1", "bin p2"], Some("p3"));
}

#[test]
fn card561_the_last_and_the_only_picture() {
    check(5, 4, &[Key::Delete, Key::ArrowRight], &["bin p4"], Some("p0"));
    check(5, 4, &[Key::Delete, Key::Delete], &["bin p4", "bin p3"], Some("p2"));
    check(1, 0, &[Key::Delete, Key::ArrowRight], &["bin p0"], None);
    check(1, 0, &[Key::Delete, Key::Delete], &["bin p0"], None);
}

/// Delete held down while the page stands still: one picture goes, as before.
#[test]
fn card561_a_held_delete_bins_one_picture_a_frame() {
    let mut t = viewer(5, 1);
    let [down, up] = press(Key::Delete, false);
    t.send([down.clone(), down.clone(), down, up]);
    t.h.run_steps(3);
    assert_eq!(t.asked(), ["bin p1"]);
}

#[test]
fn card561_keys_around_escape() {
    check(5, 1, &[Key::F, Key::Escape], &["star p1"], None);
    check(5, 1, &[Key::Escape, Key::Delete], &[], None);
}

#[test]
fn card561_edit_then_an_arrow_opens_the_picture_looked_at() {
    let mut t = viewer(5, 1);
    t.keys(&[Key::E, Key::ArrowRight], true);
    let id = t.pm().editor.as_ref().map(|e| e.id.clone());
    assert_eq!(id.as_deref(), Some("p1"));
}

/// A film that comes on in the same frame gets the Space, not the slideshow.
#[test]
fn card561_right_then_space_plays_the_film_that_came() {
    let mut t = viewer(5, 1);
    t.pm().pics[2].media = "video/mp4".into();
    let before = super::super::video::toggles();
    t.send(press(Key::ArrowRight, false));
    t.send(press(Key::Space, false));
    t.h.step();
    assert_eq!(super::super::video::toggles(), before, "its player only comes with this frame");
    t.h.run_steps(3);
    assert_eq!(super::super::video::toggles() - before, 1, "the film is played or paused once");
    let v = t.pm().viewer.as_ref().expect("still open");
    assert!(!v.show && !v.playing, "no slideshow");
}

#[test]
fn card561_a_click_and_a_key_in_one_frame_keep_their_order() {
    // The Bin button, then Right.
    let mut t = viewer(5, 1);
    let bin = t.target("viewer:bin");
    t.hover(bin);
    t.click(bin);
    t.keys(&[Key::ArrowRight], true);
    assert_eq!((t.asked(), t.open().as_deref()), (vec!["bin p1".to_string()], Some("p3")), "Bin button, then Right");
    // Right, then the Bin button.
    let mut t = viewer(5, 1);
    t.hover(bin);
    t.send(press(Key::ArrowRight, false));
    t.click(bin);
    t.h.run_steps(3);
    assert_eq!((t.asked(), t.open().as_deref()), (vec!["bin p2".to_string()], Some("p3")), "Right, then the Bin button");
    // The arrow button at the right side, then F.
    let mut t = viewer(5, 1);
    let next = pos2(1280.0 - 36.0, 400.0);
    t.hover(next);
    t.click(next);
    t.keys(&[Key::F], true);
    assert_eq!((t.asked(), t.open().as_deref()), (vec!["star p2".to_string()], Some("p2")), "the arrow button, then F");
}

/// The slideshow moves on in the very frame F or a click arrives: the picture looked at counts.
#[test]
fn card561_the_slideshow_moving_on_does_not_take_the_action_along() {
    for click in [false, true] {
        let mut t = viewer(5, 1);
        let bin = t.target("viewer:bin");
        t.hover(bin);
        let v = t.pm().viewer.as_mut().expect("open");
        (v.playing, v.show, v.next_at) = (true, true, 0.0);
        if click {
            t.click(bin);
        } else {
            t.send(press(Key::Delete, false));
        }
        t.h.step();
        assert_eq!(t.asked(), ["bin p1"], "click: {click}");
    }
}

#[test]
fn card561_the_list_changes_underneath() {
    type Change = fn(&mut PhotoMode);
    let changes: [(&str, Change); 4] = [
        ("one before it leaves", |pm| drop(pm.pics.remove(0))),
        ("a new one comes in front", |pm| pm.pics.insert(0, pic("new"))),
        ("one leaves, one comes", |pm| {
            pm.pics.remove(0);
            pm.pics.push(pic("new"));
        }),
        ("another order", |pm| pm.pics.reverse()),
    ];
    for (what, change) in changes {
        for click in [false, true] {
            let mut t = viewer(5, 1);
            let bin = t.target("viewer:bin");
            t.hover(bin);
            change(t.pm());
            if click {
                t.click(bin);
            } else {
                t.send(press(Key::Delete, false));
            }
            t.h.run_steps(3);
            assert_eq!(t.asked(), ["bin p1"], "{what}, click: {click}");
        }
    }
}

/// The open picture itself left the list: Delete or a click meant that one, never the one now there.
#[test]
fn card561_the_open_picture_left_the_list() {
    for click in [false, true] {
        let mut t = viewer(5, 1);
        let bin = t.target("viewer:bin");
        t.hover(bin);
        t.pm().pics.remove(1);
        if click {
            t.click(bin);
        } else {
            t.send(press(Key::Delete, false));
        }
        t.h.step();
        assert_eq!(t.asked(), Vec::<String>::new(), "click: {click}");
        // The next one is shown, and from now on the keys are for it.
        t.keys(&[Key::Delete], true);
        assert_eq!(t.asked(), ["bin p2"], "click: {click}");
    }
}
