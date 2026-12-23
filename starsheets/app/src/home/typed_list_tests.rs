//! Card 347 slice 1a: Drive reads the file list through the shared reply types
//! (`starbase_api::FilesListing`). A reply without the list's shape is an error (the error page,
//! or the message line over the last good list), never an empty Drive and never admin buttons;
//! the desktop's local mode (no accounts: no `space`, `admin` or roles) still lists your files as
//! yours. Replies are the server's real shape (from `GET /api/files`), in the order they come.

use serde_json::{Value, json};
use starbase_design::Role;

use super::driver::{Driver, FakeServer, Reply};
use crate::store::Method;

/// A real `GET /api/files` reply for bob (not the server's owner), copied from the server's
/// shape: his own file, plus one shared with him as `role`.
fn server_reply(name: &str, role: &str) -> Value {
    json!({"admin": false, "extra_folders": [], "files": [
        {"changed_by": "bob", "folder": "bob", "id": "b1", "modified": 1796921719, "name": name, "owner": "bob", "role": "owner", "shared": false, "size": 4, "starred": false, "version": "18eff2c8a4eef00b-4"},
        {"folder": "~f7", "id": "s1", "modified": 1796921719, "name": "Theirs.txt", "owner": "ann", "role": role, "shared": true, "size": 4, "starred": false, "version": "18eff2c8a69a2fe3-4"}
    ], "folder_info": {"bob": {"colour": "", "id": "62d0cbcfad5e9b4f", "owner": "bob", "role": "owner", "shared": false, "sharing": null, "starred": false}},
    "folders": ["bob"], "moving": {}, "people": [{"colour": "#188038", "name": "bob", "username": "bob"}],
    "shared": {"files": ["s1"], "folders": [], "roles": {}}, "space": "bob"})
}

/// What the app says about a list reply that does not read.
const BAD: &str = "Couldn\u{2019}t read the server\u{2019}s file list.";

fn names(d: &Driver) -> Vec<String> {
    d.home().files.iter().map(|f| f.name.clone()).collect()
}

fn role_of(d: &Driver, id: &str) -> Role {
    Role::from_you(Some(&d.home().files.iter().find(|f| f.id == id).expect("row listed").role))
}

fn lists(s: &FakeServer) -> usize {
    s.sent(Method::Get, "api/files").len()
}

#[test]
fn the_real_reply_lists_the_files_with_their_roles() {
    let s = FakeServer::new();
    s.on(Method::Get, "api/files", server_reply("Mine.txt", "view"));
    let d = Driver::drive(&s);
    assert_eq!(names(&d), ["Mine.txt", "Theirs.txt"]);
    assert_eq!(role_of(&d, "b1"), Role::Owner);
    assert_eq!(role_of(&d, "s1"), Role::Viewer);
    assert!(!d.home().admin, "bob is not the server's owner");
    assert!(d.home().error.is_none() && d.home().load_failed.is_none());
}

#[test]
fn a_role_word_this_build_does_not_know_is_a_viewer_and_a_missing_one_is_owner() {
    let s = FakeServer::new();
    let mut reply = server_reply("Mine.txt", "superuser");
    reply["files"][0].as_object_mut().unwrap().remove("role");
    s.on(Method::Get, "api/files", reply);
    let d = Driver::drive(&s);
    assert_eq!(role_of(&d, "s1"), Role::Viewer, "unknown word: viewer, never owner");
    assert_eq!(role_of(&d, "b1"), Role::Owner, "no word: your own item");
}

#[test]
fn a_server_reply_without_admin_is_not_admin() {
    let s = FakeServer::new();
    let mut reply = server_reply("Mine.txt", "view");
    reply.as_object_mut().unwrap().remove("admin");
    s.on(Method::Get, "api/files", reply);
    let d = Driver::drive(&s);
    assert_eq!(names(&d).len(), 2, "the list itself reads (positive control)");
    assert!(!d.home().admin, "a server reply (it names a space) with no admin: not admin");
}

/// The desktop's local store answers with files and folders only (localstore.rs `list`).
#[test]
fn local_mode_lists_your_files_as_owner_and_admin() {
    let s = FakeServer::new();
    s.on(
        Method::Get,
        "api/files",
        json!({"files": [{"id": "Plan.xlsx", "name": "Plan.xlsx", "folder": "", "modified": 1796921719, "size": 10, "version": "18eff2c8a4eef00b-a", "opened": null}], "folders": ["Trips"]}),
    );
    let d = Driver::drive(&s);
    assert_eq!(names(&d), ["Plan.xlsx"]);
    assert!(d.home().admin, "no accounts: the computer's owner");
    assert!(role_of(&d, "Plan.xlsx").can_share(), "your own file: owner actions");
    let trips = d.home().folders.iter().find(|f| f.path == "Trips").expect("folder listed");
    assert!(Role::from_you(Some(&trips.role)).can_share());
    assert!(d.home().error.is_none() && d.home().load_failed.is_none());
}

#[test]
fn a_first_reply_that_does_not_read_shows_the_error_page_and_try_again_recovers() {
    let s = FakeServer::new();
    let mut bad = server_reply("Mine.txt", "view");
    bad["files"][0].as_object_mut().unwrap().remove("version");
    s.on(Method::Get, "api/files", bad);
    let mut d = Driver::drive(&s);
    assert!(d.home().files.is_empty());
    assert_eq!(d.home().load_failed.as_deref(), Some(BAD), "the error page, not an empty Drive");
    assert!(!d.home().loading, "no stuck Loading");
    assert!(!d.home().admin && d.home().space.is_empty(), "nothing of the bad reply is taken");
    s.on(Method::Get, "api/files", server_reply("Mine.txt", "view"));
    let ctx = d.h.ctx.clone();
    d.home_mut().load_failed = None;
    d.home_mut().refresh(&ctx);
    d.frames(4);
    assert_eq!(names(&d), ["Mine.txt", "Theirs.txt"], "the next read is shown");
    assert!(d.home().load_failed.is_none());
}

#[test]
fn a_later_reply_that_does_not_read_keeps_the_last_good_list_and_says_so() {
    let s = FakeServer::new();
    s.on(Method::Get, "api/files", server_reply("Mine.txt", "view"));
    let mut d = Driver::drive(&s);
    assert_eq!(names(&d), ["Mine.txt", "Theirs.txt"], "positive control");
    // The server's admin flag of another kind: the whole reply does not read, nothing taken.
    let mut bad = server_reply("Gone.txt", "view");
    bad["admin"] = json!("yes");
    s.on(Method::Get, "api/files", bad);
    let before = lists(&s);
    let ctx = d.h.ctx.clone();
    d.home_mut().refresh(&ctx);
    d.frames(4);
    assert_eq!(lists(&s) - before, 1, "the bad read was made");
    assert_eq!(names(&d), ["Mine.txt", "Theirs.txt"], "the last good list stays");
    assert!(!d.home().admin, "a bad admin flag never makes admin");
    assert_eq!(d.home().error.as_deref(), Some(BAD), "the message line says so");
    assert!(!d.home().loading && !d.home().list_flight.out, "no flag left set");
    s.on(Method::Get, "api/files", server_reply("Next.txt", "view"));
    d.home_mut().error = None;
    d.home_mut().refresh(&ctx);
    d.frames(4);
    assert_eq!(names(&d), ["Next.txt", "Theirs.txt"], "the next good read is shown");
}

#[test]
fn a_failed_or_unanswered_list_read_still_shows_its_error_and_recovers() {
    let s = FakeServer::new();
    s.on(Method::Get, "api/files", server_reply("Mine.txt", "view"));
    let mut d = Driver::drive(&s);
    let ctx = d.h.ctx.clone();
    s.on_fn(Method::Get, "api/files", |_| Reply::Json(500, json!({"error": "no"})));
    d.home_mut().refresh(&ctx);
    d.frames(4);
    assert!(d.home().error.is_some(), "the failure is shown");
    assert_eq!(names(&d), ["Mine.txt", "Theirs.txt"], "the last list stays");
    s.on_fn(Method::Get, "api/files", |_| Reply::Hold);
    d.home_mut().error = None;
    d.home_mut().refresh(&ctx);
    d.frames(2);
    d.home_mut().list_flight.since -= 31_000.0;
    s.on(Method::Get, "api/files", server_reply("Later.txt", "view"));
    d.frames(4);
    assert_eq!(names(&d), ["Later.txt", "Theirs.txt"], "a read that never answered is given up and the next one shown");
}

#[test]
fn a_lazy_part_that_does_not_read_is_a_failed_folder_read() {
    let s = FakeServer::new();
    s.on(Method::Get, "api/files", server_reply("Mine.txt", "view"));
    let mut d = Driver::drive(&s);
    let folder = "bob/starbase-mounts/Music";
    d.home_mut().take_lazy(json!({"lazy": folder, "folders": [], "files": [{"id": "m1", "name": "a.mp3", "folder": folder}]}));
    assert!(d.home().lazy.failed.contains(folder), "a failed read of that folder (Try again)");
    assert!(!d.home().lazy.done.contains(folder));
    assert_eq!(d.home().error.as_deref(), Some(BAD));
    assert_eq!(names(&d), ["Mine.txt", "Theirs.txt"], "the rows shown stay");
    d.home_mut().take_lazy(json!({"lazy": folder, "folders": [], "files": [{"id": "m1", "name": "a.mp3", "folder": folder, "modified": 1, "size": 1, "version": "1-1"}]}));
    assert!(!d.home().lazy.failed.contains(folder) && d.home().lazy.done.contains(folder), "a good part read again recovers");
    assert!(names(&d).contains(&"a.mp3".to_string()));
}

#[test]
fn an_optional_mark_of_the_wrong_kind_drops_only_that_mark() {
    // Positive control: the same marks of the right kind come through.
    let s = FakeServer::new();
    let mut good = server_reply("Mine.txt", "view");
    good["files"][0]["opened"] = json!(1796921000);
    good["folder_info"]["bob"]["colour"] = json!(super::house::hex(super::house::FOLDER_COLOURS[0].1));
    s.on(Method::Get, "api/files", good);
    let d = Driver::drive(&s);
    assert_eq!(d.home().files.iter().find(|f| f.id == "b1").and_then(|f| f.opened), Some(1796921000));
    let blue = d.home().folders.iter().find(|f| f.path == "bob").expect("folder").colour;
    assert_eq!(blue, Some(super::house::FOLDER_COLOURS[0].1), "positive control: a colour of the right kind is read");
    // Odd stored values: a colour saved as a number, an opened time saved as a word.
    let s = FakeServer::new();
    let mut odd = server_reply("Mine.txt", "view");
    odd["files"][0]["opened"] = json!("x");
    odd["folder_info"]["bob"]["colour"] = json!(3);
    s.on(Method::Get, "api/files", odd);
    let d = Driver::drive(&s);
    assert_eq!(names(&d), ["Mine.txt", "Theirs.txt"], "every row is still shown");
    assert!(d.home().load_failed.is_none() && d.home().error.is_none(), "no error for an odd mark");
    assert_eq!(d.home().files.iter().find(|f| f.id == "b1").and_then(|f| f.opened), None, "the odd opened time is absent");
    let bob = d.home().folders.iter().find(|f| f.path == "bob").expect("the folder is still listed");
    assert_eq!(bob.colour, super::house::folder_colour(""), "the odd colour is absent");
    assert_ne!(blue, super::house::folder_colour(""), "the odd colour differs from the good one");
    assert_eq!(bob.id, "62d0cbcfad5e9b4f", "the rest of the folder's facts are kept");
}
