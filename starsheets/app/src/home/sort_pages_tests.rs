//! Card 616: the Sort button and its Alt+/ commands are only on the pages whose order they change.

use egui_kittest::kittest::Queryable;
use serde_json::json;

use super::View;
use super::driver::{Driver, FakeServer};
use crate::store::Method;

/// Ada's Drive with two files (one opened and starred, one shared) and a shared drive.
fn drive() -> Driver {
    let s = FakeServer::new();
    let file = |id: &str, name: &str, size: u64| {
        json!({"folder": "ada", "id": id, "modified": 1798131487, "name": name, "owner": "ada", "role": "owner", "shared": id == "b",
            "sharing": if id == "b" { json!({"people": [{"username": "bob", "role": "view"}]}) } else { json!(null) },
            "opened": 1798131500, "size": size, "starred": true, "version": "v1"})
    };
    s.on(
        Method::Get,
        "api/files",
        json!({"admin": true, "extra_folders": [], "files": [file("a", "Garden.xlsx", 9), file("b", "Harvest.xlsx", 5)],
            "folder_info": {"ada": {"colour": "", "id": "f0", "owner": "ada", "role": "owner", "shared": false, "sharing": null, "starred": false}},
            "folders": ["ada"], "moving": {}, "people": [{"colour": "#188038", "name": "Ada", "username": "ada"}],
            "shared": {"files": [], "folders": [], "roles": {}}, "space": "ada"}),
    );
    s.on(Method::Get, "api/drives", json!({"drives": [{"id": "tp01", "name": "Team plans", "role": "manager", "members": 4}]}));
    s.on(Method::Get, "api/bin", json!([]));
    Driver::drive(&s)
}

/// Whether the page shows the Sort button, and how many Sort commands Alt+/ has.
fn sort_shown(d: &mut Driver) -> (bool, usize) {
    d.frames(4);
    assert!(d.h.query_by_label_contains("Go ›").is_none(), "Alt+/ is closed");
    let pill = d.count_text("Sort: Name") + d.count_text("Sort: Size") > 0;
    (pill, d.home().commands().iter().filter(|c| c.id.starts_with("sort.")).count())
}

fn fixed_pages() -> [View; 5] {
    [View::Recent, View::Storage, View::Bin, View::DriveBin("tp01".into()), View::Drives]
}

#[test]
fn no_sort_where_it_does_nothing() {
    let mut d = drive();
    for v in fixed_pages() {
        d.home_mut().navigate(v.clone());
        assert_eq!(sort_shown(&mut d), (false, 0), "{v:?}");
    }
    // An app's home has no folders, so it has no command for where they stand.
    for (v, n) in [(View::Mine("ada".into()), 5), (View::Kind("sheet"), 4), (View::Starred, 5), (View::Shared(None), 5), (View::Sharing, 5)] {
        d.home_mut().navigate(v.clone());
        assert_eq!(sort_shown(&mut d), (true, n), "{v:?}");
    }
}

#[test]
fn a_search_has_sort_on_every_page() {
    let mut d = drive();
    for v in [View::Recent, View::Storage] {
        d.home_mut().navigate(v.clone());
        d.home_mut().finder.search = "har".into();
        assert_eq!(sort_shown(&mut d), (true, 5), "searching from {v:?}");
        d.home_mut().finder.search.clear();
        assert_eq!(sort_shown(&mut d), (false, 0), "{v:?}, the search cleared");
    }
}

#[test]
fn the_folders_sort_is_kept_while_away() {
    let mut d = drive();
    let ctx = d.h.ctx.clone();
    d.home_mut().run_command(&ctx, "sort.size");
    assert_eq!(sort_shown(&mut d), (true, 5));
    for v in fixed_pages() {
        d.home_mut().navigate(v);
        d.frames(3);
    }
    d.home_mut().navigate(View::Mine("ada".into()));
    d.frames(4);
    assert_eq!(d.count_text("Sort: Size"), 1, "still by size");
    assert_eq!(d.home().store.setting("starsheets_home_sort").as_deref(), Some("210"), "and saved so");
}
