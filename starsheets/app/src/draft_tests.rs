//! Card 647: a kept draft belongs to the person who typed it.
#![allow(clippy::unwrap_used, clippy::expect_used, reason = "tests")]
use std::cell::RefCell;
use std::collections::BTreeMap;

use super::*;
use gridcraft_engine::Session;
use gridcraft_ui_egui::Services;

#[derive(Default)]
struct Tab(RefCell<BTreeMap<String, String>>);

impl Store for Tab {
    fn keys(&self) -> Vec<String> {
        self.0.borrow().keys().cloned().collect()
    }
    fn get(&self, key: &str) -> Option<String> {
        self.0.borrow().get(key).cloned()
    }
    fn set(&self, key: &str, text: &str) -> bool {
        self.0.borrow_mut().insert(key.into(), text.into());
        true
    }
    fn remove(&self, key: &str) {
        self.0.borrow_mut().remove(key);
    }
}

fn account(id: &str) -> Owner {
    owner(Some(id.into()), true, true).unwrap()
}

/// What the page got back, and opened.
fn take(tab: &Tab, owner: &Owner, file: &str) -> Option<Json> {
    let mut got = None;
    give_back(tab, owner, file, |v| {
        got = Some(v.clone());
        true
    });
    got
}

fn cell(text: &str) -> Json {
    json!({ "sheet": 0, "row": 1, "col": 2, "text": text, "lost": null })
}

#[test]
fn a_kept_draft_is_its_own_persons() {
    let (tab, ann, ben) = (Tab::default(), account("a1"), account("b2"));
    assert!(keep(&tab, &ann, "f1", &cell("ann's")));
    for other in [&ben, &Owner::NoAccounts] {
        assert_eq!(words(&tab, other, "f1"), None);
        assert_eq!(take(&tab, other, "f1"), None);
    }
    // Another person's own draft for the same file takes nothing away.
    assert!(keep(&tab, &ben, "f1", &cell("ben's")));
    assert_eq!(take(&tab, &ben, "f1").unwrap()["text"], "ben's");
    assert_eq!(words(&tab, &ann, "f1").as_deref(), Some("ann's"));
    assert_eq!(words(&tab, &ann, "f1").as_deref(), Some("ann's"), "looking leaves it there");
    assert_eq!(words(&tab, &ann, "f2"), None, "another file");
    assert_eq!(take(&tab, &ann, "f1").unwrap()["text"], "ann's");
    assert_eq!(take(&tab, &ann, "f1"), None, "given back once");
}

#[test]
fn a_draft_without_an_owner_is_left_alone_and_not_shown() {
    let tab = Tab::default();
    tab.set("starsheets_draft_f1", &cell("text").to_string());
    for who in [account("a1"), Owner::NoAccounts] {
        assert_eq!(words(&tab, &who, "f1"), None);
        assert_eq!(take(&tab, &who, "f1"), None);
    }
    assert_eq!(tab.keys(), ["starsheets_draft_f1"]);
}

#[test]
fn whose_page_it_is_must_be_known() {
    assert_eq!(owner(Some("a1".into()), true, false), Some(Owner::Account("a1".into())));
    assert_eq!(owner(None, true, true), None, "a name alone is not enough");
    assert_eq!(owner(None, false, false), None, "nothing heard yet, or signed out");
    assert_eq!(owner(None, false, true), Some(Owner::NoAccounts), "sign-in is off");
    let tab = Tab::default();
    assert!(keep(&tab, &Owner::NoAccounts, "f1", &cell("mine")));
    assert_eq!(words(&tab, &Owner::NoAccounts, "f1").as_deref(), Some("mine"));
}

#[test]
fn words_that_could_not_be_entered_are_shown_as_they_were_said() {
    let (tab, ann) = (Tab::default(), account("a1"));
    let mut lost = cell("=A1+");
    lost["lost"] = "This was not entered: =A1+".into();
    keep(&tab, &ann, "f1", &lost);
    assert_eq!(words(&tab, &ann, "f1").as_deref(), Some("This was not entered: =A1+"));
    keep(&tab, &ann, "f1", &cell(""));
    assert_eq!(words(&tab, &ann, "f1"), None, "nothing typed");
}

#[test]
fn a_draft_goes_only_after_its_cell_is_open() {
    let (tab, ann) = (Tab::default(), account("a1"));
    keep(&tab, &ann, "f1", &cell("half a word"));
    let kept = || words(&tab, &ann, "f1");
    give_back(&tab, &ann, "f1", |_| {
        assert!(kept().is_some(), "still there while the cell opens");
        false
    });
    assert_eq!(kept().as_deref(), Some("half a word"), "it did not open");
    give_back(&tab, &ann, "f1", |_| true);
    assert_eq!(kept(), None);
}

// ---- the kept cell and a real spreadsheet: it is given back when the page joins the file (again) ----

const BOX: &str = "Not entered";

/// What waits in the bar (card 706).
fn bar() -> String {
    crate::arrived::texts().join("\n")
}

/// A spreadsheet with the sheets 0 and 1, the first in view.
fn book() -> SheetApp {
    let mut app = SheetApp::new(Session::new(), Services::default());
    app.ui.autocomplete = false;
    for (command, args) in [("file.new", json!({})), ("home.insertSheet", json!({"name": "Two"})), ("sheet.activate", json!({"sheet": 0}))] {
        app.session.execute(command, args).unwrap();
    }
    app
}

fn types(app: &mut SheetApp, sheet: usize, at: &str, text: &str) {
    app.session.execute("sheet.activate", json!({ "sheet": sheet })).unwrap();
    app.session.execute("selection.set", json!({ "range": at })).unwrap();
    app.begin_edit(Some(text.into()), false);
}

/// Somebody protects sheet `sheet`, or takes that away. What is in view stays.
fn lock(app: &mut SheetApp, sheet: usize, on: bool) {
    let shown = app.session.active().unwrap().wb.active_sheet();
    app.session.execute("sheet.activate", json!({ "sheet": sheet })).unwrap();
    app.session.execute(if on { "review.protectSheet" } else { "review.unprotectSheet" }, json!({})).unwrap();
    app.session.execute("sheet.activate", json!({ "sheet": shown })).unwrap();
}

/// The open cell: its sheet, its place and its text.
fn being_typed(app: &SheetApp) -> Option<(usize, String, String)> {
    app.editor.as_ref().map(|e| (e.sheet, e.cell.to_string(), e.text.clone()))
}

fn joins(tab: &Tab, app: &mut SheetApp) {
    if let Some(text) = restore(tab, &account("a1"), "f1", app) {
        app.message = Some((BOX.into(), text));
    }
}

fn kept(tab: &Tab) -> Option<String> {
    words(tab, &account("a1"), "f1")
}

/// "half" was typed in B2, the page loaded again, and B2 is locked meanwhile.
fn locked_meanwhile() -> (Tab, SheetApp) {
    let (tab, mut app) = (Tab::default(), book());
    types(&mut app, 0, "B2", "half");
    assert!(keep_cell(&tab, Some(&account("a1")), "f1", &app));
    app.cancel_edit();
    lock(&mut app, 0, true);
    joins(&tab, &mut app);
    assert_eq!((being_typed(&app), kept(&tab).as_deref()), (None, Some("half")), "it can't open now");
    app.message = None;
    (tab, app)
}

#[test]
fn a_locked_draft_waits_while_another_cell_is_typed_in() {
    let (tab, mut app) = locked_meanwhile();
    types(&mut app, 1, "D4", "other");
    joins(&tab, &mut app);
    assert_eq!(being_typed(&app), Some((1, "D4".into(), "other".into())));
    assert_eq!(kept(&tab).as_deref(), Some("half"), "still locked");
    assert!(app.message.is_none(), "and nobody is interrupted: {:?}", app.message);
    lock(&mut app, 0, false);
    joins(&tab, &mut app);
    assert_eq!(being_typed(&app), Some((1, "D4".into(), "other".into())));
    assert_eq!(kept(&tab).as_deref(), Some("half"), "unlocked");
    assert!(app.commit_edit(0, 0, false, false));
    joins(&tab, &mut app);
    assert_eq!(being_typed(&app), Some((0, "B2".into(), "half".into())), "its own cell, when nothing is open");
    assert_eq!(kept(&tab), None);
}

#[test]
fn a_draft_waits_while_its_own_cell_is_typed_in() {
    let (tab, mut app) = locked_meanwhile();
    lock(&mut app, 0, false);
    types(&mut app, 0, "B2", "new");
    joins(&tab, &mut app);
    assert_eq!(being_typed(&app), Some((0, "B2".into(), "new".into())));
    assert_eq!(kept(&tab).as_deref(), Some("half"));
}

/// The page is to load again while an earlier draft still waits: that is one place, for one draft.
#[test]
fn a_draft_that_waits_is_not_replaced_by_the_next() {
    let (tab, mut app) = locked_meanwhile();
    types(&mut app, 1, "D4", "other");
    assert!(!keep_cell(&tab, Some(&account("a1")), "f1", &app), "the page stays as it is");
    assert_eq!(kept(&tab).as_deref(), Some("half"));
    app.cancel_edit();
    assert!(keep_cell(&tab, Some(&account("a1")), "f1", &app), "nothing is being typed");
    assert!(
        !keep_cell(&tab, None, "f1", &{
            types(&mut app, 1, "D4", "other");
            app
        }),
        "whose it is isn't known"
    );
}

/// The place it was typed in is no cell of its own any more, or not there at all.
#[test]
fn a_draft_opens_in_no_cell_but_its_own() {
    let (tab, mut app) = locked_meanwhile();
    lock(&mut app, 0, false);
    app.session.execute("selection.set", json!({"range": "A1:B2"})).unwrap();
    app.session.execute("home.mergeCells", json!({"range": "A1:B2"})).unwrap();
    joins(&tab, &mut app);
    assert_eq!((being_typed(&app), kept(&tab).as_deref()), (None, Some("half")), "merged away");
    let mut gone = cell("far");
    gone["sheet"] = 7.into();
    let (tab, mut app) = (Tab::default(), book());
    keep(&tab, &account("a1"), "f1", &gone);
    joins(&tab, &mut app);
    assert_eq!((being_typed(&app), kept(&tab).as_deref()), (None, Some("far")), "no such sheet");
}

/// The box holds what was typed and could not be entered: neither a draft nor GridCraft's own words
/// take its place.
#[test]
fn a_box_with_words_is_not_replaced() {
    let (tab, mut app) = locked_meanwhile();
    let mut lost = cell("=A1+");
    lost["lost"] = "This was not entered: =A1+".into();
    for draft in [None, Some(lost)] {
        if let Some(d) = draft {
            tab.remove(&key(&account("a1"), "f1"));
            keep(&tab, &account("a1"), "f1", &d);
        }
        let was = kept(&tab);
        app.message = Some((BOX.into(), "typed before".into()));
        joins(&tab, &mut app);
        assert_eq!(app.message.as_ref().map(|m| m.1.as_str()), Some("typed before"));
        assert_eq!(kept(&tab), was);
    }
    app.message = None;
    joins(&tab, &mut app);
    assert_eq!(app.message.as_ref().map(|m| m.1.as_str()), Some("This was not entered: =A1+"));
    assert_eq!(kept(&tab), None, "the box has it");
}

/// Fixed-seed random numbers (xorshift).
struct Rng(u64);

impl Rng {
    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        ((self.0 >> 11) % n as u64) as usize
    }
}

/// More than one: it is asked for more often.
const STEPS: [&str; 16] = [
    "open",
    "open",
    "open",
    "type",
    "type",
    "enter",
    "escape",
    "lock",
    "lock",
    "lock",
    "unlock",
    "reconnect",
    "reload",
    "reload",
    "rows moved",
    "box read",
];
const CELLS: [&str; 3] = ["A1", "B2", "C3"];

fn in_cell(app: &SheetApp, sheet: usize, at: CellRef) -> String {
    let wb = &app.session.active().unwrap().wb;
    gridcraft_engine::display::edit_text(wb, wb.sheet(sheet).unwrap(), at)
}

fn is_locked(app: &SheetApp, sheet: usize, at: CellRef) -> bool {
    app.session.locked_cell_message(sheet, at).is_some()
}

/// Card 647: cells opened, typed in, closed, locked and unlocked, the connection lost and the page loaded
/// again, in a random order (fixed seeds). After every step each typed word is in a cell, in the open one,
/// in a box, in the bar or still kept, unless the person themselves typed over it or pressed Escape.
#[test]
fn typed_words_are_never_lost_in_any_order() {
    // How often a draft waited for an open cell, opened, was locked out; a page stayed as it was.
    let mut met = [0; 4];
    for seed in 1..=600u64 {
        let mut r = Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15));
        let (tab, mut app, me) = (Tab::default(), book(), account("a1"));
        crate::arrived::empty();
        let (mut typed, mut n, mut did): (Vec<String>, usize, Vec<&str>) = (Vec::new(), 0, Vec::new());
        let mut word = |typed: &mut Vec<String>| {
            n += 1;
            typed.push(format!("w{n:03}x"));
            typed.last().cloned().unwrap()
        };
        for _ in 0..60 {
            let step = STEPS[r.below(STEPS.len())];
            did.push(step);
            let waits = tab.get(&key(&me, "f1"));
            match step {
                // A box that is open has to be closed first.
                "open" if app.editor.is_none() && app.message.is_none() => {
                    types(&mut app, r.below(2), CELLS[r.below(3)], "");
                    app.message = None;
                }
                "type" => {
                    if let Some(e) = app.editor.as_mut() {
                        e.text.push_str(&word(&mut typed));
                    }
                }
                // Enter in a cell that was locked while it was open: GridCraft's own answer, not asked here.
                "enter" if app.editor.as_ref().is_some_and(|e| e.sheet_uid == 0 || !is_locked(&app, e.sheet, e.cell)) => {
                    let (sheet, at) = app.editor.as_ref().map(|e| (e.sheet, e.cell)).unwrap();
                    let before = in_cell(&app, sheet, at);
                    app.commit_edit(0, 0, false, false);
                    crate::opencell::say(&mut app);
                    let after = in_cell(&app, sheet, at);
                    typed.retain(|w| !before.contains(w) || after.contains(w));
                }
                "escape" => {
                    if let Some(e) = app.editor.as_ref() {
                        typed.retain(|w| !e.text.contains(w));
                        app.cancel_edit();
                    }
                }
                "lock" | "unlock" => lock(&mut app, r.below(2), step == "lock"),
                "reconnect" | "reload" => {
                    if step == "reload" && app.message.is_none() {
                        if keep_cell(&tab, Some(&me), "f1", &app) {
                            app.cancel_edit();
                        } else {
                            met[3] += 1;
                        }
                    }
                    let (open, waits) = (being_typed(&app), tab.get(&key(&me, "f1")));
                    joins(&tab, &mut app);
                    if let Some(v) = waits.as_ref().map(|t| serde_json::from_str::<Json>(t).unwrap()) {
                        if open.is_some() {
                            met[0] += 1;
                            assert_eq!((being_typed(&app), tab.get(&key(&me, "f1"))), (open, waits), "seed {seed}: {did:?}");
                        } else if let Some((sheet, _, text)) = being_typed(&app) {
                            met[1] += 1;
                            let e = app.editor.as_ref().unwrap();
                            assert_eq!(json!([sheet, e.cell.row, e.cell.col, text]), json!([v["sheet"], v["row"], v["col"], v["text"]]));
                        } else {
                            met[2] += 1;
                        }
                    }
                    app.message.take_if(|m| m.0 != BOX);
                }
                "rows moved" => {
                    if let Some(e) = app.editor.as_mut() {
                        e.sheet_uid = 0;
                    }
                }
                "box read" => {
                    let text = app.message.take().map(|(_, text)| text).unwrap_or_default() + &bar();
                    crate::arrived::empty();
                    typed.retain(|w| !text.contains(w));
                }
                _ => {}
            }
            let mut all: String = tab.keys().iter().filter_map(|k| tab.get(k)).collect();
            all += &app.editor.as_ref().map(|e| e.text.clone()).unwrap_or_default();
            all += &app.message.as_ref().map(|m| m.1.clone()).unwrap_or_default();
            all += &bar();
            for (sheet, at) in (0..2).flat_map(|s| CELLS.map(|c| (s, CellRef::parse(c).unwrap()))) {
                all += &in_cell(&app, sheet, at);
            }
            let lost: Vec<&String> = typed.iter().filter(|w| !all.contains(*w)).collect();
            assert!(lost.is_empty(), "seed {seed}: {lost:?} after {did:?}; before it {waits:?} was kept");
        }
    }
    assert!(met.iter().all(|n| *n > 20), "each of them happened: {met:?}");
}

/// Card 679: before Move to bin what is typed in a cell is entered, and an open cell with nothing new in it is closed.
#[test]
fn move_to_bin_enters_the_typed_cell_first() {
    let mut app = book();
    types(&mut app, 0, "B2", "last word");
    assert!(crate::shell::settle_for_bin(&mut app));
    assert_eq!(being_typed(&app), None);
    let cell = gridcraft_engine::core::CellRef::parse("B2").unwrap();
    let entered = app.session.active().unwrap().wb.sheets[0].cell(cell).map(|c| c.input_text());
    assert_eq!(entered.as_deref(), Some("last word"));
    assert!(crate::shell::settle_for_bin(&mut app), "nothing is being typed");
    assert_eq!(app.message, None);
}

/// Card 679: what can't be entered, or is only half there, stays open with every letter, and the file stays.
#[test]
fn move_to_bin_waits_for_what_is_half_written() {
    let stays = |app: &mut SheetApp, words: &str| {
        let typed = being_typed(app);
        assert!(!crate::shell::settle_for_bin(app), "{words}");
        assert_eq!(being_typed(app), typed, "{words}");
        let (_, said) = app.message.take().expect("it says why");
        assert!(said.starts_with("Not moved to the bin: ") && said.contains(words), "{said}");
    };
    let mut app = book();
    let mut note = starbase_design::half_written::Draft::empty("a note");
    egui::TextBuffer::replace_with(&mut note, "words");
    stays(&mut app, "a note");
    drop(note);
    types(&mut app, 0, "B2", "=SUM(A1");
    stays(&mut app, "a formula");
    let mut app = book();
    types(&mut app, 0, "B2", "mine");
    lock(&mut app, 0, true);
    stays(&mut app, "locked");
    let mut app = book();
    let made = app.session.execute("insert.textBox", json!({"text": "was"})).unwrap();
    let shape = u32::try_from(made["shape"].as_u64().unwrap()).unwrap();
    assert!(app.begin_text_box_edit(shape));
    assert!(crate::shell::settle_for_bin(&mut app), "a text box that was only opened");
    assert!(app.begin_text_box_edit(shape));
    app.text_box_editor.as_mut().unwrap().text.push('x');
    stays(&mut app, "in a text box");
    assert!(app.text_box_editor.is_some());
}

/// A cell that may have moved can't be entered before Move to bin: it stays open, and the file stays.
#[test]
fn move_to_bin_waits_for_a_cell_that_may_have_moved() {
    crate::arrived::empty();
    let mut app = book();
    types(&mut app, 0, "B2", "mine");
    app.editor.as_mut().unwrap().sheet_uid = 0;
    assert!(!crate::shell::settle_for_bin(&mut app));
    assert_eq!(being_typed(&app), Some((0, "B2".into(), "mine".into())));
    assert!(app.message.take().is_some_and(|m| m.1.ends_with("The file was not moved to the bin.")), "it says why");
}

/// Card 583: the page asks about a letter in a cell or a text box, not about one that was only opened.
#[test]
fn only_what_is_typed_in_the_sheet_is_asked_about() {
    use crate::shell::typed_in_sheet;
    let mut app = book();
    types(&mut app, 0, "B2", "mine");
    assert_eq!(typed_in_sheet(&app), Some("in a cell"));
    let ed = app.editor.as_mut().unwrap();
    ed.original = Some(ed.text.clone());
    assert_eq!(typed_in_sheet(&app), None, "a cell that was only opened");
    let mut app = book();
    let made = app.session.execute("insert.textBox", json!({"text": "was"})).unwrap();
    assert!(app.begin_text_box_edit(u32::try_from(made["shape"].as_u64().unwrap()).unwrap()));
    assert_eq!(typed_in_sheet(&app), None, "a text box that was only opened");
    app.text_box_editor.as_mut().unwrap().text.push('x');
    assert_eq!(typed_in_sheet(&app), Some("in a text box"));
}

/// Card 679: a change the server refused is counted, whatever else is said is not.
#[test]
fn a_refused_change_is_counted_for_move_to_bin() {
    let app = book();
    let before = crate::arrived::refusals();
    crate::arrived::say(&app, "Starbase Sheets", "Something else".into(), None);
    assert_eq!(crate::arrived::refusals(), before);
    crate::arrived::say(&app, "Change not saved", "B2 is locked".into(), None);
    crate::arrived::refused(&app, "it is locked", "B3".into(), None);
    crate::arrived::say(&app, BOX, "Not entered: v".into(), None);
    assert_eq!(crate::arrived::refusals(), before + 3);
}
