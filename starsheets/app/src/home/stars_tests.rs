//! Card 364: a star in Drive changes its row at once and reads nothing again. Requests are counted at the fake
//! server; what is on screen is read from `contents()`, the kept rows every view is drawn from.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

use serde_json::{Value, json};

use super::driver::{Driver, FakeServer, Reply};
use super::{Item, View};
use crate::store::Method;

const TRIP: &str = "ada/X/Trip";

/// ada's Drive: f0 to f4 and the folder Trip (id d1) in ada/X; the ones in `starred` have a star.
fn list(starred: &[&str]) -> Value {
    list_at(starred, TRIP)
}

fn list_at(starred: &[&str], trip: &str) -> Value {
    let files: Vec<Value> = (0..5)
        .map(|i| {
            let id = format!("f{i}");
            json!({"id": id, "name": format!("File {i}.xlsx"), "folder": "ada/X", "size": 10, "modified": 1, "version": "1-1", "opened": 5 + i,
                "owner": "ada", "role": "owner", "starred": starred.contains(&id.as_str())})
        })
        .collect();
    json!({"space": "ada", "files": files, "folders": ["ada/X", trip], "shared": {"files": ["f0", "f1"], "folders": []},
        "folder_info": {trip: {"id": "d1", "owner": "ada", "role": "owner", "starred": starred.contains(&"d1")}}})
}

fn drive(starred: &[&str]) -> (Rc<FakeServer>, Driver) {
    let s = FakeServer::new();
    s.on(Method::Get, "api/files", list(starred));
    let d = Driver::at_folder(&s, "ada/X");
    (s, d)
}

fn file(id: &str) -> Item {
    Item::File(id.into())
}

fn trip(d: &Driver) -> Item {
    Item::Folder(d.home().dir(TRIP))
}

fn star(d: &mut Driver, items: &[Item], on: bool) {
    let ctx = d.h.ctx.clone();
    d.home_mut().star(&ctx, items, on);
}

/// The items on screen that have a star, files and folders.
fn shown(d: &Driver) -> Vec<String> {
    let rows = d.home().contents();
    let files = rows.1.iter().filter(|f| f.starred).map(|f| f.id.clone());
    rows.0.iter().filter(|f| f.starred).map(|f| f.id.clone()).chain(files).collect()
}

/// (list reads, storage reads) so far.
fn reads(s: &FakeServer) -> (usize, usize) {
    (s.sent(Method::Get, "api/files").len(), s.sent(Method::Get, "api/usage").len())
}

fn since(s: &FakeServer, before: (usize, usize)) -> (usize, usize) {
    let now = reads(s);
    (now.0 - before.0, now.1 - before.1)
}

fn ok() -> Reply {
    Reply::Json(200, json!({"ok": true}))
}

fn no() -> Reply {
    Reply::Json(403, json!({"error": "You can only open this."}))
}

/// The stars that were sent: (id, on), in order.
fn sent(s: &FakeServer) -> Vec<(String, bool)> {
    let on = |b: &Option<Vec<u8>>| b.as_deref() == Some(b"{\"on\":true}");
    let stars = s.sent(Method::Post, "api/f*").into_iter().filter(|r| r.path().ends_with("star"));
    stars.map(|r| (r.path().trim_start_matches("api/files/").trim_end_matches("/star").to_string(), on(&r.body))).collect()
}

#[test]
fn card364_a_star_shows_at_once_in_every_view_and_reads_nothing_again() {
    let views: [(&str, fn(&mut Driver)); 6] = [
        ("list", |d| d.home_mut().list = true),
        ("grid", |d| d.home_mut().list = false),
        ("recent", |d| d.home_mut().navigate(View::Recent)),
        ("shared", |d| d.home_mut().navigate(View::Shared(None))),
        ("search", |d| d.home_mut().finder.search = "file".into()),
        ("details", |d| {
            let ctx = d.h.ctx.clone();
            d.home_mut().show_details(&ctx, file("f1"));
        }),
    ];
    for (name, open) in views {
        for many in [false, true] {
            let (s, mut d) = drive(&[]);
            open(&mut d);
            d.frames(4);
            assert_eq!(shown(&d), Vec::<String>::new(), "{name}");
            s.on_fn(Method::Post, "api/files/*", |_| Reply::Hold);
            let before = reads(&s);
            let (items, ids) = if many { (vec![file("f0"), file("f1")], vec!["f0", "f1"]) } else { (vec![file("f1")], vec!["f1"]) };
            star(&mut d, &items, true);
            let mut now = shown(&d);
            now.sort();
            assert_eq!(now, ids, "{name}: before any answer");
            s.answer_held("api/files", |_| ok());
            d.frames(6);
            let mut now = shown(&d);
            now.sort();
            assert_eq!(now, ids, "{name}: and after it");
            assert_eq!(since(&s, before), (0, 0), "{name}: no list and no storage total");
            assert_eq!(d.home().error, None);
        }
    }
}

#[test]
fn card364_a_folder_star_shows_at_once_and_reads_nothing_again() {
    let (s, mut d) = drive(&[]);
    let before = reads(&s);
    let t = trip(&d);
    star(&mut d, &[t], true);
    assert_eq!(shown(&d), ["d1"]);
    d.frames(6);
    assert_eq!((shown(&d), since(&s, before)), (vec!["d1".to_string()], (0, 0)));
}

#[test]
fn card364_a_star_taken_off_leaves_starred_and_the_selection() {
    let (s, mut d) = drive(&["f1", "f2", "d1"]);
    d.home_mut().navigate(View::Starred);
    d.frames(2);
    let t = trip(&d);
    d.home_mut().selected = vec![file("f1"), file("f2"), t.clone()];
    let before = reads(&s);
    star(&mut d, &[file("f1"), t], false);
    assert_eq!(shown(&d), ["f2"]);
    assert_eq!(d.home().selected, [file("f2")], "what left can't be reached by Delete");
    d.frames(6);
    assert_eq!((shown(&d), since(&s, before)), (vec!["f2".to_string()], (0, 0)));
}

/// The list was asked for before the star and lands after its answer (or before it): it doesn't have the star.
#[test]
fn card364_an_older_list_does_not_take_the_star_back() {
    for answered_first in [true, false] {
        let (s, mut d) = drive(&["f3"]);
        s.on_fn(Method::Get, "api/files", |_| Reply::Hold);
        s.on_fn(Method::Post, "api/f*", |_| Reply::Hold);
        let ctx = d.h.ctx.clone();
        d.home_mut().refresh(&ctx);
        let t = trip(&d);
        star(&mut d, &[file("f1"), t], true);
        star(&mut d, &[file("f3")], false);
        let steps: [&str; 2] = if answered_first { ["star", "list"] } else { ["list", "star"] };
        for step in steps {
            s.answer_held("api/f", |r| match (step, r.path() == "api/files") {
                ("list", true) => Reply::Json(200, list(&["f3"])),
                ("star", false) => ok(),
                _ => Reply::Hold,
            });
            d.frames(2);
            assert_eq!(shown(&d), ["d1", "f1"], "after the {step}; answered first: {answered_first}");
        }
        // The next list is newer than the stars: what it says counts (another tab took f1's star off).
        d.home_mut().refresh(&ctx);
        s.answer_held("api/files", |_| Reply::Json(200, list(&["d1"])));
        d.frames(3);
        assert_eq!(shown(&d), ["d1"], "a newer list is believed");
    }
}

/// The same for a folder that is read by itself (an extra folder).
#[test]
fn card364_an_older_read_of_one_folder_does_not_take_the_star_back() {
    let top = "ada/starbase-mounts/Films";
    let rows =
        json!({"lazy": top, "folders": [], "files": [{"id": "m1", "name": "a.mp4", "folder": top, "size": 1, "modified": 1, "version": "1-1"}]});
    let s = FakeServer::new();
    let mut all = list(&[]);
    all["extra_folders"] = json!([top]);
    s.on(Method::Get, "api/files", all);
    let mut d = Driver::at_folder(&s, "ada/X");
    d.home_mut().take_lazy(rows.clone());
    d.home_mut().navigate(View::Mine(top.into()));
    s.on_fn(Method::Get, "api/files", |_| Reply::Hold);
    d.frames(2);
    assert!(s.sent(Method::Get, "api/files").iter().any(|r| r.query("folder").is_some()), "the folder is being read");
    assert_eq!(d.home().contents().1.len(), 1, "and its file is on screen: {:?}", d.home().files.iter().map(|f| &f.folder).collect::<Vec<_>>());
    star(&mut d, &[file("m1")], true);
    d.frames(2);
    s.answer_held("api/files", |_| Reply::Json(200, rows.clone()));
    d.frames(2);
    assert_eq!(shown(&d), ["m1"]);
}

#[test]
fn card364_only_the_refused_stars_go_back_and_one_sentence_says_so() {
    let (s, mut d) = drive(&[]);
    s.on_fn(Method::Post, "api/files/*", |r| if ["f1", "f3"].iter().any(|id| r.path().contains(id)) { no() } else { ok() });
    let before = reads(&s);
    let items: Vec<Item> = (0..5).map(|i| file(&format!("f{i}"))).collect();
    star(&mut d, &items, true);
    d.frames(4);
    assert_eq!(shown(&d), ["f0", "f2", "f4"]);
    assert_eq!(d.home().error.as_deref(), Some("Couldn't change the star of 2 items: You can only open this."));
    assert_eq!(since(&s, before), (0, 0));

    d.home_mut().error = None;
    star(&mut d, &[file("f1")], true);
    d.frames(4);
    assert_eq!(d.home().error.as_deref(), Some("Couldn't change the star of \u{201c}File 1.xlsx\u{201d}: You can only open this."));
}

/// On, off, on, faster than the server answers: one request at a time, and the last click is what stays.
#[test]
fn card364_quick_clicks_on_one_item_end_as_the_last_one() {
    let (s, mut d) = drive(&[]);
    s.on_fn(Method::Post, "api/files/*", |_| Reply::Hold);
    let before = reads(&s);
    for on in [true, false, true] {
        star(&mut d, &[file("f1")], on);
        d.frames(1);
    }
    assert_eq!(sent(&s), [("f1".to_string(), true)], "the next waits for the answer");
    // The first one is refused: that is no answer to the third click, which is asked by itself.
    s.answer_held("api/files", |_| no());
    d.frames(2);
    assert_eq!((shown(&d), d.home().error.clone()), (vec!["f1".to_string()], None), "an old refusal undoes nothing");
    assert_eq!(sent(&s).len(), 2);
    s.answer_held("api/files", |_| ok());
    d.frames(2);
    assert_eq!((shown(&d), sent(&s).len()), (vec!["f1".to_string()], 2));

    for on in [false, true, false] {
        star(&mut d, &[file("f1")], on);
    }
    s.answer_held("api/files", |_| ok());
    d.frames(2);
    assert_eq!((shown(&d), sent(&s).len()), (vec![], 3), "the server has it already: nothing more to ask");
    star(&mut d, &[file("f1")], true);
    star(&mut d, &[file("f1")], false);
    s.answer_held("api/files", |_| ok());
    d.frames(2);
    assert_eq!(sent(&s)[3..], [("f1".to_string(), true), ("f1".to_string(), false)], "the last click is sent too");
    assert_eq!(since(&s, before), (0, 0));
}

/// No answer is not a no: the list is asked for once, whatever was starred, and it decides.
#[test]
fn card364_a_lost_answer_asks_for_the_list_once() {
    let (s, mut d) = drive(&[]);
    s.on_fn(Method::Post, "api/files/*", |_| Reply::Fail("no connection".into()));
    s.on(Method::Get, "api/files", list(&["f1"]));
    let before = reads(&s);
    star(&mut d, &[file("f1"), file("f2")], true);
    d.frames(1);
    assert_eq!(d.home().error.as_deref(), Some("It isn't known whether the star of 2 items was saved."));
    d.frames(4);
    assert_eq!(shown(&d), ["f1"], "as the list has it");
    assert_eq!(since(&s, before), (1, 0));
}

/// Neither the star nor the list gets through: the row is as before, and the message says both.
#[test]
fn card364_a_lost_answer_and_no_list_leave_the_row_as_it_was() {
    for refused in [true, false] {
        let (s, mut d) = drive(&["f2"]);
        s.on_fn(Method::Post, "api/files/*", |_| Reply::Fail("no connection".into()));
        s.on_fn(Method::Get, "api/files", move |_| {
            if refused { Reply::Json(500, json!({"error": "The list can't be read."})) } else { Reply::Fail("no connection".into()) }
        });
        star(&mut d, &[file("f1")], true);
        assert_eq!(shown(&d), ["f1", "f2"], "at once, as always");
        d.frames(6);
        assert_eq!(shown(&d), ["f2"], "nothing says the server has it; the list refused: {refused}");
        let said = d.home().error.clone().unwrap_or_default();
        assert!(said.starts_with("It isn't known whether the star of \u{201c}File 1.xlsx\u{201d} was saved."), "{said}");
        assert_eq!(said.contains("The list can't be read."), refused, "{said}");
    }
}

/// The answer was lost, but the server had saved the star: the row waits as before, the list puts it on.
#[test]
fn card364_a_lost_answer_of_a_saved_star_comes_back_with_the_list() {
    let (s, mut d) = drive(&[]);
    s.on_fn(Method::Post, "api/files/*", |_| Reply::Json(504, json!({})));
    s.on_fn(Method::Get, "api/files", |_| Reply::Hold);
    star(&mut d, &[file("f1")], true);
    d.frames(3);
    assert_eq!(shown(&d), Vec::<String>::new(), "not known yet");
    s.answer_held("api/files", |_| Reply::Json(200, list(&["f1"])));
    d.frames(3);
    assert_eq!(shown(&d), ["f1"], "the list decides");
}

/// Trip is renamed while its star is on the way: the star is Trip's under its new name too.
#[test]
fn card364_a_folder_renamed_meanwhile_keeps_its_star() {
    let (s, mut d) = drive(&[]);
    s.on_fn(Method::Post, "api/folders/star", |_| Reply::Hold);
    s.on_fn(Method::Get, "api/files", |_| Reply::Hold);
    let ctx = d.h.ctx.clone();
    d.home_mut().refresh(&ctx);
    let t = trip(&d);
    star(&mut d, &[t], true);
    s.answer_held("api/files", |_| Reply::Json(200, list_at(&[], "ada/X/Trip 2026")));
    d.frames(2);
    assert_eq!(shown(&d), ["d1"], "found again by its id");
    let t = Item::Folder(d.home().dir("ada/X/Trip 2026"));
    star(&mut d, &[t], false);
    s.answer_held("api/folders", |_| ok());
    d.frames(2);
    let urls: Vec<String> = s.sent(Method::Post, "api/folders/star").into_iter().map(|r| r.url).collect();
    assert_eq!(urls, ["api/folders/star?path=ada%2FX%2FTrip", "api/folders/star?path=ada%2FX%2FTrip%202026"]);
}

#[test]
fn card364_a_rename_asks_for_the_list_and_not_for_the_storage_total() {
    let (s, mut d) = drive(&[]);
    s.on(Method::Post, "api/files/f1/rename", json!({"id": "f1", "name": "New.xlsx"}));
    let before = reads(&s);
    let ctx = d.h.ctx.clone();
    d.home_mut().commit_rename(&ctx, &file("f1"), "New.xlsx", false);
    d.frames(6);
    assert_eq!(since(&s, before), (1, 0));

    // Something that does change sizes is waiting for its refresh: the rename doesn't take the total from it.
    s.on_fn(Method::Get, "api/files", |_| Reply::Hold);
    let before = reads(&s);
    d.home_mut().relist_quiet(&ctx);
    d.frames(2);
    d.home_mut().refresh(&ctx);
    d.home_mut().commit_rename(&ctx, &file("f1"), "Newer.xlsx", false);
    d.frames(2);
    s.answer_held("api/files", |_| Reply::Json(200, list(&[])));
    d.frames(2);
    assert_eq!(since(&s, before), (2, 1), "one queued refresh, with the total");
}

/// Clicks, answers (yes, no, lost before or after it was done) and lists, in any order. Once all is quiet,
/// every row says what the server has, and that is the last click unless its own answer was not a yes.
#[test]
fn card364_whatever_the_order_the_rows_end_as_the_server_has_them() {
    for seed in 1..=300u64 {
        let mut x = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15);
        let mut dice = move |n: u64| {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            (x >> 20) % n
        };
        let ids = ["f0", "f1", "d1"];
        let (s, mut d) = drive(&[]);
        let has: Rc<RefCell<HashMap<&str, bool>>> = Rc::new(RefCell::new(ids.iter().map(|i| (*i, false)).collect()));
        let listed = |has: &HashMap<&str, bool>| list(&ids.iter().copied().filter(|i| has[i]).collect::<Vec<_>>());
        // What the server had when the list was asked for.
        let old = Rc::new(RefCell::new(Value::Null));
        let (h2, o2) = (has.clone(), old.clone());
        s.on_fn(Method::Get, "api/files", move |_| {
            *o2.borrow_mut() = list(&ids.iter().copied().filter(|i| h2.borrow()[i]).collect::<Vec<_>>());
            Reply::Hold
        });
        s.on_fn(Method::Post, "api/files/*", |_| Reply::Hold);
        s.on_fn(Method::Post, "api/folders/star", |_| Reply::Hold);
        // The last click on each, and whether its request ended in anything but a yes.
        let mut wish: HashMap<&str, (bool, bool)> = ids.iter().map(|i| (*i, (false, false))).collect();
        let ctx = d.h.ctx.clone();
        for step in 0..40 {
            let ending = step >= 25;
            match if ending { 2 + dice(2) } else { dice(5) } {
                0 => {
                    let id = ids[dice(3) as usize];
                    let on = dice(2) == 0;
                    let item = if id == "d1" { trip(&d) } else { file(id) };
                    wish.insert(id, (on, false));
                    star(&mut d, &[item], on);
                }
                1 => d.home_mut().refresh(&ctx),
                3 => {
                    let late = dice(2) == 0;
                    let v = if late { listed(&has.borrow()) } else { old.borrow().clone() };
                    s.answer_held("api/files", |r| if r.method == Method::Get { Reply::Json(200, v.clone()) } else { Reply::Hold });
                }
                _ => {
                    // One star is answered.
                    let (how, one) = (dice(6), Cell::new(false));
                    let bad = RefCell::new(None);
                    s.answer_held("api/f", |r| {
                        if r.method == Method::Get || one.replace(true) {
                            return Reply::Hold;
                        }
                        let id = ids.iter().copied().find(|i| r.path().contains(*i)).unwrap_or("d1");
                        let on = r.body.as_deref() == Some(b"{\"on\":true}");
                        if how != 0 && how != 1 {
                            has.borrow_mut().insert(id, on);
                        }
                        if how < 3 {
                            *bad.borrow_mut() = Some(id);
                        }
                        match how {
                            0 => no(),
                            1 | 2 => Reply::Fail("no connection".into()),
                            _ => ok(),
                        }
                    });
                    if let Some(id) = bad.into_inner() {
                        wish.entry(id).and_modify(|w| w.1 = true);
                    }
                }
            }
            d.frames(1);
        }
        // Everything still on its way arrives, as it should.
        for _ in 0..12 {
            s.answer_held("api/f", |r| {
                if r.method == Method::Get {
                    return Reply::Json(200, listed(&has.borrow()));
                }
                let id = ids.iter().copied().find(|i| r.path().contains(*i)).unwrap_or("d1");
                has.borrow_mut().insert(id, r.body.as_deref() == Some(b"{\"on\":true}"));
                ok()
            });
            d.frames(2);
        }
        let on_screen = shown(&d);
        for id in ids {
            let row = on_screen.iter().any(|i| i == id);
            assert_eq!(row, has.borrow()[id], "seed {seed}, {id}: the row and the server");
            if !wish[id].1 {
                assert_eq!(row, wish[id].0, "seed {seed}, {id}: the last click");
            }
        }
    }
}
