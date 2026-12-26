//! Card 645: Link in Docs, driven as a person does; the document changes underneath by commands.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing, reason = "tests")]

use egui::{Event, Key, Modifiers, PointerButton};
use egui_kittest::Harness;
use egui_kittest::kittest::{By, Queryable};
use serde_json::{Value, json};
use wordcraft_engine::io;

use super::*;
use crate::shell_tests::{Win, body_text, click, click_target, keys, run, steps, type_text, window};

type H = Harness<'static, Win>;

const PARAS: [(&str, &str); 7] = [
    ("Heading1", "Plan"),
    ("", "The shared garden shed has a key."),
    ("Heading1", "Costs"),
    ("", "Soil and pots."),
    ("Heading2", "Tools"),
    ("Heading1", "Summer"),
    ("", "Open on Sundays."),
];
/// "shared garden" in paragraph 1; "garden" is bold.
const WORDS: ((u64, u64), (u64, u64)) = ((1, 4), (1, 17));

fn select(h: &mut H, a: (u64, u64), b: (u64, u64)) {
    run(h, "select.range", json!({"anchor": {"block": a.0, "off": a.1}, "focus": {"block": b.0, "off": b.1}}));
}

fn garden() -> H {
    let mut h = window(1400.0);
    let text: Vec<&str> = PARAS.iter().map(|p| p.1).collect();
    h.state_mut().app.session.set_document(Document::from_text(&text.join("\n")));
    steps(&mut h, 2);
    for (i, (style, _)) in (0..).zip(PARAS).filter(|(_, p)| !p.0.is_empty()) {
        select(&mut h, (i, 0), (i, 0));
        run(&mut h, "para.style", json!({"style": style}));
    }
    select(&mut h, (1, 11), (1, 17));
    run(&mut h, "format.bold", json!({}));
    select(&mut h, WORDS.0, WORDS.1);
    h
}

/// The garden with "shared garden" linked to `url`.
fn linked(url: &str) -> H {
    let mut h = garden();
    run(&mut h, "insert.link", json!({"url": url}));
    h
}

fn open(h: &mut H) {
    keys(h, Modifiers::COMMAND, Key::K);
    steps(h, 3);
    assert_eq!(shown(h)["open"], true);
}

fn shown(h: &mut H) -> Value {
    h.state_mut().state()["link"].clone()
}

fn enter(h: &mut H) {
    keys(h, Modifiers::NONE, Key::Enter);
}

/// Everything in the Link box replaced by `text`.
fn address(h: &mut H, text: &str) {
    write(h, "link:address", text);
}

fn write(h: &mut H, field: &str, text: &str) {
    click_target(h, field);
    keys(h, Modifiers::COMMAND, Key::A);
    if text.is_empty() {
        keys(h, Modifiers::NONE, Key::Delete);
    } else {
        type_text(h, text);
    }
}

/// Clicks the place named so.
fn choose(h: &mut H, name: &str) {
    let all = crate::shell::targets(&h.ctx);
    let row = all.as_object().unwrap().keys().find(|k| k.starts_with("link:place:") && k.ends_with(&format!(":{name}"))).expect("the place").clone();
    click_target(h, &row);
}

/// Every link of the body: its paragraph, its words, where it goes. A heading's own mark is given as its words.
fn links(h: &H) -> Vec<(usize, String, String)> {
    links_of(&h.state().app.session.doc)
}

fn links_of(doc: &Document) -> Vec<(usize, String, String)> {
    let marks = doc.bookmarks();
    let mut out: Vec<(usize, String, String)> = Vec::new();
    for (i, path) in doc.para_paths(StoryRef::Body).iter().enumerate() {
        let para = doc.para(StoryRef::Body, path).unwrap();
        for (r, props) in para.run_ranges() {
            let Some(link) = props.link.as_ref().map(ToString::to_string) else { continue };
            let goes = marks
                .iter()
                .find(|(n, _)| link == format!("#{n}") && n.starts_with('_'))
                .map_or(link.clone(), |(_, pos)| doc.para(pos.story, &pos.path).unwrap().text.replace(wordcraft_doc::para::OBJ, ""));
            match out.last_mut() {
                Some(last) if last.0 == i && last.2 == goes => last.1.push_str(&para.text[r]),
                _ => out.push((i, para.text[r].to_string(), goes)),
            }
        }
    }
    out
}

fn is_link(h: &H, para: usize, words: &str, goes: &str) {
    assert_eq!(links(h), [(para, words.to_string(), goes.to_string())]);
}

fn bold(h: &H) -> String {
    let doc = &h.state().app.session.doc;
    let mut out = String::new();
    for path in doc.para_paths(StoryRef::Body) {
        let para = doc.para(StoryRef::Body, &path).unwrap();
        para.run_ranges().filter(|(_, c)| c.bold == Some(true)).for_each(|(r, _)| out.push_str(&para.text[r]));
    }
    out
}

fn docx(h: &H) -> Vec<u8> {
    io::save_bytes("a.docx", &h.state().app.session.doc).unwrap()
}

fn plain() -> String {
    PARAS.map(|p| p.1).join("\n")
}

fn text(h: &mut H) -> String {
    body_text(h).trim_end().to_string()
}

fn undo(h: &mut H) {
    run(h, "edit.undo", json!({}));
}

#[test]
fn words_get_a_link_and_stay_as_they_are() {
    let mut h = garden();
    open(&mut h);
    let w = shown(&mut h);
    assert_eq!((&w["title"], &w["text"], &w["address"], &w["ready"]), (&json!("Insert link"), &json!("shared garden"), &json!(""), &json!(false)));
    enter(&mut h);
    assert!(links(&h).is_empty() && shown(&mut h)["open"] == true, "nothing to link to yet");
    type_text(&mut h, "example.com");
    assert_eq!(shown(&mut h)["ready"], true);
    enter(&mut h);
    assert!(shown(&mut h).is_null());
    is_link(&h, 1, "shared garden", "https://example.com");
    assert_eq!((text(&mut h), bold(&h)), (plain(), "garden".into()));
    undo(&mut h);
    assert_eq!((links(&h).len(), bold(&h), text(&mut h)), (0, "garden".into(), plain()), "one Undo");
}

#[test]
fn a_link_that_is_there_is_shown_whole_and_saving_it_changes_nothing() {
    for (a, b) in [((1, 9), (1, 9)), ((1, 6), (1, 8)), WORDS] {
        let mut h = linked("https://example.com/a");
        select(&mut h, a, b);
        let (before, rev, sel) = (docx(&h), h.state().app.session.rev(), h.state().app.session.sel.clone());
        open(&mut h);
        let w = shown(&mut h);
        assert_eq!((&w["title"], &w["text"], &w["address"]), (&json!("Edit link"), &json!("shared garden"), &json!("https://example.com/a")));
        click_target(&mut h, "link:save");
        assert!(shown(&mut h).is_null());
        assert_eq!((h.state().app.session.rev(), &h.state().app.session.sel), (rev, &sel));
        assert!(docx(&h) == before);
    }
}

#[test]
fn a_changed_address_is_for_the_whole_link_and_the_caret_stays() {
    let mut h = linked("https://example.com");
    select(&mut h, (1, 9), (1, 9));
    let sel = h.state().app.session.sel.clone();
    open(&mut h);
    type_text(&mut h, "example.org/b");
    enter(&mut h);
    is_link(&h, 1, "shared garden", "https://example.org/b");
    assert_eq!((&h.state().app.session.sel, bold(&h)), (&sel, "garden".into()));
    // Also when the heading above it in the same place gets a mark.
    open(&mut h);
    choose(&mut h, "Summer");
    click_target(&mut h, "link:save");
    is_link(&h, 1, "shared garden", "Summer");
    assert_eq!(h.state().app.session.sel, sel);
}

#[test]
fn at_the_edge_of_a_link_it_is_a_new_one() {
    let mut h = linked("https://example.com");
    for at in [4, 17] {
        select(&mut h, (1, at), (1, at));
        open(&mut h);
        assert_eq!(shown(&mut h)["title"], "Insert link");
        keys(&mut h, Modifiers::NONE, Key::Escape);
    }
}

#[test]
fn remove_link_leaves_the_words() {
    let mut h = linked("https://example.com");
    select(&mut h, (1, 9), (1, 9));
    let sel = h.state().app.session.sel.clone();
    open(&mut h);
    click_target(&mut h, "link:remove");
    assert!(shown(&mut h).is_null() && links(&h).is_empty());
    assert_eq!((text(&mut h), bold(&h), &h.state().app.session.sel), (plain(), "garden".into(), &sel));
    undo(&mut h);
    is_link(&h, 1, "shared garden", "https://example.com");
}

#[test]
fn several_links_or_a_part_of_one_begin_empty() {
    let mut h = linked("https://example.com");
    select(&mut h, (3, 0), (3, 4));
    run(&mut h, "insert.link", json!({"url": "https://example.net"}));
    for (a, b) in [((1, 0), (3, 4)), ((1, 0), (1, 8))] {
        select(&mut h, a, b);
        open(&mut h);
        let w = shown(&mut h);
        assert_eq!((&w["title"], &w["address"], &w["ready"], &w["note"]), (&json!("Insert link"), &json!(""), &json!(false), &json!(SEVERAL)));
        enter(&mut h);
        assert_eq!(links(&h).len(), 2);
        keys(&mut h, Modifiers::NONE, Key::Escape);
    }
}

#[test]
fn only_changed_text_is_sent() {
    let mut h = garden();
    open(&mut h);
    write(&mut h, "link:text", "allotment");
    address(&mut h, "example.com");
    enter(&mut h);
    is_link(&h, 1, "allotment", "https://example.com");
    assert!(text(&mut h).contains("The allotment shed has a key."));
    undo(&mut h);
    assert_eq!((text(&mut h), bold(&h)), (plain(), "garden".into()), "words and formatting in one Undo");
    // Emptied, the words stay.
    select(&mut h, WORDS.0, WORDS.1);
    open(&mut h);
    write(&mut h, "link:text", "");
    address(&mut h, "example.com");
    enter(&mut h);
    assert_eq!((text(&mut h), bold(&h)), (plain(), "garden".into()));
}

#[test]
fn with_nothing_selected_the_address_or_the_place_is_the_text() {
    for (typed, place, words, goes) in
        [("example.com", "", "example.com", "https://example.com"), ("", "Costs", "Costs", "Costs"), ("", TOP, TOP, TOP_ADDRESS)]
    {
        let mut h = garden();
        select(&mut h, (3, 0), (3, 0));
        open(&mut h);
        assert_eq!(shown(&mut h)["text"], "");
        if place.is_empty() {
            type_text(&mut h, typed)
        } else {
            choose(&mut h, place)
        }
        enter(&mut h);
        is_link(&h, 3, words, goes);
        assert!(text(&mut h).contains(&format!("{words}Soil and pots.")));
        type_text(&mut h, "x");
        assert!(text(&mut h).contains(&format!("{words}xSoil")), "typing goes on behind it: {}", body_text(&mut h));
        assert_eq!(links(&h)[0].1, words);
    }
}

#[test]
fn several_lines_or_a_field_have_no_text_row() {
    let mut h = garden();
    select(&mut h, (1, 4), (3, 4));
    open(&mut h);
    assert!(shown(&mut h)["text"].is_null() && crate::shell::targets(&h.ctx).get("link:text").is_none());
    type_text(&mut h, "example.com");
    enter(&mut h);
    let all = links(&h);
    assert_eq!(all.iter().map(|l| l.1.as_str()).collect::<Vec<_>>(), ["shared garden shed has a key.", "Costs", "Soil"]);
    assert!(all.iter().all(|l| l.2 == "https://example.com"));
    assert_eq!(text(&mut h), plain());
    // One link over all of it, edited as one.
    select(&mut h, (1, 6), (3, 2));
    open(&mut h);
    assert_eq!(shown(&mut h)["title"], "Edit link");
    click_target(&mut h, "link:remove");
    assert!(links(&h).is_empty(), "{:?}", links(&h));

    let mut h = garden();
    select(&mut h, (3, 0), (3, 0));
    run(&mut h, "insert.field", json!({"instr": "PAGE", "result": "7"}));
    select(&mut h, (3, 0), (3, 99));
    open(&mut h);
    assert!(shown(&mut h)["text"].is_null());
    type_text(&mut h, "example.com");
    enter(&mut h);
    assert!(links(&h).iter().any(|l| l.1.contains("Soil and pots.")), "{:?}", links(&h));
}

#[test]
fn a_link_that_the_document_makes_itself_is_left_alone() {
    let mut h = garden();
    select(&mut h, (0, 0), (0, 0));
    run(&mut h, "references.toc", json!({}));
    let doc = &h.state().app.session.doc;
    let (at, _) = doc
        .para_paths(StoryRef::Body)
        .into_iter()
        .zip(0u64..)
        .map(|(p, i)| (i, doc.para(StoryRef::Body, &p).unwrap().run_ranges().any(|(_, c)| c.link.is_some())))
        .find(|(_, linked)| *linked)
        .expect("a contents list with links");
    let before = docx(&h);
    select(&mut h, (at, 3), (at, 3));
    open(&mut h);
    assert_eq!((&shown(&mut h)["ready"], &shown(&mut h)["note"]), (&json!(false), &json!(FILLED_IN)));
    click_target(&mut h, "link:remove");
    address(&mut h, "example.com");
    enter(&mut h);
    assert!(shown(&mut h)["open"] == true && docx(&h) == before);
}

#[test]
fn a_column_of_text_is_not_linked() {
    let mut h = garden();
    run(&mut h, "select.column", json!({"anchor": {"block": 1, "off": 2}, "focus": {"block": 3, "off": 6}}));
    assert!(h.state().app.session.column_segments().is_some(), "{:?}", h.state().app.session.sel);
    open(&mut h);
    type_text(&mut h, "example.com");
    assert_eq!((&shown(&mut h)["ready"], &shown(&mut h)["note"]), (&json!(false), &json!(IN_COLUMNS)));
}

#[test]
fn the_places_are_the_top_the_headings_and_peoples_bookmarks() {
    let mut h = garden();
    select(&mut h, (6, 0), (6, 4));
    run(&mut h, "insert.bookmark", json!({"name": "Hours"}));
    // A link to a heading puts a hidden bookmark there.
    select(&mut h, (3, 0), (3, 4));
    run(&mut h, "insert.link", json!({"heading": 2}));
    select(&mut h, WORDS.0, WORDS.1);
    open(&mut h);
    assert_eq!(shown(&mut h)["places"], json!([TOP, "Plan", "Costs", "Tools", "Summer", "Hours"]));
    let indents: Vec<f32> = h.state().shell.link_window.open.as_ref().unwrap().places.iter().map(|p| p.1).collect();
    assert_eq!(indents, [0.0, 0.0, 0.0, space::L, 0.0, 0.0]);
    type_text(&mut h, "o");
    type_text(&mut h, "S");
    assert_eq!(shown(&mut h)["places"], json!(["Costs"]));
    choose(&mut h, "Costs");
    assert_eq!(shown(&mut h)["places"], json!(["Costs"]), "the list stays under the pointer");
    address(&mut h, "hours");
    choose(&mut h, "Hours");
    enter(&mut h);
    assert!(links(&h).contains(&(1, "shared garden".into(), "#Hours".into())), "{:?}", links(&h));
    // And it is found again.
    select(&mut h, (1, 6), (1, 6));
    open(&mut h);
    let w = shown(&mut h);
    assert_eq!((&w["place"]["name"], &w["address"], &w["ready"]), (&json!("Hours"), &json!("Hours"), &json!(true)));
}

#[test]
fn a_chosen_place_is_never_a_typed_name() {
    let mut h = garden();
    open(&mut h);
    type_text(&mut h, "Costs");
    let w = shown(&mut h);
    assert_eq!((&w["place"], &w["ready"]), (&Value::Null, &json!(false)));
    enter(&mut h);
    assert!(links(&h).is_empty());
    choose(&mut h, "Costs");
    let w = shown(&mut h);
    assert_eq!((&w["place"]["name"], &w["address"], &w["ready"]), (&json!("Costs"), &json!("Costs"), &json!(true)));
    // Typed further, it is words again, also when they end up the same.
    type_text(&mut h, "!");
    assert_eq!((&shown(&mut h)["place"], &shown(&mut h)["ready"]), (&Value::Null, &json!(false)));
    address(&mut h, "Costs");
    assert_eq!(shown(&mut h)["ready"], false);
    // A heading that looks like an address is chosen, not followed.
    choose(&mut h, "Costs");
    enter(&mut h);
    is_link(&h, 1, "shared garden", "Costs");
}

#[test]
fn addresses() {
    for (typed, goes) in [
        ("https://example.com/a b", None),
        ("http://nas/x", Some("http://nas/x")),
        ("mailto:ada@example.com", Some("mailto:ada@example.com")),
        ("ada@example.com", Some("mailto:ada@example.com")),
        ("  example.com  ", Some("https://example.com")),
        ("https://", None),
        ("javascript:alert(1)", None),
        ("shed", None),
        ("C:\\plans\\shed.docx", None),
    ] {
        let mut h = garden();
        open(&mut h);
        type_text(&mut h, typed);
        assert_eq!(shown(&mut h)["note"], if goes.is_some() { Value::Null } else { json!(NO_ADDRESS) }, "{typed}");
        enter(&mut h);
        match goes {
            Some(goes) => is_link(&h, 1, "shared garden", goes),
            None => assert!(links(&h).is_empty() && shown(&mut h)["open"] == true, "{typed}"),
        }
    }
}

#[test]
fn an_odd_address_stays_until_it_is_changed() {
    for odd in ["file:///plans/shed.docx", "#nowhere", "example.com"] {
        let mut h = linked(odd);
        select(&mut h, (1, 6), (1, 6));
        let before = docx(&h);
        open(&mut h);
        assert_eq!((&shown(&mut h)["address"], &shown(&mut h)["note"]), (&json!(odd), &Value::Null));
        click_target(&mut h, "link:save");
        assert!(shown(&mut h).is_null() && docx(&h) == before, "{odd}");
        // New words, the same address.
        open(&mut h);
        write(&mut h, "link:text", "shed");
        click_target(&mut h, "link:save");
        is_link(&h, 1, "shed", odd);
    }
}

#[test]
fn closing_changes_nothing_and_a_click_outside_does_not_close() {
    for way in ["link:cancel", "link:close", "Escape"] {
        let mut h = garden();
        let before = docx(&h);
        open(&mut h);
        type_text(&mut h, "example.com");
        for down in [true, false] {
            let pos = egui::pos2(12.0, 700.0);
            h.input_mut().events.extend([
                Event::PointerMoved(pos),
                Event::PointerButton { pos, button: PointerButton::Primary, pressed: down, modifiers: Modifiers::NONE },
            ]);
            steps(&mut h, 2);
        }
        type_text(&mut h, "/a");
        assert_eq!(shown(&mut h)["address"], "example.com/a", "still open, still typing");
        if way == "Escape" {
            keys(&mut h, Modifiers::NONE, Key::Escape)
        } else {
            click_target(&mut h, way)
        }
        assert!(shown(&mut h).is_null() && docx(&h) == before, "{way}");
        steps(&mut h, 4);
        type_text(&mut h, "z");
        assert!(text(&mut h).contains("The z shed"), "{way}: the page has the keyboard and the selection");
    }
}

#[test]
fn a_double_click_makes_one_link_and_one_undo_step() {
    let mut h = garden();
    open(&mut h);
    write(&mut h, "link:text", "allotment");
    choose(&mut h, "Summer");
    let at = crate::shell::targets(&h.ctx)["link:save"].clone();
    let pos = egui::pos2(at[0].as_f64().unwrap() as f32, at[1].as_f64().unwrap() as f32);
    h.input_mut().events.push(Event::PointerMoved(pos));
    steps(&mut h, 1);
    let press = |pressed| Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
    h.input_mut().events.extend([press(true), press(false), press(true), press(false)]);
    steps(&mut h, 4);
    is_link(&h, 1, "allotment", "Summer");
    undo(&mut h);
    assert_eq!((links(&h).len(), text(&mut h), bold(&h)), (0, plain(), "garden".into()));
}

/// Puts `new` into the document while the window is open, as another person's or an agent's change.
fn put_in(h: &mut H, at: (u64, u64), new: &str) {
    let sel = h.state().app.session.sel.clone();
    let app = &mut h.state_mut().app;
    let pos = json!({"block": at.0, "off": at.1});
    app.session.run("select.range", &json!({"anchor": pos, "focus": pos})).unwrap();
    for (i, line) in new.split('\n').enumerate() {
        if i > 0 {
            app.session.run("text.newParagraph", &json!({})).unwrap();
        }
        app.session.run("text.insert", &json!({"text": line})).unwrap();
    }
    app.session.sel = sel;
    steps(h, 2);
}

fn take_out(h: &mut H, a: (u64, u64), b: (u64, u64)) {
    let app = &mut h.state_mut().app;
    app.session.run("select.range", &json!({"anchor": {"block": a.0, "off": a.1}, "focus": {"block": b.0, "off": b.1}})).unwrap();
    app.session.run("text.delete", &json!({})).unwrap();
    steps(h, 2);
}

#[test]
fn text_put_in_before_the_words_does_not_move_the_link() {
    for (at, new, para) in [((1, 0), "Today: ", 1), ((0, 0), "New\n", 2), ((1, 4), "big ", 1), ((1, 17), "s", 1), ((1, 4), "sh", 1)] {
        let mut h = garden();
        open(&mut h);
        type_text(&mut h, "example.com");
        put_in(&mut h, at, new);
        assert_eq!((&shown(&mut h)["ready"], &shown(&mut h)["address"]), (&json!(true), &json!("example.com")), "{new}");
        enter(&mut h);
        is_link(&h, para, "shared garden", "https://example.com");
    }
}

#[test]
fn words_that_changed_are_not_linked() {
    for changed in [
        |h: &mut H| put_in(h, (1, 8), "x"),
        |h: &mut H| take_out(h, (1, 2), (1, 9)),
        |h: &mut H| take_out(h, (1, 0), (2, 0)),
        // The same words right beside them: which ones were meant?
        |h: &mut H| put_in(h, (1, 4), "shared garden"),
        // Somebody else linked them.
        |h: &mut H| {
            select(h, (1, 4), (1, 9));
            run(h, "insert.link", json!({"url": "https://example.net"}));
        },
    ] {
        let mut h = garden();
        open(&mut h);
        type_text(&mut h, "example.com");
        changed(&mut h);
        let (now, w) = (docx(&h), shown(&mut h));
        assert_eq!((&w["ready"], &w["note"], &w["address"]), (&json!(false), &json!(TEXT_CHANGED), &json!("example.com")));
        enter(&mut h);
        click_target(&mut h, "link:save");
        assert!(shown(&mut h)["open"] == true && docx(&h) == now);
    }
}

#[test]
fn a_change_in_the_frame_of_enter_counts() {
    let mut h = garden();
    open(&mut h);
    choose(&mut h, "Costs");
    let app = &mut h.state_mut().app;
    app.session.run("select.range", &json!({"anchor": {"block": 0, "off": 0}, "focus": {"block": 0, "off": 0}})).unwrap();
    app.session.run("text.insert", &json!({"text": "Our"})).unwrap();
    app.session.run("text.newParagraph", &json!({})).unwrap();
    enter(&mut h);
    is_link(&h, 2, "shared garden", "Costs");
}

#[test]
fn a_chosen_heading_is_followed_or_let_go() {
    // Moved: a heading above, and one with the same words elsewhere.
    for new in [((0, 0), "New\n"), ((2, 0), "Early\n"), ((4, 0), "Costs\n")] {
        let mut h = garden();
        open(&mut h);
        choose(&mut h, "Costs");
        put_in(&mut h, new.0, new.1);
        let doc = &h.state().app.session.doc;
        let at = doc.para_paths(StoryRef::Body).iter().position(|p| doc.para(StoryRef::Body, p).unwrap().text == "Costs").unwrap();
        enter(&mut h);
        assert_eq!(links(&h).len(), 1, "{new:?}");
        let doc = &h.state().app.session.doc;
        let (_, mark) = doc.bookmarks().into_iter().find(|(n, _)| n.starts_with("_Toc")).unwrap();
        assert_eq!(mark.path, Path::top(at), "{new:?}: the one that was chosen");
    }
    // Renamed, gone, no heading any more, or a twin right before it.
    for lost in [
        |h: &mut H| put_in(h, (2, 5), " 2026"),
        |h: &mut H| take_out(h, (2, 0), (3, 0)),
        |h: &mut H| {
            select(h, (2, 0), (2, 0));
            run(h, "para.style", json!({"style": "Normal"}));
        },
        |h: &mut H| put_in(h, (2, 0), "Costs\n"),
    ] {
        let mut h = garden();
        open(&mut h);
        choose(&mut h, "Costs");
        lost(&mut h);
        let w = shown(&mut h);
        assert_eq!((&w["ready"], &w["place"], &w["note"]), (&json!(false), &Value::Null, &json!(HEADING_CHANGED)));
        enter(&mut h);
        assert!(links(&h).is_empty() && shown(&mut h)["open"] == true);
        choose(&mut h, "Summer");
        enter(&mut h);
        assert_eq!(links(&h)[0].2, "Summer");
    }
}

#[test]
fn a_bookmark_that_is_gone_is_let_go() {
    let mut h = garden();
    select(&mut h, (6, 0), (6, 4));
    run(&mut h, "insert.bookmark", json!({"name": "Hours"}));
    select(&mut h, WORDS.0, WORDS.1);
    open(&mut h);
    choose(&mut h, "Hours");
    run(&mut h, "insert.deleteBookmark", json!({"name": "Hours"}));
    assert_eq!((&shown(&mut h)["ready"], &shown(&mut h)["note"]), (&json!(false), &json!(BOOKMARK_GONE)));
}

#[test]
fn another_document_or_no_right_to_edit_closes_it() {
    for away in [
        |h: &mut H| h.state_mut().app.session.set_document(Document::from_text("Another")),
        |h: &mut H| h.state_mut().app.session.view.viewing = true,
        |h: &mut H| h.state_mut().app.session.view.commenting = true,
        |h: &mut H| h.state_mut().shell.history.open = true,
    ] {
        let mut h = garden();
        open(&mut h);
        type_text(&mut h, "example.com");
        away(&mut h);
        let before = text(&mut h);
        // Typed for the window that is just going: not for the page behind it.
        h.input_mut().events.push(Event::Text("x".into()));
        enter(&mut h);
        steps(&mut h, 3);
        assert!(shown(&mut h).is_null() && links(&h).is_empty());
        assert_eq!(text(&mut h), before, "nothing typed into the document");
    }
}

#[test]
fn a_heading_that_is_gone_leaves_the_whole_list() {
    let mut h = garden();
    open(&mut h);
    type_text(&mut h, "Cos");
    choose(&mut h, "Costs");
    put_in(&mut h, (2, 5), " 2026");
    assert_eq!((&shown(&mut h)["address"], &shown(&mut h)["note"]), (&json!(""), &json!(HEADING_CHANGED)));
    assert_eq!(shown(&mut h)["places"], json!([TOP, "Plan", "Costs 2026", "Tools", "Summer"]));
}

#[test]
fn the_name_of_the_list_stands_only_above_a_list() {
    let mut h = garden();
    let name = |h: &mut H| h.query_by_label("In this document").is_some();
    open(&mut h);
    let save = |h: &H| crate::shell::targets(&h.ctx)["link:save"].clone();
    let at = save(&h);
    assert!(name(&mut h));
    type_text(&mut h, "example.com");
    assert!(!name(&mut h), "nothing fits");
    assert_eq!(save(&h), at, "the buttons stand still");
    address(&mut h, "cos");
    assert!(name(&mut h));
}

#[test]
fn a_word_file_has_the_address_the_place_and_the_words() {
    let mut h = garden();
    open(&mut h);
    type_text(&mut h, "example.com/a?b=1&c=2");
    enter(&mut h);
    select(&mut h, (3, 0), (3, 4));
    open(&mut h);
    choose(&mut h, "Summer");
    enter(&mut h);
    select(&mut h, (6, 0), (6, 4));
    open(&mut h);
    choose(&mut h, TOP);
    enter(&mut h);
    let want = links(&h);
    assert_eq!(want.iter().map(|l| l.2.as_str()).collect::<Vec<_>>(), ["https://example.com/a?b=1&c=2", "Summer", TOP_ADDRESS]);
    let again = io::open_bytes("a.docx", &docx(&h)).unwrap();
    assert_eq!(links_of(&again), want);
}

#[test]
fn every_way_in_opens_ours() {
    let ways: [fn(&mut H); 5] = [
        |h| keys(h, Modifiers::COMMAND, Key::K),
        |h| {
            click(h, "Insert");
            h.get(By::new().predicate(|n| n.label().is_some_and(|l| l == "Link" || l.starts_with("Link Ctrl") || l.starts_with("Link ⌘")))).click();
        },
        |h| {
            h.state_mut().app.canvas.context_menu_from_keys = true;
            steps(h, 3);
            h.get(By::new().predicate(|n| n.label().is_some_and(|l| l.trim().starts_with("Link…")))).click();
        },
        |h| drop(h.state_mut().app.run("insert.link", json!({}))),
        |h| drop(h.state_mut().app.run("ui.dialog", json!({"name": "link"}))),
    ];
    for (i, way) in ways.iter().enumerate() {
        let mut h = garden();
        way(&mut h);
        steps(&mut h, 4);
        assert!(shown(&mut h)["open"] == true && h.state().app.dialog.is_none(), "way {i}");
        assert_eq!(shown(&mut h)["text"], "shared garden", "way {i}");
    }
    for commenting in [false, true] {
        let mut h = garden();
        let view = &mut h.state_mut().app.session.view;
        (view.viewing, view.commenting) = (!commenting, commenting);
        steps(&mut h, 2);
        for way in [0, 3, 4] {
            ways[way](&mut h);
            steps(&mut h, 4);
            assert!(shown(&mut h).is_null() && h.state().app.dialog.is_none(), "way {way}");
        }
    }
}

#[test]
fn typing_around_the_window_loses_no_letter() {
    let key = |key, modifiers| Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers };
    let mut h = garden();
    h.input_mut().events.extend([key(Key::K, Modifiers::COMMAND), Event::Text("exam".into())]);
    steps(&mut h, 1);
    h.input_mut().events.push(Event::Text("ple".into()));
    steps(&mut h, 1);
    h.input_mut().events.push(Event::Text(".com".into()));
    steps(&mut h, 5);
    assert_eq!((&shown(&mut h)["address"], text(&mut h)), (&json!("example.com"), plain()));
    h.input_mut().events.extend([Event::Text("/a".into()), key(Key::Escape, Modifiers::NONE), Event::Text("n".into())]);
    steps(&mut h, 1);
    h.input_mut().events.push(Event::Text("ow".into()));
    steps(&mut h, 6);
    assert!(shown(&mut h).is_null());
    assert!(text(&mut h).contains("The now shed"), "{}", body_text(&mut h));

    // Everything in one frame: Enter from before the window could be seen puts nothing in, and what follows it
    // stays out of the document.
    let mut h = garden();
    h.input_mut().events.extend([
        key(Key::K, Modifiers::COMMAND),
        Event::Text("example.com".into()),
        key(Key::Enter, Modifiers::NONE),
        Event::Text("/z".into()),
    ]);
    steps(&mut h, 10);
    assert_eq!((&shown(&mut h)["address"], links(&h).len(), text(&mut h)), (&json!("example.com/z"), 0, plain()));

    // A viewer's typing after Ctrl+K isn't kept for later.
    let mut h = garden();
    h.state_mut().app.session.view.viewing = true;
    h.input_mut().events.extend([key(Key::K, Modifiers::COMMAND), Event::Text("x".into())]);
    steps(&mut h, 5);
    assert_eq!(text(&mut h), plain());
}

/// A slow frame: the Text box is clicked, a letter typed and Insert clicked, all at once.
#[test]
fn a_letter_between_two_clicks_goes_into_the_box_that_was_clicked() {
    let mut h = garden();
    open(&mut h);
    type_text(&mut h, "example.com");
    let click = |name: &str| {
        let at = crate::shell::targets(&h.ctx)[name].clone();
        let pos = egui::pos2(at[0].as_f64().unwrap() as f32, at[1].as_f64().unwrap() as f32);
        let button = |pressed| Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
        [Event::PointerMoved(pos), button(true), button(false)]
    };
    let events = [&click("link:text")[..], &[Event::Text("Z".into())], &click("link:save")].concat();
    h.input_mut().events.extend(events);
    steps(&mut h, 9);
    let found = links(&h);
    assert_eq!((found.len(), found[0].2.as_str(), found[0].1.replace('Z', "")), (1, "https://example.com", "shared garden".into()), "{found:?}");
    assert_eq!((found[0].1.matches('Z').count(), body_text(&mut h).matches('Z').count()), (1, 1), "{found:?}");
}

#[test]
fn a_low_window_keeps_everything_in_view() {
    let mut h = garden();
    h.set_size(egui::vec2(1200.0, 600.0));
    steps(&mut h, 3);
    open(&mut h);
    let all = crate::shell::targets(&h.ctx);
    for name in ["link:text", "link:address", "link:save", "link:cancel", "link:close"] {
        let y = all[name][1].as_f64().unwrap();
        assert!((0.0..590.0).contains(&y), "{name} {y}");
    }
    let rows: Vec<&String> = all.as_object().unwrap().keys().filter(|k| k.starts_with("link:place:")).collect();
    assert!(rows.len() >= 5, "{rows:?}");
}

#[test]
fn where_a_piece_of_text_went() {
    let t = |all: &str| Text { story: StoryRef::Body, all: all.into(), starts: vec![(Path::top(0), 0)] };
    let old = t("one two three");
    let went = |new: &str, r: Range<usize>| old.moved(&t(new), &r).map(|r| new[r].to_string());
    assert_eq!(went("one two three", 4..7).as_deref(), Some("two"));
    assert_eq!(went("zero one two three", 4..7).as_deref(), Some("two"));
    assert_eq!(went("one two", 4..7).as_deref(), Some("two"));
    assert_eq!(went("one 2 three", 4..7), None);
    assert_eq!(went("one two two three", 4..7), None, "either of them");
    assert_eq!(went("", 4..7), None);
    assert_eq!(old.moved(&t("one two three"), &(4..4)), Some(4..4), "a caret");
}

#[path = "link_window_suggest_tests.rs"]
mod suggesting;
