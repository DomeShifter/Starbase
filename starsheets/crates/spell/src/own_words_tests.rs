#![allow(clippy::unwrap_used, reason = "tests")]
use super::*;
use serde_json::json;

fn list(words: &[&str]) -> Words {
    words.iter().map(|w| (key(w), Entry::new(w))).collect()
}
fn texts(l: &Words) -> Vec<&str> {
    l.values().map(|e| e.text.as_str()).collect()
}
fn edit(from: &str, to: &str) -> Change {
    Change { remove: vec![Take::Word(from.into())], add: vec![Entry::new(to)] }
}
fn add(words: &[&str]) -> Change {
    Change { remove: vec![], add: words.iter().map(|w| Entry::new(w)).collect() }
}

#[test]
fn s634_one_word_is_one_word_however_it_is_typed() {
    assert_eq!(key(" O’Brien "), "o'brien");
    assert_eq!(key("CAFE\u{301}"), "café");
    let mut l = list(&["O'Brien"]);
    assert_eq!(apply(&mut l, &add(&["o’brien", "O’BRIEN"]), None), Did::default(), "there already");
    assert_eq!(apply(&mut l, &edit("o’brien", "O’Brien"), None).removed, [Entry::new("O'Brien")]);
    assert_eq!(texts(&l), ["O’Brien"], "kept as typed");
}

#[test]
fn s634_undo_of_an_edit_into_a_word_that_was_there_keeps_that_word() {
    let mut l = list(&["Fenwick", "Fenwik"]);
    let did = apply(&mut l, &edit("fenwik", "FENWICK"), Some("2026-12-25"));
    assert_eq!((texts(&l), did.added.len()), (vec!["Fenwick"], 0), "the two become one");
    apply(&mut l, &did.undo(), Some("2026-12-26"));
    assert_eq!(l, list(&["Fenwick", "Fenwik"]), "back as it was, without a new date");
}

#[test]
fn s634_undo_leaves_what_somebody_put_there_since() {
    let mut l = list(&[]);
    let did = apply(&mut l, &add(&["kita"]), Some("2026-12-25"));
    // Another device took it out and put it in again its own way.
    l = list(&["Kita"]);
    apply(&mut l, &did.undo(), None);
    assert_eq!(texts(&l), ["Kita"]);
    // Taken out here, added again elsewhere: theirs stays.
    let did = apply(&mut l, &Change { remove: vec![Take::Word("kita".into())], add: vec![] }, None);
    apply(&mut l, &add(&["KITA"]), None);
    assert_eq!(apply(&mut l, &did.undo(), None), Did::default());
    assert_eq!(texts(&l), ["KITA"]);
}

#[test]
fn s634_capitals_only_and_details_travel_along() {
    let mut l = Words::new();
    let known = Entry::from_json(&json!({ "as": "fenwick", "added": "2026-01-02", "langs": ["de"], "later": { "x": 1 } })).unwrap();
    apply(&mut l, &Change { remove: vec![], add: vec![known.clone()] }, Some("2026-12-25"));
    assert_eq!(l["fenwick"], known, "what this version doesn't know stays");
    let did = apply(&mut l, &Change { remove: vec![Take::Word("fenwick".into())], add: vec![known.spelt("Fenwick")] }, Some("2026-12-25"));
    assert_eq!((texts(&l), l["fenwick"].extra["added"].as_str()), (vec!["Fenwick"], Some("2026-01-02")));
    apply(&mut l, &did.undo(), Some("2026-12-25"));
    assert_eq!(l["fenwick"], known);
    // The two parts of the file and back.
    let (words, more) = to_parts(&l);
    assert_eq!((json!(words), more["fenwick"].get("as")), (json!(["fenwick"]), None), "only what differs");
    assert_eq!(from_parts(&json!(words), Some(&Value::Object(more))).unwrap(), l);
}

#[test]
fn s634_words_win_over_extras_and_strange_ones_are_refused() {
    let more = json!({ "gone": { "as": "Gone" }, "kita": { "as": "Other", "added": "2026-12-25" } });
    let l = from_parts(&json!(["Kita", "o’brien"]), Some(&more)).unwrap();
    assert_eq!((texts(&l), l.contains_key("o'brien")), (vec!["kita", "o'brien"], true));
    for (words, more) in [(json!([7]), json!({})), (json!({}), json!({})), (json!(["a"]), json!([])), (json!(["a"]), json!({ "a": 7 }))] {
        assert_eq!(from_parts(&words, Some(&more)), None, "{words} {more}");
    }
}

#[test]
fn s634_a_full_list_says_how_many_did_not_fit() {
    let many: Vec<String> = (0..MAX_WORDS).map(|i| format!("w{i}")).collect();
    let mut l: Words = many.iter().map(|w| (key(w), Entry::new(w))).collect();
    assert_eq!(apply(&mut l, &add(&["one", "two", "w1"]), None).left_out, 2);
    assert_eq!(apply(&mut l, &edit("w1", "one"), None).added.len(), 1, "an edit always fits");
}

#[test]
fn s634_what_can_be_kept() {
    let ok = |v: Value| Entry::from_json(&v).unwrap().check().is_ok();
    assert!(ok(json!("new malden")) && ok(json!({ "as": "Kita", "added": null })) && ok(json!({ "as": "x", "new": 1 })));
    for bad in [
        json!(" "),
        json!("x".repeat(65)),
        json!("a\u{7}b"),
        json!({ "as": "x", "added": "today" }),
        json!({ "as": "x", "langs": "de" }),
        json!({ "as": "x", "y": "z".repeat(2000) }),
    ] {
        assert!(!ok(bad.clone()), "{bad}");
    }
}

#[test]
fn s634_the_own_word_behind_a_word_of_the_text_is_named_as_it_is_kept() {
    let l: Words = ["Fenwick", "O’Brien", "kita", "fly", "b", "Jones", "Bakes", "Bake"].iter().map(|w| (key(w), Entry::new(w))).collect();
    let en = Some(Language::default());
    let own = |lang, w: &str| own_word(&l, lang, w).map(|e| e.text.clone());
    for (word, kept) in [
        ("Fenwick", "Fenwick"),
        ("FENWICK", "Fenwick"),
        ("Fenwicks", "Fenwick"),
        ("fenwick’s", "Fenwick"),
        ("Fenwicks's", "Fenwick"),
        ("O'Brien", "O’Brien"),
        ("O’BRIEN'S", "O’Brien"),
        ("flies", "fly"),
        ("kitas", "kita"),
        ("bakes", "Bakes"),
        ("baking", "Bake"),
        ("Fenwick-Smith", "Fenwick"),
    ] {
        assert_eq!(own(en, word).as_deref(), Some(kept), "{word}");
    }
    for word in ["bed", "Fen", "Fenwickish", "Fenwick-Jones", "", "-", "'s"] {
        assert_eq!(own(en, word), None, "{word}");
    }
    // Text in a language without a dictionary: nothing is known about its endings.
    assert_eq!((own(None, "Fenwick").as_deref(), own(None, "Fenwicks")), (Some("Fenwick"), None));
}
