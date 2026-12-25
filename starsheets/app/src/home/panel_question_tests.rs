//! The details panel's two questions ("Stop sharing?", "Turn off the public link?") belong to the
//! item they were asked for. Before: Bob deletes the file while Ada's question about it is open,
//! the question waits unseen, comes back over the next file with that file's name and people, and
//! Yes goes to the deleted file's address while the file it names stays shared.

use std::rc::Rc;

use serde_json::{Value, json};

use super::Item;
use super::driver::{Driver, FakeServer, Reply};
use super::panel::{TAB_SHARING, share_addresses};
use crate::house;
use crate::store::{Method, enc};

const STOP: &str = "sharing:confirm:ok";
const LINK_OFF: &str = "sharing:public:ok";

/// Plans.txt is shared with Bob, Menu.txt with Cleo; both have a public link.
fn file(id: &str, name: &str, with: &str) -> Value {
    json!({"changed_by": "ada", "folder": "ada", "id": id, "modified": 1796921719, "name": name, "owner": "ada", "role": "owner", "shared": false,
        "sharing": {"people": [{"username": with, "role": "edit"}], "link": "none", "public": true}, "size": 4, "starred": false, "version": "18eff2c8a4eef00b-4"})
}

fn folder(with: Option<&str>) -> Value {
    let sharing = with.map(|w| json!({"people": [{"username": w, "role": "view"}], "link": "none", "public": false}));
    json!({"colour": "", "id": "62d0cbcfad5e9b4f", "owner": "ada", "role": "owner", "shared": false, "sharing": sharing, "starred": false})
}

/// Ada's list; without `first`, Plans.txt and the folder Trips are gone.
fn list(first: bool) -> Value {
    let mut files = vec![file("b1", "Menu.txt", "cleo")];
    let mut folders = vec!["ada", "ada/Music"];
    let mut info = json!({"ada": folder(None), "ada/Music": folder(Some("cleo"))});
    if first {
        files.insert(0, file("a1", "Plans.txt", "bob"));
        folders.push("ada/Trips");
        info["ada/Trips"] = folder(Some("bob"));
    }
    json!({"admin": false, "extra_folders": [], "files": files, "folder_info": info, "folders": folders, "moving": {},
        "people": [{"colour": "", "name": "Ada", "username": "ada"}, {"colour": "", "name": "Bob", "username": "bob"}, {"colour": "", "name": "Cleo", "username": "cleo"}],
        "shared": {"files": [], "folders": [], "roles": {}}, "space": "ada"})
}

fn a() -> Item {
    Item::File("a1".into())
}

fn b() -> Item {
    Item::File("b1".into())
}

fn trips() -> Item {
    Item::Folder("ada/Trips".into())
}

fn music() -> Item {
    Item::Folder("ada/Music".into())
}

/// The panel's own reads get no answer: it shows the share the list gives.
fn world() -> (Rc<FakeServer>, Driver) {
    let s = FakeServer::new();
    s.on(Method::Get, "api/files", list(true));
    s.on_fn(Method::Get, "api/files/*", |_| Reply::Hold);
    s.on_fn(Method::Get, "api/folders/*", |_| Reply::Hold);
    let d = Driver::at_folder(&s, "ada");
    (s, d)
}

fn open(d: &mut Driver, item: Item) {
    let ctx = d.h.ctx.clone();
    d.home_mut().open_panel(&ctx, item, TAB_SHARING);
    d.frames(6);
}

/// Reads the list again; `first` as in [`list`].
fn read_again(s: &FakeServer, d: &mut Driver, first: bool) {
    s.on(Method::Get, "api/files", list(first));
    let ctx = d.h.ctx.clone();
    d.home_mut().refresh(&ctx);
    d.frames(6);
}

fn drawn(d: &Driver, target: &str) -> bool {
    house::targets(&d.h.ctx).get(target).is_some()
}

fn press(d: &mut Driver, target: &str) {
    let t = house::targets(&d.h.ctx);
    let c = t.get(target).unwrap_or_else(|| panic!("{target} is not drawn"));
    d.click_at(egui::pos2(c[0].as_f64().unwrap() as f32, c[1].as_f64().unwrap() as f32));
    d.frames(4);
}

/// Every sharing change sent: address and body.
fn sent(s: &FakeServer) -> Vec<(String, Value)> {
    let read = |r: super::driver::Req| (r.url, serde_json::from_slice(&r.body.unwrap_or_default()).unwrap_or_default());
    s.writes().into_iter().filter(|r| r.url.contains("/sharing")).map(read).collect()
}

/// No question on screen or waiting, and nothing was sent.
fn nothing_asked(s: &FakeServer, d: &Driver, yes: &str) {
    assert!(!drawn(d, yes), "the question is on screen");
    d.expect_no_text("Stop sharing?");
    d.expect_no_text("Turn off the public link?");
    assert!(d.home().panel.confirm_stop.is_none() && d.home().panel.confirm_public.is_none(), "a question waits unseen");
    assert_eq!(sent(s), vec![]);
}

#[test]
fn panel_question_gone_stop_sharing_when_the_file_is_deleted_and_another_opened() {
    let (s, mut d) = world();
    open(&mut d, a());
    press(&mut d, "sharing:stop:a1");
    d.expect_text("Bob (can change)");
    assert!(drawn(&d, STOP));
    read_again(&s, &mut d, false);
    assert!(d.home().details.is_none(), "the panel closed with its file");
    nothing_asked(&s, &d, STOP);
    open(&mut d, b());
    nothing_asked(&s, &d, STOP);
    // Control: asked for Menu.txt itself, Yes goes to Menu.txt with its own people.
    press(&mut d, "sharing:stop:b1");
    press(&mut d, STOP);
    assert_eq!(
        sent(&s),
        [("api/files/b1/sharing".into(), json!({"people": {"cleo": "remove"}, "everyone": "remove", "link": "none", "public": {"on": false}}))]
    );
}

#[test]
fn panel_question_gone_stop_sharing_when_the_folder_is_deleted_and_another_opened() {
    let (s, mut d) = world();
    open(&mut d, trips());
    press(&mut d, "sharing:stop:ada/Trips");
    assert!(drawn(&d, STOP));
    read_again(&s, &mut d, false);
    open(&mut d, music());
    nothing_asked(&s, &d, STOP);
    press(&mut d, "sharing:stop:ada/Music");
    press(&mut d, STOP);
    let sent = sent(&s);
    assert_eq!(sent.len(), 1);
    assert!(sent[0].0.starts_with("api/folders/sharing?path=ada") && sent[0].0.ends_with("Music"), "{sent:?}");
    assert_eq!(sent[0].1["people"], json!({"cleo": "remove"}));
}

#[test]
fn panel_question_gone_stop_sharing_when_another_item_is_opened_directly() {
    for (from, stop, to) in [(a(), "sharing:stop:a1", b()), (trips(), "sharing:stop:ada/Trips", music()), (a(), "sharing:stop:a1", trips())] {
        let (s, mut d) = world();
        open(&mut d, from);
        press(&mut d, stop);
        assert!(drawn(&d, STOP));
        open(&mut d, to);
        nothing_asked(&s, &d, STOP);
    }
}

#[test]
fn panel_question_gone_public_link_when_another_file_is_opened() {
    // Directly, and in the very frame that the deleted file's panel closed.
    for deleted in [false, true] {
        let (s, mut d) = world();
        open(&mut d, a());
        press(&mut d, "sharing:publicoff");
        assert!(drawn(&d, LINK_OFF));
        if deleted {
            d.home_mut().files.retain(|f| f.id != "a1");
            d.frames(1);
            assert!(d.home().details.is_none());
        }
        open(&mut d, b());
        nothing_asked(&s, &d, LINK_OFF);
        press(&mut d, "sharing:publicoff");
        press(&mut d, LINK_OFF);
        assert_eq!(sent(&s), [("api/files/b1/sharing".into(), json!({"public": {"on": false}}))]);
    }
}

#[test]
fn panel_question_stays_while_its_file_is_still_in_the_list() {
    for (ask, yes) in [("sharing:stop:a1", STOP), ("sharing:publicoff", LINK_OFF)] {
        let (s, mut d) = world();
        open(&mut d, a());
        press(&mut d, ask);
        read_again(&s, &mut d, true);
        assert!(drawn(&d, yes), "a list read again does not close it");
        press(&mut d, yes);
        let sent = sent(&s);
        assert_eq!((sent.len(), sent[0].0.as_str()), (1, "api/files/a1/sharing"));
        assert!(!drawn(&d, yes));
    }
}

/// The first lock, before another item is opened: in the frame that finds the file gone, and when
/// the panel is closed another way.
#[test]
fn panel_question_gone_in_the_frame_its_panel_closes() {
    for deleted in [true, false] {
        let (s, mut d) = world();
        open(&mut d, a());
        let h = d.home_mut();
        h.panel.confirm_stop = Some(a());
        h.panel.confirm_public = Some(a());
        if deleted {
            h.files.retain(|f| f.id != "a1");
        } else {
            h.details = None;
        }
        d.frames(1);
        assert!(d.home().details.is_none());
        assert!(d.home().panel.confirm_stop.is_none() && d.home().panel.confirm_public.is_none(), "deleted: {deleted}");
        assert_eq!(sent(&s), vec![]);
    }
}

/// The second lock: a question for one item while the panel shows another draws nothing and sends nothing.
#[test]
fn panel_question_for_another_item_than_the_one_shown_is_dropped_by_the_dialog_itself() {
    let (s, mut d) = world();
    open(&mut d, b());
    let ctx = d.h.ctx.clone();
    let h = d.home_mut();
    h.panel.confirm_stop = Some(a());
    h.panel.confirm_public = Some(a());
    h.stop_sharing_dialog(&ctx);
    h.public_off_dialog(&ctx);
    nothing_asked(&s, &d, STOP);
    // Control: asked for the item shown, both stay.
    let h = d.home_mut();
    h.panel.confirm_stop = Some(b());
    h.panel.confirm_public = Some(b());
    d.frames(2);
    assert!(d.home().panel.confirm_stop.is_some() && d.home().panel.confirm_public.is_some());
}

/// `GET api/files/a1/sharing` with these people on it.
fn access(with: &[&str]) -> Value {
    let mut people = vec![json!({"username": "ada", "role": "owner"})];
    people.extend(with.iter().map(|w| json!({"username": w, "role": "edit"})));
    json!({"people": people, "link": "none", "you": "owner", "folder": false, "public": {"on": false}})
}

/// Card 471: the question reads the list again and names who is on it now; Yes means everyone,
/// whether that answer came, came late or never came.
#[test]
fn panel_question_stop_sharing_names_and_means_everyone_on_the_list_now() {
    for answered in [true, false] {
        let (s, mut d) = world();
        open(&mut d, a());
        assert_eq!(s.answer_held("api/files/a1/sharing", |_| Reply::Json(200, access(&["bob"]))), 1, "the panel's own read");
        d.frames(4);
        press(&mut d, "sharing:stop:a1");
        d.expect_text("Bob (can change)");
        if answered {
            assert_eq!(s.answer_held("api/files/a1/sharing", |_| Reply::Json(200, access(&["bob", "cleo"]))), 1, "read again for the question");
            d.frames(4);
            d.expect_text("Bob (can change), Cleo (can change)");
        }
        press(&mut d, STOP);
        let all = sent(&s);
        assert_eq!(all.len(), 1, "{all:?}");
        assert_eq!(
            (all[0].0.as_str(), &all[0].1["everyone"], &all[0].1["people"]["bob"]),
            ("api/files/a1/sharing", &json!("remove"), &json!("remove"))
        );
    }
}

/// Card 471: the others were taken off meanwhile: the question says so, never " will lose access".
/// It speaks of the item itself: somebody may have it through a folder.
#[test]
fn panel_question_stop_sharing_with_nobody_left_says_so() {
    let (s, mut d) = world();
    open(&mut d, a());
    press(&mut d, "sharing:stop:a1");
    s.answer_held("api/files/a1/sharing", |_| Reply::Json(200, access(&[])));
    d.frames(4);
    d.expect_text("\"Plans.txt\" itself isn't shared with anyone now.");
    d.expect_no_text("will lose access");
    d.expect_no_text("Nobody else has access");
    d.expect_no_text("Through the folder");
}

/// Stopping a file's own share doesn't end what its folder gives: the question says who keeps it.
#[test]
fn panel_question_stop_sharing_says_who_keeps_it_through_the_folder() {
    for (with, line) in
        [(vec![], "\"Notes.txt\" itself isn't shared with anyone now."), (vec!["cleo"], "Cleo (can change) will be taken off \"Notes.txt\".")]
    {
        let (s, mut d) = world();
        let mut all = list(true);
        let mut f = file("c1", "Notes.txt", "cleo");
        f["folder"] = json!("ada/Trips/Italy");
        all["files"].as_array_mut().unwrap().push(f);
        all["folders"].as_array_mut().unwrap().push(json!("ada/Trips/Italy"));
        all["folder_info"]["ada/Trips/Italy"] = folder(None);
        s.on(Method::Get, "api/files", all);
        let ctx = d.h.ctx.clone();
        d.home_mut().refresh(&ctx);
        d.frames(6);
        open(&mut d, Item::File("c1".into()));
        press(&mut d, "sharing:stop:c1");
        s.answer_held("api/files/c1/sharing", |_| Reply::Json(200, access(&with)));
        d.frames(4);
        d.expect_text(line);
        d.expect_text("Through the folder \"Trips\" it stays open to Bob (can view).");
        d.expect_no_text("will lose access");
    }
}

/// Somebody else's file, shared with me to change: I can't see how its folders are shared.
#[test]
fn panel_question_stop_sharing_of_anothers_file_leaves_folders_open() {
    let (s, mut d) = world();
    let mut all = list(true);
    all["files"][0]["owner"] = json!("bob");
    s.on(Method::Get, "api/files", all);
    let ctx = d.h.ctx.clone();
    d.home_mut().refresh(&ctx);
    d.frames(6);
    open(&mut d, a());
    press(&mut d, "sharing:stop:a1");
    d.expect_text("Anyone who has it through a shared folder keeps that access.");
}

/// The panel's first read comes after the question's own: the older list is not shown.
#[test]
fn panel_question_a_late_older_list_is_ignored() {
    let (s, mut d) = world();
    open(&mut d, a());
    s.on(Method::Get, "api/files/a1/sharing", access(&["bob", "cleo"]));
    press(&mut d, "sharing:stop:a1");
    d.frames(4);
    d.expect_text("Bob (can change), Cleo (can change)");
    assert_eq!(s.answer_held("api/files/a1/sharing", |_| Reply::Json(200, access(&["bob"]))), 1, "control: the first read is still out");
    d.frames(4);
    d.expect_text("Bob (can change), Cleo (can change)");
}

/// A folder's question goes to the folder it was asked about, by id: somebody may have given its
/// name to another folder since.
#[test]
fn panel_question_stop_sharing_of_a_folder_sends_its_id() {
    let (s, mut d) = world();
    let trips = Item::Folder(d.home().dir("ada/Trips"));
    open(&mut d, trips);
    press(&mut d, "sharing:stop:ada/Trips");
    press(&mut d, STOP);
    let sent = sent(&s);
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].0, "api/folders/sharing?path=ada%2FTrips&id=62d0cbcfad5e9b4f");
}

/// The Share window reads and saves with the folder's id too, or people would be added to another
/// folder that has its name since. Its link names the folder as before.
#[test]
fn panel_question_the_share_window_of_a_folder_has_its_id() {
    let (_s, d) = world();
    let trips = Item::Folder(d.home().dir("ada/Trips"));
    let (url, page) = share_addresses(&trips, &d.home().folder_link("ada/Trips"));
    assert_eq!(url, "api/folders/sharing?path=ada%2FTrips&id=62d0cbcfad5e9b4f");
    assert_eq!(page, format!("?dir={}", enc("~62d0cbcfad5e9b4f/Trips")));
    let file = share_addresses(&a(), "");
    assert_eq!(file, ("api/files/a1/sharing".to_string(), "?file=a1".to_string()));
}
