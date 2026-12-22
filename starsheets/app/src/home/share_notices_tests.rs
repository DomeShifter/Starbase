//! Card 355 S6 in Drive: the reply of `GET api/share-notices` (copied from the server's
//! sharenotices.rs `shown`), the toast, and what Open and Dismiss do.
use super::*;
use starbase_design::ui::message_bar;
use starbase_design::ui::share_notice::{Action, parse};

const REPLY: &str = r#"{"notices":[{"item":"folder","key":"d2","name":"Plans","by":"Bo","role":"view","at":1796954622500},{"item":"file","key":"f1","name":"Budget.xlsx","by":"Ada","role":"edit","at":1796954622401}]}"#;

fn home() -> Home {
    let mut h = Home { accounts: true, space: "me".into(), ..Default::default() };
    h.shared_folders = vec!["~d2/Plans".into()];
    h
}

fn text(ctx: &egui::Context) -> Option<String> {
    message_bar::current(ctx).map(|m| m.text)
}

#[test]
fn the_notice_shows_as_a_toast_with_open_and_dismiss_and_a_failed_get_shows_nothing() {
    let ctx = egui::Context::default();
    let mut h = home();
    h.share_notices_arrived(&ctx, None);
    assert!(text(&ctx).is_none(), "a failed GET: nothing");
    let list = parse(&serde_json::from_str(REPLY).unwrap());
    h.share_notices_arrived(&ctx, Some(list));
    let m = message_bar::current(&ctx).expect("a toast");
    assert_eq!(m.text, "Bo shared Plans with you");
    assert_eq!((m.action.as_deref(), m.second.as_deref()), (Some("Open"), Some("Dismiss")));
    assert_eq!(h.drv.share_notices.snapshot()["waiting"], 1);
}

#[test]
fn open_goes_to_the_folder_and_dismiss_stays_where_it_is() {
    let ctx = egui::Context::default();
    let n = parse(&serde_json::from_str(REPLY).unwrap());
    let mut h = home();
    h.share_notice_acted(&ctx, Action::Dismiss(n[0].clone()));
    assert!(h.view.is_none(), "Dismiss opens nothing");
    h.share_notice_acted(&ctx, Action::Open(n[0].clone()));
    assert_eq!(h.view, Some(View::Shared(Some("~d2/Plans".into()))), "Open goes into the shared folder");
}

// ---- Card 355 S6b follow-ups (#1104 review): Dismiss-only kinds, the two notices never push each
// other out, and Open on a file. Replies are the server's own (sharenotices.rs `shown`, api/drives).

/// A store that records what the home asked of it: calls (method, url, body) and opened files.
#[derive(Default)]
struct Rec {
    calls: std::cell::RefCell<Vec<(Method, String, Option<Vec<u8>>)>>,
    opened: std::cell::RefCell<Vec<(String, String)>>,
}

impl crate::store::Store for Rec {
    fn call(&self, _: &egui::Context, method: Method, url: &str, body: Option<Vec<u8>>, done: crate::store::Done) {
        self.calls.borrow_mut().push((method, url.to_string(), body));
        // The file list answers as the server's does (an empty Drive); the rest `{}`.
        let reply: &[u8] = if url == "api/files" { br#"{"files":[],"folders":[]}"# } else { b"{}" };
        done(Ok((200, reply.to_vec())));
    }
    fn has_photos(&self) -> bool {
        true
    }
    fn open(&self, id: &str, name: &str) -> Result<(), String> {
        self.opened.borrow_mut().push((id.to_string(), name.to_string()));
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
}

const DRIVE_REPLY: &str = r#"{"drives":[{"id":"d3608b3f","members":3,"name":"Family","role":"viewer"}],"notices":[{"kind":"added","drive":"d3608b3f","name":"Family","by":"ann","at":1765400000000}]}"#;
const ALBUM_REPLY: &str = r#"{"notices":[{"item":"album","key":"ada/a1","name":"Holiday","by":"Ada","role":"view","at":1796954622450},{"item":"file","key":"f1","name":"Budget.xlsx","by":"Ada","role":"edit","at":1796954622401}]}"#;

fn rec_home() -> (Rc<Rec>, egui_kittest::Harness<'static, Home>) {
    let rec = Rc::new(Rec::default());
    let mut home = Home::with_store(crate::store::Backend(rec.clone()));
    home.accounts = true;
    let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(1280.0, 800.0)).build_ui_state(
        |ui, home: &mut Home| {
            // The app shell draws the message bar each frame (before the home's notice code reads its clicks).
            message_bar::show_editor(ui.ctx());
            home.frame_for_test(ui);
        },
        home,
    );
    for _ in 0..4 {
        h.step();
    }
    (rec, h)
}

fn steps(h: &mut egui_kittest::Harness<'static, Home>) {
    for _ in 0..10 {
        h.step();
    }
}

fn shown(h: &egui_kittest::Harness<'static, Home>) -> Option<(String, bool)> {
    message_bar::current(&h.ctx).map(|m| (m.text, m.second.is_some()))
}

fn deletes(rec: &Rec) -> Vec<serde_json::Value> {
    rec.calls.borrow().iter().filter(|c| c.0 == Method::Delete).filter_map(|c| serde_json::from_slice(c.2.as_ref()?).ok()).collect()
}

#[test]
fn kittest_share_notice_an_album_opens_in_photos_and_a_file_opens() {
    use egui_kittest::kittest::Queryable;
    let (rec, mut h) = rec_home();
    h.state_mut().space = "bob".into();
    crate::fonts::install();
    h.ctx.set_fonts(gridcraft_ui_egui::theme::font_definitions());
    let ctx = h.ctx.clone();
    // The app has started (`logic` runs before every frame; its first run reads Photos' setting).
    for _ in 0..3 {
        h.state_mut().logic(&ctx);
        h.step();
    }
    // As in the real app the person is in Drive when the notice shows (a loaded view).
    h.state_mut().view = Some(View::Mine("bob".into()));
    let list = parse(&serde_json::from_str(ALBUM_REPLY).unwrap());
    h.state_mut().share_notices_arrived(&ctx, Some(list));
    steps(&mut h);
    let m = message_bar::current(&h.ctx).expect("the album notice");
    assert_eq!(
        (m.text.as_str(), m.action.as_deref(), m.second.as_deref()),
        ("Ada shared Holiday with you", Some("Open"), Some("Dismiss")),
        "an album can be opened now"
    );
    h.get_by_label("Open").click();
    // The app's driver runs `logic` before every frame (answers reach Photos there).
    for _ in 0..10 {
        h.state_mut().logic(&ctx);
        h.step();
    }
    assert!(h.state().photos.on, "Open goes into Photos");
    assert_eq!(h.state().photos.alb.tab, photos::albums::Tab::Albums, "on the Albums page");
    let asked: Vec<String> = rec.calls.borrow().iter().filter(|c| c.0 == Method::Get).map(|c| c.1.clone()).collect();
    let ph = &h.state().photos;
    assert!(
        asked.iter().any(|u| u == "api/photos/albums/ada/a1"),
        "and that album (owner/id) is asked for: {asked:?}, open={:?}",
        ph.open_album().map(|c| c.id)
    );
    assert_eq!(deletes(&rec), [serde_json::json!({"item": "album", "key": "ada/a1"})], "clearing exactly that notice");
    // The file notice is next: Dismiss clears it and opens nothing.
    assert_eq!(shown(&h), Some(("Ada shared Budget.xlsx with you".into(), true)));
    h.get_by_label("Dismiss").click();
    steps(&mut h);
    assert!(rec.opened.borrow().is_empty());
    assert_eq!(deletes(&rec)[1], serde_json::json!({"item": "file", "key": "f1"}));
}

#[test]
fn kittest_share_notice_an_unknown_kind_is_never_opened() {
    let (rec, mut h) = rec_home();
    let ctx = h.ctx.clone();
    let n = parse(&serde_json::from_str(r#"{"notices":[{"item":"future","key":"x1","name":"Thing","by":"Bo"}]}"#).unwrap());
    assert!(!starbase_design::ui::share_notice::drive_can_open(&n[0]), "no Open is offered for it");
    // The home's own boot (logic now runs every frame) already chose a page; a forced Open must not move it.
    let before = h.state().view.clone();
    h.state_mut().share_notice_acted(&ctx, Action::Open(n[0].clone()));
    assert!(rec.opened.borrow().is_empty() && h.state().view == before, "even a forced Open opens nothing");
}

#[test]
fn kittest_share_notice_and_the_added_you_notice_wait_for_each_other_in_both_orders() {
    use egui_kittest::kittest::Queryable;
    // Share notice on show first: the drive notice waits, then shows after Dismiss.
    let (_rec, mut h) = rec_home();
    let ctx = h.ctx.clone();
    let list = parse(&serde_json::from_str(REPLY).unwrap());
    h.state_mut().share_notices_arrived(&ctx, Some(list));
    h.state_mut().drive_notice_arrived(&ctx, drives::parse_notices(&serde_json::from_str(DRIVE_REPLY).unwrap()));
    steps(&mut h);
    assert_eq!(shown(&h).map(|s| s.0), Some("Bo shared Plans with you".into()), "the share notice was not pushed out");
    assert!(h.state().drv.drive_notice.is_none() && h.state().drv.drive_notice_queue.len() == 1, "the drive notice waits");
    h.get_by_label("Dismiss").click();
    steps(&mut h);
    let texts: Vec<_> = {
        let mut seen = vec![shown(&h).unwrap().0];
        for _ in 0..4 {
            if shown(&h).is_none() {
                break;
            }
            h.get_by_label("Dismiss").click();
            steps(&mut h);
            if let Some(s) = shown(&h) {
                seen.push(s.0);
            }
        }
        seen
    };
    assert!(texts.iter().any(|t| t.ends_with("added you to the shared drive Family")), "both were shown, one after the other: {texts:?}");
    assert!(shown(&h).is_none(), "nothing left");
    // Drive notice on show first: the share notice waits.
    let (_rec, mut h) = rec_home();
    let ctx = h.ctx.clone();
    h.state_mut().drive_notice_arrived(&ctx, drives::parse_notices(&serde_json::from_str(DRIVE_REPLY).unwrap()));
    steps(&mut h);
    let list = parse(&serde_json::from_str(REPLY).unwrap());
    h.state_mut().share_notices_arrived(&ctx, Some(list));
    steps(&mut h);
    assert!(shown(&h).unwrap().0.ends_with("added you to the shared drive Family"), "the drive notice was not pushed out");
    h.get_by_label("Dismiss").click();
    steps(&mut h);
    assert_eq!(shown(&h).map(|s| s.0), Some("Bo shared Plans with you".into()), "the share notice's turn came without a new fetch");
}

#[test]
fn kittest_share_notice_the_added_you_notice_goes_back_in_line_when_another_message_takes_the_bar() {
    use egui_kittest::kittest::Queryable;
    let (_rec, mut h) = rec_home();
    let ctx = h.ctx.clone();
    h.state_mut().drive_notice_arrived(&ctx, drives::parse_notices(&serde_json::from_str(DRIVE_REPLY).unwrap()));
    steps(&mut h);
    assert!(shown(&h).unwrap().0.ends_with("added you to the shared drive Family"), "positive control: it was showing");
    // Something else (an Undo bar) takes the bar before it was read.
    message_bar::say(&ctx, "other", "Moved to Reports", Some("Undo"));
    steps(&mut h);
    assert_eq!(h.state().drv.drive_notice_queue.len(), 1, "the notice is waiting again, not lost");
    assert!(h.state().drv.drive_notice.is_none());
    assert_eq!(shown(&h).map(|s| s.0), Some("Moved to Reports".into()), "the other message was not pushed out either");
    h.get_by_label("Undo").click();
    steps(&mut h);
    let m = shown(&h).expect("its turn");
    assert!(m.0.starts_with("Ann added you") || m.0.ends_with("added you to the shared drive Family"), "{m:?}");
}
