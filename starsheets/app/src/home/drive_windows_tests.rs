//! The Members window and the Leave / Delete question of one shared drive, while answers about
//! another drive are still on their way (cards 611 and 409). The requests really go out, and the
//! server's answers (words from crates/server/src/drives.rs) come in the order a test picks.
use super::drives::{DriveAsk, DriveInfo, Step};
use super::*;
use crate::store::{Done, Store};
use egui_kittest::kittest::Queryable;
use serde_json::json;

type Sent = (Method, String, Option<Json>, Done);

/// Keeps every request until the test answers it.
#[derive(Default)]
struct Held(RefCell<Vec<Sent>>);

impl Store for Held {
    fn call(&self, _: &egui::Context, m: Method, url: &str, body: Option<Vec<u8>>, done: Done) {
        self.0.borrow_mut().push((m, url.into(), body.and_then(|b| serde_json::from_slice(&b).ok()), done));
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

struct T {
    h: egui_kittest::Harness<'static, Home>,
    net: Rc<Held>,
}

fn drive(id: &str) -> DriveInfo {
    let name = if id == "tp01" { "Team plans" } else { "Kids' school" };
    DriveInfo { id: id.into(), name: name.into(), role: "owner".into(), members: 3, changed: 0 }
}

/// Ann and Bob are in Team plans, Ann and Cat in Kids' school.
fn detail(id: &str) -> Json {
    let other = if id == "tp01" {
        json!({"username": "bob", "name": "Bob", "role": "editor"})
    } else {
        json!({"username": "cat", "name": "Cat", "role": "editor"})
    };
    json!({"id": id, "name": drive(id).name, "role": "manager", "version": 3, "members": [
        {"username": "me", "name": "Me", "role": "manager"}, {"username": "ann", "name": "Ann", "role": "viewer"}, other]})
}

fn users() -> Json {
    json!([{"username": "me", "name": "Me", "colour": "#112233"}, {"username": "ann", "name": "Ann", "colour": "#445566"},
        {"username": "bob", "name": "Bob", "colour": "#778899"}, {"username": "cat", "name": "Cat", "colour": "#aabbcc"}])
}

impl T {
    fn new() -> T {
        let net = Rc::new(Held::default());
        let mut home = Home::with_store(Backend(net.clone()));
        home.accounts = true;
        home.space = "me".into();
        home.view = Some(View::Drive("ks03".into(), "+ks03".into()));
        let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(1280.0, 800.0)).build_ui_state(
            |ui, h: &mut Home| {
                h.frame_for_test_with(ui, |h, ui| {
                    h.drive_members_ui_for_test(ui.ctx());
                    h.drive_ask_ui_for_test(ui.ctx());
                })
            },
            home,
        );
        h.run_steps(3);
        T { h, net }
    }
    /// Answers the oldest request like this one.
    fn answer(&mut self, m: Method, url: &str, answer: Result<(u16, Json), &str>) {
        let at = self.net.0.borrow().iter().position(|c| c.0 == m && c.1 == url);
        let (.., done) = self.net.0.borrow_mut().remove(at.unwrap_or_else(|| panic!("no request {m:?} {url}")));
        done(answer.map(|(s, v)| (s, v.to_string().into_bytes())).map_err(String::from));
        self.h.run_steps(3);
    }
    fn open(&mut self, id: &str) {
        let ctx = self.h.ctx.clone();
        self.h.state_mut().open_drive_members(&ctx, &drive(id));
        self.h.run_steps(3);
    }
    fn load(&mut self, id: &str) {
        self.open(id);
        self.answer(Method::Get, &format!("api/drives/{id}"), Ok((200, detail(id))));
        self.answer(Method::Get, "api/users", Ok((200, users())));
        assert!(self.sees("Ann"), "loaded");
    }
    fn click(&mut self, target: &str) {
        let p = crate::house::targets(&self.h.ctx)[target].clone();
        let at = egui::pos2(p[0].as_f64().unwrap_or_else(|| panic!("no {target}")) as f32, p[1].as_f64().unwrap() as f32);
        self.h.event(egui::Event::PointerMoved(at));
        for pressed in [true, false] {
            self.h.event(egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE });
        }
        self.h.run_steps(8);
    }
    fn remove(&mut self, who: &str) {
        self.click(&format!("share: role {who}"));
        self.click(&format!("share: option {who} remove"));
        assert!(self.sees("Removing 1"), "{who} is marked");
    }
    fn sees(&self, t: &str) -> bool {
        self.h.query_all_by_label_contains(t).next().is_some()
    }
    fn window(&self) -> Json {
        self.h.state().drives_state()["members_open"].clone()
    }
    fn said(&self) -> String {
        starbase_design::ui::message_bar::current(&self.h.ctx).map(|m| m.text).unwrap_or_default()
    }
    /// The member lists on their way to the server: the drive's address, and who is in it.
    fn puts(&self) -> Vec<(String, Json)> {
        self.net.0.borrow().iter().filter(|c| c.0 == Method::Put).map(|c| (c.1.clone(), c.2.clone().unwrap()["members"].clone())).collect()
    }
    fn ask(&mut self, id: &str, step: Step) {
        self.h.state_mut().drv.drive_ask = Some(DriveAsk::new(&drive(id), step));
        self.h.run_steps(8);
    }
    fn asked(&self) -> Json {
        self.h.state().drives_state()["ask"].clone()
    }
}

const TEAM: &str = "api/drives/tp01/members";
const KIDS: &str = "api/drives/ks03/members";

#[test]
fn kittest_drive_windows_a_late_saved_leaves_the_other_drives_window_open() {
    let mut t = T::new();
    t.load("tp01");
    t.remove("bob");
    t.click("share: save");
    assert_eq!(t.puts(), [(TEAM.to_string(), json!([["me", "manager"], ["ann", "viewer"]]))]);
    t.load("ks03");
    t.remove("cat");
    t.answer(Method::Put, TEAM, Ok((200, json!({"ok": true}))));
    assert_eq!(t.window(), "ks03", "Kids' school stays open");
    assert!(t.sees("Removing 1"), "and Cat is still marked");
    assert_eq!(t.said(), "Members of Team plans saved");
    t.click("share: save");
    assert_eq!(t.puts(), [(KIDS.to_string(), json!([["me", "manager"], ["ann", "viewer"]]))], "Kids' school's own Save goes to Kids' school");
    t.answer(Method::Put, KIDS, Ok((200, json!({"ok": true}))));
    assert_eq!((t.window(), t.said()), (Json::Null, "Members saved".to_string()), "its own answer closes it");
}

#[test]
fn kittest_drive_windows_a_late_refusal_is_said_with_its_drive() {
    let refused = "Someone else changed the members just now. Reload and try again.";
    for (answer, words) in [(Ok((409, json!({"error": refused}))), refused), (Err("The server didn't answer."), "The server didn't answer.")] {
        let mut t = T::new();
        t.load("tp01");
        t.remove("bob");
        t.click("share: save");
        t.load("ks03");
        t.answer(Method::Put, TEAM, answer.clone());
        assert_eq!(t.said(), format!("Members of Team plans: {words}"));
        assert!(!t.sees(words), "not in Kids' school's window");
        // Its own refusal does stand in the window, and Save works again.
        t.remove("cat");
        t.click("share: save");
        t.answer(Method::Put, KIDS, answer);
        assert!(t.sees(words) && t.window() == "ks03", "its own refusal");
        t.click("share: save");
        assert_eq!(t.puts().len(), 1, "sent again");
    }
}

#[test]
fn kittest_drive_windows_the_same_drive_opened_again_is_another_window() {
    let mut t = T::new();
    t.load("tp01");
    t.remove("bob");
    t.click("share: save");
    t.load("tp01");
    t.remove("ann");
    t.answer(Method::Put, TEAM, Ok((200, json!({"ok": true}))));
    assert_eq!(t.window(), "tp01");
    assert!(t.sees("Removing 1"), "Ann is still marked");
}

/// The lists: an answer the earlier opening asked for doesn't fill this one, in any order.
#[test]
fn kittest_drive_windows_lists_of_an_earlier_opening_are_dropped() {
    let mut t = T::new();
    t.open("tp01");
    t.open("tp01");
    let mut old = detail("tp01");
    old["members"].as_array_mut().unwrap().push(json!({"username": "cat", "name": "Cat", "role": "viewer"}));
    t.answer(Method::Get, "api/drives/tp01", Ok((200, old)));
    t.answer(Method::Get, "api/users", Ok((200, users())));
    assert!(!t.sees("Ann"), "still loading: both were the first opening's");
    t.answer(Method::Get, "api/users", Ok((200, users())));
    t.answer(Method::Get, "api/drives/tp01", Ok((200, detail("tp01"))));
    assert!(t.sees("Ann") && t.sees("Bob"));
    t.remove("bob");
    t.click("share: save");
    assert_eq!(t.puts(), [(TEAM.to_string(), json!([["me", "manager"], ["ann", "viewer"]]))], "Cat was in the old list only");
}

/// Leave and Delete: an answer about one drive never fills or closes the question about another.
#[test]
fn kittest_drive_windows_a_late_leave_or_delete_answer_is_about_its_own_drive() {
    let refused = "Only an empty shared drive can be deleted. Move or bin its files and empty its Bin first.";
    for (answer, said) in [
        (json!({"ok": true, "left": true}), "You left Team plans"),
        (json!({"error": "Leaving deletes this empty shared drive.", "confirm": "delete"}), ""),
        (json!({"error": refused}), "Only an empty shared drive"),
    ] {
        let mut t = T::new();
        t.ask("tp01", Step::Leave);
        t.click("drive:ask:go");
        t.ask("ks03", Step::Leave);
        let before = t.asked();
        let ok = answer["ok"] == true;
        t.answer(Method::Post, "api/drives/tp01/leave", Ok((if ok { 200 } else { 409 }, answer)));
        assert_eq!(t.asked(), before, "the question about Kids' school stands as it was");
        assert!(t.sees("Leave Kids' school?"));
        assert!(t.said().contains(said) && !t.said().contains("Kids"), "{}", t.said());
        t.click("drive:ask:go");
        t.answer(Method::Post, "api/drives/ks03/leave", Ok((200, json!({"ok": true, "left": true}))));
        assert_eq!((t.asked(), t.said()), (Json::Null, "You left Kids' school".to_string()), "its own answer counts");
    }
}

/// Leaving a drive closes that drive's Members window and page, not another one's.
#[test]
fn kittest_drive_windows_leaving_one_drive_keeps_the_page_and_members_of_another() {
    for (open, stays) in [("ks03", true), ("tp01", false)] {
        let mut t = T::new();
        t.h.state_mut().view = Some(View::Drive(open.into(), format!("+{open}")));
        t.ask("tp01", Step::Leave);
        t.click("drive:ask:go");
        t.load(open);
        t.answer(Method::Post, "api/drives/tp01/leave", Ok((200, json!({"ok": true, "left": true}))));
        assert_eq!(t.said(), "You left Team plans");
        assert_eq!(t.window() == open, stays, "{open}'s Members window");
        assert_eq!(matches!(&t.h.state().view, Some(View::Drive(id, _)) if id == open), stays, "{open}'s page");
    }
}

/// A Leave that gets no answer at all is not a Leave: the question says so and nothing closes.
#[test]
fn kittest_drive_windows_a_leave_without_an_answer_is_not_a_leave() {
    let mut t = T::new();
    t.ask("ks03", Step::Leave);
    t.click("drive:ask:go");
    t.answer(Method::Post, "api/drives/ks03/leave", Err("The server didn't answer."));
    assert_eq!((t.asked()["refused"].clone(), t.said()), (json!("The server didn't answer."), String::new()));
    assert!(matches!(&t.h.state().view, Some(View::Drive(id, _)) if id == "ks03"), "the drive's page stays");
}
