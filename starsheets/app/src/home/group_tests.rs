//! Card 616: Group by in Drive. The rule of this feature: the list drawn, `shown_order()`, Ctrl+A,
//! Shift+click and the viewer's next file all have one order. Times are noon UTC, so that a day is the
//! same day on a machine in any usual time zone.

use std::cell::RefCell;
use std::rc::Rc;

use egui::{Event, Key, Modifiers, PointerButton, Pos2};
use serde_json::{Value as Json, json};
use starbase_design::group::GroupBy;

use super::driver::{Driver, FakeServer, Reply};
use super::grouping::{GroupChoices, TEST_NOW, group_rows};
use super::{Item, View, house};
use crate::store::Method;

const DAY: i64 = 86_400;
/// Wednesday 16 December 2026.
const NOW: i64 = 1_797_422_400;
/// 10 November 2026.
const NOV: i64 = 1_794_312_000;

fn file(id: &str, name: &str, dir: &str, owner: &str, modified: i64) -> Json {
    json!({"folder": dir, "id": id, "modified": modified, "name": name, "owner": owner, "role": "owner", "shared": false,
        "size": 7, "starred": false, "version": "v1"})
}

fn folder(id: &str, modified: i64) -> Json {
    json!({"colour": "", "id": id, "modified": modified, "owner": "ada", "role": "owner", "shared": false, "sharing": null, "starred": false})
}

fn person(username: &str, name: &str) -> Json {
    json!({"colour": "#188038", "name": name, "username": username})
}

/// Ada's Drive with these files and folders (path, own date).
fn listing(files: &[Json], folders: &[(&str, i64)]) -> Json {
    let info: serde_json::Map<String, Json> =
        std::iter::once(&("ada", NOW)).chain(folders).enumerate().map(|(i, (p, m))| (p.to_string(), folder(&format!("f{i}"), *m))).collect();
    let paths: Vec<&str> = std::iter::once("ada").chain(folders.iter().map(|f| f.0)).collect();
    json!({"admin": true, "extra_folders": [], "files": files, "folder_info": info, "folders": paths, "moving": {},
        "people": [person("ada", "Ada"), person("sam1", "Sam Hill"), person("sam2", "Sam Hill"), person("zoe", "Zoe")],
        "shared": {"files": [], "folders": [], "roles": {}}, "space": "ada"})
}

/// One file of every date group and of several types and owners, and two folders.
fn mixture() -> Json {
    listing(
        &[
            file("today", "plan.xlsx", "ada", "ada", NOW),
            file("yesterday", "letter.docx", "ada", "zoe", NOW - DAY),
            file("monday", "talk.pptx", "ada", "sam1", NOW - 2 * DAY),
            file("early", "work.kanban", "ada", "sam2", NOW - 14 * DAY),
            file("nov", "beach.jpg", "ada", "ada", NOV),
            file("nov2", "alps.jpg", "ada", "ada", NOV + DAY),
            file("none", "notes.txt", "ada", "", 0),
            file("odd", "thing.xyz", "ada", "~9f", 0),
            file("later", "song.mp3", "ada", "ada", NOW + 4 * DAY),
        ],
        &[("ada/Beans", NOW), ("ada/Old", NOV)],
    )
}

fn open(list: Json) -> Driver {
    TEST_NOW.set(Some(NOW));
    let s = FakeServer::new();
    s.on(Method::Get, "api/files", list);
    let mut d = Driver::drive(&s);
    // High enough for every item: only what is on screen is drawn.
    d.h.set_size(egui::vec2(1280.0, 2600.0));
    d.home_mut().navigate(View::Mine("ada".into()));
    d.frames(3);
    d
}

fn run(d: &mut Driver, id: &str) {
    let ctx = d.h.ctx.clone();
    d.home_mut().run_command(&ctx, id);
    d.frames(3);
}

fn heads(d: &Driver) -> Vec<String> {
    d.home().shown_groups().iter().map(|g| format!("{} {}", g.words, g.n)).collect()
}

fn names(d: &Driver) -> Vec<String> {
    d.home().shown_order().iter().map(|i| d.home().label_of(i)).collect()
}

fn rect(d: &Driver, name: &str) -> Option<egui::Rect> {
    house::target_drawn(&d.h.ctx, name)
}

/// What is drawn, read by where it stands on the page: headings as "# words", then items by row and column.
fn drawn(d: &Driver) -> Vec<String> {
    let mut at: Vec<(f32, f32, String)> = Vec::new();
    for g in d.home().shown_groups().iter() {
        if let Some(r) = rect(d, &format!("group:{}", g.words)) {
            at.push((r.top().round(), 0.0, format!("# {}", g.words)));
        }
    }
    for n in names(d) {
        let r = rect(d, &format!("item:{n}")).unwrap_or_else(|| panic!("{n} is not drawn"));
        at.push((r.top().round(), r.left(), n));
    }
    at.sort_by(|a, b| a.partial_cmp(b).expect("numbers"));
    at.into_iter().map(|a| a.2).collect()
}

/// `shown_order()` under its headings, as [`drawn`] writes it.
fn expected(d: &Driver) -> Vec<String> {
    let mut items = names(d).into_iter();
    let mut out = Vec::new();
    for g in d.home().shown_groups().iter() {
        out.push(format!("# {}", g.words));
        out.extend(items.by_ref().take(g.n));
    }
    out.extend(items);
    out
}

/// The files in the order the viewer goes through them, against the page's.
fn one_order(d: &mut Driver, what: &str) {
    assert_eq!(drawn(d), expected(d), "{what}: drawn = shown_order()");
    let shown = d.home().shown_order();
    let files: Vec<String> = shown.iter().filter_map(|i| if let Item::File(id) = i { Some(id.clone()) } else { None }).collect();
    assert_eq!(d.home().contents().1.iter().map(|f| f.id.clone()).collect::<Vec<_>>(), files, "{what}: the viewer's order");
    d.h.key_press_modifiers(Modifiers::COMMAND, Key::A);
    d.frames(2);
    assert_eq!(d.home().selected, shown.to_vec(), "{what}: Ctrl+A");
    d.home_mut().selected.clear();
    d.frames(1);
}

/// Every choice, with the folders at the top and among the files, in list and grid, in both directions.
#[test]
fn every_choice_has_its_headings_and_one_order() {
    let mut d = open(mixture());
    let dates = ["Later 1", "Today 1", "Yesterday 1", "Earlier this week 1", "Earlier this month 1", "November 2026 2", "No date 2"];
    let types = ["Spreadsheets 1", "Documents 1", "Presentations 1", "Kanban boards 1", "Images 2", "Audio 1", "Text files 1", "Other files 1"];
    let owners = ["me 4", "Sam Hill (sam1) 1", "Sam Hill (sam2) 1", "Zoe 1", "someone 2"];
    for list in [true, false] {
        d.home_mut().list = list;
        for down in [false, true] {
            d.home_mut().sort.descending = down;
            for (by, plain) in [("date", &dates[..]), ("type", &types), ("owner", &owners)] {
                run(&mut d, &format!("group.{by}"));
                let what = format!("{by} list={list} down={down}");
                d.home_mut().sort.mixed = false;
                d.frames(3);
                let top: Vec<String> = std::iter::once("Folders 2").chain(plain.iter().copied()).map(String::from).collect();
                assert_eq!(heads(&d), top, "{what}");
                one_order(&mut d, &what);
                d.home_mut().sort.mixed = true;
                d.frames(3);
                let mut among: Vec<String> = plain.iter().map(|s| s.to_string()).collect();
                match by {
                    "date" => (among[1], among[5]) = ("Today 2".into(), "November 2026 3".into()),
                    "type" => among.insert(0, "Folders 2".into()),
                    _ => among[0] = "me 6".into(),
                }
                assert_eq!(heads(&d), among, "{what}, mixed");
                one_order(&mut d, &format!("{what}, mixed"));
            }
        }
    }
    run(&mut d, "group.none");
    assert!(heads(&d).is_empty());
    one_order(&mut d, "none");
}

/// The dates turn round only when they are what is sorted, oldest first; no date stays last.
#[test]
fn oldest_first_turns_the_date_groups_round() {
    let mut d = open(mixture());
    run(&mut d, "group.date");
    d.home_mut().sort.sort_by = 1;
    d.home_mut().sort.descending = false;
    d.frames(3);
    let up = ["Folders 2", "November 2026 2", "Earlier this month 1", "Earlier this week 1", "Yesterday 1", "Today 1", "Later 1", "No date 2"];
    assert_eq!(heads(&d), up);
    assert_eq!(names(&d)[2..4], ["beach.jpg", "alps.jpg"], "inside a group: the sort");
    d.home_mut().sort.sort_by = 2;
    d.frames(3);
    assert_eq!(heads(&d)[1], "Later 1", "sorted by size: newest first");
}

/// Files with equal keys stand in one order among the folders and without them.
#[test]
fn equal_names_keep_one_order_when_the_sort_is_turned() {
    let mut files: Vec<Json> = (0..6).map(|i| file(&format!("s{i}"), "same.txt", "ada", "ada", NOW)).collect();
    files.push(file("x", "other.txt", "ada", "ada", NOV));
    let mut d = open(listing(&files, &[("ada/Beans", NOW)]));
    for mixed in [false, true] {
        for by in ["none", "date", "type"] {
            run(&mut d, &format!("group.{by}"));
            d.home_mut().sort.descending = true;
            d.home_mut().sort.mixed = mixed;
            d.frames(2);
            let shown: Vec<String> =
                d.home().shown_order().iter().filter_map(|i| if let Item::File(id) = i { Some(id.clone()) } else { None }).collect();
            assert_eq!(d.home().contents().1.iter().map(|f| f.id.clone()).collect::<Vec<_>>(), shown, "{by} mixed={mixed}");
        }
    }
}

fn press(d: &mut Driver, at: Pos2, modifiers: Modifiers) {
    d.h.event(Event::PointerMoved(at));
    d.h.event(Event::ModifiersChanged(modifiers));
    for pressed in [true, false] {
        d.h.event(Event::PointerButton { pos: at, button: PointerButton::Primary, pressed, modifiers });
    }
    d.h.step();
    d.h.event(Event::ModifiersChanged(Modifiers::NONE));
    d.frames(2);
}

fn at(d: &Driver, name: &str) -> Pos2 {
    rect(d, &format!("item:{name}")).unwrap_or_else(|| panic!("{name} is not drawn")).center()
}

/// Shift+click across headings takes what stands between the two on the page.
#[test]
fn shift_click_across_a_heading() {
    for list in [true, false] {
        let mut d = open(mixture());
        d.home_mut().list = list;
        run(&mut d, "group.type");
        let (a, b) = (at(&d, "letter.docx"), at(&d, "alps.jpg"));
        press(&mut d, a, Modifiers::NONE);
        press(&mut d, b, Modifiers::SHIFT);
        let picked = |d: &Driver| d.home().selected.iter().map(|i| d.home().label_of(i)).collect::<Vec<_>>();
        assert_eq!(picked(&d), ["letter.docx", "talk.pptx", "work.kanban", "alps.jpg"], "list={list}");
        // From a folder (in the grid a chip) to a card.
        let (a, b) = (at(&d, "Old"), at(&d, "plan.xlsx"));
        press(&mut d, a, Modifiers::NONE);
        press(&mut d, b, Modifiers::SHIFT);
        assert_eq!(picked(&d), ["Old", "plan.xlsx"], "list={list}");
        // A heading is the empty page: a click on it selects nothing.
        let h = rect(&d, "group:Images").expect("drawn").center();
        press(&mut d, h, Modifiers::NONE);
        assert!(picked(&d).is_empty(), "list={list}: a click on a heading");
    }
}

/// A drive whose folder list follows New folder and Rename, as the server's does.
fn making() -> Driver {
    TEST_NOW.set(Some(NOW));
    let s = FakeServer::new();
    let made: Rc<RefCell<Option<String>>> = Rc::default();
    let old: Vec<Json> = (0..80).map(|i| file(&format!("o{i}"), &format!("old {i:02}.txt"), "ada", "ada", NOV - i * 30 * DAY)).collect();
    let m = made.clone();
    s.on_fn(Method::Get, "api/files", move |_| {
        let name = m.borrow().clone();
        let mut folders = vec![("ada/Beans", NOV), ("ada/Aged", NOV)];
        folders.extend(name.as_deref().map(|n| (n, NOW)));
        Reply::Json(200, listing(&old, &folders))
    });
    let m = made.clone();
    s.on_fn(Method::Post, "api/folders", move |_| {
        *m.borrow_mut() = Some("ada/New folder".into());
        Reply::Json(200, json!({"id": "f3", "path": "ada/New folder"}))
    });
    s.on_fn(Method::Post, "api/folders/rename", move |r| {
        let path = format!("ada/{}", r.query("name").unwrap_or_default());
        *made.borrow_mut() = Some(path.clone());
        Reply::Json(200, json!({"id": "f3", "path": path}))
    });
    let mut d = Driver::drive(&s);
    d.home_mut().navigate(View::Mine("ada".into()));
    d.frames(3);
    d
}

/// A new, empty folder is under Today (or in Folders) from its first frame on, on screen while its name
/// is typed, and in the same group after it is named and after a reload.
#[test]
fn a_new_folder_stands_in_today() {
    for list in [true, false] {
        for mixed in [true, false] {
            let what = format!("list={list} mixed={mixed}");
            let mut d = making();
            d.home_mut().list = list;
            d.home_mut().sort.mixed = mixed;
            run(&mut d, "group.date");
            let first = if mixed { "Today 1" } else { "Folders 3" };
            let check = |d: &Driver, name: &str, step: &str| {
                assert_eq!(heads(d)[0], first, "{what}, {step}");
                let at = rect(d, &format!("item:{name}"));
                assert!(at.is_some_and(|r| r.top() > 0.0 && r.bottom() < 800.0), "{what}, {step}: {at:?} {:?}", &names(d)[..3]);
            };
            d.click("New");
            d.frames(1);
            d.click_last("New folder");
            d.frames(7);
            assert!(d.home().renaming.is_some(), "{what}: the name box is open");
            assert_eq!(names(&d)[0], "New folder", "{what}: first of its group");
            check(&d, "New folder", "before naming");
            d.type_text("Zebra");
            d.key(Key::Enter);
            d.frames(8);
            let asked: Vec<String> = d.server.writes().iter().map(|r| r.url.clone()).collect();
            assert!(asked.iter().any(|u| u.ends_with("name=Zebra")), "{what}: {asked:?} {:?}", d.home().renaming);
            check(&d, "Zebra", "named");
            let ctx = d.h.ctx.clone();
            d.home_mut().refresh(&ctx);
            d.frames(6);
            check(&d, "Zebra", "read again");
        }
    }
}

/// Two inputs in one frame: the choice made while Delete is pressed takes away what was selected, not
/// what comes to stand there.
#[test]
fn a_choice_and_delete_in_one_frame() {
    for by in [GroupBy::Date, GroupBy::Type] {
        let mut d = open(mixture());
        d.server.on(Method::Post, "api/bin", json!({}));
        d.home_mut().selected = vec![Item::File("nov".into())];
        d.home_mut().set_group(Some(by));
        d.h.key_press(Key::Delete);
        d.h.step();
        d.frames(3);
        let gone: Vec<String> = d
            .server
            .writes()
            .iter()
            .map(|r| format!("{} {}", r.url, String::from_utf8_lossy(r.body.as_deref().unwrap_or_default())))
            .filter(|r| !r.contains("settings"))
            .collect();
        assert_eq!(gone.len(), 1, "{gone:?}");
        assert!(gone[0].contains("nov") && !gone[0].contains("nov2"), "{gone:?}");
    }
}

/// A click lands on what was drawn under the pointer, also when that item moves in the same frame.
#[test]
fn a_click_on_an_item_that_moves_selects_that_item() {
    let mut d = open(mixture());
    d.home_mut().list = true;
    d.frames(3);
    let p = at(&d, "work.kanban");
    d.h.event(Event::PointerMoved(p));
    d.h.step();
    d.home_mut().set_group(Some(GroupBy::Date));
    for pressed in [true, false] {
        d.h.event(Event::PointerButton { pos: p, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE });
    }
    d.h.step();
    d.frames(1);
    assert_eq!(d.home().selected, [Item::File("early".into())]);
}

/// A list read again while items are selected and a name is typed keeps both; the renamed file's box
/// stays with the file when it goes to another group.
#[test]
fn the_list_read_again_keeps_the_selection_and_the_typed_name() {
    let mut d = open(mixture());
    d.home_mut().list = true;
    run(&mut d, "group.date");
    let item = Item::File("nov".into());
    d.home_mut().selected = vec![item.clone()];
    d.home_mut().start_rename(&item);
    d.frames(3);
    let mut newer = mixture();
    newer["files"][4]["modified"] = json!(NOW);
    d.home_mut().take_list(newer);
    d.frames(4);
    assert_eq!(heads(&d)[2], "Today 2");
    assert!(matches!(&d.home().renaming, Some((i, _, _)) if *i == item), "the name box is still open on it");
    assert_eq!(d.home().selected, [item]);
}

/// Midnight: Today is another day, without a new list.
#[test]
fn past_midnight_today_is_yesterday() {
    let mut d = open(mixture());
    run(&mut d, "group.date");
    assert_eq!(heads(&d)[2], "Today 1");
    TEST_NOW.set(Some(NOW + DAY));
    d.frames(2);
    assert_eq!(heads(&d)[1..4], ["Later 1", "Yesterday 1", "Earlier this week 2"]);
}

fn many(n: usize, months: i64) -> Json {
    let files: Vec<Json> =
        (0..n).map(|i| file(&format!("m{i}"), &format!("file {i:04}.txt"), "ada", "ada", NOV - (i as i64 % months) * 30 * DAY)).collect();
    listing(&files, &[])
}

/// 5,000 files under some 60 headings: only what is on screen is drawn, and an idle frame makes no
/// order; the last file is where the layout says, also with 2 and with 5 cards in a row.
#[test]
fn many_files_under_many_headings() {
    for (list, width) in [(true, 1280.0), (false, 760.0), (false, 1500.0)] {
        let mut d = open(many(5000, 60));
        d.h.set_size(egui::vec2(width, 800.0));
        d.home_mut().list = list;
        run(&mut d, "group.date");
        assert!(heads(&d).len() >= 58, "{} headings", heads(&d).len());
        assert_eq!(d.home().shown_groups().iter().map(|g| g.n).sum::<usize>(), 5000);
        let built = d.home().memo.borrow().order_builds;
        d.frames(10);
        assert_eq!(d.home().memo.borrow().order_builds, built, "idle frames make no order");
        assert!(d.home().grid.rows_drawn < 40, "{} lines drawn", d.home().grid.rows_drawn);
        // The last file, by the way a new name is always brought on screen.
        let order = d.home().shown_order();
        let last = order.last().expect("files").clone();
        d.home_mut().start_rename(&last);
        d.frames(40);
        let r = rect(&d, &format!("item:{}", d.home().label_of(&last))).expect("the last file is drawn");
        assert!(r.top() > 60.0 && r.bottom() <= 800.0, "list={list} width={width}: {r:?}");
    }
}

/// The menu with all five choices a page can get, on a small window: every row is there to click.
#[test]
fn a_menu_with_five_choices_fits_a_small_window() {
    let picked: Rc<RefCell<Vec<Option<GroupBy>>>> = Rc::default();
    let p = picked.clone();
    let five = [GroupBy::Date, GroupBy::Type, GroupBy::Owner, GroupBy::Folder];
    let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(960.0, 600.0)).build_ui(move |ui| {
        house::menu(ui, 240.0);
        if let Some(by) = group_rows(ui, &five, Some(GroupBy::Type)) {
            p.borrow_mut().push(by);
        }
    });
    h.run_steps(3);
    let words = ["none", "date", "type", "owner", "folder"];
    for w in words {
        let r = house::target_drawn(&h.ctx, &format!("Group by {w}")).unwrap_or_else(|| panic!("{w} is not drawn"));
        super::pointer_tests::click(&mut h, r.center());
    }
    assert_eq!(*picked.borrow(), [None, Some(GroupBy::Date), Some(GroupBy::Type), Some(GroupBy::Owner), Some(GroupBy::Folder)]);
}

/// The whole Sort menu at 960×600, through the pill: it stands inside the window and its rows work.
#[test]
fn the_sort_menu_groups_the_page() {
    let mut d = open(mixture());
    d.h.set_size(egui::vec2(960.0, 600.0));
    d.frames(4);
    d.click("Name");
    d.frames(3);
    for row in ["Group by none", "Group by date", "Group by type", "Group by owner", "Folders at top"] {
        let r = rect(&d, row).unwrap_or_else(|| panic!("no row {row}"));
        assert!(r.top() >= 0.0 && r.bottom() <= 600.0, "{row}: {r:?}");
    }
    let p = rect(&d, "Group by type").expect("row").center();
    d.click_at(p);
    d.frames(3);
    assert_eq!(d.home().grouped_by(), Some(GroupBy::Type));
    assert_eq!(d.home().sort_words(), "Sorted by name, grouped by type");
}

/// The Group by commands of each page: the same choices as its menu.
#[test]
fn each_page_offers_what_it_can_be_grouped_by() {
    let mut d = open(mixture());
    let ids = |d: &Driver| {
        d.home().commands().iter().filter(|c| c.id.starts_with("group.")).map(|c| c.id.trim_start_matches("group.").to_string()).collect::<Vec<_>>()
    };
    let all = ["none", "date", "type", "owner"];
    for (view, offers) in [
        (View::Mine("ada".into()), &all[..]),
        (View::Shared(Some("ada/Beans".into())), &all),
        (View::Drive("d1".into(), String::new()), &all),
        (View::Starred, &all),
        (View::Kind("sheet"), &["none", "date", "owner"]),
        (View::Kind("board"), &["none", "date", "owner"]),
        (View::Shared(None), &[]),
        (View::Sharing, &[]),
        (View::Recent, &[]),
        (View::Storage, &[]),
        (View::Bin, &[]),
        (View::Drives, &[]),
    ] {
        d.home_mut().view = Some(view.clone());
        assert_eq!(ids(&d), offers, "{view:?}");
    }
    // What a search finds isn't grouped.
    d.home_mut().view = Some(View::Starred);
    d.home_mut().set_group(Some(GroupBy::Date));
    d.home_mut().finder.search = "plan".into();
    assert!(ids(&d).is_empty() && d.home().grouped_by().is_none());
    // Without accounts there are no owners.
    d.home_mut().finder.search.clear();
    d.home_mut().accounts = false;
    assert_eq!(ids(&d), ["none", "date", "type"]);
}

/// Each kind of page keeps its own choice, kept as one setting, and Sort and Group by leave each other alone.
#[test]
fn choices_are_kept_per_kind_of_page() {
    let mut d = open(mixture());
    let before = d.home().store.setting("starsheets_home_sort");
    run(&mut d, "group.date");
    d.home_mut().navigate(View::Kind("sheet"));
    run(&mut d, "group.owner");
    d.home_mut().navigate(View::Starred);
    d.frames(2);
    assert_eq!(d.home().grouped_by(), None);
    d.home_mut().navigate(View::Mine("ada/Beans".into()));
    assert_eq!(d.home().grouped_by(), Some(GroupBy::Date), "every folder has the folders' choice");
    assert_eq!(d.home().store.setting("starsheets_home_group").as_deref(), Some("folders=date,sheet=owner"));
    assert_eq!(d.home().store.setting("starsheets_home_sort"), before);
    run(&mut d, "sort.size");
    assert_eq!(d.home().grouped_by(), Some(GroupBy::Date));
    run(&mut d, "group.none");
    assert_eq!(d.home().store.setting("starsheets_home_group").as_deref(), Some("sheet=owner"));
}

#[test]
fn damaged_choices_count_as_none_and_leave_the_others() {
    let read = |s: &str| GroupChoices::parse(s).text();
    assert_eq!(read(""), "");
    assert_eq!(read("folders=date,sheet=owner"), "folders=date,sheet=owner");
    assert_eq!(read("folders=colour,sheet=owner"), "sheet=owner");
    assert_eq!(read("cellar=date,,=,x,board=date=type,starred=type"), "starred=type");
    // Choices of pages and kinds that come later stay for the build that knows them.
    assert_eq!(read("bin=deleted,recent=opened,search=folder"), "bin=deleted,recent=opened,search=folder");
    // One that this page doesn't offer: not grouped.
    let mut d = open(mixture());
    d.home_mut().sort.group = GroupChoices::parse("folders=folder,sheet=type");
    assert_eq!(d.home().grouped_by(), None);
    d.home_mut().view = Some(View::Kind("sheet"));
    assert_eq!(d.home().grouped_by(), None);
}

/// What is on screen of a long page, scrolled to random places: a piece of the page's order without gaps,
/// and a click there selects that very item; a Shift+click what stands between.
#[test]
fn a_long_page_scrolled_anywhere() {
    let mut seed = 99_u64;
    let mut next = move |n: u64| {
        seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        (seed >> 33) % n
    };
    for (list, width) in [(true, 1280.0), (false, 760.0), (false, 1500.0)] {
        let mut d = open(many(400, 37));
        d.h.set_size(egui::vec2(width, 800.0));
        d.home_mut().list = list;
        run(&mut d, "group.date");
        let page = expected(&d);
        let order = names(&d);
        let mut anchor: Option<usize> = None;
        for step in 0..60 {
            let by = [-3000.0, -900.0, -150.0, 150.0, 900.0, 3000.0][next(6) as usize];
            d.h.event(Event::PointerMoved(Pos2::new(width - 200.0, 500.0)));
            d.h.event(Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: egui::vec2(0.0, by),
                phase: egui::TouchPhase::Move,
                source: egui::MouseWheelSource::Unknown,
                modifiers: Modifiers::NONE,
            });
            d.frames(30);
            let on: Vec<usize> = (0..page.len())
                .filter(|&i| {
                    let name = page[i].strip_prefix("# ").map_or_else(|| format!("item:{}", page[i]), |w| format!("group:{w}"));
                    rect(&d, &name).is_some()
                })
                .collect();
            assert!(on.len() > 3 && on.windows(2).all(|w| w[1] == w[0] + 1), "list={list} width={width} step {step}: {on:?}");
            let seen: Vec<&String> = on
                .iter()
                .map(|&i| &page[i])
                .filter(|n| rect(&d, &format!("item:{n}")).is_some_and(|r| r.center().y > 260.0 && r.center().y < 760.0))
                .collect();
            let Some(name) = (!seen.is_empty()).then(|| seen[next(seen.len() as u64) as usize].clone()) else { continue };
            let i = order.iter().position(|n| *n == name).expect("listed");
            let shift = anchor.is_some() && next(2) == 0;
            let p = at(&d, &name);
            press(&mut d, p, if shift { Modifiers::SHIFT } else { Modifiers::NONE });
            let from = if shift { anchor.unwrap_or(i) } else { i };
            let picked: Vec<String> = d.home().selected.iter().map(|x| d.home().label_of(x)).collect();
            assert_eq!(picked, order[from.min(i)..=from.max(i)], "list={list} width={width} step {step}");
            if !shift {
                anchor = Some(i);
            }
            // Two clicks at one place are a double click only when they come close together.
            let now = d.h.ctx.input(|i| i.time);
            d.h.input_mut().time = Some(now + 10.0);
        }
    }
}

/// Many random lists: drawn = `shown_order()` = the viewer's order = Ctrl+A, each item once, no heading twice.
#[test]
fn random_lists_have_one_order() {
    let mut seed = 616_u64;
    let mut next = move |n: u64| {
        seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        (seed >> 33) % n
    };
    let mut d = open(mixture());
    d.h.set_size(egui::vec2(1500.0, 6000.0));
    for round in 0..60 {
        let n = next(24) as usize;
        let ends = ["xlsx", "docx", "pptx", "kanban", "png", "mp4", "mp3", "pdf", "txt", "zzz"];
        let files: Vec<Json> = (0..n)
            .map(|i| {
                let owner = ["ada", "sam1", "sam2", "zoe", "", "~1", "gone"][next(7) as usize];
                let when = [0, NOW, NOW - DAY, NOW - 3 * DAY, NOV, NOV - 40 * DAY, NOW + DAY][next(7) as usize];
                file(&format!("r{i}"), &format!("{} {i}.{}", ["b", "a"][next(2) as usize], ends[next(10) as usize]), "ada", owner, when)
            })
            .collect();
        let names: Vec<String> = (0..next(5)).map(|i| format!("ada/F{i}")).collect();
        let folders: Vec<(&str, i64)> = names.iter().map(|n| (n.as_str(), [0, NOW, NOV][next(3) as usize])).collect();
        d.home_mut().take_list(listing(&files, &folders));
        let h = d.home_mut();
        h.list = next(2) == 0;
        h.sort.sort_by = next(3) as u8;
        h.sort.descending = next(2) == 0;
        h.sort.mixed = next(2) == 0;
        let by = [None, Some(GroupBy::Date), Some(GroupBy::Type), Some(GroupBy::Owner)][next(4) as usize];
        h.set_group(by);
        d.frames(3);
        let shown = d.home().shown_order();
        assert_eq!(shown.len(), n + folders.len(), "round {round}: nothing lost");
        let mut words = heads(&d);
        words.sort();
        words.dedup();
        assert_eq!(words.len(), d.home().shown_groups().len(), "round {round}: a heading twice");
        if !shown.is_empty() {
            one_order(&mut d, &format!("round {round} by {by:?}"));
        }
    }
}
