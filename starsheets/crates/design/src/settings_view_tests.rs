//! Card 142 slice 5: Drive's view choices follow the account. The account's side is shaped
//! exactly like the server's answer (`{name: {"v", "t"}}`, spaces.rs settings area); a save is
//! what `Local::save_due` sends (`{"for", "changes"}`), whose `changes` the server merges in.
use super::*;
use crate::settings_ask::{ROWS, Step, asked_rows, asked_value, plan, plan_rows};
use serde_json::json;

/// `owner`'s copy after the server answered a read with `settings`.
fn read(owner: &str, settings: Value) -> Local {
    let mut l = Local::new(owner);
    l.fetched(&settings).unwrap();
    l
}

/// What computer A sends, as the account holds it afterwards.
fn sent(l: &mut Local) -> Value {
    let body = l.save_due(u64::MAX / 2, true).expect("the choice is sent");
    assert_eq!(body["for"], json!(l.owner()), "sent only for its owner");
    body["changes"].clone()
}

#[test]
fn a_view_choice_made_on_computer_a_shows_on_computer_b() {
    let mut a = read("ann", json!({}));
    // On A: List view, sort by the second key descending, Owner hidden (Modified dragged wider:
    // that width is A's screen's), small grid cards with no dates, "all" in the tree.
    for (key, word) in [
        ("starsheets_home_list", "1"),
        ("starsheets_home_sort", "110"),
        ("starsheets_home_cols", "-owner,modified=240"),
        ("starsheets_home_grid", "100"),
        ("tree_scope_drive", "all"),
    ] {
        let kept = write_with(&mut a, false, key, word, 10);
        assert!(kept.is_some(), "{key}: the choice goes to the account");
    }
    assert_eq!(
        write_with(&mut a, false, "starsheets_home_cols", "-owner,modified=240", 11),
        Some(Some("modified=240".into())),
        "A keeps its own width"
    );
    let account = sent(&mut a);
    // B: the same person on another computer, whose browser holds nothing (or other widths).
    let b = read("ann", account);
    assert_eq!(read_with(&b, false, "starsheets_home_list", None), Some(Some("1".into())), "List view on B");
    assert_eq!(read_with(&b, false, "starsheets_home_sort", None), Some(Some("110".into())));
    assert_eq!(read_with(&b, false, "starsheets_home_grid", None), Some(Some("100".into())));
    assert_eq!(read_with(&b, false, "tree_scope_drive", None), Some(Some("all".into())));
    assert_eq!(
        read_with(&b, false, "starsheets_home_cols", Some("type=90")),
        Some(Some("-owner,type=90".into())),
        "Owner hidden on B, B's own widths"
    );
    // Grid chosen on B later shows on A after its next read.
    let mut b = b;
    write_with(&mut b, false, "starsheets_home_list", "0", 20).unwrap();
    let a = read("ann", sent(&mut b));
    assert_eq!(read_with(&a, false, "starsheets_home_list", None), Some(Some("0".into())), "Grid view back on A");
}

#[test]
fn an_empty_account_gets_the_defaults_and_nothing_is_copied_or_asked() {
    // This browser holds someone's old choices (person A, before slice 5).
    let old = |k: &str| match k {
        "starsheets_home_list" => Some("1".to_string()),
        "starsheets_home_cols" => Some("-size,owner=200".to_string()),
        "tree_scope_drive" => Some("all".to_string()),
        _ => None,
    };
    let here = here_with(old);
    assert_eq!(here.get("drive.view"), Some(&json!("list")), "the old choices are read for the question");
    assert_eq!(here.get("drive.hidden_columns"), Some(&json!(["size"])));
    let b = read("bob", json!({}));
    for key in ["starsheets_home_list", "starsheets_home_sort", "starsheets_home_grid", "tree_scope_drive"] {
        assert_eq!(read_with(&b, false, key, old(key).as_deref()), Some(None), "{key}: Bob gets the default, not the browser's");
    }
    assert_eq!(
        read_with(&b, false, "starsheets_home_cols", Some("-size,owner=200")),
        Some(Some("owner=200".into())),
        "no hidden column; this screen's width stays"
    );
    // James (11 Dec): nothing asked, nothing copied into Bob's account.
    let mut b = b;
    assert!(matches!(plan(&b, false, &here), Step::Defaults(_)), "an empty account is never asked");
    assert!(b.save_due(u64::MAX / 2, true).is_none(), "nothing sent for Bob");
}

#[test]
fn only_on_this_computer_keeps_this_computers_scheme_while_the_views_follow() {
    use crate::scheme::{self, Scheme};
    scheme::sign_in(Some("ann"));
    // Ann turned "Only on this computer" on with Dark; her account says Light and List view.
    scheme::store(&scheme::here_key("ann"), "dark");
    let mut l = read("ann", json!({"scheme": {"v": "light", "t": 5}, "drive.view": {"v": "list", "t": 5}}));
    write_with(&mut l, false, "starsheets_home_sort", "201", 10).unwrap();
    assert_eq!(scheme::follow_with(l.raw("scheme").as_ref(), "ann"), Some(Scheme::Dark), "the switch keeps this computer's");
    assert!(scheme::only_here_for("ann"), "a view choice never turns the switch off");
    assert_eq!(read_with(&l, false, "starsheets_home_list", None), Some(Some("1".into())), "the view still follows");
    // Old view choices are offered by the question; the scheme kept here is not.
    scheme::store("starsheets_home_grid", "001");
    let here = crate::settings_ask::here();
    assert!(!here.contains_key("scheme"), "a scheme kept on purpose is never offered");
    assert_eq!(here.get("drive.grid"), Some(&json!("001")));
    scheme::sign_in(None);
}

#[test]
fn reset_resets_the_views_too_and_drive_reads_again() {
    let mut l = read("ann", json!({"drive.view": {"v": "list", "t": 5}, "drive.hidden_columns": {"v": ["owner"], "t": 5}}));
    let before = stamp_with(Some(&l), false);
    let undo = l.reset(10).unwrap();
    assert_ne!(stamp_with(Some(&l), false), before, "Drive sees the change and reads again");
    assert_eq!(read_with(&l, false, "starsheets_home_list", Some("1")), Some(None), "back to the default view");
    assert_eq!(read_with(&l, false, "starsheets_home_cols", Some("-owner,size=80")), Some(Some("size=80".into())), "every column shows again");
    l.undo_reset("ann", &undo, 11).unwrap();
    assert_eq!(read_with(&l, false, "starsheets_home_list", None), Some(Some("1".into())), "Undo puts it back");
}

#[test]
fn not_signed_in_or_the_question_waiting_reads_this_browser_as_before() {
    let mut l = Local::new("ann");
    assert_eq!(read_with(&l, false, "starsheets_home_list", Some("1")), None, "the account not read yet");
    assert_eq!(write_with(&mut l, false, "starsheets_home_list", "1", 1), None);
    let mut l = read("ann", json!({"drive.view": {"v": "grid", "t": 5}}));
    assert_eq!(read_with(&l, true, "starsheets_home_list", Some("1")), None, "held while the question waits");
    assert_eq!(write_with(&mut l, true, "starsheets_home_list", "1", 1), None);
    assert_ne!(stamp_with(Some(&l), true), stamp_with(Some(&l), false), "answering the question reads again");
    assert_eq!(read_with(&l, false, "starsheets_home_photos_hint_locked", Some("1")), None, "a key that stays in the browser");
    // Junk never reaches the account.
    assert_eq!(write_with(&mut l, false, "starsheets_home_sort", "x1", 2), None);
    assert!(l.pending().is_empty());
}

#[test]
fn old_choices_are_offered_once_in_the_question_and_then_cleared_keeping_widths() {
    use crate::scheme;
    let l = read("ann", json!({"drive.view": {"v": "grid", "t": 5}}));
    let mut here = Map::new();
    here.insert("drive.view".into(), json!("list"));
    here.insert("drive.tree_scope".into(), json!("all"));
    let Step::Ask(d) = plan(&l, false, &here) else { panic!("a different choice is asked about") };
    let rows: Vec<(&str, String, String)> = d.iter().map(|d| (d.name, d.here_words(), d.account_words())).collect();
    assert!(rows.contains(&("drive.view", "List".into(), "Grid".into())), "{rows:?}");
    assert!(rows.contains(&("drive.tree_scope", "Include subfolders".into(), "This folder".into())), "{rows:?}");
    scheme::store("starsheets_home_list", "1");
    scheme::store("starsheets_home_cols", "-owner,size=80");
    clear_here(&crate::settings_ask::asked_rows(Some(&crate::settings_ask::asked_value(&[]))));
    assert_eq!(scheme::stored("starsheets_home_list"), None, "never offered again, to anyone");
    assert_eq!(scheme::stored("starsheets_home_cols").as_deref(), Some("size=80"), "widths stay on this computer");
}

/// Review r1 M1: step 4 stored "1" for everyone it settled (asked about the colour scheme only).
const STEP4_MARKER: &str = "1";

/// This browser's old Drive keys, as a person who used Drive before slice 5 left them.
fn store_old_drive_keys() {
    crate::scheme::store("starsheets_home_list", "1");
    crate::scheme::store("starsheets_home_sort", "110");
    crate::scheme::store("starsheets_home_cols", "-owner,size=80");
}

fn drive_rows() -> Vec<&'static str> {
    ROWS.iter().map(|r| r.name).filter(|n| n.starts_with("drive.")).collect()
}

#[test]
fn a_person_asked_in_step_4_is_asked_about_the_drive_rows_and_nothing_is_cleared_first() {
    use crate::scheme;
    store_old_drive_keys();
    let asked = asked_rows(Some(STEP4_MARKER));
    assert_eq!(asked, vec!["scheme".to_string()], "step 4's marker covers the colour scheme only");
    // Ann answered step 4 (her account has a scheme) and kept Drive choices in this browser.
    let ann = read("ann", json!({"scheme": {"v": "light", "t": 5}}));
    let mut here = crate::settings_view::here();
    here.insert("scheme".into(), json!("dark"));
    let step = plan_rows(&ann, &asked, &here);
    let Step::Ask(d) = step else { panic!("the Drive rows are new to her: she is asked, got {step:?}") };
    let names: Vec<&str> = d.iter().map(|d| d.name).collect();
    assert!(!names.contains(&"scheme"), "never asked about the colour scheme again: {names:?}");
    assert!(names.contains(&"drive.view") && names.contains(&"drive.sort") && names.contains(&"drive.hidden_columns"), "{names:?}");
    // Nothing is cleared for rows she has not been asked about yet.
    clear_here(&asked);
    assert_eq!(scheme::stored("starsheets_home_list").as_deref(), Some("1"), "kept until she answers");
    assert_eq!(scheme::stored("starsheets_home_cols").as_deref(), Some("-owner,size=80"));
    // She answers: the marker now covers every row, and only then the old keys go.
    let now = asked_value(&asked);
    let after = asked_rows(Some(&now));
    for n in ROWS.iter().map(|r| r.name) {
        assert!(after.iter().any(|a| a == n), "{n} is covered once answered");
    }
    assert_eq!(plan_rows(&ann, &after, &here), Step::Settled, "asked once: never again");
    clear_here(&after);
    assert_eq!(scheme::stored("starsheets_home_list"), None, "cleared after the answer");
    assert_eq!(scheme::stored("starsheets_home_cols").as_deref(), Some("size=80"), "widths stay");
}

#[test]
fn a_person_with_nothing_stored_here_is_never_asked() {
    let ann = read("ann", json!({"scheme": {"v": "light", "t": 5}, "drive.view": {"v": "list", "t": 5}}));
    for marker in [None, Some(STEP4_MARKER)] {
        assert_eq!(plan_rows(&ann, &asked_rows(marker), &Map::new()), Step::Settled, "marker {marker:?}: nothing to ask");
    }
    // The same choice here as on the account: nothing to ask either.
    let mut here = Map::new();
    here.insert("drive.view".into(), json!("list"));
    assert_eq!(plan_rows(&ann, &asked_rows(Some(STEP4_MARKER)), &here), Step::Settled);
}

#[test]
fn the_james_rules_still_hold_for_a_person_asked_in_step_4() {
    // An empty account: defaults for the Drive rows only, nothing asked, nothing sent.
    let mut bob = read("bob", json!({}));
    let mut here = Map::new();
    here.insert("scheme".into(), json!("dark"));
    here.insert("drive.view".into(), json!("list"));
    let Step::Defaults(m) = plan_rows(&bob, &asked_rows(Some(STEP4_MARKER)), &here) else { panic!("an empty account is never asked") };
    assert_eq!(m.keys().map(String::as_str).collect::<Vec<_>>(), vec!["drive.view"], "only the rows not asked about yet");
    assert_eq!(m["drive.view"], json!("grid"));
    assert!(bob.save_due(u64::MAX / 2, true).is_none(), "nothing sent for Bob");
    // A marker this version does not know is never read as "asked": asked again, nothing lost.
    assert!(asked_rows(Some("junk")).is_empty());
    assert!(asked_rows(Some("[1,2]")).is_empty());
    // Every row known now is covered by the marker written now.
    let all = asked_rows(Some(&asked_value(&[])));
    assert_eq!(all.len(), ROWS.len());
    assert!(drive_rows().iter().all(|n| all.iter().any(|a| a == n)));
}

// ---- Card 142 slice 5b: compact mode follows the account; choices made while waiting survive.

/// The marker slice 5 wrote for everyone it settled: every row it had, compact mode not yet.
fn slice5_marker() -> String {
    json!(["scheme", "drive.view", "drive.sort", "drive.hidden_columns", "drive.grid", "drive.tree_scope"]).to_string()
}

#[test]
fn s5b_compact_follows_the_account_across_two_computers() {
    // Computer A: menus hidden in Sheets.
    let mut a = read("ann", json!({"drive.view": {"v": "list", "t": 5}}));
    assert_eq!(compact_read_with(&a, false), Some(false), "never chosen: menus shown");
    assert!(compact_write_with(&mut a, false, true, 10), "the choice goes to the account");
    assert_eq!(compact_read_with(&a, false), Some(true));
    // Computer B (Docs, Slides or Sheets: one value for every app) shows it after its read.
    let mut b = read("ann", sent(&mut a));
    assert_eq!(compact_read_with(&b, false), Some(true), "menus hidden on B without a click");
    assert_eq!(compact_read_with(&b, true), None, "not while the one-time question waits");
    // Shown again on B: A follows.
    assert!(compact_write_with(&mut b, false, false, 20));
    let a = read("ann", sent(&mut b));
    assert_eq!(compact_read_with(&a, false), Some(false), "menus back on A");
    // Nothing known yet (no read answered): this browser's own key as before.
    assert_eq!(compact_read_with(&Local::new("ann"), false), None);
    assert!(!compact_write_with(&mut Local::new("ann"), false, true, 30));
}

#[test]
fn s5b_compact_here_reads_every_apps_old_key() {
    let get = |m: &'static [(&'static str, &'static str)]| move |k: &str| m.iter().find(|(x, _)| *x == k).map(|(_, v)| v.to_string());
    assert_eq!(compact_here_with(get(&[])), None, "nothing stored");
    assert_eq!(compact_here_with(get(&[("starbase.compact.docs", "junk")])), None, "junk is nothing");
    assert_eq!(compact_here_with(get(&[("starbase.compact.sheets", "0"), ("starbase.compact.slides", "0")])), Some(false));
    assert_eq!(compact_here_with(get(&[("starbase.compact.sheets", "0"), ("starbase.compact.docs", "1")])), Some(true), "on in any app");
    assert_eq!(here_with(get(&[("starbase.compact.slides", "1")])).get("compact"), Some(&json!(true)), "offered to the question");
}

#[test]
fn s5b_a_person_asked_before_is_asked_only_about_compact_and_only_when_it_differs() {
    let asked = asked_rows(Some(&slice5_marker()));
    assert!(!asked.iter().any(|a| a == "compact"), "slice 5's marker never covered compact mode");
    let ann = read("ann", json!({"drive.view": {"v": "list", "t": 5}}));
    // This computer has menus hidden (old key), and an old Drive choice already asked about.
    let mut here = Map::new();
    here.insert("compact".into(), json!(true));
    here.insert("drive.view".into(), json!("grid"));
    let Step::Ask(d) = plan_rows(&ann, &asked, &here) else { panic!("compact differs: asked") };
    assert_eq!(d.iter().map(|d| d.name).collect::<Vec<_>>(), vec!["compact"], "asked about compact only");
    assert_eq!((d[0].here_words(), d[0].account_words()), ("Menus hidden".to_string(), "Menus shown".to_string()));
    // The same as the account (off = never chosen): nothing asked.
    here.insert("compact".into(), json!(false));
    assert_eq!(plan_rows(&ann, &asked, &here), Step::Settled, "no difference: not asked");
    // Nothing stored here: never asked.
    here.remove("compact");
    assert_eq!(plan_rows(&ann, &asked, &here), Step::Settled, "nothing stored: never asked");
    assert_eq!(plan_rows(&ann, &asked, &Map::new()), Step::Settled);
    // Once settled, the marker covers compact: never asked again.
    let after = asked_rows(Some(&asked_value(&asked)));
    here.insert("compact".into(), json!(true));
    assert_eq!(plan_rows(&ann, &after, &here), Step::Settled, "asked once");
}

#[test]
fn s5b_compact_settles_clear_the_old_keys_only_once_asked() {
    use crate::scheme;
    scheme::store("starbase.compact.sheets", "1");
    scheme::store("starbase.compact.docs", "1");
    clear_here(&asked_rows(Some(&slice5_marker())));
    assert_eq!(scheme::stored("starbase.compact.sheets").as_deref(), Some("1"), "not asked about yet: kept");
    clear_here(&asked_rows(Some(&asked_value(&[]))));
    assert_eq!(scheme::stored("starbase.compact.sheets"), None, "asked: cleared");
    assert_eq!(scheme::stored("starbase.compact.docs"), None);
}

#[test]
fn s5b_a_view_click_while_the_settings_load_survives() {
    // The page is loading: nothing read yet, so Drive keeps the click in this browser.
    let mut l = Local::new("ann");
    assert_eq!(write_with(&mut l, false, "starsheets_home_list", "1", 10), None, "not answered yet");
    let mut early = Early::default();
    early.note("drive.view", json!("list"), "");
    early.note("compact", json!(true), "ann");
    // The account answers with older choices of its own.
    l.fetched(&json!({"drive.view": {"v": "grid", "t": 5}, "compact": {"v": false, "t": 5}, "scheme": {"v": "dark", "t": 5}})).unwrap();
    assert!(early.flush(&mut l, false, 20), "the click is chosen once the account answers");
    assert_eq!(read_with(&l, false, "starsheets_home_list", None), Some(Some("1".into())), "List stays: never overwritten by the account's Grid");
    assert_eq!(compact_read_with(&l, false), Some(true));
    let sent = sent(&mut l);
    assert_eq!(sent["drive.view"]["v"], json!("list"), "and it is sent: {sent}");
    assert!(!early.flush(&mut l, false, 30), "sent once");
}

#[test]
fn s5b_a_view_click_while_the_question_is_open_survives_either_answer() {
    for keep_here in [false, true] {
        let mut l = read("ann", json!({"drive.view": {"v": "list", "t": 5}, "drive.sort": {"v": "000", "t": 5}}));
        // Old choices here differ: the question is open (held).
        let mut here = Map::new();
        here.insert("drive.view".into(), json!("grid"));
        here.insert("drive.sort".into(), json!("110"));
        let mut early = Early::default();
        // Sort by size clicked while it waits: kept, not asked about.
        early.note("drive.sort", json!("200"), "ann");
        assert!(!early.flush(&mut l, true, 10), "nothing chosen while the question waits");
        early.keep_out(&mut here);
        let Step::Ask(d) = plan_rows(&l, &[], &here) else { panic!("asked about the view") };
        assert_eq!(d.iter().map(|d| d.name).collect::<Vec<_>>(), vec!["drive.view"], "the sort clicked now is not asked about");
        let answer = if keep_here { crate::settings_ask::Answer::KeepHere } else { crate::settings_ask::Answer::UseAccount };
        crate::settings_ask::apply(&mut l, "ann", answer, &d, 20).unwrap();
        assert!(early.flush(&mut l, false, 30), "chosen once the question is answered");
        assert_eq!(read_with(&l, false, "starsheets_home_sort", None), Some(Some("200".into())), "keep_here={keep_here}: the click wins");
    }
}

#[test]
fn s5b_an_early_click_is_never_another_persons() {
    let mut l = read("bob", json!({"drive.view": {"v": "grid", "t": 5}}));
    let mut early = Early::default();
    early.note("drive.view", json!("list"), "ann");
    assert!(!early.flush(&mut l, false, 10), "Ann's click is never sent for Bob");
    assert_eq!(read_with(&l, false, "starsheets_home_list", None), Some(Some("0".into())));
    assert!(l.save_due(u64::MAX / 2, true).is_none(), "nothing sent");
}

/// Card 142 slice 5b (d), review of #896 LOW, driven through the real widgets by label: Drive's
/// view pill clicked while the settings load, then again while the one-time question waits (a
/// file open, so it is not drawn), then the question answered with its own buttons. The last early
/// click wins: never cleared or overwritten by the account's value, never asked about. The glue
/// mirrors `read`/`write`/`with_engine` and `settings_ask::web::hold`/`ui`, whose engine copy lives
/// only in the browser build (wasm32); the browser kit could not get back to Drive in compact mode.
#[cfg(feature = "egui")]
#[test]
fn s5b_view_clicks_while_loading_and_while_the_question_waits_survive_by_label() {
    use crate::settings_ask::{Answer, Diff, show};
    use egui_kittest::kittest::Queryable;
    use std::cell::RefCell;
    use std::rc::Rc;
    const KEY: &str = "starsheets_home_list";
    #[derive(Default)]
    struct Page {
        engine: Option<Local>,
        settled: bool,
        ask: Option<Vec<Diff>>,
        early: Early,
        here: Map<String, Value>,
        free: bool,
        now: u64,
    }
    impl Page {
        /// `settings_ask::web::hold` for this page's copy.
        fn hold(&mut self) -> bool {
            let Some(l) = self.engine.as_ref() else { return true };
            if self.settled {
                return false;
            }
            if self.ask.is_some() {
                return true;
            }
            let mut here = self.here.clone();
            self.early.keep_out(&mut here);
            match plan_rows(l, &[], &here) {
                Step::Ask(d) => {
                    self.ask = Some(d);
                    true
                }
                Step::Wait => true,
                _ => {
                    self.settled = true;
                    false
                }
            }
        }
        /// `with_engine`: early choices first, then `f`.
        fn engine<R>(&mut self, f: impl FnOnce(&mut Local, bool) -> R) -> Option<R> {
            let held = self.hold();
            self.now += 1;
            let now = self.now;
            let l = self.engine.as_mut()?;
            self.early.flush(l, held, now);
            Some(f(l, held))
        }
        /// Drive's view as `WebStore::setting` reads it (`read`, else this browser's key).
        fn list(&mut self) -> bool {
            let local = self.here.get("drive.view").map(|v| if v == "list" { "1" } else { "0" }.to_string());
            let word = self.engine(|l, held| read_with(l, held, KEY, local.as_deref())).flatten().unwrap_or(local);
            word.as_deref() == Some("1")
        }
        /// `WebStore::set_setting` → `write`, else kept here and noted early.
        fn click(&mut self, word: &str) {
            let now = self.now + 1;
            if self.engine(|l, held| write_with(l, held, KEY, word, now)).flatten().is_none() {
                self.early.note("drive.view", choice(KEY, word).unwrap(), "");
                self.here.insert("drive.view".into(), json!(if word == "1" { "list" } else { "grid" }));
            }
        }
    }
    for answer in [Answer::UseAccount, Answer::KeepHere] {
        // This computer had Grid and Dark; nothing is read yet (the page is loading).
        let page =
            Rc::new(RefCell::new(Page { here: json!({"drive.view": "grid", "scheme": "dark"}).as_object().unwrap().clone(), ..Default::default() }));
        let p = page.clone();
        let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(900.0, 600.0)).with_accessibility_check(false).build_ui(move |ui| {
            let mut pg = p.borrow_mut();
            let list = pg.list();
            let (picked, _) = crate::ui::section_head::view_pill(ui, &crate::ui::Look::LIGHT, [None, None], if list { 0 } else { 1 }, true);
            if let Some(i) = picked {
                pg.click(if i == 0 { "1" } else { "0" });
            }
            let ctx = ui.ctx().clone();
            let free = pg.free;
            let diffs = pg.ask.clone();
            if let Some(d) = diffs
                && let Some((Some(a), _)) = show(&ctx, &crate::ui::Look::LIGHT, &d, free)
            {
                let now = pg.now + 1;
                let to_here = crate::settings_ask::apply(pg.engine.as_mut().unwrap(), "ann", a, &d, now).unwrap();
                for (k, v) in to_here {
                    pg.here.insert(k, v);
                }
                pg.ask = None;
                pg.settled = true;
            }
        });
        h.run();
        h.get_by_label("Grid settings");
        // (1) While the settings load: List clicked.
        h.get_by_label("List").click();
        h.run();
        h.get_by_label("List settings");
        assert!(page.borrow().engine.is_none(), "still loading");
        // The account answers with older choices of its own: Grid, light. The question waits (a
        // file is open, so it is not drawn) about the colour scheme only.
        page.borrow_mut().engine = Some(read("ann", json!({"drive.view": {"v": "grid", "t": 5}, "scheme": {"v": "light", "t": 5}})));
        h.run();
        let asked: Vec<&str> = page.borrow().ask.as_ref().expect("the question waits").iter().map(|d| d.name).collect();
        assert_eq!(asked, vec!["scheme"], "{answer:?}: the view clicked early is not asked about");
        h.get_by_label("List settings");
        assert!(h.query_by_label("Use my account's").is_none(), "not drawn while a file is open");
        // (2) While the question waits: Grid, then List again: the last click wins.
        h.get_by_label("Grid").click();
        h.run();
        h.get_by_label("Grid settings");
        h.get_by_label("List").click();
        h.run();
        h.get_by_label("List settings");
        assert!(page.borrow().engine.as_ref().unwrap().get("drive.view") == Some(json!("grid")), "nothing chosen while it waits");
        // (3) Back on the Drive home the question shows; answered with its own button.
        page.borrow_mut().free = true;
        h.run();
        h.get_by_label(match answer {
            Answer::UseAccount => "Use my account's",
            Answer::KeepHere => "Keep the ones here",
        })
        .click();
        h.run();
        h.run();
        assert!(page.borrow().settled, "{answer:?}: answered");
        h.get_by_label("List settings");
        let mut pg = page.borrow_mut();
        let l = pg.engine.as_mut().unwrap();
        assert_eq!(l.get("drive.view"), Some(json!("list")), "{answer:?}: the early click is chosen on the account, never overwritten");
        assert_eq!(sent(l)["drive.view"]["v"], json!("list"), "{answer:?}: and sent");
    }
}

// ---- Card 142 slice 6a: Photos' order (newest or oldest first) follows the account. Photo mode
// itself (`starsheets_home_photos`) is where the tab is and stays in the browser.

const PHOTOS_ON: &str = "starsheets_home_photos";
const PHOTOS_ORDER: &str = "starsheets_home_photos_order";

/// The marker slice 5b wrote for everyone it settled: every row it had, Photos not yet.
fn slice5b_marker() -> String {
    json!(["scheme", "drive.view", "drive.sort", "drive.hidden_columns", "drive.grid", "drive.tree_scope", "compact"]).to_string()
}

#[test]
fn s6a_photos_order_follows_the_account_across_two_computers() {
    let mut a = read("ann", json!({"drive.view": {"v": "list", "t": 5}}));
    assert_eq!(read_with(&a, false, PHOTOS_ORDER, Some("old")), Some(None), "never chosen: newest first, whatever this browser held");
    assert_eq!(write_with(&mut a, false, PHOTOS_ORDER, "old", 10), Some(None), "goes to the account, nothing kept here");
    let mut b = read("ann", sent(&mut a));
    assert_eq!(read_with(&b, false, PHOTOS_ORDER, None), Some(Some("old".into())), "oldest first on B");
    write_with(&mut b, false, PHOTOS_ORDER, "new", 20).unwrap();
    let a = read("ann", sent(&mut b));
    assert_eq!(read_with(&a, false, PHOTOS_ORDER, None), Some(Some("new".into())), "newest first back on A");
    // Junk never reaches the account; held or not read yet: this browser as before.
    let mut c = read("ann", json!({}));
    assert_eq!(write_with(&mut c, false, PHOTOS_ORDER, "sideways", 30), None);
    assert!(c.pending().is_empty());
    assert_eq!(read_with(&c, true, PHOTOS_ORDER, Some("old")), None, "held while the question waits");
    assert_eq!(read_with(&Local::new("ann"), false, PHOTOS_ORDER, Some("old")), None, "not read yet");
    // Photo mode (where the tab is) never follows.
    assert_eq!(read_with(&a, false, PHOTOS_ON, Some("1")), None, "photo mode stays this tab's");
    assert_eq!(write_with(&mut c, false, PHOTOS_ON, "1", 31), None);
}

#[test]
fn s6a_reset_only_here_and_the_stamp_cover_the_photos_order() {
    use crate::scheme;
    let mut l = read("ann", json!({"photos.order": {"v": "old", "t": 5}}));
    let before = stamp_with(Some(&l), false);
    let undo = l.reset(10).unwrap();
    assert_ne!(stamp_with(Some(&l), false), before, "Photos reads again after Reset");
    assert_eq!(read_with(&l, false, PHOTOS_ORDER, Some("old")), Some(None), "Reset: newest first");
    l.undo_reset("ann", &undo, 11).unwrap();
    assert_eq!(read_with(&l, false, PHOTOS_ORDER, None), Some(Some("old".into())), "Undo puts it back");
    // "Only on this computer" keeps the colour scheme only: the order still follows.
    scheme::sign_in(Some("ann"));
    scheme::store(&scheme::here_key("ann"), "dark");
    write_with(&mut l, false, PHOTOS_ORDER, "new", 12).unwrap();
    assert_eq!(read_with(&l, false, PHOTOS_ORDER, Some("old")), Some(Some("new".into())), "follows with the switch on");
    assert!(scheme::only_here_for("ann"), "an order choice never turns the switch off");
    scheme::sign_in(None);
}

#[test]
fn s6a_the_marker_from_every_older_format_asks_only_about_the_order_and_only_when_it_differs() {
    let ann = read("ann", json!({"drive.view": {"v": "list", "t": 5}, "compact": {"v": true, "t": 5}}));
    for m in [STEP4_MARKER.to_string(), slice5_marker(), slice5b_marker()] {
        let asked = asked_rows(Some(&m));
        assert!(!asked.is_empty() && !asked.iter().any(|a| a.starts_with("photos.")), "{m}: read, never covered Photos");
        // This computer: oldest first (account: never chosen = newest), plus rows it answered
        // already with other values (never asked again, whatever is stored).
        let mut here = Map::new();
        for (n, v) in [("drive.view", json!("grid")), ("compact", json!(false))] {
            if asked.iter().any(|a| a == n) {
                here.insert(n.into(), v);
            }
        }
        here.insert("photos.order".into(), json!("old"));
        let Step::Ask(d) = plan_rows(&ann, &asked, &here) else { panic!("{m}: the order differs: asked") };
        assert_eq!(d.iter().map(|d| d.name).collect::<Vec<_>>(), vec!["photos.order"], "{m}: only the Photos row");
        assert_eq!((d[0].here_words(), d[0].account_words()), ("Oldest first".to_string(), "Newest first".to_string()));
        // The same as the account: nothing asked. Nothing stored here: never asked.
        here.insert("photos.order".into(), json!("new"));
        assert_eq!(plan_rows(&ann, &asked, &here), Step::Settled, "{m}: no difference");
        assert_eq!(plan_rows(&ann, &asked, &Map::new()), Step::Settled, "{m}: nothing stored");
        // Answered: the marker covers the order and everything it covered before; never again.
        let after = asked_rows(Some(&asked_value(&asked)));
        assert!(asked.iter().all(|n| after.contains(n)), "{m}: old rows still covered");
        here.insert("photos.order".into(), json!("old"));
        assert_eq!(plan_rows(&ann, &after, &here), Step::Settled, "{m}: asked once");
    }
    // An empty account: the order goes to the default here, nothing asked or sent.
    let mut bob = read("bob", json!({}));
    let mut here = Map::new();
    here.insert("photos.order".into(), json!("old"));
    let Step::Defaults(d) = plan_rows(&bob, &asked_rows(Some(&slice5b_marker())), &here) else { panic!("never asked") };
    assert_eq!(d.get("photos.order"), Some(&json!("new")));
    assert!(bob.save_due(u64::MAX / 2, true).is_none(), "nothing sent for Bob");
}

#[test]
fn s6a_the_old_order_key_is_offered_once_then_cleared_only_once_asked() {
    use crate::scheme;
    scheme::store(PHOTOS_ON, "1");
    scheme::store(PHOTOS_ORDER, "old");
    let here = here_with(scheme::stored);
    assert_eq!(here.get("photos.order"), Some(&json!("old")), "offered to the question");
    assert!(!here.contains_key("photos.on"), "photo mode is never offered");
    clear_here(&asked_rows(Some(&slice5b_marker())));
    assert_eq!(scheme::stored(PHOTOS_ORDER).as_deref(), Some("old"), "not asked about yet: kept");
    clear_here(&asked_rows(Some(&asked_value(&[]))));
    assert_eq!(scheme::stored(PHOTOS_ORDER), None, "asked: cleared");
    assert_eq!(scheme::stored(PHOTOS_ON).as_deref(), Some("1"), "photo mode stays");
}

#[test]
fn s6a_an_order_click_while_the_settings_load_survives() {
    let mut l = Local::new("ann");
    assert_eq!(write_with(&mut l, false, PHOTOS_ORDER, "old", 10), None, "not answered yet: kept here");
    let mut early = Early::default();
    early.note("photos.order", choice(PHOTOS_ORDER, "old").unwrap(), "");
    l.fetched(&json!({"photos.order": {"v": "new", "t": 5}, "scheme": {"v": "dark", "t": 5}})).unwrap();
    // Never asked about: the early click is chosen anyway.
    let mut here = Map::new();
    here.insert("photos.order".into(), json!("old"));
    early.keep_out(&mut here);
    assert!(here.is_empty(), "the early click is not asked about");
    assert!(early.flush(&mut l, false, 20), "chosen once the account answers");
    assert_eq!(read_with(&l, false, PHOTOS_ORDER, None), Some(Some("old".into())), "never overwritten by the account's");
    assert_eq!(sent(&mut l)["photos.order"]["v"], json!("old"), "and sent");
}

/// Slice 6a, by label on two egui contexts (two computers): the order clicked on A shows on B
/// after B's read, and back. The glue is `WebStore::setting`/`set_setting` → `read`/`write`
/// (their engine copy lives only in the browser build).
#[cfg(feature = "egui")]
#[test]
fn s6a_photos_order_follows_the_account_across_two_contexts_by_label() {
    use egui_kittest::kittest::Queryable;
    use std::cell::RefCell;
    use std::rc::Rc;
    fn computer(l: Rc<RefCell<Local>>) -> egui_kittest::Harness<'static> {
        egui_kittest::Harness::builder().with_size(egui::vec2(600.0, 300.0)).with_accessibility_check(false).build_ui(move |ui| {
            let mut l = l.borrow_mut();
            let old = read_with(&l, false, PHOTOS_ORDER, None).flatten().as_deref() == Some("old");
            ui.label(format!("Order: {}", if old { "oldest first" } else { "newest first" }));
            if ui.button("Oldest first").clicked() {
                write_with(&mut l, false, PHOTOS_ORDER, "old", 10).unwrap();
            }
            if ui.button("Newest first").clicked() {
                write_with(&mut l, false, PHOTOS_ORDER, "new", 20).unwrap();
            }
        })
    }
    let a = Rc::new(RefCell::new(read("ann", json!({"scheme": {"v": "dark", "t": 5}}))));
    let b = Rc::new(RefCell::new(read("ann", json!({"scheme": {"v": "dark", "t": 5}}))));
    let mut ha = computer(a.clone());
    let mut hb = computer(b.clone());
    ha.run();
    hb.run();
    hb.get_by_label("Order: newest first");
    ha.get_by_label("Oldest first").click();
    ha.run();
    ha.get_by_label("Order: oldest first");
    // B reads the account (focus catch-up) and shows A's choice without a click of its own.
    let account = sent(&mut a.borrow_mut());
    *b.borrow_mut() = read("ann", account);
    hb.run();
    hb.get_by_label("Order: oldest first");
    // Newest first chosen on B: A follows after its read.
    hb.get_by_label("Newest first").click();
    hb.run();
    let account = sent(&mut b.borrow_mut());
    *a.borrow_mut() = read("ann", account);
    ha.run();
    ha.get_by_label("Order: newest first");
}

// ---- Card 142 slice 7a: Sheets' default formats for new sheets follow the account. The words
// are the JSON Sheets' Settings has always written under `starsheets_settings`.

/// The markers slice 6a and slice 6b write: 6a adds the Photos order, 6b spelling.
fn slice6a_marker() -> String {
    json!(["scheme", "drive.view", "drive.sort", "drive.hidden_columns", "drive.grid", "drive.tree_scope", "compact", "photos.order"]).to_string()
}
fn slice6b_marker() -> String {
    json!(["scheme", "drive.view", "drive.sort", "drive.hidden_columns", "drive.grid", "drive.tree_scope", "compact", "photos.order", "spell"])
        .to_string()
}

/// US formats as Sheets writes them.
fn us_formats() -> String {
    json!({"locale": 1, "date": "m/d/yyyy", "time": "h:mm:ss AM/PM", "number": "#,##0.00", "separators": 0, "toolbar": null}).to_string()
}

#[test]
fn s7a_formats_follow_the_account_across_two_computers() {
    let mut a = read("ann", json!({"drive.view": {"v": "list", "t": 5}}));
    assert_eq!(read_with(&a, false, FORMATS_KEY, Some(&us_formats())), Some(None), "never chosen: the defaults, whatever this browser held");
    assert_eq!(write_with(&mut a, false, FORMATS_KEY, &us_formats(), 10), Some(None), "goes to the account, nothing kept here");
    let mut b = read("ann", sent(&mut a));
    let on_b: Value = serde_json::from_str(&read_with(&b, false, FORMATS_KEY, None).flatten().unwrap()).unwrap();
    assert_eq!(on_b.to_string(), serde_json::from_str::<Value>(&us_formats()).unwrap().to_string(), "US formats on B");
    let de = json!({"locale": 5, "date": "dd.mm.yyyy", "time": "hh:mm:ss", "number": "", "separators": 1, "toolbar": 3355443}).to_string();
    write_with(&mut b, false, FORMATS_KEY, &de, 20).unwrap();
    let a = read("ann", sent(&mut b));
    assert_eq!(read_with(&a, false, FORMATS_KEY, None).flatten().map(|t| serde_json::from_str::<Value>(&t).unwrap()), serde_json::from_str(&de).ok());
    // An older save without separators or toolbar is filled in with the defaults.
    assert_eq!(to_account(FORMATS_KEY, r#"{"locale":1,"date":"m/d/yyyy","time":"hh:mm","number":""}"#).unwrap()["separators"], json!(0));
    // Junk never reaches the account; held or not read yet: this browser as before.
    let mut c = read("ann", json!({}));
    for junk in ["not json", "[1,2]", r#"{"locale":"x"}"#] {
        let v = to_account(FORMATS_KEY, junk);
        assert!(v.is_none() || v == Some(formats_default()), "{junk}: never more than the defaults");
    }
    assert_eq!(write_with(&mut c, false, FORMATS_KEY, "not json", 30), None);
    assert!(c.pending().is_empty());
    assert!(crate::settings::check("sheets.formats", &json!({"locale": 1, "macro": "x"})).is_err(), "unknown parts refused");
    assert!(crate::settings::check("sheets.formats", &json!({"date": "d\u{202E}m"})).is_err(), "invisible characters refused");
    assert_eq!(read_with(&c, true, FORMATS_KEY, Some(&us_formats())), None, "held while the question waits");
    assert_eq!(read_with(&Local::new("ann"), false, FORMATS_KEY, Some(&us_formats())), None, "not read yet");
}

#[test]
fn s7a_reset_only_here_and_the_stamp_cover_the_formats() {
    use crate::scheme;
    let mut l = read("ann", json!({"sheets.formats": {"v": serde_json::from_str::<Value>(&us_formats()).unwrap(), "t": 5}}));
    let before = stamp_with(Some(&l), false);
    let undo = l.reset(10).unwrap();
    assert_ne!(stamp_with(Some(&l), false), before, "read again after Reset");
    assert_eq!(read_with(&l, false, FORMATS_KEY, Some(&us_formats())), Some(None), "Reset: the defaults");
    l.undo_reset("ann", &undo, 11).unwrap();
    assert!(read_with(&l, false, FORMATS_KEY, None).flatten().is_some_and(|t| t.contains("m/d/yyyy")), "Undo puts them back");
    // "Only on this computer" keeps the colour scheme only: the formats still follow.
    scheme::sign_in(Some("ann"));
    scheme::store(&scheme::here_key("ann"), "dark");
    write_with(&mut l, false, FORMATS_KEY, &formats_default().to_string(), 12).unwrap();
    assert_eq!(read_with(&l, false, FORMATS_KEY, Some(&us_formats())).flatten(), Some(formats_default().to_string()), "follows with the switch on");
    assert!(scheme::only_here_for("ann"), "a formats choice never turns the switch off");
    scheme::sign_in(None);
}

#[test]
fn s7a_the_marker_from_every_older_format_asks_only_about_the_formats_and_only_when_they_differ() {
    let ann = read("ann", json!({"drive.view": {"v": "list", "t": 5}, "compact": {"v": true, "t": 5}}));
    for m in [STEP4_MARKER.to_string(), slice5_marker(), slice5b_marker(), slice6a_marker(), slice6b_marker()] {
        let asked = asked_rows(Some(&m));
        assert!(!asked.is_empty() && !asked.iter().any(|a| a.starts_with("sheets.")), "{m}: read, never covered the formats");
        let mut here = Map::new();
        for (n, v) in [("drive.view", json!("grid")), ("compact", json!(false)), ("photos.order", json!("old"))] {
            if asked.iter().any(|a| a == n) {
                here.insert(n.into(), v);
            }
        }
        here.insert("sheets.formats".into(), to_account(FORMATS_KEY, &us_formats()).unwrap());
        let Step::Ask(d) = plan_rows(&ann, &asked, &here) else { panic!("{m}: the formats differ: asked") };
        assert_eq!(d.iter().map(|d| d.name).collect::<Vec<_>>(), vec!["sheets.formats"], "{m}: only the formats row");
        assert_eq!(d[0].here_words(), "Dates m/d/yyyy, times h:mm:ss AM/PM, numbers #,##0.00, written 1,234.56");
        assert_eq!(d[0].account_words(), "Dates dd/mm/yyyy, times hh:mm:ss, numbers Automatic, written 1,234.56");
        // The same as the account (the defaults, also an older save without the newer parts):
        // nothing asked. Nothing stored here: never asked.
        here.insert("sheets.formats".into(), to_account(FORMATS_KEY, r#"{"locale":0,"date":"dd/mm/yyyy","time":"hh:mm:ss","number":""}"#).unwrap());
        assert_eq!(plan_rows(&ann, &asked, &here), Step::Settled, "{m}: no difference");
        assert_eq!(plan_rows(&ann, &asked, &Map::new()), Step::Settled, "{m}: nothing stored");
        let after = asked_rows(Some(&asked_value(&asked)));
        assert!(asked.iter().all(|n| after.contains(n)), "{m}: old rows still covered");
        here.insert("sheets.formats".into(), to_account(FORMATS_KEY, &us_formats()).unwrap());
        assert_eq!(plan_rows(&ann, &after, &here), Step::Settled, "{m}: asked once");
    }
    // An empty account: the defaults here, nothing asked or sent.
    let mut bob = read("bob", json!({}));
    let mut here = Map::new();
    here.insert("sheets.formats".into(), to_account(FORMATS_KEY, &us_formats()).unwrap());
    let Step::Defaults(d) = plan_rows(&bob, &asked_rows(Some(&slice6b_marker())), &here) else { panic!("never asked") };
    assert_eq!(d.get("sheets.formats"), Some(&formats_default()));
    assert!(bob.save_due(u64::MAX / 2, true).is_none(), "nothing sent for Bob");
}

#[test]
fn s7a_the_old_formats_key_is_offered_once_then_cleared_only_once_asked() {
    use crate::scheme;
    scheme::store(FORMATS_KEY, &us_formats());
    let here = here_with(scheme::stored);
    assert_eq!(here.get("sheets.formats"), to_account(FORMATS_KEY, &us_formats()).as_ref(), "offered to the question");
    clear_here(&asked_rows(Some(&slice6b_marker())));
    assert_eq!(scheme::stored(FORMATS_KEY), Some(us_formats()), "not asked about yet: kept");
    clear_here(&asked_rows(Some(&asked_value(&[]))));
    assert_eq!(scheme::stored(FORMATS_KEY), None, "asked: cleared");
}

#[test]
fn s7a_a_formats_save_while_the_settings_load_survives() {
    let mut l = Local::new("ann");
    assert_eq!(write_with(&mut l, false, FORMATS_KEY, &us_formats(), 10), None, "not answered yet: kept here");
    let mut early = Early::default();
    early.note("sheets.formats", choice(FORMATS_KEY, &us_formats()).unwrap(), "");
    l.fetched(&json!({"sheets.formats": {"v": formats_default(), "t": 5}, "scheme": {"v": "dark", "t": 5}})).unwrap();
    let mut here = Map::new();
    here.insert("sheets.formats".into(), to_account(FORMATS_KEY, &us_formats()).unwrap());
    early.keep_out(&mut here);
    assert!(here.is_empty(), "the early save is not asked about");
    assert!(early.flush(&mut l, false, 20), "chosen once the account answers");
    assert!(read_with(&l, false, FORMATS_KEY, None).flatten().is_some_and(|t| t.contains("m/d/yyyy")), "never overwritten by the account's");
    assert_eq!(sent(&mut l)["sheets.formats"]["v"]["date"], json!("m/d/yyyy"), "and sent");
    // Another person's early save is never sent for Ann.
    let mut early = Early::default();
    early.note("sheets.formats", choice(FORMATS_KEY, &us_formats()).unwrap(), "bob");
    let mut l = read("ann", json!({"scheme": {"v": "dark", "t": 5}}));
    assert!(!early.flush(&mut l, false, 30), "Bob's never Ann's");
}

/// Slice 7a, by label on two egui contexts (two computers): the formats saved on A show on B
/// after B's read, and back. The glue is the Sheets app's `Prefs::load`/`save` →
/// `formats_text`/`formats_save` → `read`/`write` (their engine copy lives only in the browser).
#[cfg(feature = "egui")]
#[test]
fn s7a_formats_follow_the_account_across_two_contexts_by_label() {
    use egui_kittest::kittest::Queryable;
    use std::cell::RefCell;
    use std::rc::Rc;
    fn computer(l: Rc<RefCell<Local>>) -> egui_kittest::Harness<'static> {
        egui_kittest::Harness::builder().with_size(egui::vec2(600.0, 300.0)).with_accessibility_check(false).build_ui(move |ui| {
            let mut l = l.borrow_mut();
            let us = read_with(&l, false, FORMATS_KEY, None).flatten().is_some_and(|t| t.contains("m/d/yyyy"));
            ui.label(format!("New sheets: {}", if us { "US dates" } else { "UK dates" }));
            if ui.button("Save US formats").clicked() {
                write_with(&mut l, false, FORMATS_KEY, &us_formats(), 10).unwrap();
            }
            if ui.button("Save UK formats").clicked() {
                write_with(&mut l, false, FORMATS_KEY, &formats_default().to_string(), 20).unwrap();
            }
        })
    }
    let a = Rc::new(RefCell::new(read("ann", json!({"scheme": {"v": "dark", "t": 5}}))));
    let b = Rc::new(RefCell::new(read("ann", json!({"scheme": {"v": "dark", "t": 5}}))));
    let mut ha = computer(a.clone());
    let mut hb = computer(b.clone());
    ha.run();
    hb.run();
    hb.get_by_label("New sheets: UK dates");
    ha.get_by_label("Save US formats").click();
    ha.run();
    ha.get_by_label("New sheets: US dates");
    let account = sent(&mut a.borrow_mut());
    *b.borrow_mut() = read("ann", account);
    hb.run();
    hb.get_by_label("New sheets: US dates");
    hb.get_by_label("Save UK formats").click();
    hb.run();
    let account = sent(&mut b.borrow_mut());
    *a.borrow_mut() = read("ann", account);
    ha.run();
    ha.get_by_label("New sheets: UK dates");
}

// ---- Card 142 slice 6b: spelling (on/off, UK or US English, Docs' grammar) follows the account,
// one choice for Sheets, Docs and Slides (old key `starsheets.spell`).

/// Sheets' Spelling tab's stored words (`SpellPrefs::to_json`).
fn spell_json(on: bool, lang: &str, grammar: bool) -> String {
    json!({"on": on, "lang": lang, "grammar": grammar}).to_string()
}

/// Slice 6a's marker (every row up to Photos' order, spelling not yet).
const SLICE6A_MARKER: &str =
    r#"["scheme","drive.view","drive.sort","drive.hidden_columns","drive.grid","drive.tree_scope","compact","photos.order"]"#;

#[test]
fn s6b_spelling_follows_the_account_across_two_computers() {
    let mut a = read("ann", json!({"drive.view": {"v": "list", "t": 5}}));
    let us_off = spell_json(false, "en-US", true);
    assert_eq!(read_with(&a, false, SPELL_KEY, Some(&us_off)), Some(None), "never chosen: the default, whatever this browser held");
    assert_eq!(spell_parts(None), (true, "en-GB".into(), true), "the default: on, British English, grammar on");
    assert_eq!(write_with(&mut a, false, SPELL_KEY, &us_off, 10), Some(None), "goes to the account, nothing kept here");
    let mut b = read("ann", sent(&mut a));
    let on_b = read_with(&b, false, SPELL_KEY, None).flatten();
    assert_eq!(spell_parts(on_b.as_deref()), (false, "en-US".into(), true), "off, US English on B");
    write_with(&mut b, false, SPELL_KEY, &spell_json(true, "en-GB", false), 20).unwrap();
    let a = read("ann", sent(&mut b));
    assert_eq!(spell_parts(read_with(&a, false, SPELL_KEY, None).flatten().as_deref()), (true, "en-GB".into(), false), "grammar off on A");
    // Junk never reaches the account; a half choice is filled in as the apps always read it.
    let mut c = read("ann", json!({}));
    assert_eq!(write_with(&mut c, false, SPELL_KEY, "junk", 30), None);
    assert_eq!(write_with(&mut c, false, SPELL_KEY, r#"["on"]"#, 30), None);
    assert!(c.pending().is_empty());
    write_with(&mut c, false, SPELL_KEY, r#"{"on":false,"lang":"fr","x":1}"#, 31).unwrap();
    assert_eq!(sent(&mut c)["spell"]["v"], json!({"on": false, "lang": "en-GB", "grammar": true}));
    // Held or not read yet: this browser as before.
    assert_eq!(read_with(&c, true, SPELL_KEY, Some(&us_off)), None, "held while the question waits");
    assert_eq!(read_with(&Local::new("ann"), false, SPELL_KEY, Some(&us_off)), None, "not read yet");
}

#[test]
fn s6b_reset_only_here_and_the_stamp_cover_spelling() {
    use crate::scheme;
    let mut l = read("ann", json!({"spell": {"v": {"on": false, "lang": "en-US", "grammar": true}, "t": 5}}));
    let before = stamp_with(Some(&l), false);
    let undo = l.reset(10).unwrap();
    assert_ne!(stamp_with(Some(&l), false), before, "the apps read spelling again after Reset");
    assert_eq!(read_with(&l, false, SPELL_KEY, Some("{}")), Some(None), "Reset: the default");
    l.undo_reset("ann", &undo, 11).unwrap();
    assert!(!spell_parts(read_with(&l, false, SPELL_KEY, None).flatten().as_deref()).0, "Undo puts it back");
    // "Only on this computer" keeps the colour scheme only: spelling still follows.
    scheme::sign_in(Some("ann"));
    scheme::store(&scheme::here_key("ann"), "dark");
    write_with(&mut l, false, SPELL_KEY, &spell_json(true, "en-US", true), 12).unwrap();
    assert_eq!(spell_parts(read_with(&l, false, SPELL_KEY, None).flatten().as_deref()).1, "en-US", "follows with the switch on");
    assert!(scheme::only_here_for("ann"), "a spelling choice never turns the switch off");
    scheme::sign_in(None);
}

#[test]
fn s6b_the_marker_from_every_older_format_asks_only_about_spelling_and_only_when_it_differs() {
    let ann = read("ann", json!({"drive.view": {"v": "list", "t": 5}, "compact": {"v": true, "t": 5}}));
    for m in [STEP4_MARKER.to_string(), slice5_marker(), slice5b_marker(), SLICE6A_MARKER.to_string()] {
        let asked = asked_rows(Some(&m));
        assert!(!asked.is_empty() && !asked.iter().any(|a| a == "spell"), "{m}: read, never covered spelling");
        // This computer: off, US English (account: never chosen = the default), plus rows it
        // answered already with other values (never asked again, whatever is stored).
        let mut here = Map::new();
        for (n, v) in [("drive.view", json!("grid")), ("compact", json!(false))] {
            if asked.iter().any(|a| a == n) {
                here.insert(n.into(), v);
            }
        }
        here.insert("spell".into(), to_account(SPELL_KEY, &spell_json(false, "en-US", true)).unwrap());
        let Step::Ask(d) = plan_rows(&ann, &asked, &here) else { panic!("{m}: spelling differs: asked") };
        let rows: Vec<&str> = d.iter().map(|d| d.name).filter(|n| asked.iter().any(|a| a == n) || *n == "spell").collect();
        assert_eq!(rows, vec!["spell"], "{m}: of the rows it had and spelling, only spelling");
        let s = d.iter().find(|d| d.name == "spell").unwrap();
        assert_eq!((s.label, s.here_words(), s.account_words()), ("Spelling", "Off, US English".to_string(), "On, British English".to_string()));
        // The same as the account (the default written out in full): nothing asked about spelling.
        here.insert("spell".into(), to_account(SPELL_KEY, &spell_json(true, "en-GB", true)).unwrap());
        assert!(!matches!(plan_rows(&ann, &asked, &here), Step::Ask(d) if d.iter().any(|d| d.name == "spell")), "{m}: no difference");
        assert!(!matches!(plan_rows(&ann, &asked, &Map::new()), Step::Ask(_)), "{m}: nothing stored: never asked");
        // Answered: the marker covers spelling and everything it covered before; never again.
        let after = asked_rows(Some(&asked_value(&asked)));
        assert!(asked.iter().all(|n| after.contains(n)) && after.iter().any(|n| n == "spell"), "{m}: old rows still covered");
        here.insert("spell".into(), json!({"on": false, "lang": "en-US", "grammar": true}));
        assert_eq!(plan_rows(&ann, &after, &here), Step::Settled, "{m}: asked once");
    }
    // An empty account: spelling goes to the default here, nothing asked or sent.
    let mut bob = read("bob", json!({}));
    let mut here = Map::new();
    here.insert("spell".into(), json!({"on": false, "lang": "en-US", "grammar": true}));
    let Step::Defaults(d) = plan_rows(&bob, &asked_rows(Some(SLICE6A_MARKER)), &here) else { panic!("never asked") };
    assert_eq!(d.get("spell"), Some(&spell_default()));
    assert!(bob.save_due(u64::MAX / 2, true).is_none(), "nothing sent for Bob");
}

#[test]
fn s6b_the_old_spelling_key_is_offered_once_then_cleared_only_once_asked() {
    use crate::scheme;
    scheme::store(SPELL_KEY, &spell_json(false, "en-US", false));
    let here = here_with(scheme::stored);
    assert_eq!(here.get("spell"), Some(&json!({"on": false, "lang": "en-US", "grammar": false})), "offered to the question");
    clear_here(&asked_rows(Some(SLICE6A_MARKER)));
    assert!(scheme::stored(SPELL_KEY).is_some(), "not asked about yet: kept");
    clear_here(&asked_rows(Some(&asked_value(&[]))));
    assert_eq!(scheme::stored(SPELL_KEY), None, "asked: cleared");
    scheme::store(SPELL_KEY, "junk");
    assert!(!here_with(scheme::stored).contains_key("spell"), "junk is never offered");
    scheme::unstore(SPELL_KEY);
}

#[test]
fn s6b_a_spelling_click_while_the_settings_load_survives() {
    let mut l = Local::new("ann");
    let off = spell_json(false, "en-GB", true);
    assert_eq!(write_with(&mut l, false, SPELL_KEY, &off, 10), None, "not answered yet: kept here");
    let mut early = Early::default();
    early.note("spell", choice(SPELL_KEY, &off).unwrap(), "");
    l.fetched(&json!({"spell": {"v": {"on": true, "lang": "en-US", "grammar": true}, "t": 5}, "scheme": {"v": "dark", "t": 5}})).unwrap();
    // Never asked about: the early click is chosen anyway.
    let mut here = Map::new();
    here.insert("spell".into(), choice(SPELL_KEY, &off).unwrap());
    early.keep_out(&mut here);
    assert!(here.is_empty(), "the early click is not asked about");
    assert!(early.flush(&mut l, false, 20), "chosen once the account answers");
    assert_eq!(spell_parts(read_with(&l, false, SPELL_KEY, None).flatten().as_deref()), (false, "en-GB".into(), true), "never overwritten");
    assert_eq!(sent(&mut l)["spell"]["v"]["on"], json!(false), "and sent");
}

/// Slice 6b, by label on two computers with all three apps each: spelling switched off and set
/// to US English in Sheets' Spelling tab on A shows in Sheets, Docs and Slides on B after B's
/// read, and back. Each app reads `spell_read`/`spell_parts` (the glue in their web.rs is
/// browser-only; Sheets writes through `spell_save` → `write`).
#[cfg(feature = "egui")]
#[test]
fn s6b_spelling_follows_the_account_in_sheets_docs_and_slides_by_label() {
    use egui_kittest::kittest::Queryable;
    use std::cell::RefCell;
    use std::rc::Rc;
    fn app(name: &'static str, l: Rc<RefCell<Local>>) -> egui_kittest::Harness<'static> {
        egui_kittest::Harness::builder().with_size(egui::vec2(600.0, 300.0)).with_accessibility_check(false).build_ui(move |ui| {
            let mut l = l.borrow_mut();
            let (on, lang, _) = spell_parts(read_with(&l, false, SPELL_KEY, None).flatten().as_deref());
            ui.label(format!("{name} spelling: {}, {lang}", if on { "on" } else { "off" }));
            if name == "Sheets" {
                if ui.button("Off, US English").clicked() {
                    write_with(&mut l, false, SPELL_KEY, &spell_json(false, "en-US", true), 10).unwrap();
                }
                if ui.button("On, British English").clicked() {
                    write_with(&mut l, false, SPELL_KEY, &spell_json(true, "en-GB", true), 20).unwrap();
                }
            }
        })
    }
    let a = Rc::new(RefCell::new(read("ann", json!({"scheme": {"v": "dark", "t": 5}}))));
    let b = Rc::new(RefCell::new(read("ann", json!({"scheme": {"v": "dark", "t": 5}}))));
    let names = ["Sheets", "Docs", "Slides"];
    let mut on_a: Vec<_> = names.iter().map(|n| app(n, a.clone())).collect();
    let mut on_b: Vec<_> = names.iter().map(|n| app(n, b.clone())).collect();
    for (h, n) in on_b.iter_mut().zip(names) {
        h.run();
        h.get_by_label(&format!("{n} spelling: on, en-GB"));
    }
    on_a[0].run();
    on_a[0].get_by_label("Off, US English").click();
    on_a[0].run();
    // B reads the account (focus catch-up): every app shows A's choice without a click.
    let account = sent(&mut a.borrow_mut());
    *b.borrow_mut() = read("ann", account);
    for (h, n) in on_b.iter_mut().zip(names) {
        h.run();
        h.get_by_label(&format!("{n} spelling: off, en-US"));
    }
    on_b[0].get_by_label("On, British English").click();
    on_b[0].run();
    let account = sent(&mut b.borrow_mut());
    *a.borrow_mut() = read("ann", account);
    for (h, n) in on_a.iter_mut().zip(names) {
        h.run();
        h.get_by_label(&format!("{n} spelling: on, en-GB"));
    }
}

/// Card 633: which languages the account's setting may name comes from the table.
#[test]
fn s633_the_setting_takes_the_languages_of_the_table_and_no_others() {
    let takes = |code: &str| crate::settings::check("spell", &serde_json::json!({"on": true, "lang": code, "grammar": true})).is_ok();
    let read = |code: &str| spell_parts(Some(&serde_json::json!({"lang": code}).to_string())).1;
    assert!(takes("en-GB") && takes("en-US") && !takes("qx-QX") && !takes("en") && !takes("EN-GB"));
    assert_eq!((read("en-US"), read("qx-QX")), ("en-US".to_string(), "en-GB".to_string()), "one it doesn't know is the default");
    starbase_spell::pretend::with(3, || {
        assert!(takes("qx-QX") && takes("en-GB") && !takes("de"));
        assert_eq!(read("qx-QX"), "qx-QX");
    });
}
