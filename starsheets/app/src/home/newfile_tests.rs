//! Card 293 S5 tests 14-18, 20, 21: Drive's side of the New popup, run through the whole home
//! screen against a fake server that records every request.
use super::super::*;
use crate::store::{Done, Store};
use egui_kittest::kittest::Queryable;
use starbase_design::ui::new_dialog::{OFFLINE, Phase};
use std::cell::RefCell;
use std::collections::VecDeque;

#[derive(Default)]
struct Fake {
    calls: RefCell<Vec<(Method, String)>>,
    /// Answers to the next `api/new` posts (front first); empty = 201 with a made file.
    answers: RefCell<VecDeque<Result<(u16, Vec<u8>), String>>>,
    opened: RefCell<Vec<String>>,
    /// The address bar, e.g. `?test&new=doc&dir=Docs`; read by the same `param` the web store uses.
    search: &'static str,
    /// What `api/files` lists; none = two folders, no files.
    listing: RefCell<Option<serde_json::Value>>,
}

impl Store for Fake {
    fn call(&self, _: &egui::Context, method: Method, url: &str, _: Option<Vec<u8>>, done: Done) {
        self.calls.borrow_mut().push((method, url.to_string()));
        let a = if method == Method::Post && url.starts_with("api/new") {
            match self.answers.borrow_mut().pop_front() {
                Some(a) => a,
                None => Ok((201, br#"{"id":"f1","name":"Untitled document.docx"}"#.to_vec())),
            }
        } else if method == Method::Get && url == "api/files" {
            let body = serde_json::json!({
                "files": [],
                "folders": ["Docs", "Shared"],
                "folder_info": {"Shared": {"role": "view", "owner": "ann"}},
            });
            let body = self.listing.borrow().clone().unwrap_or(body);
            Ok((200, body.to_string().into_bytes()))
        } else {
            Ok((200, b"{}".to_vec()))
        };
        done(a);
    }
    fn open(&self, _: &str, _: &str) -> Result<(), String> {
        Ok(())
    }
    fn open_here(&self, id: &str, _: &str) -> Result<(), String> {
        self.opened.borrow_mut().push(id.to_string());
        Ok(())
    }
    fn new_file(&self, _: &str, _: bool) -> Result<(), String> {
        Ok(())
    }
    fn has_slides(&self) -> bool {
        true
    }
    fn start_dir(&self) -> Option<String> {
        crate::store::param(self.search, "dir")
    }
    fn start_new(&self) -> Option<String> {
        crate::store::param(self.search, "new")
    }
    fn pick_files(&self, _: crate::store::GotFile) {}
    fn download(&self, _: &str, _: &[u8]) -> Result<(), String> {
        Ok(())
    }
    fn setting(&self, _: &str) -> Option<String> {
        None
    }
    fn set_setting(&self, _: &str, _: &str) {}
}

fn drive_with(fake: &Rc<Fake>, open_dir: Option<&str>) -> egui_kittest::Harness<'static, Home> {
    let mut home = Home::with_store(Backend(fake.clone()));
    home.open_dir = open_dir.map(str::to_string);
    let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(1280.0, 800.0)).build_ui_state(
        |ui, home: &mut Home| {
            home.frame_for_test(ui);
        },
        home,
    );
    settle(&mut h);
    h
}

fn drive(fake: &Rc<Fake>) -> egui_kittest::Harness<'static, Home> {
    drive_with(fake, None)
}

fn settle(h: &mut egui_kittest::Harness<'static, Home>) {
    for _ in 0..8 {
        h.step();
    }
}

fn posts(fake: &Fake) -> Vec<String> {
    fake.calls.borrow().iter().filter(|(m, u)| *m == Method::Post && u.starts_with("api/new")).map(|(_, u)| u.clone()).collect()
}

fn pick_new_row(h: &mut egui_kittest::Harness<'static, Home>, row: &str) {
    h.get_by_label("New").click();
    settle(h);
    h.get_all_by_label(row).last().unwrap_or_else(|| panic!("the New menu has {row}")).click();
    settle(h);
}

fn popup_kind(h: &egui_kittest::Harness<'static, Home>) -> Option<NewKind> {
    h.state().new_popup.as_ref().map(|p| p.state.kind)
}

/// 14: each New row opens the popup of its kind, saving in the folder shown.
#[test]
fn t14_each_new_row_opens_the_popup_in_the_folder_shown() {
    for (row, kind) in [("New document", NewKind::Document), ("New spreadsheet", NewKind::Spreadsheet), ("New presentation", NewKind::Presentation)] {
        let fake = Rc::new(Fake::default());
        let mut h = drive(&fake);
        h.state_mut().view = Some(View::Mine("Docs".into()));
        settle(&mut h);
        pick_new_row(&mut h, row);
        assert_eq!(popup_kind(&h), Some(kind), "{row} opens its popup");
        assert_eq!(h.state().new_popup.as_ref().map(|p| p.state.folder.clone()), Some("Docs".to_string()), "{row} saves in the folder shown");
        h.get_by_label(kind.title());
        assert!(posts(&fake).is_empty(), "opening the popup makes nothing");
    }
}

/// 15: the app-home pills open the popup saving in My files.
#[test]
fn t15_app_home_pills_save_in_my_files() {
    for (api, kind) in [("doc", NewKind::Document), ("sheet", NewKind::Spreadsheet), ("slides", NewKind::Presentation)] {
        let fake = Rc::new(Fake::default());
        let mut h = drive(&fake);
        let ctx = h.ctx.clone();
        h.state_mut().kind_new(&ctx, api);
        settle(&mut h);
        assert_eq!(popup_kind(&h), Some(kind));
        assert_eq!(h.state().new_popup.as_ref().map(|p| p.state.folder.clone()), Some(String::new()), "My files");
    }
}

/// 16: Create sends one POST api/new with kind, name, folder, template and token; the answer opens the file.
#[test]
fn t16_create_posts_once_and_opens_the_file() {
    let fake = Rc::new(Fake::default());
    let mut h = drive(&fake);
    h.state_mut().view = Some(View::Mine("Docs".into()));
    settle(&mut h);
    pick_new_row(&mut h, "New document");
    {
        let p = h.state_mut().new_popup.as_mut().expect("popup");
        let c = p.choices.clone();
        p.state.pick(1, &c);
    }
    settle(&mut h);
    let template = h.state().new_popup.as_ref().map(|p| p.choices[p.state.picked - 1].key.clone()).unwrap_or_default();
    assert!(!template.is_empty(), "a template is picked");
    let template_name = h.state().new_popup.as_ref().map(|p| p.state.name.clone()).unwrap_or_default();
    h.get_by_label("Create").click();
    settle(&mut h);
    let sent = posts(&fake);
    assert_eq!(sent.len(), 1, "one request: {sent:?}");
    let q = &sent[0];
    assert!(q.contains("kind=doc") && q.contains("folder=Docs"), "{q}");
    // Picking a template renames the untouched name after it (new_dialog.rs pick).
    let name = h.state().new_popup.as_ref().map(|_| template_name.replace(' ', "%20")).unwrap_or_default();
    assert!(q.contains(&format!("name={name}")), "{q}");
    assert!(q.contains(&format!("template={template}")), "{q}");
    let token = q.split("token=").nth(1).unwrap_or("");
    assert_eq!(token.len(), 16, "token: {q}");
    assert_eq!(*fake.opened.borrow(), ["f1"], "the made file opens in this tab");
    assert!(h.state().new_popup.is_none(), "the popup is gone");
}

/// 17: Cancel makes nothing.
#[test]
fn t17_cancel_sends_nothing() {
    let fake = Rc::new(Fake::default());
    let mut h = drive(&fake);
    pick_new_row(&mut h, "New spreadsheet");
    assert!(h.state().new_popup.is_some());
    h.get_by_label("Cancel").click();
    settle(&mut h);
    assert!(h.state().new_popup.is_none(), "closed");
    assert!(posts(&fake).is_empty(), "no request");
    assert!(fake.opened.borrow().is_empty());
}

/// 18: a view-only default folder falls back to My files, with a note.
#[test]
fn t18_view_only_default_falls_back_to_my_files() {
    let fake = Rc::new(Fake::default());
    let mut h = drive(&fake);
    let ctx = h.ctx.clone();
    h.state_mut().open_new(&ctx, NewKind::Document, "Shared");
    settle(&mut h);
    let p = h.state().new_popup.as_ref().expect("popup");
    assert_eq!(p.state.folder, "", "My files");
    assert_eq!(p.fell_back_from.as_deref(), Some("Shared"));
    h.get_by_label_contains("You can only view");
}

/// 20: a refusal keeps the popup with its words; a network error says offline; Create again reuses the token.
#[test]
fn t20_failures_keep_the_popup_and_the_token() {
    let fake = Rc::new(Fake::default());
    fake.answers.borrow_mut().push_back(Ok((403, br#"{"error":"You can only view that folder."}"#.to_vec())));
    fake.answers.borrow_mut().push_back(Err("network down".into()));
    let mut h = drive(&fake);
    pick_new_row(&mut h, "New document");
    h.get_by_label("Create").click();
    settle(&mut h);
    assert!(matches!(h.state().new_popup.as_ref().map(|p| &p.state.phase), Some(Phase::Failed(w)) if w != OFFLINE), "403 words kept");
    h.get_by_label("Create").click();
    settle(&mut h);
    assert!(matches!(h.state().new_popup.as_ref().map(|p| &p.state.phase), Some(Phase::Failed(w)) if w == OFFLINE), "offline words");
    h.get_by_label("Create").click();
    settle(&mut h);
    let sent = posts(&fake);
    assert_eq!(sent.len(), 3, "{sent:?}");
    let tokens: Vec<&str> = sent.iter().map(|q| q.split("token=").nth(1).unwrap_or("")).collect();
    assert!(tokens[0].len() == 16 && tokens.iter().all(|t| *t == tokens[0]), "same token each try: {tokens:?}");
    assert_eq!(*fake.opened.borrow(), ["f1"], "the third try worked");
}

/// Card 293 S9 (desktop): `--home --new sheet|doc|slides` opens the same popup on the first frame, with the
/// templates among its cards, saving in My files; Create posts once; an unknown kind opens nothing.
#[test]
fn s9_desktop_home_new_opens_the_popup_with_the_templates() {
    for (word, kind) in [("sheet", NewKind::Spreadsheet), ("doc", NewKind::Document), ("slides", NewKind::Presentation)] {
        let fake = Rc::new(Fake::default());
        let mut home = Home::with_store(Backend(fake.clone()));
        home.ask_new(word);
        let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(1280.0, 800.0)).build_ui_state(
            |ui, home: &mut Home| {
                home.frame_for_test(ui);
            },
            home,
        );
        settle(&mut h);
        assert_eq!(popup_kind(&h), Some(kind), "{word}");
        assert_eq!(h.state().new_popup.as_ref().map(|p| p.state.folder.clone()), Some(String::new()), "My files");
        h.get_by_label(kind.title());
        h.get_by_label("Blank");
        assert!(posts(&fake).is_empty(), "opening makes nothing");
        // Asked for once: closing it and drawing more frames does not bring it back.
        h.state_mut().new_popup = None;
        settle(&mut h);
        assert!(popup_kind(&h).is_none(), "{word} opens once");
    }
    let fake = Rc::new(Fake::default());
    let mut home = Home::with_store(Backend(fake));
    home.ask_new("nonsense");
    let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(1280.0, 800.0)).build_ui_state(
        |ui, home: &mut Home| {
            home.frame_for_test(ui);
        },
        home,
    );
    settle(&mut h);
    assert!(popup_kind(&h).is_none());
}

/// 21: `?new=doc&dir=X` opens the popup in X at arrival; the address parameter is dropped cleanly.
#[test]
fn t21_start_new_opens_the_popup_in_the_named_folder() {
    let fake = Rc::new(Fake { search: "?test&new=doc&dir=Docs", ..Default::default() });
    let h = drive(&fake);
    assert_eq!(popup_kind(&h), Some(NewKind::Document));
    assert_eq!(h.state().new_popup.as_ref().map(|p| p.state.folder.clone()), Some("Docs".to_string()));
    let fake = Rc::new(Fake { search: "?new=sheet", ..Default::default() });
    let h = drive(&fake);
    assert_eq!(popup_kind(&h), Some(NewKind::Spreadsheet));
    assert_eq!(h.state().new_popup.as_ref().map(|p| p.state.folder.clone()), Some(String::new()), "no dir = My files");
    let fake = Rc::new(Fake { search: "?new=nonsense", ..Default::default() });
    assert!(drive(&fake).state().new_popup.is_none());
    use crate::store::without_param;
    assert_eq!(without_param("?a=1&new=doc&dir=X", "new"), "?a=1&dir=X");
    assert_eq!(without_param("?new=doc", "new"), "");
    // The page decides home-or-editor from the address: the popup links must stay on the home screen.
    use super::super::wanted_for;
    assert!(wanted_for("?test&new=doc&dir=claude%2Fa%20b"));
    assert!(wanted_for("?new=slides") && wanted_for("") && wanted_for("?dir=X"));
    assert!(!wanted_for("?new=1") && !wanted_for("?file=x") && !wanted_for("?folder=y"));
    assert_eq!(crate::store::param("?dir=claude%2Fa%20b&x=1", "dir").as_deref(), Some("claude/a b"));
}

/// Card 293 S7: the New menu has no "From a template…" row, and the Docs popup offers the cards
/// (Blank first, then the templates) in its place.
#[test]
fn s7_templates_live_in_the_popup_not_the_menu() {
    let fake = Rc::new(Fake::default());
    let mut h = drive(&fake);
    h.get_by_label("New").click();
    settle(&mut h);
    assert!(h.query_by_label("From a template…").is_none(), "the gallery row is gone");
    h.get_all_by_label("New document").last().unwrap().click();
    settle(&mut h);
    for card in ["Blank", "CV", "Letter", "Meeting notes", "Report"] {
        h.get_by_label(card);
    }
    h.get_by_label("CV").click();
    settle(&mut h);
    h.get_by_label("Create").click();
    settle(&mut h);
    let sent = posts(&fake);
    assert_eq!(sent.len(), 1, "{sent:?}");
    assert!(sent[0].contains("&template=cv&") && sent[0].contains("name=CV&"), "{}", sent[0]);
}

/// Review fix 3: an answer for a cancelled popup, or for an older ask, is ignored.
#[test]
fn s7_a_late_answer_for_another_ask_is_ignored() {
    let fake = Rc::new(Fake::default());
    fake.answers.borrow_mut().push_back(Err("network down".into()));
    let mut h = drive(&fake);
    pick_new_row(&mut h, "New document");
    h.get_by_label("Create").click();
    settle(&mut h);
    let old = h.state().new_popup.as_ref().unwrap().state.token.clone();
    h.get_by_label("Cancel").click();
    settle(&mut h);
    assert!(h.state().new_popup.is_none());
    h.state_mut().new_made(&egui::Context::default(), &old, Ok(("late".into(), "x.docx".into())));
    assert!(fake.opened.borrow().is_empty(), "nothing opens for a cancelled popup");
    // A second popup is not closed by the first one's answer.
    pick_new_row(&mut h, "New spreadsheet");
    h.state_mut().new_made(&egui::Context::default(), &old, Ok(("late".into(), "x.docx".into())));
    assert!(h.state().new_popup.is_some() && fake.opened.borrow().is_empty());
}

/// Review fix 2, through the home screen: a retry after a lost reply keeps the token; after the
/// name is changed the ask carries a fresh one.
#[test]
fn s7_changed_name_after_a_lost_reply_uses_a_fresh_token() {
    let fake = Rc::new(Fake::default());
    fake.answers.borrow_mut().push_back(Err("network down".into()));
    fake.answers.borrow_mut().push_back(Err("network down".into()));
    let mut h = drive(&fake);
    pick_new_row(&mut h, "New document");
    h.get_by_label("Create").click();
    settle(&mut h);
    h.get_by_label("Create").click();
    settle(&mut h);
    h.state_mut().new_popup.as_mut().unwrap().state.name = "Plans".into();
    settle(&mut h);
    h.get_by_label("Create").click();
    settle(&mut h);
    let tok: Vec<String> = posts(&fake).iter().map(|q| q.split("token=").nth(1).unwrap_or("").to_string()).collect();
    assert_eq!(tok.len(), 3, "{tok:?}");
    assert_eq!(tok[0], tok[1], "plain retry");
    assert_ne!(tok[1], tok[2], "a changed name is a new ask");
}

/// Card 293 S6, tests 15/16 for boards (fail-first: on main the Kanban pill opened the old
/// full-page create screen and natively did nothing): the pill opens the board popup in My files
/// with no "Start from" row; Create sends one `api/new` with kind=board and opens what it made.
#[test]
fn s6_board_pill_opens_the_popup_and_create_makes_one_board() {
    let fake = Rc::new(Fake::default());
    fake.answers.borrow_mut().push_back(Ok((201, br#"{"id":"b1","name":"Untitled board.kanban"}"#.to_vec())));
    let mut h = drive(&fake);
    let ctx = h.ctx.clone();
    h.state_mut().kind_new(&ctx, "board");
    settle(&mut h);
    assert_eq!(popup_kind(&h), Some(NewKind::Board));
    assert_eq!(h.state().new_popup.as_ref().map(|p| p.state.folder.clone()), Some(String::new()), "My files");
    h.get_by_label("New Kanban board");
    assert!(h.query_by_label("Start from").is_none() && h.query_by_label("Number cards").is_none(), "no templates for boards (Q3+Q6)");
    h.get_by_label("Create").click();
    settle(&mut h);
    // A second press (double click) must not make a second board; the popup may already be gone.
    if let Some(b) = h.query_by_label("Create") {
        b.click();
    }
    settle(&mut h);
    let sent = posts(&fake);
    assert_eq!(sent.len(), 1, "one request: {sent:?}");
    assert!(sent[0].contains("kind=board") && sent[0].contains("name=Untitled%20board"), "{}", sent[0]);
    assert_eq!(*fake.opened.borrow(), ["b1"], "the made board opens");
    assert!(h.state().new_popup.is_none());
}

/// Card 293 S6, test 17 for boards: Cancel makes nothing, and `?new=board` opens the board popup.
#[test]
fn s6_board_cancel_makes_nothing_and_the_address_opens_it() {
    let fake = Rc::new(Fake { search: "?test&new=board&dir=Docs", ..Default::default() });
    let mut h = drive(&fake);
    assert_eq!(popup_kind(&h), Some(NewKind::Board));
    assert_eq!(h.state().new_popup.as_ref().map(|p| p.state.folder.clone()), Some("Docs".to_string()));
    h.get_by_label("Cancel").click();
    settle(&mut h);
    assert!(h.state().new_popup.is_none(), "closed");
    assert!(posts(&fake).is_empty() && fake.opened.borrow().is_empty(), "nothing made or opened");
}

// Card 629: templates of your own.

fn with_files() -> Rc<Fake> {
    let fake = Rc::new(Fake::default());
    let file = |id: &str, name: &str, folder: &str, owner: &str, role: &str| serde_json::json!({"id": id, "name": name, "folder": folder, "owner": owner, "role": role, "size": 4, "modified": 1, "version": "1-1"});
    *fake.listing.borrow_mut() = Some(serde_json::json!({
        "space": "ada", "admin": false,
        "files": [
            file("d1", "Club letter.docx", "ada/Letters", "ada", "owner"),
            file("t1", "Club letter.dotx", "ada/Letters", "ada", "owner"),
            file("x1", "Budget.xlsx", "ada/Letters", "ada", "owner"),
            file("s1", "Rota.docx", "bob/Private", "bob", "view"),
        ],
        "folders": ["ada", "ada/Letters"],
        "folder_info": {"ada": {"id": "r0", "owner": "ada"}, "ada/Letters": {"id": "r1", "owner": "ada"}},
        "shared": {"folders": [], "files": ["s1"], "roles": {}},
        "people": [{"username": "ada", "name": "Ada"}, {"username": "bob", "name": "Bob"}],
    }));
    fake
}

fn in_letters(fake: &Rc<Fake>) -> egui_kittest::Harness<'static, Home> {
    let mut h = drive(fake);
    h.state_mut().go_folder("ada/Letters");
    settle(&mut h);
    h
}

fn press(h: &mut egui_kittest::Harness<'static, Home>, at: egui::Pos2, button: egui::PointerButton) {
    h.event(egui::Event::PointerMoved(at));
    settle(h);
    for pressed in [true, false] {
        h.event(egui::Event::PointerButton { pos: at, button, pressed, modifiers: egui::Modifiers::NONE });
        // Not the 8 frames of `settle`: a button held for 2 s is no click.
        h.step();
        h.step();
    }
    settle(h);
}

/// The rows of the right-click menu of the file shown as `target`.
fn menu_of(h: &mut egui_kittest::Harness<'static, Home>, target: &str) -> Vec<String> {
    let c = crate::house::targets(&h.ctx)[target].clone();
    let at = egui::pos2(c[0].as_f64().expect("x") as f32, c[1].as_f64().expect("y") as f32);
    press(h, at, egui::PointerButton::Secondary);
    h.state().menu_rects.iter().map(|(l, _)| l.clone()).collect()
}

fn pick(h: &mut egui_kittest::Harness<'static, Home>, label: &str) {
    let r = h.state().menu_rects.iter().find(|(l, _)| l == label).map(|(_, r)| *r).unwrap_or_else(|| panic!("no {label}"));
    press(h, r.center(), egui::PointerButton::Primary);
}

/// The rows: a document can become a template, a template can also be used; other files have neither.
#[test]
fn the_right_click_menu_offers_templates_for_word_files_only() {
    for (target, from, save) in [("item:Club letter.docx", false, true), ("item:Club letter.dotx", true, true), ("item:Budget.xlsx", false, false)] {
        let mut h = in_letters(&with_files());
        let rows = menu_of(&mut h, target);
        assert!(!rows.is_empty(), "{target}: a menu");
        assert_eq!(rows.iter().any(|l| l == "New document from it"), from, "{target}: {rows:?}");
        assert_eq!(rows.iter().any(|l| l == "Save as template"), save, "{target}: {rows:?}");
    }
}

/// Save as template: beside the file, one post, the message with the server's name, and nothing opens.
#[test]
fn save_as_template_saves_beside_the_file_and_opens_nothing() {
    let fake = with_files();
    fake.answers.borrow_mut().push_back(Ok((201, r#"{"id":"n1","name":"Club letter (2).dotx"}"#.into())));
    let mut h = in_letters(&fake);
    menu_of(&mut h, "item:Club letter.docx");
    pick(&mut h, "Save as template");
    let p = h.state().new_popup.as_ref().expect("the window");
    assert_eq!((p.state.name.as_str(), p.state.place.as_str(), p.state.folder.as_str()), ("Club letter", "ada", "Letters"));
    h.get_by_label("Save as template");
    let lists = |f: &Fake| f.calls.borrow().iter().filter(|(m, u)| *m == Method::Get && u == "api/files").count();
    let before = lists(&fake);
    h.get_by_label("Save").click();
    settle(&mut h);
    let sent = posts(&fake);
    assert_eq!(sent.len(), 1, "{sent:?}");
    assert!(sent[0].contains("&template=file%3Ad1&as=template&token="), "{sent:?}");
    assert!(sent[0].contains("folder=ada%2FLetters"), "{sent:?}");
    assert!(h.state().new_popup.is_none(), "the window closed");
    assert!(fake.opened.borrow().is_empty(), "nothing opens");
    assert!(lists(&fake) > before, "the list is read again");
    let said = starbase_design::ui::message_bar::current(&h.ctx).expect("a message");
    assert_eq!(said.text, "Saved as a template: “Club letter (2)”. To use it, right-click it in Drive and choose New document from it.");
}

/// Somebody else's file, whose folder I don't see: the template goes in My files, not beside it.
#[test]
fn a_shared_file_s_template_is_saved_in_my_files() {
    let fake = with_files();
    let mut h = in_letters(&fake);
    let ctx = h.ctx.clone();
    h.state_mut().open_save_template(&ctx, "s1");
    settle(&mut h);
    let p = h.state().new_popup.as_ref().expect("the window");
    assert_eq!((p.state.name.as_str(), p.state.place.as_str(), p.state.folder.as_str()), ("Rota", "ada", ""));
}

/// New document from it: always My files at first, no note about it; the new document opens once.
#[test]
fn a_new_document_from_a_template_starts_in_my_files_and_opens() {
    let fake = with_files();
    fake.answers.borrow_mut().push_back(Ok((201, r#"{"id":"n2","name":"Club letter.docx"}"#.into())));
    let mut h = in_letters(&fake);
    menu_of(&mut h, "item:Club letter.dotx");
    pick(&mut h, "New document from it");
    let p = h.state().new_popup.as_ref().expect("the window");
    assert_eq!((p.state.name.as_str(), p.state.place.as_str(), p.state.folder.as_str()), ("Club letter", "ada", ""));
    assert!(p.fell_back_from.is_none(), "no note");
    h.get_by_label("Create").click();
    settle(&mut h);
    let sent = posts(&fake);
    assert_eq!(sent.len(), 1, "{sent:?}");
    assert!(sent[0].contains("&template=file%3At1&token=") && !sent[0].contains("&as="), "{sent:?}");
    assert_eq!(*fake.opened.borrow(), ["n2"]);
}

/// A refusal keeps the window with the server's words; no answer names the Save button; the token stays.
#[test]
fn a_refused_template_keeps_the_window_and_the_token() {
    let fake = with_files();
    fake.answers.borrow_mut().push_back(Ok((422, r#"{"error":"This file is signed, so it can't be a template."}"#.into())));
    fake.answers.borrow_mut().push_back(Err("network down".into()));
    let mut h = in_letters(&fake);
    menu_of(&mut h, "item:Club letter.docx");
    pick(&mut h, "Save as template");
    h.get_by_label("Save").click();
    settle(&mut h);
    h.get_by_label("This file is signed, so it can't be a template.");
    h.get_by_label("Save").click();
    settle(&mut h);
    h.get_by_label("Could not reach Starbase. Nothing was lost: press Save to try again.");
    let sent = posts(&fake);
    assert_eq!(sent.len(), 2);
    assert_eq!(sent[0], sent[1], "the same request, the same token");
    assert!(starbase_design::ui::message_bar::current(&h.ctx).is_none(), "nothing was said to be saved");
}

/// The answer to a window that was closed says and opens nothing.
#[test]
fn a_late_answer_after_cancel_does_nothing() {
    let fake = with_files();
    let mut h = in_letters(&fake);
    let ctx = h.ctx.clone();
    h.state_mut().open_save_template(&ctx, "d1");
    settle(&mut h);
    h.state_mut().new_made(&ctx, "another-token", Ok(("n9".into(), "Old.dotx".into())));
    assert!(h.state().new_popup.is_some(), "the window of now stays");
    assert!(starbase_design::ui::message_bar::current(&h.ctx).is_none());
    assert!(fake.opened.borrow().is_empty());
}

/// Only templates carry the mark, in the grid, the list and what I'm sharing; it stands after the name.
#[test]
fn only_templates_carry_the_mark() {
    for list in [false, true] {
        let mut h = in_letters(&with_files());
        h.state_mut().list = list;
        settle(&mut h);
        let t = crate::house::targets(&h.ctx);
        let marks: Vec<&String> = t.as_object().expect("targets").keys().filter(|k| k.starts_with("drive:template-mark:")).collect();
        assert_eq!(marks, ["drive:template-mark:Club letter"], "list {list}");
    }
    // What I'm sharing: a template and a document of the same name.
    let fake = with_files();
    if let Some(l) = fake.listing.borrow_mut().as_mut() {
        for i in [0, 1] {
            l["files"][i]["shared"] = true.into();
            l["files"][i]["sharing"] = serde_json::json!({"people": [{"username": "bob", "role": "view"}], "link": "none", "public": false});
        }
    }
    let mut h = in_letters(&fake);
    h.state_mut().navigate(View::Sharing);
    settle(&mut h);
    let t = crate::house::targets(&h.ctx);
    let row = |id: &str| t[&format!("sharing:row:{id}")][1].as_f64().expect("y");
    let mark = t["drive:template-mark:Club letter"][1].as_f64().expect("y");
    assert!((mark - row("t1")).abs() < 2.0 && (mark - row("d1")).abs() > 2.0, "the mark stands in the template's row");
}
