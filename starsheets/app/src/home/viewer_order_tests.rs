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

/// The pictures whose preview hasn't come yet; all others have one.
type Slow = Rc<RefCell<Vec<String>>>;

struct T {
    h: egui_kittest::Harness<'static, (PhotoMode, Backend)>,
    rec: Rc<Rec>,
    slow: Slow,
}

/// `n` pictures p0, p1, .. with number `at` open.
fn viewer(n: usize, at: usize) -> T {
    slow_viewer(n, at, &[])
}

/// The same; the previews of `slow` haven't come yet.
fn slow_viewer(n: usize, at: usize, slow: &[&str]) -> T {
    let slow: Slow = Rc::new(RefCell::new(slow.iter().map(|s| s.to_string()).collect()));
    let late = slow.clone();
    let rec = Rc::new(Rec::default());
    let mut pm = PhotoMode::default();
    pm.on = true;
    pm.pics = (0..n).map(|i| pic(&format!("p{i}"))).collect();
    pm.viewer = Some(Viewer::new(at, n));
    let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(1280.0, 800.0)).with_step_dt(0.05).build_ui_state(
        move |u, (pm, store): &mut (PhotoMode, Backend)| {
            for p in pm.pics.iter().filter(|p| !late.borrow().contains(&p.id)) {
                let k = (p.id.clone(), SMALL);
                if !pm.tex.has(&k) {
                    let t = u.ctx().load_texture(&p.id, egui::ColorImage::filled([3, 2], Color32::GRAY), Default::default());
                    pm.tex.insert(k, t, 0);
                }
            }
            ui(pm, &u.ctx().clone(), store);
        },
        (pm, Backend(rec.clone())),
    );
    h.run_steps(3);
    T { h, rec, slow }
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
                // The page draws once more by itself before a quick finger is there again (card 570).
                self.h.run_steps(2);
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
    /// The mouse button goes down, or up, over `at`.
    fn button(&mut self, at: egui::Pos2, pressed: bool) {
        self.send([egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Modifiers::NONE }]);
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
            Out::Delete(ids, ..) => Some(format!("bin {}", ids.join("+"))),
            Out::Star(ids, _) => Some(format!("star {}", ids.join("+"))),
            _ => None,
        });
        out.chain(self.rec.turned.borrow().iter().map(|id| format!("turn {id}"))).collect()
    }
    /// What the page does around the viewer: the Undos asked for in the last frames get the numbers 0, 1, ..
    fn undos(&mut self, n: usize) {
        let pm = self.pm();
        let turns: Vec<u64> = pm.out.iter().filter_map(|o| if let Out::ViewerUndo(turn) = o { Some(*turn) } else { None }).collect();
        pm.out.retain(|o| !matches!(o, Out::ViewerUndo(_)));
        assert_eq!(turns.len(), n, "the Undos asked for");
        for (k, turn) in turns.into_iter().enumerate() {
            pm.undo_asked(k as u64, Some(turn));
        }
    }
    /// The server answered Undo number `k`: picture `id` is back.
    fn undone(&mut self, k: u64, id: &str) {
        self.pm().undone(k, &[id.to_string()]);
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
fn card561_delete_twice_in_one_frame_bins_only_the_picture_seen() {
    for (one_frame, asked, open) in [(true, &["bin p1"][..], "p2"), (false, &["bin p1", "bin p2"], "p3")] {
        let mut t = viewer(5, 1);
        t.keys(&[Key::Delete, Key::Delete], one_frame);
        assert_eq!((t.asked(), t.open().as_deref()), (asked.iter().map(|a| a.to_string()).collect(), Some(open)), "one frame: {one_frame}");
    }
}

/// p2 takes p1's place but was never on screen: no key acts on it until an arrow asked for a picture.
#[test]
fn card561_nothing_acts_on_a_picture_never_shown() {
    for key in [Key::F, Key::R, Key::E] {
        let mut t = viewer(5, 1);
        t.keys(&[Key::Delete, key], true);
        assert_eq!((t.asked(), t.open().as_deref()), (vec!["bin p1".to_string()], Some("p2")), "Delete, then {key:?}");
        assert!(t.pm().editor.is_none(), "Delete, then {key:?}: no editor");
    }
    for (step, next) in [(Key::ArrowRight, "p3"), (Key::ArrowLeft, "p0"), (Key::Home, "p0"), (Key::End, "p4")] {
        let mut t = viewer(5, 1);
        t.keys(&[Key::Delete, step, Key::Delete], true);
        assert_eq!(t.asked(), ["bin p1".to_string(), format!("bin {next}")], "Delete, {step:?}, Delete");
    }
}

/// The same for what waits behind a click in the same frame, and for what comes before p2 is drawn.
#[test]
fn card561_nor_a_key_or_click_around_the_bin_button() {
    let mut t = viewer(5, 1);
    let bin = t.target("viewer:bin");
    t.hover(bin);
    t.click(bin);
    t.keys(&[Key::Delete], true);
    assert_eq!((t.asked(), t.open().as_deref()), (vec!["bin p1".to_string()], Some("p2")), "Bin button and Delete in one frame");
    let mut t = viewer(5, 1);
    t.hover(bin);
    t.click(bin);
    t.h.step();
    t.keys(&[Key::Delete], true);
    assert_eq!((t.asked(), t.open().as_deref()), (vec!["bin p1".to_string()], Some("p2")), "Delete before p2 is drawn");
    let mut t = viewer(5, 1);
    t.hover(bin);
    t.send(press(Key::Delete, false));
    t.click(bin);
    t.h.run_steps(3);
    assert_eq!((t.asked(), t.open().as_deref()), (vec!["bin p1".to_string()], Some("p2")), "Delete and the Bin button in one frame");
    // Delete, a click on nothing, Delete: the second one waits, and still isn't for p2.
    let mut t = viewer(5, 1);
    let empty = pos2(640.0, 780.0);
    t.hover(empty);
    t.send(press(Key::Delete, false));
    t.click(empty);
    t.keys(&[Key::Delete], true);
    assert_eq!((t.asked(), t.open().as_deref()), (vec!["bin p1".to_string()], Some("p2")), "Delete, a click, Delete in one frame");
    // The arrow button asks for a picture, like the arrow keys.
    let mut t = viewer(5, 1);
    let next = pos2(1280.0 - 36.0, 400.0);
    t.hover(next);
    t.send(press(Key::Delete, false));
    t.h.step();
    t.click(next);
    t.keys(&[Key::F], true);
    assert_eq!((t.asked(), t.open().as_deref()), (vec!["bin p1".to_string(), "star p3".to_string()], Some("p3")), "the arrow button, then F");
}

/// The mouse button goes down in one frame and up some frames later: the click is for the picture
/// it went down on, or for none.
#[test]
fn card561_a_slow_click_counts_for_the_picture_it_began_on() {
    // The slideshow is due while the button is down: it waits, and goes on afterwards.
    let mut t = viewer(5, 1);
    let bin = t.target("viewer:bin");
    t.hover(bin);
    let v = t.pm().viewer.as_mut().expect("open");
    (v.playing, v.show, v.every, v.next_at) = (true, true, 3.0, 0.0);
    t.button(bin, true);
    t.h.run_steps(5);
    assert_eq!(t.open().as_deref(), Some("p1"), "the slideshow waits while the button is down");
    t.button(bin, false);
    t.h.step();
    assert_eq!(t.asked(), ["bin p1"], "the slideshow was due");
    t.h.run_steps(3);
    assert_eq!(t.open().as_deref(), Some("p2"), "card 570: the next one stays, not one drawn frame of it");
    t.h.run_steps(70);
    assert_eq!(t.open().as_deref(), Some("p3"), "the slideshow goes on after its 3 seconds");

    type Change = fn(&mut T);
    let changes: [(&str, Change, &[&str]); 4] = [
        ("p1 leaves the list", |t| drop(t.pm().pics.remove(1)), &[]),
        ("another one leaves", |t| drop(t.pm().pics.remove(0)), &["bin p1"]),
        ("a new one comes", |t| t.pm().pics.insert(0, pic("new")), &["bin p1"]),
        ("the right arrow is pressed", |t| t.send(press(Key::ArrowRight, false)), &[]),
    ];
    for (what, change, asked) in changes {
        let mut t = viewer(5, 1);
        t.hover(bin);
        t.button(bin, true);
        t.h.run_steps(2);
        change(&mut t);
        t.h.run_steps(2);
        t.button(bin, false);
        t.h.run_steps(3);
        assert_eq!(t.asked(), asked, "{what} while the button is down");
        // The next click counts again.
        t.click(bin);
        t.h.run_steps(3);
        assert_eq!(t.asked().len(), asked.len() + 1, "{what}: the next click");
    }
}

/// The same for a row of the ⋮ menu.
#[test]
fn card561_a_slow_click_in_the_more_menu() {
    for leaves in [false, true] {
        let mut t = viewer(5, 1);
        t.pm().viewer.as_mut().expect("open").menu = true;
        t.h.run_steps(3);
        let row = t.target("viewer:more:rotate-right");
        t.hover(row);
        t.button(row, true);
        t.h.run_steps(2);
        if leaves {
            // Another picture is open, the menu stays where it is.
            t.send(press(Key::ArrowRight, false));
            t.h.run_steps(2);
        }
        t.button(row, false);
        t.h.run_steps(3);
        let want: &[&str] = if leaves { &[] } else { &["turn p1"] };
        assert_eq!(t.asked(), want, "another picture came: {leaves}");
    }
}

#[test]
fn card561_the_last_and_the_only_picture() {
    check(5, 4, &[Key::Delete, Key::ArrowRight], &["bin p4"], Some("p0"));
    check(1, 0, &[Key::Delete, Key::ArrowRight], &["bin p0"], None);
    check(1, 0, &[Key::Delete, Key::Delete], &["bin p0"], None);
}

/// Delete held down: one picture goes, however long it is held and however the frames fall.
#[test]
fn card561_a_held_delete_bins_one_picture() {
    for one_frame in [false, true] {
        let mut t = viewer(5, 1);
        let [down, up] = press(Key::Delete, false);
        for _ in 0..4 {
            t.send([down.clone()]);
            if !one_frame {
                t.h.step();
            }
        }
        t.send([up]);
        t.h.run_steps(3);
        assert_eq!(t.asked(), ["bin p1"], "one frame: {one_frame}");
        t.keys(&[Key::Delete], true);
        assert_eq!(t.asked(), ["bin p1", "bin p2"], "pressed anew, one frame: {one_frame}");
    }
}

/// Shift+L held down in an album: one picture is taken out; Shift let go first opens no album picker.
#[test]
fn card561_a_held_shift_l_takes_one_picture_out() {
    let mut t = viewer(5, 1);
    t.pm().alb.tab = super::super::photos::albums::Tab::Albums;
    t.pm().alb.open = Some(super::super::photos::albums::Card { id: "a1".into(), name: "Album".into(), ..Default::default() });
    let [down, up] = press(Key::L, true);
    for _ in 0..4 {
        t.send([down.clone()]);
        t.h.step();
    }
    let [plain, _] = press(Key::L, false);
    t.send([plain, up]);
    t.h.run_steps(3);
    let left: Vec<String> = t.pm().pics.iter().map(|p| p.id.clone()).collect();
    assert_eq!(left, ["p0", "p2", "p3", "p4"]);
    assert!(!t.pm().pick_busy(), "no album picker");
}

/// Cards 450 and 537: the list is read again (an upload comes in) with a picture open and its Info
/// being typed in: the same picture stays, with the text, and Delete is for it.
#[test]
fn card561_the_list_read_again_keeps_the_picture_and_the_typed_text() {
    let mut t = viewer(5, 1);
    t.pm().viewer.as_mut().expect("open").info = true;
    t.h.run_steps(3);
    t.pm().info_edit = Some(("title".into(), starbase_design::half_written::Draft::from_saved("x", "Grandma")));
    let mut full = vec![pic("new")];
    full.extend((0..5).map(|i| pic(&format!("p{i}"))));
    t.pm().shell.full = full;
    t.pm().refilter();
    t.h.run_steps(3);
    assert_eq!(t.open().as_deref(), Some("p1"), "the same picture is open");
    assert_eq!(t.pm().info_edit.as_ref().map(|e| e.1.text()), Some("Grandma"), "the text is kept");
    t.pm().info_edit = None;
    t.keys(&[Key::Delete], true);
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
        t.h.step();
        // The next one is shown, and from now on the keys are for it.
        t.keys(&[Key::Delete], true);
        assert_eq!(t.asked(), ["bin p2"], "click: {click}");
    }
}

// ------------------------------------------------------------ card 570: a slow page

/// What comes in the frame after another picture took the open one's place was pressed while that frame's picture was
/// still being drawn: it is for none. One drawn frame later it counts.
#[test]
fn card570_a_key_waits_until_the_next_picture_was_on_the_screen() {
    type Leave = fn(&mut T);
    // How p1 leaves, and how many drawn frames later the first key counts.
    let ways: [(&str, Leave, usize); 4] = [
        ("Delete", |t| t.send(press(Key::Delete, false)), 2),
        ("binned elsewhere", |t| drop(t.pm().pics.remove(1)), 2),
        ("the Bin button", |t| t.click(t.target("viewer:bin")), 3),
        (
            "the slideshow",
            |t| {
                let v = t.pm().viewer.as_mut().expect("open");
                (v.playing, v.show, v.every, v.next_at) = (true, true, 100.0, 0.0);
            },
            2,
        ),
    ];
    for (what, leave, counts) in ways {
        for frames in 1..=3 {
            for by in ["Delete", "F", "R", "E", "click"] {
                let mut t = viewer(5, 1);
                let bin = t.target("viewer:bin");
                t.hover(bin);
                leave(&mut t);
                t.h.run_steps(frames);
                let before = t.asked();
                match by {
                    "Delete" => t.send(press(Key::Delete, false)),
                    "F" => t.send(press(Key::F, false)),
                    "R" => t.send(press(Key::R, false)),
                    "E" => t.send(press(Key::E, false)),
                    _ => t.click(bin),
                }
                t.h.run_steps(4);
                let edits = t.pm().editor.is_some();
                let more = t.asked()[before.len()..].join(", ") + if edits { "edit" } else { "" };
                let want = match by {
                    _ if frames < counts => "",
                    "F" => "star p2",
                    "R" => "turn p2",
                    "E" => "edit",
                    _ => "bin p2",
                };
                assert_eq!(more, want, "p1 left by {what}; {by} {frames} frames later");
            }
        }
    }
}

/// The page draws again by itself, so the next deliberate key finds the picture seen. Without any input here: egui draws
/// once more after a key anyway.
#[test]
fn card570_the_page_draws_once_more_by_itself() {
    let mut t = viewer(5, 1);
    t.h.run_steps(10);
    t.h.step();
    assert!(!t.h.ctx.has_requested_repaint(), "the page was quiet");
    t.pm().pics.remove(1);
    t.h.step();
    assert!(t.h.ctx.has_requested_repaint(), "p2 has come: another frame is asked for");
    t.h.run_steps(3);
    assert!(!t.h.ctx.has_requested_repaint(), "and the page is quiet again");
}

/// Quick but deliberate: every key counts.
#[test]
fn card570_quick_fingers_lose_nothing() {
    let mut t = viewer(6, 1);
    t.keys(&[Key::Delete, Key::Delete, Key::Delete], false);
    assert_eq!((t.asked().join(", ").as_str(), t.open().as_deref()), ("bin p1, bin p2, bin p3", Some("p4")));
    // The arrow held down, then Delete at once: the picture the arrow reached.
    for wait in [false, true] {
        let mut t = viewer(9, 1);
        let [down, up] = press(Key::ArrowRight, false);
        for _ in 0..4 {
            t.send([down.clone()]);
            t.h.step();
        }
        t.send([up]);
        if wait {
            t.h.step();
        }
        t.keys(&[Key::Delete], true);
        assert_eq!(t.asked(), ["bin p5"], "a frame between: {wait}");
    }
    // An arrow after a Delete asks for a picture: the next key is for it, at once.
    let mut t = viewer(5, 1);
    for k in [Key::Delete, Key::ArrowRight, Key::F] {
        t.send(press(k, false));
        t.h.step();
    }
    t.h.run_steps(3);
    assert_eq!(t.asked(), ["bin p1", "star p3"]);
}

/// A slideshow of one picture comes round to the same one: it was on the screen all the time.
#[test]
fn card570_a_slideshow_of_one_picture_stays_awake() {
    let mut t = viewer(1, 0);
    let v = t.pm().viewer.as_mut().expect("open");
    (v.playing, v.show, v.every, v.next_at) = (true, true, 100.0, 0.0);
    t.h.step();
    t.keys(&[Key::F], true);
    assert_eq!(t.asked(), ["star p0"]);
}

/// The list with the editor's copy in it is there.
fn copy_listed(t: &mut T) {
    t.pm().open_when_listed = Some("copy".into());
    t.pm().pics.insert(2, pic("copy"));
    t.pm().show_listed_copy();
}

/// A copy saved in the editor comes on the screen when the list is read again. A key or a click of that moment was for
/// the picture shown until then.
#[test]
fn card570_the_editors_copy_takes_no_key_or_click_of_the_moment_it_comes() {
    for frames in 0..=2 {
        for click in [false, true] {
            let mut t = viewer(5, 1);
            let bin = t.target("viewer:bin");
            t.hover(bin);
            copy_listed(&mut t);
            t.h.run_steps(frames);
            if click {
                t.click(bin);
            } else {
                t.send(press(Key::Delete, false));
            }
            t.h.run_steps(4);
            let want: &[&str] = if frames < 2 { &[] } else { &["bin copy"] };
            assert_eq!(t.asked(), want, "{frames} frames after the list, click: {click}");
        }
    }
    // The mouse button was down already.
    let mut t = viewer(5, 1);
    let bin = t.target("viewer:bin");
    t.hover(bin);
    t.button(bin, true);
    t.h.run_steps(2);
    copy_listed(&mut t);
    t.h.run_steps(3);
    t.button(bin, false);
    t.h.run_steps(3);
    assert_eq!((t.asked(), t.open().as_deref()), (vec![], Some("copy")), "held on the Bin button");
    t.click(bin);
    t.h.run_steps(3);
    assert_eq!(t.asked(), ["bin copy"], "the next click counts");
}

/// Space waits a frame for a film's player: a click behind it in the same frame is still for no unseen picture.
#[test]
fn card570_space_waiting_for_a_film_and_a_click() {
    let run = |keys: &[Key]| {
        let mut t = viewer(6, 1);
        t.pm().pics[2].media = "video/mp4".into();
        let bin = t.target("viewer:bin");
        t.hover(bin);
        for k in keys {
            t.send(press(*k, false));
        }
        t.click(bin);
        t.h.run_steps(4);
        t.asked()
    };
    assert_eq!(run(&[Key::Delete, Key::Space]), ["bin p1"], "the film took p1's place");
    assert_eq!(run(&[Key::ArrowRight, Key::Space]), ["bin p2"], "the film was asked for");
    assert_eq!(run(&[Key::ArrowRight, Key::Space, Key::ArrowRight]), Vec::<String>::new(), "the click came after an arrow that still waits");
}

/// E and then the Bin button in one frame: the picture opens in the editor and stays.
#[test]
fn card570_a_click_behind_edit_is_not_for_the_picture() {
    let mut t = viewer(5, 1);
    let bin = t.target("viewer:bin");
    t.hover(bin);
    t.send(press(Key::E, false));
    t.click(bin);
    t.h.run_steps(3);
    assert_eq!(t.asked(), Vec::<String>::new());
    assert_eq!(t.pm().editor.as_ref().map(|e| e.id.clone()).as_deref(), Some("p1"));
}

/// Delete and Undo: the viewer goes back to the picture that came back, unless something else was done meanwhile.
#[test]
fn card570_undo_shows_the_picture_that_came_back() {
    let undo =
        || [true, false].map(|pressed| egui::Event::Key { key: Key::Z, physical_key: None, pressed, repeat: false, modifiers: Modifiers::COMMAND });
    // What is done between Ctrl+Z and the list with p1 in it, and the picture open then.
    for (then, open) in [(None, "p1"), (Some(Key::ArrowRight), "p3"), (Some(Key::F), "p2"), (Some(Key::End), "p4")] {
        let mut t = viewer(5, 1);
        t.keys(&[Key::Delete], true);
        t.send(undo());
        t.h.run_steps(2);
        t.undos(1);
        t.keys(then.as_slice(), true);
        t.undone(0, "p1");
        t.pm().pics.insert(1, pic("p1"));
        // A key of that moment was for p2, which is no longer shown.
        t.send(press(Key::R, false));
        t.h.run_steps(3);
        assert_eq!(t.open().as_deref(), Some(open), "{then:?} after Ctrl+Z");
        if then.is_none() {
            assert!(!t.asked().iter().any(|a| a.starts_with("turn")), "{:?}", t.asked());
            t.keys(&[Key::R], true);
            assert_eq!(t.asked().last().map(String::as_str), Some("turn p1"));
        }
    }
    // Two taken, two put back, together or one by one: the one put back last.
    for together in [false, true] {
        let mut t = viewer(5, 1);
        t.keys(&[Key::Delete, Key::Delete], false);
        t.send(undo().into_iter().chain(undo()));
        t.h.run_steps(2);
        t.undos(2);
        t.undone(0, "p2");
        if together {
            t.undone(1, "p1");
        }
        t.pm().pics.insert(1, pic("p2"));
        if !together {
            t.h.run_steps(3);
            assert_eq!(t.open().as_deref(), Some("p2"));
            t.undone(1, "p1");
        }
        t.pm().pics.insert(1, pic("p1"));
        t.h.run_steps(3);
        assert_eq!(t.open().as_deref(), Some("p1"), "together: {together}");
    }
    // The Bin button or the editor, before p1 is listed again: the person has gone on.
    for edit in [false, true] {
        let mut t = viewer(5, 1);
        let bin = t.target("viewer:bin");
        t.keys(&[Key::Delete], true);
        t.send(undo());
        t.h.run_steps(2);
        t.undos(1);
        if edit {
            t.keys(&[Key::E], true);
            assert!(t.pm().editor.is_some(), "the editor is open");
        } else {
            t.hover(bin);
            t.click(bin);
            t.h.run_steps(3);
        }
        t.undone(0, "p1");
        t.pm().pics.insert(1, pic("p1"));
        t.h.run_steps(2);
        t.pm().editor = None;
        t.h.run_steps(3);
        assert_eq!(t.open().as_deref(), Some(if edit { "p2" } else { "p3" }), "the editor: {edit}");
    }
    // Without Undo a list that still has p1 in it (read before the Bin was done) moves nothing.
    let mut t = viewer(5, 1);
    t.keys(&[Key::Delete], true);
    t.pm().pics.insert(1, pic("p1"));
    t.h.run_steps(3);
    assert_eq!(t.open().as_deref(), Some("p2"));
    // Words being typed in Info stay with their picture.
    let mut t = viewer(5, 1);
    t.pm().viewer.as_mut().expect("open").info = true;
    t.keys(&[Key::Delete], true);
    t.send(undo());
    t.h.run_steps(2);
    t.undos(1);
    t.pm().info_edit = Some(("title".into(), starbase_design::half_written::Draft::from_saved("x", "Grandma")));
    t.h.step();
    t.undone(0, "p1");
    t.pm().pics.insert(1, pic("p1"));
    t.h.run_steps(3);
    assert_eq!(t.open().as_deref(), Some("p2"), "typing in Info");
    assert_eq!(t.pm().info_edit.as_ref().map(|e| e.1.text()), Some("Grandma"));
    // Ctrl+Z and an arrow in one frame: the person has gone on.
    let mut t = viewer(5, 1);
    t.keys(&[Key::Delete], true);
    t.send(undo().into_iter().chain(press(Key::ArrowRight, false)));
    t.h.run_steps(2);
    t.undos(1);
    t.undone(0, "p1");
    t.pm().pics.insert(1, pic("p1"));
    t.h.run_steps(3);
    assert_eq!(t.open().as_deref(), Some("p3"), "Ctrl+Z and Right in one frame");
}

// ------------------------------------------------------------ card 570: a slow line

/// Both ways to bin the picture shown.
fn bin_it(t: &mut T, click: bool) {
    let bin = t.target("viewer:bin");
    if click { t.click(bin) } else { t.send(press(Key::Delete, false)) }
}

/// Only "Loading" was ever shown of p2: Delete is not for it, however long after. Once its preview was on the screen it is.
#[test]
fn card570_delete_waits_until_something_of_the_picture_was_on_the_screen() {
    // How p2 becomes the open one: p1 is binned, or an arrow asks for it, or it is opened from the grid.
    for way in ["binned", "arrow", "opened"] {
        for click in [false, true] {
            let what = format!("{way}, click: {click}");
            let mut t = slow_viewer(5, if way == "opened" { 2 } else { 1 }, &["p2"]);
            let bin = t.target("viewer:bin");
            t.hover(bin);
            match way {
                "binned" => t.keys(&[Key::Delete], true),
                "arrow" => t.keys(&[Key::ArrowRight], true),
                _ => {}
            }
            t.h.run_steps(20);
            let before = t.asked().len();
            assert_eq!(t.open().as_deref(), Some("p2"), "{what}");
            bin_it(&mut t, click);
            t.h.run_steps(4);
            assert_eq!(t.asked().len(), before, "{what}: nothing of p2 was shown yet");
            // The preview comes: a Delete of the frame it is first drawn in, or of the next, was pressed before it was seen.
            t.slow.borrow_mut().clear();
            for _ in 0..2 {
                bin_it(&mut t, click);
                t.h.step();
                assert_eq!(t.asked().len(), before, "{what}: p2 is only just being drawn");
            }
            t.h.run_steps(2);
            assert_eq!(t.asked().len(), before, "{what}: and nothing is kept for later");
            bin_it(&mut t, click);
            t.h.run_steps(3);
            assert_eq!(t.asked().last().map(String::as_str), Some("bin p2"), "{what}: p2 was seen");
        }
    }
}

/// The button went down, or Delete was pressed behind a click, before the preview was seen: still for none.
#[test]
fn card570_what_was_pressed_before_the_preview_came_stays_for_none() {
    let mut t = slow_viewer(5, 2, &["p2"]);
    let bin = t.target("viewer:bin");
    t.hover(bin);
    t.button(bin, true);
    t.h.run_steps(2);
    t.slow.borrow_mut().clear();
    t.h.run_steps(5);
    t.button(bin, false);
    t.h.run_steps(3);
    assert_eq!(t.asked(), Vec::<String>::new(), "the button was down before");
    t.click(bin);
    t.h.run_steps(3);
    assert_eq!(t.asked(), ["bin p2"], "the next click counts");

    let mut t = slow_viewer(5, 2, &["p2"]);
    let empty = pos2(640.0, 780.0);
    t.hover(empty);
    t.slow.borrow_mut().clear();
    t.h.step();
    t.click(empty);
    t.send(press(Key::Delete, false));
    t.h.run_steps(4);
    assert_eq!(t.asked(), Vec::<String>::new(), "Delete behind a click, pressed while the preview was being drawn");
}

/// While p2 loads, only what takes it away waits: arrows, Escape, Close, the star and turning go on.
#[test]
fn card570_the_other_keys_go_on_while_a_picture_loads() {
    let mut t = slow_viewer(5, 1, &["p2"]);
    t.keys(&[Key::ArrowRight], true);
    t.keys(&[Key::F, Key::R], false);
    assert_eq!(t.asked(), ["star p2", "turn p2"]);
    t.keys(&[Key::ArrowRight, Key::Delete], true);
    assert_eq!((t.asked()[1].as_str(), t.open().as_deref()), ("bin p3", Some("p4")), "the arrow, then Delete: p3 has its preview");
    for close in ["Escape", "the button"] {
        let mut t = slow_viewer(5, 2, &["p2"]);
        if close == "Escape" {
            t.send(press(Key::Escape, false));
        } else {
            let at = t.target("viewer:close");
            t.hover(at);
            t.click(at);
        }
        t.h.run_steps(2);
        assert_eq!(t.open(), None, "{close}");
    }
}

/// Delete is never dead for good: a film, a file without a preview, a preview that failed and one that never comes.
#[test]
fn card570_delete_counts_in_the_end_whatever_the_preview_does() {
    for what in ["a film", "no preview", "not supported", "failed", "never comes"] {
        for click in [false, true] {
            let mut t = slow_viewer(5, 1, &["p2"]);
            match what {
                "a film" => t.pm().pics[2].media = "video/mp4".into(),
                "no preview" => t.pm().pics[2].state = "failed".into(),
                "not supported" => t.pm().pics[2].state = "unsupported".into(),
                "failed" => t.pm().image_failed("p2", LARGE),
                _ => {}
            }
            let bin = t.target("viewer:bin");
            t.hover(bin);
            t.keys(&[Key::ArrowRight], true);
            if what == "never comes" {
                bin_it(&mut t, click);
                t.h.run_steps(20 * 14);
                assert_eq!(t.asked(), Vec::<String>::new(), "after 14 seconds the page still says Loading");
                t.h.run_steps(20 * 2);
            }
            bin_it(&mut t, click);
            t.h.run_steps(3);
            assert_eq!(t.asked(), ["bin p2"], "{what}, click: {click}");
        }
    }
}

/// A preview that never comes: the page draws the new words by itself, and is quiet until then and afterwards.
#[test]
fn card570_a_loading_picture_does_not_keep_the_page_busy() {
    let mut t = slow_viewer(5, 2, &["p2"]);
    t.h.run_steps(10);
    let next = |t: &T| t.h.output().viewport_output[&egui::ViewportId::ROOT].repaint_delay.as_secs_f64();
    for _ in 0..40 {
        t.h.step();
        let secs = next(&t);
        assert!((5.0..15.0).contains(&secs), "a page that only waits draws again when it has something to say: in {secs} s");
    }
    t.slow.borrow_mut().clear();
    t.h.step();
    assert_eq!(next(&t), 0.0, "the preview is drawn: one more frame, so that the next Delete counts");
}

/// Card 583: the words typed in Info go with the picture when the page takes it away (Locked closes by itself), so
/// leaving doesn't ask about words nobody can see any more. While the picture is there it does.
#[test]
fn viewer_order_info_words_go_when_the_page_takes_the_picture_away() {
    use starbase_design::half_written::{Draft, half_written};
    let mut t = viewer(3, 1);
    let mut words = Draft::empty("a description");
    egui::TextBuffer::replace_with(&mut words, "Grandma");
    t.pm().info_edit = Some(("description".into(), words));
    t.h.run_steps(2);
    assert_eq!(half_written(), Some("a description"));
    t.pm().viewer = None;
    t.h.run_steps(2);
    assert_eq!((half_written(), t.pm().info_edit.is_none()), (None, true));
}
