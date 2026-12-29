//! Card 348 slice S0: a guard on the test-hook key list of Home and PhotoMode, BEFORE any field
//! moves into a sub-record. The browser kits and the real-input scripts read these keys by name;
//! a key lost or renamed in a move turns a kit blind instead of red. This test walks every key PATH
//! (`tree.head`, `files[].id`, ...) of a filled-in state and compares it with `state_keys.txt`.
//!
//! - The state is built the way a person gets there: the real server's list reply, then the
//!   sections that are `null` until something opens (move dialog, clipboard, details panel, music
//!   bar, preview, a batch and a big move, a Photos viewer) are switched on, so the keys inside
//!   them are walked too. A key that stays `null` is listed under "not filled" in the file; it is
//!   covered only as a top-level name.
//! - Not covered on desktop (out of scope): Kanban's and Notes' keys (`kanban`, `notes`). The test
//!   hook builds them only for the browser, so here they are `null`.
//! - To accept an intended change, replace `state_keys.txt` with the list the failing test prints.

use std::collections::BTreeSet;

use serde_json::{Value, json};

use super::driver::{Driver, FakeServer};
use super::photos::Pic;
use super::{Item, viewer::Viewer};
use crate::store::Method;

/// Every key path under `v`, as `a.b`, `rows[].id`; arrays merge their elements' keys. A `null`
/// leaf (or an empty array) is returned in `bare` too: its inside is not walked.
fn walk(v: &Value, at: &str, keys: &mut BTreeSet<String>, bare: &mut BTreeSet<String>) {
    match v {
        Value::Object(m) => {
            for (k, x) in m {
                let p = if at.is_empty() { k.clone() } else { format!("{at}.{k}") };
                keys.insert(p.clone());
                walk(x, &p, keys, bare);
            }
        }
        Value::Array(a) => {
            if a.is_empty() {
                bare.insert(at.to_string());
            }
            for x in a {
                walk(x, &format!("{at}[]"), keys, bare);
            }
        }
        Value::Null => {
            bare.insert(at.to_string());
        }
        _ => {}
    }
}

/// The checked-in list: key paths, then a `# not filled` line and the paths whose inside was empty.
fn render(root: &str, v: &Value) -> String {
    let (mut keys, mut bare) = (BTreeSet::new(), BTreeSet::new());
    walk(v, "", &mut keys, &mut bare);
    let mut out = String::new();
    for k in &keys {
        out += &format!("{root} {k}\n");
    }
    for b in &bare {
        out += &format!("# not filled: {root} {b}\n");
    }
    out
}

/// The real server's list answer (`GET /api/files`, same words and shape as the live one).
fn list_reply() -> Value {
    json!({"admin": false, "extra_folders": [], "files": [
        {"changed_by": "bob", "folder": "bob", "id": "b1", "modified": 1796921719, "name": "Mine.txt", "owner": "bob", "shared": false, "size": 4, "starred": true, "version": "18eff2c8a4eef00b-4"},
        {"folder": "bob", "id": "s1", "modified": 1796921719, "name": "Theirs.txt", "owner": "ann", "role": "edit", "shared": true, "size": 4, "starred": false, "version": "18eff2c8a69a2fe3-4"}
    ], "folder_info": {"bob": {"colour": "", "id": "62d0cbcfad5e9b4f", "owner": "bob", "role": "owner", "shared": false, "sharing": null, "starred": false}},
    "folders": ["bob", "bob/Trips"], "moving": {}, "people": [{"colour": "#188038", "name": "bob", "username": "bob"}],
    "shared": {"files": ["s1"], "folders": [], "roles": {}}, "space": "bob"})
}

/// A Drive screen with every optional section switched on.
fn filled() -> Driver {
    let s = FakeServer::new();
    s.on(Method::Get, "api/files", list_reply());
    let mut d = Driver::photos(&s);
    d.home_mut().go_folder("bob");
    d.frames(4);
    let ctx = d.h.ctx.clone();
    let store = d.home().store.clone();
    let (a, b) = (Item::File("b1".into()), Item::File("s1".into()));
    {
        let h = d.home_mut();
        h.open_move_to(&ctx, &a, vec![a.clone(), b.clone()], true);
        h.clipboard = Some((vec![a.clone()], true));
        h.photo_paste_log = Some("copy 1 -> folder".into());
        h.storage = Some((Some(1), Some(2), Some(3), Some(4)));
        h.finder.found.insert("b1".into(), "a snippet".into());
        h.details = Some((a.clone(), None));
        h.panel.confirm_public = Some(a.clone());
        h.panel.versions = Some(("b1".into(), starbase_design::ui::version_client::Client::default()));
        h.open_purge(None);
        h.purge.empty_kind = Some("folder");
        h.batch.job = Some(super::batch::Job::default());
        h.big.jobs = vec![super::bigmove::BigJob::default()];
        h.top_shown = Some(super::header::TopShown {
            app: "drive",
            search: Some(egui::Rect::from_min_size(egui::pos2(1.0, 2.0), egui::vec2(3.0, 4.0))),
            panel_edge: Some(5.0),
        });
        h.music = Some(super::musicbar::MusicBar::open(&ctx, "b1", "Mine.mp3", vec![]));
        h.file_preview = Some(super::filepreview::FilePreview::open(&ctx, &store, "b1", "Mine.txt", 4, 1796921719, "bob".into(), (0, 2)));
        h.grid.tile_rects.insert("b1".into(), egui::Rect::from_min_size(egui::pos2(1.0, 2.0), egui::vec2(3.0, 4.0)));
        h.menu_rects = vec![("Rename".into(), egui::Rect::from_min_size(egui::pos2(1.0, 2.0), egui::vec2(3.0, 4.0)))];
        h.error = Some("a problem".into());
        h.photos.pics = vec![Pic { id: "p1".into(), name: "a.jpg".into(), state: "ready".into(), width: 3, height: 2, ..Default::default() }].into();
        h.photos.viewer = Some(Viewer::new(0, 1));
        // Shared drives (card 348 H1a): the list, a Leave question, the Members and Activity windows.
        let drive =
            super::drives::DriveInfo { id: "tp01".into(), name: "Team plans".into(), role: "owner".into(), members: 4, changed: 1_700_000_000 };
        h.drv.drives = Some(vec![drive.clone()]);
        h.drv.drive_ask = Some(super::drives::DriveAsk::new(&drive, super::drives::Step::Leave));
        h.open_drive_members(&ctx, &drive);
        h.open_drive_activity(&ctx, &drive);
        // Card 348 H1b: one Activity row (a real line: kind, who, item, time in ms), so the keys of
        // `activity.rows[]` are walked; the "added you" notice on show; a share notice on the bar.
        h.drv.drive_activity.as_mut().expect("the Activity window is open").lines =
            vec![json!({ "kind": "added", "by": "ann", "who": "bob", "at": 1_765_400_000_000_i64 })];
        h.drv.drive_notice = Some(("tp01".into(), "Team plans".into()));
        h.share_notices_arrived(
            &ctx,
            Some(vec![starbase_design::ui::share_notice::Notice {
                item: "file".into(),
                key: "f1".into(),
                name: "Budget.xlsx".into(),
                by: "Ada".into(),
            }]),
        );
    }
    d
}

fn expected() -> String {
    include_str!("state_keys.txt").to_string()
}

/// Both lists in the one file: Home's whole state (it holds Photos' under `photos`), and PhotoMode's
/// own `test_state` read directly.
fn actual(d: &Driver) -> String {
    let home = render("home", &d.home().test_state());
    let photos = render("photomode", &d.home().photos.test_state(true));
    home + &photos
}

fn lines(s: &str) -> BTreeSet<&str> {
    s.lines().filter(|l| !l.is_empty()).collect()
}

/// The guard's verdict: the checked-in list and the walked one are the same set.
fn same(want: &str, got: &str) -> bool {
    lines(want) == lines(got)
}

/// What the failing test prints: the keys that are gone and the ones that are new, and the whole new file.
fn diff(want: &str, got: &str) -> String {
    let (w, g) = (lines(want), lines(got));
    let gone: Vec<_> = w.difference(&g).collect();
    let new: Vec<_> = g.difference(&w).collect();
    // One line: the build box's test output keeps only a failure's first line.
    format!("keys gone or renamed: {gone:?} keys new: {new:?}")
}

#[test]
fn state_keys_of_home_and_photomode_are_unchanged() {
    let d = filled();
    let got = actual(&d);
    let want = expected();
    assert!(lines(&got).len() > 150, "the walk found only {} paths: the filled state did not fill", lines(&got).len());
    assert!(same(&want, &got), "{}", diff(&want, &got));
}

/// The sections that must be filled really are: a key INSIDE each one is in the list (positive
/// control for the walk, so "no change" cannot mean "nothing was looked at").
#[test]
fn the_filled_state_reaches_inside_the_optional_sections() {
    let got = actual(&filled());
    for inside in [
        "home move_to.cut",
        "home move_to.count",
        "home clipboard.count",
        "home storage.used",
        "home found[].snippet",
        "home files[].id",
        "home folders[].path",
        "home top.panel_edge",
        "home photos.viewer.index",
        "home photos.items[].id",
        "photomode viewer.index",
        "photomode items[].id",
    ] {
        assert!(got.lines().any(|l| l == inside), "{inside} is not in the walked keys");
    }
}

/// The guard fails when one key is renamed: a nested one (`move_to.cut`) and a top one (`selected`).
#[test]
fn a_renamed_key_fails_the_guard() {
    let d = filled();
    let want = expected();
    for (from, to) in [("home move_to.cut", "home move_to.cutting"), ("home selected", "home selection")] {
        let mut v = d.home().test_state();
        // Rename inside the real JSON, then render: what a moved field with a changed key would give.
        let (path, key) = from.strip_prefix("home ").and_then(|p| p.rsplit_once('.').or(Some(("", p)))).expect("path");
        let new_key = to.rsplit('.').next().expect("name");
        let holder = if path.is_empty() { &mut v } else { v.get_mut(path).expect("holder") };
        let moved = holder.as_object_mut().expect("object").remove(key).expect("the key exists");
        holder.as_object_mut().expect("object").insert(new_key.to_string(), moved);
        let got = render("home", &v) + &render("photomode", &d.home().photos.test_state(true));
        assert!(!same(&want, &got), "renaming {from} must fail the guard");
        assert!(lines(&want).contains(from), "{from} is in the checked-in list");
        assert!(!lines(&got).contains(from), "{from} is gone after the rename");
    }
}
