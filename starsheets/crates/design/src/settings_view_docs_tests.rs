//! Card 142 slice 7b: Docs' default styles (for NEW documents only), Synonyms on double-click and
//! the View switches follow the account. Docs keeps asking for its old browser keys
//! (`stardocs.myStyles`, `stardocs.synonyms`, `stardocs.flags`); these are answered by the engine.
use super::*;
use crate::settings_ask::{Step, asked_rows, asked_value, plan_rows};
use serde_json::json;

const SYN: &str = "stardocs.synonyms";
const DOCS: [&str; 3] = ["docs.my_styles", "docs.synonyms_off", "docs.flags"];

fn read(owner: &str, settings: Value) -> Local {
    let mut l = Local::new(owner);
    l.fetched(&settings).unwrap();
    l
}

fn sent(l: &mut Local) -> Value {
    let body = l.save_due(u64::MAX / 2, true).expect("the choice is sent");
    assert_eq!(body["for"], json!(l.owner()), "sent only for its owner");
    body["changes"].clone()
}

/// Docs' styles as Docs writes them (a cut-down Normal and Heading 1; the app writes all nine).
fn styles(font: &str) -> String {
    json!([
        {"id": "Normal", "name": "Normal", "kind": "Paragraph", "para": {}, "chr": {"font": font, "size": 11.0}, "quick": true, "hidden": false, "builtin": true},
        {"id": "Heading1", "name": "Heading 1", "kind": "Paragraph", "based_on": "Normal", "para": {}, "chr": {"size": 20.0, "italic": true}, "quick": true, "hidden": false, "builtin": true}
    ])
    .to_string()
}

/// Every marker an earlier step wrote: step 4, slices 5, 5b, 6a, 6b and 7a.
fn older_markers() -> Vec<String> {
    let mut rows = vec!["scheme", "drive.view", "drive.sort", "drive.hidden_columns", "drive.grid", "drive.tree_scope"];
    let mut all = vec!["1".to_string(), json!(rows).to_string()];
    for added in ["compact", "photos.order", "spell", "sheets.formats"] {
        rows.push(added);
        all.push(json!(rows).to_string());
    }
    all
}

/// Ann has saved choices (not an empty account).
fn ann() -> Local {
    read("ann", json!({"drive.view": {"v": "list", "t": 5}, "compact": {"v": true, "t": 5}}))
}

#[test]
fn s7b_my_default_styles_follow_the_account_across_two_computers() {
    let mut a = ann();
    assert_eq!(read_with(&a, false, DOCS_STYLES_KEY, Some(&styles("Arial"))), Some(None), "never chosen: none, whatever this browser held");
    assert_eq!(write_with(&mut a, false, DOCS_STYLES_KEY, &styles("Arial"), 10), Some(None), "to the account, nothing kept here");
    let mut b = read("ann", sent(&mut a));
    let on_b: Value = serde_json::from_str(&read_with(&b, false, DOCS_STYLES_KEY, None).flatten().unwrap()).unwrap();
    assert_eq!(on_b, serde_json::from_str::<Value>(&styles("Arial")).unwrap(), "the same styles on B");
    write_with(&mut b, false, DOCS_STYLES_KEY, &styles("Georgia"), 20).unwrap();
    let a = read("ann", sent(&mut b));
    assert!(read_with(&a, false, DOCS_STYLES_KEY, None).flatten().is_some_and(|t| t.contains("Georgia")), "and back to A");
    // Junk, other styles than Docs' own, a style twice and too big never reach the account.
    let big = json!([{"id": "Normal", "name": "x".repeat(crate::settings::MAX_STYLES_BYTES)}]).to_string();
    let twice = json!([{"id": "Normal"}, {"id": "Normal"}]).to_string();
    for junk in ["not json", "[]", "{}", r#"[{"id":"Caption"}]"#, r#"[1]"#, twice.as_str(), big.as_str()] {
        assert_eq!(to_account(DOCS_STYLES_KEY, junk), None, "{junk:.40}: never sent");
    }
    let mut c = ann();
    assert_eq!(write_with(&mut c, false, DOCS_STYLES_KEY, &big, 30), None);
    assert!(c.pending().is_empty());
    assert_eq!(read_with(&c, true, DOCS_STYLES_KEY, Some(&styles("Arial"))), None, "held while the question waits");
    assert_eq!(read_with(&Local::new("ann"), false, DOCS_STYLES_KEY, None), None, "not read yet");
}

#[test]
fn s7b_synonyms_follow_the_account_across_two_computers() {
    let mut a = ann();
    assert_eq!(read_with(&a, false, SYN, Some("off")), Some(None), "never chosen: on, whatever this browser held");
    write_with(&mut a, false, SYN, "off", 10).unwrap();
    let mut b = read("ann", sent(&mut a));
    assert_eq!(read_with(&b, false, SYN, None), Some(Some("off".into())), "off on B");
    write_with(&mut b, false, SYN, "on", 20).unwrap();
    let a = read("ann", sent(&mut b));
    assert_eq!(read_with(&a, false, SYN, None), Some(Some("on".into())), "on again on A");
    assert_eq!(to_account(SYN, "maybe"), None, "junk never sent");
    assert_eq!(to_account(SYN, "off"), Some(json!(true)));
}

#[test]
fn s7b_view_switches_follow_the_account_across_two_computers() {
    let mut a = ann();
    assert_eq!(read_with(&a, false, DOCS_FLAGS_KEY, Some("pages1")), Some(None), "never chosen: Docs' defaults");
    write_with(&mut a, false, DOCS_FLAGS_KEY, "pages2,commentsHide", 10).unwrap();
    let mut b = read("ann", sent(&mut a));
    assert_eq!(
        read_with(&b, false, DOCS_FLAGS_KEY, None),
        Some(Some("pages2,commentsHide".into())),
        "details bar off, 2 pages, comments hidden on B"
    );
    write_with(&mut b, false, DOCS_FLAGS_KEY, "words", 20).unwrap();
    let a = read("ann", sent(&mut b));
    assert_eq!(read_with(&a, false, DOCS_FLAGS_KEY, None), Some(Some("words".into())));
    // Read as Docs reads them: the old compact word is its own setting now and never goes here.
    for (old, account) in [
        ("words,compact,pages1", "words,pages1"),
        ("compact", ""),
        ("", ""),
        ("words,commentsExpand,commentsSideBar", "words"),
        ("commentsSideBar,commentsHide", "commentsHide"),
        ("x", ""),
    ] {
        assert_eq!(to_account(DOCS_FLAGS_KEY, old), Some(json!(account)), "{old}");
    }
    for bad in ["pages1,pages2", "words,words", "compact", "words,<script>"] {
        assert!(crate::settings::check("docs.flags", &json!(bad)).is_err(), "{bad}: refused by the account");
    }
}

#[test]
fn s7b_reset_only_here_and_the_stamp_cover_the_docs_rows() {
    use crate::scheme;
    let mut l = read(
        "ann",
        json!({"docs.my_styles": {"v": serde_json::from_str::<Value>(&styles("Arial")).unwrap(), "t": 5}, "docs.synonyms_off": {"v": true, "t": 5}, "docs.flags": {"v": "pages1", "t": 5}}),
    );
    let before = stamp_with(Some(&l), false);
    let undo = l.reset(10).unwrap();
    assert_ne!(stamp_with(Some(&l), false), before, "read again after Reset");
    for key in [DOCS_STYLES_KEY, SYN, DOCS_FLAGS_KEY] {
        assert_eq!(read_with(&l, false, key, Some("off")), Some(None), "{key}: Reset = Docs' defaults");
    }
    l.undo_reset("ann", &undo, 11).unwrap();
    assert!(read_with(&l, false, DOCS_STYLES_KEY, None).flatten().is_some_and(|t| t.contains("Arial")), "Undo puts the styles back");
    assert_eq!(read_with(&l, false, SYN, None), Some(Some("off".into())));
    assert_eq!(read_with(&l, false, DOCS_FLAGS_KEY, None), Some(Some("pages1".into())));
    // "Only on this computer" keeps the colour scheme only: Docs' choices still follow.
    scheme::sign_in(Some("ann"));
    scheme::store(&scheme::here_key("ann"), "dark");
    write_with(&mut l, false, SYN, "on", 12).unwrap();
    assert_eq!(read_with(&l, false, SYN, Some("off")), Some(Some("on".into())), "follows with the switch on");
    assert!(scheme::only_here_for("ann"), "a Docs choice never turns the switch off");
    scheme::sign_in(None);
}

#[test]
fn s7b_the_marker_from_every_older_format_asks_only_about_docs_rows_that_differ() {
    let l = ann();
    for m in older_markers() {
        let asked = asked_rows(Some(&m));
        assert!(!asked.is_empty() && !asked.iter().any(|a| a.starts_with("docs.")), "{m}: read, never covered Docs");
        // Only the Docs rows hold something here (an older row with a value would be asked too).
        let mut here = Map::new();
        here.insert("docs.my_styles".into(), to_account(DOCS_STYLES_KEY, &styles("Arial")).unwrap());
        here.insert("docs.synonyms_off".into(), to_account(SYN, "off").unwrap());
        here.insert("docs.flags".into(), to_account(DOCS_FLAGS_KEY, "words,pages2").unwrap());
        let Step::Ask(d) = plan_rows(&l, &asked, &here) else { panic!("{m}: they differ: asked") };
        assert_eq!(d.iter().map(|d| d.name).collect::<Vec<_>>(), DOCS.to_vec(), "{m}: only the Docs rows");
        let words: Vec<(String, String)> = d.iter().map(|d| (d.here_words(), d.account_words())).collect();
        assert_eq!(words[0], ("Saved: normal text Arial 11 pt".into(), "None saved".into()));
        assert_eq!(words[1], ("Off".into(), "On".into()));
        assert_eq!(
            words[2],
            ("Details bar shown, 2 pages, comments expanded".into(), "Details bar shown, pages as many as fit, comments expanded".into())
        );
        // The same as the account's: not asked. Nothing stored here: never asked.
        here.insert("docs.synonyms_off".into(), json!(false));
        here.insert("docs.flags".into(), to_account(DOCS_FLAGS_KEY, "words").unwrap());
        here.remove("docs.my_styles");
        assert_eq!(plan_rows(&l, &asked, &here), Step::Settled, "{m}: no difference");
        assert_eq!(plan_rows(&l, &asked, &Map::new()), Step::Settled, "{m}: nothing stored");
        let after = asked_rows(Some(&asked_value(&asked)));
        assert!(asked.iter().all(|n| after.contains(n)) && DOCS.iter().all(|n| after.iter().any(|a| a == n)), "{m}: every row covered");
        here.insert("docs.synonyms_off".into(), json!(true));
        assert_eq!(plan_rows(&l, &after, &here), Step::Settled, "{m}: asked once");
    }
    // An empty account: the defaults here, nothing asked or sent.
    let mut bob = read("bob", json!({}));
    let mut here = Map::new();
    here.insert("docs.synonyms_off".into(), json!(true));
    here.insert("docs.my_styles".into(), to_account(DOCS_STYLES_KEY, &styles("Arial")).unwrap());
    let Step::Defaults(d) = plan_rows(&bob, &asked_rows(Some(&older_markers()[5])), &here) else { panic!("never asked") };
    assert_eq!(d.get("docs.synonyms_off"), Some(&json!(false)));
    assert!(bob.save_due(u64::MAX / 2, true).is_none(), "nothing sent for Bob");
}

#[test]
fn s7b_the_old_docs_keys_are_offered_once_then_cleared_only_once_asked() {
    use crate::scheme;
    scheme::store(DOCS_STYLES_KEY, &styles("Arial"));
    scheme::store(SYN, "off");
    scheme::store(DOCS_FLAGS_KEY, "pages1");
    let here = here_with(scheme::stored);
    assert_eq!(here.get("docs.synonyms_off"), Some(&json!(true)), "offered to the question");
    assert_eq!(here.get("docs.flags"), Some(&json!("pages1")));
    assert!(here.get("docs.my_styles").is_some());
    clear_here(&asked_rows(Some(&older_markers()[5])));
    assert_eq!(scheme::stored(SYN), Some("off".into()), "not asked about yet: kept");
    clear_here(&asked_rows(Some(&asked_value(&[]))));
    for key in [DOCS_STYLES_KEY, SYN, DOCS_FLAGS_KEY] {
        assert_eq!(scheme::stored(key), None, "{key}: asked, cleared");
    }
}

#[test]
fn s7b_docs_clicks_while_the_settings_load_survive_and_are_never_another_persons() {
    for (key, word) in [(DOCS_STYLES_KEY, styles("Georgia")), (SYN, "off".to_string()), (DOCS_FLAGS_KEY, "commentsHide".to_string())] {
        let name = name_for(key).unwrap();
        let mut l = Local::new("ann");
        assert_eq!(write_with(&mut l, false, key, &word, 10), None, "{key}: not answered yet: kept here");
        let mut early = Early::default();
        early.note(name, choice(key, &word).unwrap(), "");
        // The account answers with a reset of this very setting (older than the click).
        let mut account = Map::new();
        account.insert(name.into(), json!({"v": null, "t": 5}));
        account.insert("scheme".into(), json!({"v": "dark", "t": 5}));
        l.fetched(&Value::Object(account)).unwrap();
        let mut here = Map::new();
        here.insert(name.into(), to_account(key, &word).unwrap());
        early.keep_out(&mut here);
        assert!(here.is_empty(), "{key}: the early click is not asked about");
        assert!(early.flush(&mut l, false, 20), "{key}: chosen once the account answers");
        assert_eq!(read_with(&l, false, key, None).flatten().map(|t| to_account(key, &t)), Some(to_account(key, &word)), "{key}: survives");
        assert_eq!(sent(&mut l)[name]["v"], to_account(key, &word).unwrap(), "{key}: and sent");
        let mut early = Early::default();
        early.note(name, choice(key, &word).unwrap(), "bob");
        let mut l = read("ann", json!({"scheme": {"v": "dark", "t": 5}}));
        assert!(!early.flush(&mut l, false, 30), "{key}: Bob's never Ann's");
    }
}

/// One computer for the by-label tests: shows what Docs would read for `key` and has a button
/// per word Docs could write (the app's glue is `read`/`write`, whose engine copy lives only in
/// the browser).
#[cfg(feature = "egui")]
fn computer(
    l: std::rc::Rc<std::cell::RefCell<Local>>,
    key: &'static str,
    words: &'static [(&'static str, &'static str)],
) -> egui_kittest::Harness<'static> {
    egui_kittest::Harness::builder().with_size(egui::vec2(600.0, 300.0)).with_accessibility_check(false).build_ui(move |ui| {
        let mut l = l.borrow_mut();
        let now = read_with(&l, false, key, None).flatten().and_then(|w| to_account(key, &w));
        let shown = words.iter().find(|(w, _)| to_account(key, w) == now).map_or("Docs' default", |(_, label)| label);
        ui.label(format!("Docs uses: {shown}"));
        for (i, (w, label)) in words.iter().enumerate() {
            if ui.button(format!("Choose {label}")).clicked() {
                write_with(&mut l, false, key, w, 10 + i as u64).unwrap();
            }
        }
    })
}

/// Two computers by label: a choice made on A shows on B after B's read, and back.
#[cfg(feature = "egui")]
fn two_computers(key: &'static str, words: &'static [(&'static str, &'static str)]) {
    use egui_kittest::kittest::Queryable;
    use std::cell::RefCell;
    use std::rc::Rc;
    let a = Rc::new(RefCell::new(ann()));
    let b = Rc::new(RefCell::new(ann()));
    let (mut ha, mut hb) = (computer(a.clone(), key, words), computer(b.clone(), key, words));
    ha.run();
    hb.run();
    hb.get_by_label("Docs uses: Docs' default");
    ha.get_by_label(&format!("Choose {}", words[0].1)).click();
    ha.run();
    ha.get_by_label(&format!("Docs uses: {}", words[0].1));
    let account = sent(&mut a.borrow_mut());
    *b.borrow_mut() = read("ann", account);
    hb.run();
    hb.get_by_label(&format!("Docs uses: {}", words[0].1));
    hb.get_by_label(&format!("Choose {}", words[1].1)).click();
    hb.run();
    let account = sent(&mut b.borrow_mut());
    *a.borrow_mut() = read("ann", account);
    ha.run();
    ha.get_by_label(&format!("Docs uses: {}", words[1].1));
}

#[cfg(feature = "egui")]
#[test]
fn s7b_my_default_styles_follow_the_account_across_two_contexts_by_label() {
    const A: &str = r#"[{"id":"Normal","chr":{"font":"Arial","size":11.0}}]"#;
    const G: &str = r#"[{"id":"Normal","chr":{"font":"Georgia","size":12.0}}]"#;
    two_computers(DOCS_STYLES_KEY, &[(A, "Arial styles"), (G, "Georgia styles")]);
}

#[cfg(feature = "egui")]
#[test]
fn s7b_synonyms_follow_the_account_across_two_contexts_by_label() {
    two_computers(SYN, &[("off", "synonyms off"), ("on", "synonyms on")]);
}

#[cfg(feature = "egui")]
#[test]
fn s7b_view_switches_follow_the_account_across_two_contexts_by_label() {
    two_computers(DOCS_FLAGS_KEY, &[("pages2,commentsHide", "2 pages, comments hidden"), ("words,commentsSideBar", "details bar, side-bar")]);
}
