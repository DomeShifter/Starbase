//! Card 645, 2b: Link while Suggesting, in a table and in a footnote. A link that is put in is this person's
//! suggestion: it never goes with somebody's struck words, and Undo takes it back in one step.
use wordcraft_doc::{CharProps, Paragraph};

use super::*;

/// "shared" in paragraph 1, and the space behind it.
const GONE: ((u64, u64), (u64, u64)) = ((1, 4), (1, 11));

/// The garden with "shared " deleted by Ada in Suggesting, and Bob's caret right behind it.
fn struck() -> H {
    let mut h = garden();
    h.state_mut().app.session.author = "Ada".into();
    run(&mut h, "review.trackChanges", json!({"value": true}));
    select(&mut h, GONE.0, GONE.1);
    keys(&mut h, Modifiers::NONE, Key::Delete);
    assert_eq!(text(&mut h), plain(), "a suggestion: the words are still there");
    h.state_mut().app.session.author = "Bob".into();
    select(&mut h, GONE.1, GONE.1);
    h
}

fn para(h: &H, i: usize) -> &Paragraph {
    h.state().app.session.doc.para(StoryRef::Body, &Path::top(i)).unwrap()
}

/// Who put these words in and who struck them out.
fn marks(h: &H, p: &Paragraph, words: &str) -> Vec<(Option<String>, Option<String>)> {
    let who = |r: Option<u32>| r.map(|r| h.state().app.session.doc.revisions[r as usize].author.clone());
    p.run_ranges().filter(|(r, _)| p.text[r.clone()].contains(words)).map(|(_, c): (_, &CharProps)| (who(c.ins), who(c.del))).collect()
}

fn line(h: &mut H, i: usize) -> String {
    text(h).lines().nth(i).unwrap().to_string()
}

#[test]
fn a_link_behind_struck_words_is_a_suggestion_of_its_own() {
    for (all, words, there) in
        [("review.acceptAll", "The example.comgarden shed has a key.", true), ("review.rejectAll", "The shared garden shed has a key.", false)]
    {
        let mut h = struck();
        open(&mut h);
        assert_eq!(shown(&mut h)["title"], "Insert link");
        type_text(&mut h, "example.com");
        enter(&mut h);
        assert_eq!(line(&mut h, 1), "The shared example.comgarden shed has a key.");
        assert_eq!(marks(&h, para(&h, 1), "example.com"), [(Some("Bob".into()), None)]);
        assert_eq!(marks(&h, para(&h, 1), "shared"), [(None, Some("Ada".into()))]);
        run(&mut h, all, json!({}));
        assert_eq!(line(&mut h, 1), words, "{all}");
        if there { is_link(&h, 1, "example.com", "https://example.com") } else { assert!(links(&h).is_empty()) }
    }
    let mut h = struck();
    let before = docx(&h);
    open(&mut h);
    choose(&mut h, "Summer");
    enter(&mut h);
    assert_eq!(links(&h).len(), 1);
    undo(&mut h);
    assert!(docx(&h) == before, "one Undo, also for the heading's mark");
}

#[test]
fn a_changed_text_is_a_suggestion_and_the_old_link_comes_back() {
    for (all, words, goes) in [("review.acceptAll", "allotment", "https://example.net"), ("review.rejectAll", "shared garden", "https://example.com")]
    {
        let mut h = linked("https://example.com");
        run(&mut h, "review.trackChanges", json!({"value": true}));
        select(&mut h, (1, 9), (1, 9));
        open(&mut h);
        write(&mut h, "link:text", "allotment");
        address(&mut h, "example.net");
        enter(&mut h);
        run(&mut h, all, json!({}));
        assert_eq!(line(&mut h, 1), format!("The {words} shed has a key."));
        is_link(&h, 1, words, goes);
    }
}

#[test]
fn a_link_on_words_or_its_removal_never_changes_them() {
    for remove in [false, true] {
        for all in ["review.acceptAll", "review.rejectAll", "edit.undo"] {
            let mut h = if remove { linked("https://example.com") } else { garden() };
            run(&mut h, "review.trackChanges", json!({"value": true}));
            select(&mut h, WORDS.0, WORDS.1);
            open(&mut h);
            if remove {
                click_target(&mut h, "link:remove");
            } else {
                type_text(&mut h, "example.com");
                enter(&mut h);
            }
            assert_eq!(links(&h).len(), usize::from(!remove));
            run(&mut h, all, json!({}));
            assert_eq!((text(&mut h), bold(&h)), (plain(), "garden".into()), "{all}");
        }
    }
}

/// Puts the selection from `a` to `b` in the paragraph that the caret is in now.
fn here(h: &mut H, a: usize, b: usize) {
    let sel = &mut h.state_mut().app.session.sel;
    (sel.anchor, sel.focus) = (Pos { off: a, ..sel.focus.clone() }, Pos { off: b, ..sel.focus.clone() });
    steps(h, 2);
}

/// The paragraph the caret is in, and its links.
fn at_caret(h: &H) -> (String, Vec<(String, String)>) {
    let session = &h.state().app.session;
    let p = session.doc.para_at(&session.sel.focus).unwrap();
    let words = |r: Range<usize>| p.text[r].to_string();
    (p.text.replace(wordcraft_doc::para::OBJ, ""), p.run_ranges().filter_map(|(r, c)| Some((words(r), c.link.as_ref()?.to_string()))).collect())
}

/// In a table cell or a footnote that holds "Old shed", `at` bytes from its start: link, change, and suggest there.
fn there(mut h: H, at: usize) {
    let before = text(&mut h);
    let one = |t: &str, to: &str| vec![(t.to_string(), to.to_string())];
    here(&mut h, at + 4, at + 8);
    open(&mut h);
    assert_eq!(shown(&mut h)["text"], "shed");
    type_text(&mut h, "example.com");
    enter(&mut h);
    assert_eq!(at_caret(&h).1, one("shed", "https://example.com"));
    here(&mut h, at + 6, at + 6);
    open(&mut h);
    assert_eq!((&shown(&mut h)["title"], &shown(&mut h)["address"]), (&json!("Edit link"), &json!("https://example.com")));
    write(&mut h, "link:text", "barn");
    enter(&mut h);
    assert_eq!((at_caret(&h).0.trim(), at_caret(&h).1), ("Old barn", one("barn", "https://example.com")));
    undo(&mut h);
    here(&mut h, at + 6, at + 6);
    open(&mut h);
    click_target(&mut h, "link:remove");
    assert_eq!((at_caret(&h).0.trim(), at_caret(&h).1), ("Old shed", vec![]));
    // Suggesting: "Old " is struck, and a link goes in right behind it.
    run(&mut h, "review.trackChanges", json!({"value": true}));
    here(&mut h, at, at + 4);
    keys(&mut h, Modifiers::NONE, Key::Delete);
    here(&mut h, at + 4, at + 4);
    open(&mut h);
    type_text(&mut h, "example.net");
    enter(&mut h);
    assert_eq!(at_caret(&h).0.trim(), "Old example.netshed");
    let caret = h.state().app.session.sel.clone();
    let saved = io::open_bytes("a.docx", &docx(&h)).unwrap();
    let main = h.state().app.session.doc.clone();
    for (doc, from) in [(main, "the page"), (saved, "the saved file")] {
        for (all, words, goes) in
            [("review.acceptAll", "example.netshed", one("example.net", "https://example.net")), ("review.rejectAll", "Old shed", vec![])]
        {
            let mut s = Session::new(doc.clone());
            s.run(all, &json!({})).unwrap();
            s.sel = caret.clone();
            let p = s.doc.para(caret.focus.story, &caret.focus.path).unwrap();
            let got: Vec<_> = p.run_ranges().filter_map(|(r, c)| Some((p.text[r].to_string(), c.link.as_ref()?.to_string()))).collect();
            assert_eq!((p.text.replace(wordcraft_doc::para::OBJ, "").trim(), got), (words, goes), "{all}, {from}");
        }
    }
    run(&mut h, "edit.undo", json!({}));
    run(&mut h, "review.rejectAll", json!({}));
    assert_eq!(text(&mut h), before);
}

#[test]
fn in_a_table_cell() {
    let mut h = garden();
    select(&mut h, (3, 0), (3, 0));
    run(&mut h, "insert.table", json!({"rows": 2, "cols": 2}));
    type_text(&mut h, "Old shed");
    there(h, 0);
}

#[test]
fn in_a_footnote() {
    let mut h = garden();
    select(&mut h, (3, 4), (3, 4));
    run(&mut h, "references.footnote", json!({}));
    type_text(&mut h, "Old shed");
    let session = &h.state().app.session;
    let at = session.doc.para_at(&session.sel.focus).unwrap().text.find("Old").unwrap();
    assert_ne!(session.sel.focus.story, StoryRef::Body);
    there(h, at);
}
