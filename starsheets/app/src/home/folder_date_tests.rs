//! Card 616: a folder without files shows, sorts and is filtered by its own date, which the server's list
//! gives; a folder with files goes by the newest one below, as always.

use serde_json::json;

use super::driver::{Driver, FakeServer};
use super::{Item, View};
use crate::store::Method;

/// Ada's Drive: a folder with one old file (and a newer date of its own), an empty one, one the server
/// knows no date of, and one whose only file sits in a subfolder.
fn drive() -> Driver {
    let s = FakeServer::new();
    let folder = |id: &str, modified: Option<i64>| {
        let mut v = json!({"colour": "", "id": id, "owner": "ada", "role": "owner", "shared": false, "sharing": null, "starred": false});
        if let Some(m) = modified {
            v["modified"] = json!(m);
        }
        v
    };
    let file = |id: &str, dir: &str, modified: i64| {
        json!({"folder": dir, "id": id, "modified": modified, "name": format!("{id}.txt"), "owner": "ada", "role": "owner", "shared": false,
            "size": 7, "starred": false, "version": "v1"})
    };
    s.on(
        Method::Get,
        "api/files",
        json!({"admin": true, "extra_folders": [], "files": [file("a", "ada/Beans", 1_700_000_000), file("b", "ada/Deep/Down", 1_720_000_000)],
            "folder_info": {"ada": folder("f0", Some(1_790_000_000)), "ada/Beans": folder("f1", Some(1_790_000_000)),
                "ada/Empty": folder("f2", Some(1_710_000_000)), "ada/Unknown": folder("f3", None),
                "ada/Deep": folder("f4", Some(1_600_000_000)), "ada/Deep/Down": folder("f5", Some(1_600_000_000))},
            "folders": ["ada", "ada/Beans", "ada/Deep", "ada/Deep/Down", "ada/Empty", "ada/Unknown"], "moving": {},
            "people": [{"colour": "#188038", "name": "Ada", "username": "ada"}],
            "shared": {"files": [], "folders": [], "roles": {}}, "space": "ada"}),
    );
    Driver::drive(&s)
}

fn order(d: &Driver) -> Vec<String> {
    d.home().shown_order().iter().map(|i| if let Item::Folder(p) = i { p.to_string() } else { "file".into() }).collect()
}

#[test]
fn a_folders_date_is_its_newest_file_else_its_own() {
    let d = drive();
    let of = |p: &str| d.home().folder_stats(p);
    assert_eq!(of("ada/Beans"), (1_700_000_000, 7), "the file's date, though the folder's own is newer");
    assert_eq!(of("ada/Deep"), (1_720_000_000, 7), "a file further down counts");
    assert_eq!(of("ada/Empty"), (1_710_000_000, 0), "no file: its own date");
    assert_eq!(of("ada/Unknown"), (0, 0), "the server doesn't know: no date");
}

#[test]
fn an_empty_folder_sorts_by_its_own_date() {
    let mut d = drive();
    let ctx = d.h.ctx.clone();
    d.home_mut().navigate(View::Mine("ada".into()));
    d.home_mut().run_command(&ctx, "sort.date");
    d.frames(3);
    assert_eq!(order(&d), ["ada/Deep", "ada/Empty", "ada/Beans", "ada/Unknown"], "newest first");
}
