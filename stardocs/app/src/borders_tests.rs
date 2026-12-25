//! Card 624: what Borders and shading changes, and what it leaves alone. No window here: the
//! commands and the functions the preview uses too.
//!
//! `testdata/word-borders.docx` is written by hand with the markup Word writes (four different
//! sides, a box round words, a style with a frame, lines between paragraphs, thin-and-thick lines).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, reason = "tests")]

use serde_json::{Value, json};
use wordcraft_doc::para::Paragraph;
use wordcraft_doc::props::{Border, BorderStyle, Borders, Highlight, ParaProps, Rgb};
use wordcraft_doc::{Document, Path, StoryRef};
use wordcraft_engine::{Session, io};

use crate::borders::{self, APPLY, APPLY_PAGE, Kind, Paint, Patch, Seen};

const BODY: StoryRef = StoryRef::Body;
const RED: Rgb = Rgb(255, 0, 0);
const YELLOW: Rgb = Rgb(255, 255, 0);

fn session(text: &str) -> Session {
    let mut s = Session::new(Document::from_text(text));
    borders::install(&mut s);
    s
}

fn word_file() -> Session {
    let mut s = Session::new(io::open_bytes("word-borders.docx", include_bytes!("testdata/word-borders.docx")).unwrap());
    borders::install(&mut s);
    s
}

/// The document as it comes back from a saved Word file.
fn reopened(s: &Session) -> Document {
    io::open_bytes("a.docx", &io::save_bytes("a.docx", &s.doc).unwrap()).unwrap()
}

fn select(s: &mut Session, a: (u64, u64), b: (u64, u64)) {
    s.run("select.range", &json!({ "anchor": { "block": a.0, "off": a.1 }, "focus": { "block": b.0, "off": b.1 } })).unwrap();
}

fn para(doc: &Document, i: u32) -> &Paragraph {
    doc.para(BODY, &Path::top(i)).unwrap()
}

fn paras(doc: &Document) -> Vec<Paragraph> {
    doc.para_paths(BODY).iter().filter_map(|p| doc.para(BODY, p).cloned()).collect()
}

fn apply(s: &mut Session, patch: &Patch) {
    s.run(APPLY, &json!({ "patch": patch })).unwrap();
}

fn to(s: &mut Session, kind: Kind, patch: &Patch) {
    s.run(APPLY, &json!({ "target": kind, "patch": patch })).unwrap();
}

fn a_box() -> Patch {
    Patch { all: Some(true), ..Patch::default() }
}

fn none() -> Patch {
    Patch { all: Some(false), ..Patch::default() }
}

fn background(c: Rgb) -> Patch {
    Patch { background: Some(Paint::Is(c)), ..Patch::default() }
}

fn shown(doc: &Document, i: u32) -> Option<Borders> {
    doc.styles.resolve_para(&para(doc, i).props).borders.filter(Borders::any_visible)
}

/// Every box round text of a paragraph.
fn char_borders(doc: &Document, i: u32) -> usize {
    let p = para(doc, i);
    p.run_ranges().filter(|(_, c)| doc.styles.resolve_char(p.props.style.as_deref(), c).border.is_some()).count()
}

fn kinds(s: &Session) -> (Vec<Kind>, usize) {
    let t = borders::targets(s);
    (t.list.iter().map(|t| t.kind).collect(), t.first)
}

// ----- One place, one border -----

/// James's own case: the same words boxed through a word selection, the whole paragraph and a cursor.
#[test]
fn the_same_text_boxed_three_ways_has_one_border() {
    let mut s = session("Take this home\nNext");
    s.run("select.range", &json!({"anchor": {"block": 0, "off": 0}, "focus": {"block": 0, "off": 14}})).unwrap();
    s.run("format.border", &json!({})).unwrap();
    assert_eq!(char_borders(&s.doc, 0), 1, "an old document: the box is on the words");
    apply(&mut s, &a_box());
    select(&mut s, (0, 3), (0, 3));
    apply(&mut s, &a_box());
    assert_eq!(char_borders(&s.doc, 0), 0);
    assert!(shown(&s.doc, 0).is_some_and(|b| b.top == b.bottom.map(|x| Border { space: b.top.unwrap().space, ..x })));
    apply(&mut s, &none());
    assert_eq!((shown(&s.doc, 0), char_borders(&s.doc, 0)), (None, 0), "None leaves no box at all");
}

#[test]
fn a_new_background_replaces_the_highlight_behind_all_the_words() {
    let mut s = session("Take this home");
    select(&mut s, (0, 0), (0, 14));
    s.run("format.highlight", &json!({ "color": "yellow" })).unwrap();
    select(&mut s, (0, 2), (0, 2));
    let t = borders::targets(&s);
    let st = borders::state(&s.doc.styles, &borders::paragraphs(&s.doc, &t.list[0]), None);
    assert_eq!(st.background, Seen::One(Some(YELLOW)), "it is shown as the paragraph's");
    apply(&mut s, &background(RED));
    let p = para(&s.doc, 0);
    assert_eq!(p.props.shading, Some(RED));
    assert!(p.run_ranges().all(|(_, c)| c.highlight.is_none() && c.shading.is_none()));
}

#[test]
fn a_box_on_paragraphs_with_different_distances_is_one_box() {
    let mut s = session("One\nTwo\nThree\nOutside");
    for (i, space) in [(0, 1.0), (1, 9.0), (2, 4.0)] {
        let b = Border { space, ..Border::single(1.0) };
        s.doc.para_mut(BODY, &Path::top(i)).unwrap().props.borders = Some(Borders::box_(b));
    }
    select(&mut s, (0, 0), (2, 5));
    apply(&mut s, &a_box());
    let all = paras(&s.doc);
    assert!(borders::joined(&s.doc.styles, &all[0], &all[1]) && borders::joined(&s.doc.styles, &all[1], &all[2]));
    assert_eq!(all[3].props.borders, None);
}

#[test]
fn a_first_box_has_words_distances() {
    let mut s = session("One");
    apply(&mut s, &a_box());
    let b = shown(&s.doc, 0).unwrap();
    assert_eq!([b.top, b.bottom, b.left, b.right].map(|x| x.unwrap().space), [1.0, 1.0, 4.0, 4.0]);
    assert_eq!(b.top.unwrap().width, 1.0);
    assert_eq!(b.between, None);
}

// ----- What a change goes to -----

#[test]
fn a_cursor_in_a_box_of_three_means_all_three() {
    let mut s = session("One\nTwo\nThree\nOutside");
    select(&mut s, (0, 0), (2, 5));
    apply(&mut s, &a_box());
    select(&mut s, (1, 1), (1, 1));
    assert_eq!(kinds(&s), (vec![Kind::Group, Kind::One], 0));
    assert_eq!(borders::targets(&s).list[0].label, "All 3 paragraphs");
    select(&mut s, (0, 0), (1, 3));
    assert_eq!(kinds(&s), (vec![Kind::Group, Kind::Paras], 1), "a selection means what is selected");
    select(&mut s, (1, 1), (1, 1));
    apply(&mut s, &none());
    assert!((0..3).all(|i| shown(&s.doc, i).is_none()));
}

#[test]
fn a_cursor_in_a_words_box_shows_it_and_none_takes_it_off() {
    let mut s = word_file();
    select(&mut s, (1, 12), (1, 12));
    assert_eq!(kinds(&s), (vec![Kind::Boxed, Kind::One], 0));
    let t = borders::targets(&s);
    let st = borders::state(&s.doc.styles, &borders::paragraphs(&s.doc, &t.list[0]), t.list[0].words.as_ref());
    assert!(st.all_on());
    apply(&mut s, &none());
    assert_eq!((char_borders(&s.doc, 1), shown(&s.doc, 1)), (0, None));
}

#[test]
fn two_words_in_a_bordered_paragraph_change_alone() {
    let mut s = session("Take these two words home");
    apply(&mut s, &a_box());
    let before = para(&s.doc, 0).props.clone();
    select(&mut s, (0, 5), (0, 14));
    assert_eq!(kinds(&s), (vec![Kind::Words, Kind::One], 0));
    apply(&mut s, &background(YELLOW));
    let p = para(&s.doc, 0);
    assert_eq!(p.props, before);
    let marked: Vec<_> = p.run_ranges().filter(|(_, c)| c.shading == Some(YELLOW)).map(|(r, _)| r).collect();
    assert_eq!(marked, vec![5..14]);
}

#[test]
fn part_of_a_words_box_changes_the_whole_box_but_only_the_chosen_background() {
    let mut s = word_file();
    select(&mut s, (1, 10), (1, 13));
    apply(&mut s, &Patch { width: Some(3.0), background: Some(Paint::Is(RED)), ..Patch::default() });
    let p = para(&s.doc, 1);
    let of = |f: &dyn Fn(&wordcraft_doc::CharProps) -> bool| {
        p.run_ranges().filter(|(_, c)| f(c)).fold((usize::MAX, 0), |a, (r, _)| (a.0.min(r.start), a.1.max(r.end)))
    };
    assert_eq!(of(&|c| c.border.is_some_and(|b| b.width == 3.0)), (8, 20), "one box, not three");
    assert_eq!(of(&|c| c.shading == Some(RED)), (10, 13));
}

#[test]
fn a_selected_text_box_changes_and_its_paragraph_does_not() {
    let mut s = session("The paragraph it hangs in");
    let id = s.run("insert.textBox", &json!({ "text": "Inside" })).unwrap()["story"].as_u64().unwrap() as u32;
    let anchor = s.doc.text_box_anchor(id).unwrap();
    let mut end = anchor.clone();
    end.off += wordcraft_doc::para::OBJ.len_utf8();
    s.sel = wordcraft_engine::Selection { anchor, focus: end };
    let before = para(&s.doc, 0).clone();
    apply(&mut s, &a_box());
    assert_eq!(para(&s.doc, 0), &before);
    let inside = s.doc.para(StoryRef::Part(id), &Path::top(0)).unwrap();
    assert!(inside.props.borders.is_some_and(|b| b.any_visible()));
}

#[test]
fn cells_change_and_the_rest_of_the_table_does_not() {
    let mut s = session("Before");
    s.run("insert.table", &json!({ "rows": 2, "cols": 2 })).unwrap();
    s.run("table.selectRow", &json!({})).unwrap();
    apply(&mut s, &background(RED));
    let all = s.doc.para_paths(BODY);
    let red = all.iter().filter(|p| s.doc.para(BODY, p).unwrap().props.shading == Some(RED)).count();
    assert_eq!(red, 2);
}

// ----- What isn't touched stays -----

#[test]
fn four_different_sides_survive_a_change_of_background() {
    let mut s = word_file();
    let before = para(&s.doc, 0).clone();
    apply(&mut s, &background(RED));
    let mut want = before.clone();
    want.props.shading = Some(RED);
    assert_eq!(para(&s.doc, 0).props, want.props);
    assert_eq!(para(&reopened(&s), 0).props.borders, before.props.borders);
}

#[test]
fn a_new_colour_changes_the_colour_and_nothing_else() {
    let mut s = word_file();
    let before = para(&s.doc, 0).props.borders.unwrap();
    apply(&mut s, &Patch { color: Some(Paint::Is(RED)), ..Patch::default() });
    let after = para(&reopened(&s), 0).props.borders.unwrap();
    for (a, b) in [(before.top, after.top), (before.bottom, after.bottom), (before.left, after.left), (before.right, after.right)] {
        assert_eq!(Some(Border { color: Some(RED), ..a.unwrap() }), b);
    }
}

/// Opened, one thing changed, saved: everything else is as in the file saved without a change.
#[test]
fn a_word_file_differs_only_where_it_was_changed() {
    let plain = paras(&reopened(&word_file()));
    let page = word_file().doc.sections()[0].1.page_borders;
    assert!(page.is_some());
    for (at, patch) in
        [(0, background(RED)), (3, Patch { width: Some(3.0), ..Patch::default() }), (5, Patch { color: Some(Paint::Is(RED)), ..Patch::default() })]
    {
        let mut s = word_file();
        select(&mut s, (at, 1), (at, 1));
        to(&mut s, Kind::One, &patch);
        let after = reopened(&s);
        for (i, (a, b)) in plain.iter().zip(paras(&after)).enumerate() {
            assert_eq!(*a == b, i as u64 != at, "paragraph {i} after a change in {at}");
        }
        assert_eq!(after.sections()[0].1.page_borders, page);
    }
}

#[test]
fn an_empty_change_leaves_the_file_and_undo_alone() {
    let mut s = word_file();
    select(&mut s, (0, 0), (6, 3));
    let before = s.doc.clone();
    apply(&mut s, &Patch::default());
    assert_eq!(paras(&s.doc), paras(&before));
    assert!(!s.undo(), "no undo step");
}

#[test]
fn lines_between_paragraphs_stay_until_none() {
    let mut s = word_file();
    select(&mut s, (3, 1), (3, 1));
    assert_eq!(borders::targets(&s).list[0].kind, Kind::Group);
    apply(&mut s, &Patch { color: Some(Paint::Is(RED)), ..Patch::default() });
    assert!(shown(&s.doc, 4).unwrap().between.is_some_and(|b| b.color != Some(RED)));
    apply(&mut s, &none());
    assert_eq!((para(&s.doc, 3).props.borders, para(&s.doc, 4).props.borders), (None, None));
}

#[test]
fn a_box_round_words_goes_only_when_asked() {
    let mut s = word_file();
    select(&mut s, (1, 1), (1, 1));
    apply(&mut s, &a_box());
    assert_eq!(char_borders(&s.doc, 1), 1);
    apply(&mut s, &Patch { word_boxes: true, ..a_box() });
    assert_eq!(char_borders(&s.doc, 1), 0);
    assert!(shown(&s.doc, 1).is_some());
}

#[test]
fn remove_all_leaves_the_highlight_of_some_words() {
    let mut s = word_file();
    select(&mut s, (0, 0), (6, 3));
    apply(&mut s, &Patch::remove_all());
    let after = reopened(&s);
    for i in 0..7 {
        assert_eq!((shown(&after, i), char_borders(&after, i), borders::para_fill(&after.styles, para(&after, i))), (None, 0, None), "paragraph {i}");
    }
    assert!(para(&after, 6).run_ranges().any(|(_, c)| c.highlight.is_some_and(|h| h != Highlight::None)));
}

// ----- Styles -----

#[test]
fn a_styles_border_taken_off_stays_off() {
    let mut s = word_file();
    select(&mut s, (2, 1), (2, 1));
    assert!(shown(&s.doc, 2).is_some());
    apply(&mut s, &none());
    assert_eq!(shown(&s.doc, 2), None);
    assert_eq!(shown(&reopened(&s), 2), None, "after save and open");
    assert!(s.undo());
    assert!(shown(&s.doc, 2).is_some(), "one Undo");
}

#[test]
fn one_side_of_a_styles_border_off_keeps_the_others() {
    let mut s = word_file();
    select(&mut s, (2, 1), (2, 1));
    apply(&mut s, &Patch { sides: [Some(false), None, None, None], ..Patch::default() });
    let b = shown(&reopened(&s), 2).unwrap();
    assert!(!b.top.is_some_and(|b| b.is_visible()));
    assert!([b.bottom, b.left, b.right].iter().all(|b| b.is_some_and(|b| b.is_visible())));
}

#[test]
fn a_styles_background_taken_off_reads_as_none() {
    let mut s = word_file();
    select(&mut s, (2, 1), (2, 1));
    apply(&mut s, &Patch { background: Some(Paint::None), ..Patch::default() });
    let after = reopened(&s);
    assert_eq!(borders::para_fill(&after.styles, para(&after, 2)), None);
    assert_eq!(after.styles.resolve_para(&para(&after, 2).props).shading, Some(Rgb(255, 255, 255)));
}

// ----- One command -----

#[test]
fn each_change_is_one_undo_step() {
    let mut s = word_file();
    select(&mut s, (0, 0), (6, 3));
    let before = paras(&s.doc);
    apply(&mut s, &Patch { word_boxes: true, background: Some(Paint::Is(RED)), ..a_box() });
    assert_ne!(paras(&s.doc), before);
    assert!(s.undo());
    assert_eq!(paras(&s.doc), before);
    assert!(!s.undo());
}

#[test]
fn changed_text_is_not_changed_blindly() {
    let mut s = session("One\nTwo");
    let t = borders::targets(&s);
    let print = borders::fingerprint(&s.doc, &t.list[0]);
    s.doc.para_mut(BODY, &Path::top(1)).unwrap().props.shading = Some(RED);
    s.run(APPLY, &json!({ "patch": a_box(), "expect": print })).expect("a change elsewhere is no reason");
    let e = s.run(APPLY, &json!({ "patch": none(), "expect": print })).unwrap_err();
    assert!(e.to_string().contains("The text has changed"), "{e}");
    assert!(shown(&s.doc, 0).is_some());
}

#[test]
fn viewers_and_commenters_cannot() {
    for set in [|s: &mut Session| s.view.viewing = true, |s: &mut Session| s.view.commenting = true] {
        let mut s = word_file();
        let (text, page) = (paras(&s.doc), s.doc.sections()[0].1.page_borders);
        set(&mut s);
        assert!(s.run(APPLY, &json!({ "patch": Patch::remove_all() })).is_err());
        assert!(s.run(APPLY_PAGE, &json!({ "patch": none() })).is_err());
        assert_eq!((paras(&s.doc), s.doc.sections()[0].1.page_borders), (text, page));
    }
}

fn suggestions(s: &mut Session) -> usize {
    let v: Value = s.run("review.trackedSuggestions", &json!({})).unwrap();
    v.as_array().or_else(|| v["suggestions"].as_array()).unwrap_or_else(|| panic!("{v}")).len()
}

/// The words' box goes and the paragraph gets one: one suggestion, and rejecting it gives all back.
#[test]
fn a_suggested_change_is_one_suggestion() {
    let mut s = word_file();
    s.run("review.trackChanges", &json!({ "value": true })).unwrap();
    select(&mut s, (1, 1), (1, 1));
    let before = s.doc.clone();
    apply(&mut s, &Patch { word_boxes: true, ..a_box() });
    assert_eq!(suggestions(&mut s), 1);
    s.run("review.rejectAll", &json!({})).unwrap();
    assert_eq!((char_borders(&s.doc, 1), shown(&s.doc, 1)), (1, None));
    assert_eq!(s.doc.plain_text(BODY), before.plain_text(BODY));
}

#[test]
fn a_horizontal_line_keeps_the_box() {
    let mut s = session("Boxed\nPlain");
    apply(&mut s, &a_box());
    s.run("insert.horizontalLine", &json!({})).unwrap();
    let b = shown(&s.doc, 0).unwrap();
    assert_eq!([b.top, b.left, b.right, b.bottom].map(|x| x.unwrap().width), [1.0, 1.0, 1.0, 1.5]);
    select(&mut s, (1, 0), (1, 0));
    s.run("insert.horizontalLine", &json!({})).unwrap();
    assert_eq!(para(&s.doc, 1).props.borders, Some(Borders { bottom: Some(Border::single(1.5)), ..Borders::default() }));
}

// ----- The page's own rule -----

/// `joined` is a copy of the engine's rule: the page tells.
#[test]
fn the_page_joins_the_boxes_we_join() {
    let boxed = |space: f32| Some(Borders::box_(Border { space, ..Border::single(1.0) }));
    let props = |borders, indent: f32| ParaProps { borders, indent_left: Some(indent), ..ParaProps::default() };
    for (a, b) in [
        (props(boxed(4.0), 0.0), props(boxed(4.0), 0.0)),
        (props(boxed(4.0), 0.0), props(boxed(5.0), 0.0)),
        (props(boxed(4.0), 0.0), props(boxed(4.0), 36.0)),
        (props(None, 0.0), props(None, 0.0)),
    ] {
        let mut s = session("One\nTwo");
        for (i, p) in [&a, &b].into_iter().enumerate() {
            s.doc.para_mut(BODY, &Path::top(i as u32)).unwrap().props = p.clone();
        }
        let all = paras(&s.doc);
        let ours = borders::joined(&s.doc.styles, &all[0], &all[1]);
        let layout = s.layout();
        let across = layout.pages[0].items.iter().filter(|x| matches!(x, wordcraft_engine::layout::Placed::Rule { y0, y1, .. } if y0 == y1)).count();
        // One box has a line at its top and its bottom; two boxes have four.
        let want = if a.borders.is_none() {
            0
        } else if ours {
            2
        } else {
            4
        };
        assert_eq!(across, want, "{a:?} and {b:?}");
        assert_eq!(ours, a.borders.is_some() && a == b);
    }
}

// ----- Page border -----

/// Two sections, the second with its own header.
fn two_sections() -> (Session, StoryRef) {
    let mut s = session("First");
    s.run("caret.docEnd", &json!({})).unwrap();
    s.run("layout.break", &json!({ "kind": "nextPage" })).unwrap();
    s.run("text.insert", &json!({ "text": "Second" })).unwrap();
    assert_eq!(s.doc.sections().len(), 2);
    let id = s
        .doc
        .try_add_part(wordcraft_doc::PartKind::Header, vec![wordcraft_doc::para_block(Paragraph::with_text("Head", Default::default()))])
        .unwrap();
    let end = s.doc.sections()[1].0;
    s.doc.section_mut(end).headers.default = Some(id);
    (s, StoryRef::Part(id))
}

fn page_boxes(s: &Session) -> Vec<bool> {
    s.doc.sections().iter().map(|(_, p)| p.page_borders.is_some_and(|b| b.any_visible())).collect()
}

fn caret(s: &mut Session, story: StoryRef) {
    let at = s.doc.end_of(story);
    s.sel = wordcraft_engine::Selection::caret(at);
}

#[test]
fn a_page_border_from_a_header_or_a_text_box_goes_to_its_section() {
    let (mut s, header) = two_sections();
    caret(&mut s, header);
    s.run(APPLY_PAGE, &json!({ "patch": a_box() })).unwrap();
    assert_eq!(page_boxes(&s), [false, true], "from the header");

    let (mut s, _) = two_sections();
    caret(&mut s, BODY);
    s.run("insert.textBox", &json!({ "text": "Aside" })).unwrap();
    assert!(matches!(s.sel.focus.story, StoryRef::Part(_)));
    s.run(APPLY_PAGE, &json!({ "patch": a_box() })).unwrap();
    assert_eq!(page_boxes(&s), [false, true], "from the text box");
}

#[test]
fn a_page_border_changes_only_what_was_chosen() {
    let mut s = word_file();
    let before = s.doc.sections()[0].1.page_borders.unwrap();
    s.run(APPLY_PAGE, &json!({ "whole": true, "patch": Patch { width: Some(3.0), ..Patch::default() } })).unwrap();
    let after = s.doc.sections()[0].1.page_borders.unwrap();
    assert_eq!(after.top, Some(Border { width: 3.0, ..before.top.unwrap() }));
    assert_eq!(after.top.unwrap().style, BorderStyle::Double);
    assert!(s.undo());
    s.run(APPLY_PAGE, &json!({ "whole": true, "patch": none() })).unwrap();
    assert_eq!(s.doc.sections()[0].1.page_borders, None);
}
