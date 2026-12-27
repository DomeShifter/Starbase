//! Card 568: what counts as different from a heading's style, and what Make it match may and must not touch.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing, reason = "tests")]

use egui::{Event, Key, Modifiers};
use egui_kittest::Harness;
use egui_kittest::kittest::{By, Queryable};
use serde_json::{Value, json};
use wordcraft_doc::props::{LineSpacing, PropChange, Underline};
use wordcraft_doc::{Align, Block, CharProps, Document, ParaProps, Paragraph, Path, Rgb, StoryRef, TextColor};

use crate::shell_tests::{Win, body_text, entry, is_greyed, keys, menu, run, steps, type_text, window};
use crate::style_match::{count_all, make_match, style_called};
use crate::styles_panel::{SUGGESTING, reasons, saved_words};

type H = Harness<'static, Win>;

const RED: TextColor = TextColor::Rgb(Rgb(0xFF, 0, 0));

fn blank() -> Document {
    let mut doc = wordcraft_engine::blank_document(&Default::default());
    crate::shell::docs_defaults(&mut doc);
    doc
}

fn heading(style: &str, text: &str) -> Paragraph {
    let mut p = Paragraph::new();
    p.props.style = Some(style.into());
    p.insert_text(0, text, &CharProps::default()).unwrap();
    p
}

fn with(paras: Vec<Paragraph>) -> Document {
    let mut doc = blank();
    *doc.story_mut(StoryRef::Body).unwrap() = paras.into_iter().map(|p| std::sync::Arc::new(Block::Para(p))).collect();
    doc
}

fn first(doc: &Document) -> &Paragraph {
    doc.para(StoryRef::Body, &Path(vec![0])).unwrap()
}

fn words(doc: &Document) -> Vec<String> {
    count_all(doc).rows.iter().map(|r| reasons(&r.reasons, &|pt| format!("{pt} pt"))).collect()
}

fn all(p: &mut Paragraph, f: &dyn Fn(&mut CharProps)) {
    p.format(0, p.len(), f).unwrap();
}

/// "Getting started" is 15 long: a few letters, and most of them.
fn part(p: &mut Paragraph, to: usize, f: &dyn Fn(&mut CharProps)) {
    p.format(0, to, f).unwrap();
}

type Change = fn(&mut Paragraph);

/// What is done to a Heading 1 "Getting started", and what the panel says ("" = nothing).
const KINDS: &[(&str, Change)] = &[
    ("", |_| {}),
    ("Size 31", |p| all(p, &|c| c.size = Some(31.0))),
    ("Mixed sizes: 16 and 31", |p| {
        all(p, &|c| c.size = Some(16.0));
        part(p, 1, &|c| c.size = Some(31.0));
    }),
    ("Font Courier New", |p| all(p, &|c| c.font = Some("Courier New".into()))),
    ("Mixed fonts: Courier New and Georgia", |p| {
        all(p, &|c| c.font = Some("Georgia".into()));
        part(p, 1, &|c| c.font = Some("Courier New".into()));
    }),
    ("Red", |p| all(p, &|c| c.color = Some(RED))),
    ("Italic", |p| all(p, &|c| c.italic = Some(true))),
    ("Partly italic", |p| part(p, 12, &|c| c.italic = Some(true))),
    // One word is somebody's emphasis.
    ("", |p| part(p, 4, &|c| c.italic = Some(true))),
    ("", |p| part(p, 4, &|c| c.color = Some(RED))),
    ("Underlined", |p| all(p, &|c| c.underline = Some(Underline::Single))),
    ("Struck through", |p| all(p, &|c| c.strike = Some(true))),
    ("In capitals", |p| all(p, &|c| c.caps = Some(true))),
    ("Highlighted", |p| all(p, &|c| c.shading = Some(Rgb(0xFF, 0xFF, 0)))),
    ("Centred", |p| p.props.align = Some(Align::Center)),
    ("Space before 41 pt", |p| p.props.space_before = Some(41.0)),
    ("Space after 41 pt", |p| p.props.space_after = Some(41.0)),
    ("1.7 line spacing", |p| p.props.line_spacing = Some(LineSpacing::Multiple(1.7))),
    ("Indented 36 pt", |p| p.props.indent_left = Some(36.0)),
    ("Hanging indent 18 pt", |p| p.props.indent_first = Some(-18.0)),
    ("On a background", |p| p.props.shading = Some(Rgb(0xFF, 0xFF, 0))),
    ("Size 31, red, centred", |p| {
        all(p, &|c| (c.size, c.color) = (Some(31.0), Some(RED)));
        p.props.align = Some(Align::Center);
    }),
    // A link looks like one.
    ("", |p| {
        all(p, &|c| {
            c.link = Some("https://example.org/".into());
            c.underline = Some(Underline::Single);
            c.color = Some(TextColor::Rgb(Rgb(0, 0, 0xFF)));
        })
    }),
    // What is about to be deleted, and what can't be seen, isn't judged.
    ("", |p| part(p, 7, &|c| (c.del, c.size) = (Some(0), Some(31.0)))),
    ("", |p| part(p, 7, &|c| (c.hidden, c.size) = (Some(true), Some(31.0)))),
    // A symbol from another font is no mixed font.
    ("", |p| part(p, 1, &|c| (c.sym_font, c.font) = (Some("Wingdings".into()), Some("Wingdings".into())))),
    // Neither are these on the list.
    ("", |p| (p.props.keep_next, p.props.page_break_before) = (Some(false), Some(true))),
];

#[test]
fn each_kind_of_difference_is_named_and_made_to_match() {
    for (i, (want, change)) in KINDS.iter().enumerate() {
        let mut p = heading("Heading1", "Getting started");
        change(&mut p);
        let mut doc = with(vec![p, heading("Heading1", "Next")]);
        let found = count_all(&doc);
        assert_eq!(found.used[2], 2, "kind {i}");
        assert_eq!(words(&doc), if want.is_empty() { vec![] } else { vec![(*want).to_string()] }, "kind {i}");
        let before = first(&doc).clone();
        assert_eq!(make_match(&mut doc, &found.rows), !want.is_empty(), "kind {i}");
        assert_eq!(words(&doc), Vec::<String>::new(), "judged again, kind {i} ({want})");
        assert_eq!(first(&doc).text, before.text);
        if want.is_empty() {
            assert_eq!(*first(&doc), before, "kind {i} stays as it is");
        }
    }
}

/// Only what was named goes: a link, a word in italics, a language and a page break stay.
#[test]
fn a_match_touches_only_what_was_named() {
    let mut p = heading("Heading1", "Getting started today");
    all(&mut p, &|c| (c.size, c.size_cs, c.lang) = (Some(31.0), Some(31.0), Some("fr-FR".into())));
    p.format(0, 3, &|c| c.italic = Some(true)).unwrap();
    p.format(16, 21, &|c| (c.link, c.underline) = (Some("https://example.org/".into()), Some(Underline::Single))).unwrap();
    p.props.page_break_before = Some(true);
    p.props.space_before = Some(41.0);
    p.props.space_before_auto = Some(true);
    let mut doc = with(vec![p]);
    let rows = count_all(&doc).rows;
    assert!(make_match(&mut doc, &rows));
    let p = first(&doc);
    let runs: Vec<CharProps> = p.run_ranges().map(|(_, c)| c.clone()).collect();
    assert_eq!(runs.len(), 3);
    assert!(runs.iter().all(|c| c.size.is_none() && c.size_cs.is_none() && c.lang.is_some()));
    assert_eq!((runs[0].italic, runs[2].link.as_deref(), runs[2].underline), (Some(true), Some("https://example.org/"), Some(Underline::Single)));
    assert_eq!((p.props.page_break_before, p.props.space_before, p.props.space_before_auto), (Some(true), None, None));
}

/// An underlined, red heading with a link in it: the words lose their line and colour, the link keeps its own.
#[test]
fn a_link_keeps_its_line_and_colour_when_the_heading_loses_them() {
    let mut p = heading("Heading1", "Getting started today");
    all(&mut p, &|c| (c.underline, c.color) = (Some(Underline::Single), Some(RED)));
    p.format(16, 21, &|c| c.link = Some("https://example.org/".into())).unwrap();
    let mut doc = with(vec![p]);
    assert_eq!(words(&doc), ["Underlined, red"]);
    let rows = count_all(&doc).rows;
    assert!(make_match(&mut doc, &rows));
    let left: Vec<_> = first(&doc).run_ranges().map(|(_, c)| (c.underline, c.color)).collect();
    assert_eq!(left, [(None, None), (Some(Underline::Single), Some(RED))]);
}

/// Hidden words and words somebody suggested to delete don't count for the judgement, but they are part of the
/// heading: they get its look along with the rest, and stay hidden and suggested.
#[test]
fn hidden_and_deleted_words_in_a_heading_go_along() {
    let mut p = heading("Heading1", "Getting started today");
    all(&mut p, &|c| c.size = Some(31.0));
    p.format(0, 8, &|c| c.hidden = Some(true)).unwrap();
    p.format(16, 21, &|c| c.del = Some(0)).unwrap();
    let mut doc = with(vec![p]);
    let rows = count_all(&doc).rows;
    assert!(make_match(&mut doc, &rows));
    let left: Vec<_> = first(&doc).run_ranges().map(|(_, c)| (c.size, c.hidden, c.del)).collect();
    assert_eq!(left, [(None, Some(true), None), (None, None, None), (None, None, Some(0))]);
    assert_eq!(first(&doc).text, "Getting started today");
}

/// A character style that makes the difference goes, and the row names it; one that doesn't stays.
#[test]
fn a_character_style_goes_only_when_it_makes_the_difference() {
    let mut doc = with(vec![heading("Heading1", "Getting started")]);
    let sheet = std::sync::Arc::make_mut(&mut doc.styles);
    for (id, name, chr) in [
        ("Code", "Code", CharProps { size: Some(9.0), ..Default::default() }),
        ("Quiet", "Quiet", CharProps { lang: Some("de-DE".into()), ..Default::default() }),
    ] {
        let mut s = sheet.styles.iter().find(|s| s.id == "Heading1").unwrap().clone();
        (s.id, s.name, s.kind, s.chr) = (id.into(), name.into(), wordcraft_doc::StyleKind::Character, chr);
        (s.based_on, s.next, s.linked, s.para) = (None, None, None, ParaProps::default());
        sheet.styles.push(s);
    }
    let p = doc.para_mut(StoryRef::Body, &Path(vec![0])).unwrap();
    p.format(0, 7, &|c| c.style = Some("Code".into())).unwrap();
    p.format(8, 15, &|c| c.style = Some("Quiet".into())).unwrap();
    let rows = count_all(&doc).rows;
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].text_styles, ["Code"]);
    assert!(make_match(&mut doc, &rows));
    let left: Vec<Option<String>> = first(&doc).run_ranges().map(|(_, c)| c.style.clone()).collect();
    assert_eq!(left, [None, Some("Quiet".into())]);
    assert!(count_all(&doc).rows.is_empty());
}

/// The number of a footnote is no text of the heading: it is neither judged nor changed.
#[test]
fn a_note_number_in_a_heading_is_left_alone() {
    use wordcraft_doc::para::{InlineObject, OBJ};
    let mut p = heading("Heading1", "Getting started");
    let small = CharProps { size: Some(7.0), ..Default::default() };
    p.insert_object(15, InlineObject::NoteRef { kind: wordcraft_doc::para::NoteKind::Footnote, id: 1, custom: String::new() }, &small).unwrap();
    assert!(p.text.ends_with(OBJ));
    let mut doc = with(vec![p]);
    assert!(count_all(&doc).rows.is_empty());
    let p = doc.para_mut(StoryRef::Body, &Path(vec![0])).unwrap();
    p.format(0, 15, &|c| c.size = Some(31.0)).unwrap();
    let rows = count_all(&doc).rows;
    assert_eq!(words(&doc), ["Size 31"]);
    assert!(make_match(&mut doc, &rows));
    let sizes: Vec<Option<f32>> = first(&doc).run_ranges().map(|(_, c)| c.size).collect();
    assert_eq!(sizes, [None, Some(7.0)]);
}

/// Somebody's suggestion for the formatting: judged by the look before it, and never decided here.
#[test]
fn a_heading_with_a_suggested_format_is_shown_and_never_changed() {
    let mut p = heading("Heading1", "Getting started");
    all(&mut p, &|c| {
        let old = CharProps { size: Some(31.0), ..Default::default() };
        (c.size, c.fmt_change) = (Some(44.0), Some(Box::new(PropChange { rev: 0, old })));
    });
    let mut plain = heading("Heading1", "Fine until somebody suggested red");
    all(&mut plain, &|c| (c.color, c.fmt_change) = (Some(RED), Some(Box::new(PropChange { rev: 0, old: CharProps::default() }))));
    let mut doc = with(vec![p, plain]);
    let rows = count_all(&doc).rows;
    assert_eq!(words(&doc), ["Size 31"]);
    assert!(rows[0].waiting);
    let before = doc.clone();
    assert!(!make_match(&mut doc, &rows));
    assert_eq!(first(&doc), first(&before));
}

/// All or none: one heading that is no longer what the list says, and nothing is changed.
#[test]
fn an_old_list_changes_nothing() {
    let big = |t: &str| {
        let mut p = heading("Heading1", t);
        all(&mut p, &|c| c.size = Some(31.0));
        p
    };
    let mut doc = with(vec![big("One"), big("Two")]);
    let rows = count_all(&doc).rows;
    doc.para_mut(StoryRef::Body, &Path(vec![1])).unwrap().insert_text(3, "x", &CharProps::default()).unwrap();
    let before = first(&doc).clone();
    assert!(!make_match(&mut doc, &rows));
    assert_eq!(*first(&doc), before);
}

/// A Word file in another language: the same names, other ids.
#[test]
fn a_heading_style_is_known_by_its_name() {
    let mut p = heading("berschrift1", "Los geht es");
    all(&mut p, &|c| c.color = Some(RED));
    let mut doc = with(vec![p]);
    for s in &mut std::sync::Arc::make_mut(&mut doc.styles).styles {
        if s.id == "Heading1" {
            (s.id, s.name) = ("berschrift1".into(), "heading 1".into());
        }
    }
    assert_eq!(style_called(&doc.styles, "Heading1", "Heading 1").unwrap().id, "berschrift1");
    assert_eq!(count_all(&doc).used[2], 1);
    assert_eq!(words(&doc), ["Red"]);
    let saved = crate::mystyles::docs_styles(&doc);
    let one = saved.iter().find(|s| s.id == "Heading1").expect("saved under our own id");
    assert_eq!(one.based_on, blank().styles.get("Heading1").unwrap().based_on);
}

/// The first row of a table with a style is bold by that style, not by hand.
#[test]
fn a_heading_in_a_tables_first_row_is_judged_as_the_page_draws_it() {
    let mut h = window(1400.0);
    run(&mut h, "insert.table", json!({"rows": 2, "cols": 2}));
    let mut doc = h.state().app.session.doc.clone();
    let styled = doc.styles.styles.iter().filter_map(|s| Some((s.id.clone(), doc.styles.table_style(&s.id)?)));
    let bold = |s: &wordcraft_doc::styles::TableStyleProps| s.part(wordcraft_doc::styles::TablePart::FirstRow).chr.bold == Some(true);
    let id = styled.into_iter().find(|(_, s)| bold(s)).map(|(id, _)| id).expect("a table style with a bold first row");
    let paths = doc.para_paths(StoryRef::Body);
    let at = paths.iter().find(|p| p.0.len() == 4).unwrap().clone();
    let table = Path(at.0[..1].to_vec());
    doc.table_mut(StoryRef::Body, &table).unwrap().props.style = Some(id);
    let p = doc.para_mut(StoryRef::Body, &at).unwrap();
    *p = heading("Heading1", "Getting started");
    assert!(count_all(&doc).rows.is_empty(), "{:?}", words(&doc));
    all(doc.para_mut(StoryRef::Body, &at).unwrap(), &|c| c.color = Some(RED));
    let rows = count_all(&doc).rows;
    assert_eq!(words(&doc), ["Red"]);
    assert!(make_match(&mut doc, &rows));
    assert!(count_all(&doc).rows.is_empty());
}

#[test]
fn the_message_counts_the_headings_left_out() {
    let mut p = heading("Title", "One");
    all(&mut p, &|c| c.size = Some(31.0));
    assert_eq!(saved_words(&count_all(&with(vec![heading("Title", "One")]))), ("Saved as your default styles.".into(), false));
    assert_eq!(saved_words(&count_all(&with(vec![p.clone()]))).0, "Saved. 1 heading changed by hand was not used.");
    assert_eq!(saved_words(&count_all(&with(vec![p.clone(), p]))).0, "Saved. 2 headings changed by hand were not used.");
}

// The window.

fn put(h: &mut H, doc: Document) {
    let s = &mut h.state_mut().app.session;
    s.doc = doc;
    s.touch();
    steps(h, 3);
}

fn three() -> Document {
    let mut a = heading("Heading1", "First");
    all(&mut a, &|c| c.color = Some(RED));
    let mut b = heading("Heading1", "Second");
    b.props.align = Some(Align::Center);
    let mut c = heading("Heading2", "Third");
    all(&mut c, &|c| c.size = Some(31.0));
    with(vec![a, b, c, heading("Heading1", "Fourth"), heading("Normal", "Text")])
}

fn opened(doc: Document) -> H {
    let mut h = window(1400.0);
    put(&mut h, doc);
    crate::styles_panel::ask(&h.ctx);
    steps(&mut h, 4);
    h
}

fn panel(h: &mut H) -> Value {
    h.state_mut().state()["styles"].clone()
}

fn summary(h: &mut H) -> String {
    panel(h)["list"]["summary"].as_str().unwrap_or("-").to_string()
}

fn undo(h: &mut H) {
    keys(h, Modifiers::COMMAND, Key::Z);
    steps(h, 3);
}

/// The clock of the test window goes on by itself, a quarter of a second a frame.
fn pause(h: &mut H) {
    steps(h, 8);
}

fn press(h: &mut H, name: &str, times: usize) {
    let at = crate::shell::targets(&h.ctx)[name].clone();
    let pos = egui::pos2(at[0].as_f64().unwrap() as f32, at[1].as_f64().unwrap() as f32);
    h.input_mut().events.push(Event::PointerMoved(pos));
    steps(h, 1);
    for _ in 0..times {
        // Down and up in one frame: two of them are near enough for a double click.
        let button = |pressed| Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
        h.input_mut().events.extend([button(true), button(false)]);
        steps(h, 1);
    }
    steps(h, 4);
}

#[test]
fn both_menus_open_the_panel_and_its_cross_shuts_it() {
    let mut h = window(1400.0);
    put(&mut h, three());
    menu(&mut h, &["Format", "Paragraph styles", "Styles"]);
    steps(&mut h, 3);
    assert_eq!(summary(&mut h), "3 of 4 look different from their style");
    press(&mut h, "styles:close", 1);
    assert_eq!(panel(&mut h), json!({"open": false}));
}

#[test]
fn make_it_match_changes_one_heading_and_one_undo_puts_it_back() {
    let mut h = opened(three());
    let before = h.state().app.session.doc.clone();
    press(&mut h, "styles:match0", 1);
    assert_eq!(summary(&mut h), "2 of 4 look different from their style", "counted again at once");
    let doc = &h.state().app.session.doc;
    assert_eq!(first(doc).run_ranges().next().unwrap().1.color, None);
    assert_eq!(doc.para(StoryRef::Body, &Path(vec![1])).unwrap().props.align, Some(Align::Center));
    undo(&mut h);
    assert_eq!(first(&h.state().app.session.doc).runs, first(&before).runs);
    pause(&mut h);
    assert_eq!(summary(&mut h), "3 of 4 look different from their style");
}

#[test]
fn make_all_match_is_one_undo_step() {
    let mut h = opened(three());
    h.get(By::new().label("Make all 3 match"));
    press(&mut h, "styles:all", 1);
    assert_eq!(summary(&mut h), "All 4 look like their style");
    undo(&mut h);
    pause(&mut h);
    assert_eq!(summary(&mut h), "3 of 4 look different from their style");
}

/// Each heading's words and buttons start at the same line down the list, and inside the panel.
#[test]
fn the_rows_stand_straight_under_each_other() {
    let h = opened(three());
    let left = |label: &str| h.query_all(By::new().label(label)).map(|n| n.rect().left()).collect::<Vec<_>>();
    let words: Vec<f32> = ["Heading 2", "Italic", "Red", "Centred", "Size 31"].iter().flat_map(|w| left(w)).filter(|x| *x > 900.0).collect();
    assert!(words.len() >= 3, "{words:?}");
    assert!(words.iter().all(|x| (x - words[0]).abs() < 0.5), "{words:?}");
    let shows = left("Show");
    assert_eq!(shows.len(), 3);
    assert!(shows.iter().all(|x| (x - shows[0]).abs() < 0.5), "{shows:?}");
}

/// The only comment, and what stands in it.
fn comment(h: &H) -> Option<String> {
    let doc = &h.state().app.session.doc;
    let mut all = doc.comments.values().map(|c| doc.plain_text(StoryRef::Part(c.part)));
    let one = all.next();
    assert!(all.next().is_none(), "one comment");
    one
}

/// A panel stands where Comments would, or where a comment's card beside the page would (the side-bar off, as it is
/// at first): a new comment is written where it can be seen.
fn comment_behind_a_panel(open: fn(&mut H), new: fn(&mut H)) {
    for side_bar in [true, false] {
        comment_with(side_bar, open, new);
    }
}

fn comment_with(side_bar: bool, open: fn(&mut H), new: fn(&mut H)) {
    let mut h = window(1400.0);
    put(&mut h, three());
    run(&mut h, "view.commentsPane", json!({"value": side_bar}));
    steps(&mut h, 3);
    open(&mut h);
    steps(&mut h, 4);
    h.state_mut().app.run("caret.docStart", json!({})).unwrap();
    for _ in 0..3 {
        keys(&mut h, Modifiers::SHIFT, Key::ArrowRight);
    }
    let before = body_text(&mut h);
    new(&mut h);
    steps(&mut h, 3);
    type_text(&mut h, "Why");
    type_text(&mut h, " red?");
    assert_eq!(comment(&h).as_deref(), Some("Why red?"), "side-bar {side_bar}");
    let letters = |t: &str| t.replace('\u{FFFC}', "");
    assert_eq!(letters(&body_text(&mut h)), letters(&before), "not into the page");
    let state = h.state_mut().state();
    assert_eq!((&state["styles"]["open"], &state["spelling"]["open"]), (&json!(false), &json!(false)), "side-bar {side_bar}");
}

fn styles(h: &mut H) {
    crate::styles_panel::ask(&h.ctx);
}

fn spelling(h: &mut H) {
    keys(h, Modifiers::NONE, Key::F7);
}

fn insert_comment(h: &mut H) {
    menu(h, &["Insert", "Comment"]);
}

#[test]
fn insert_comment_with_styles_open_is_written_in_the_comment() {
    comment_behind_a_panel(styles, insert_comment);
}

#[test]
fn ctrl_alt_m_with_styles_open_is_written_in_the_comment() {
    comment_behind_a_panel(styles, |h| keys(h, Modifiers { alt: true, ctrl: true, ..Modifiers::COMMAND }, Key::M));
}

#[test]
fn insert_comment_with_spelling_open_is_written_in_the_comment() {
    comment_behind_a_panel(spelling, insert_comment);
}

/// Another document in the same window, at the very same revision: its own list, never the old one's.
#[test]
fn another_document_gets_its_own_list() {
    let mut h = opened(three());
    let rev = h.state().app.session.rev();
    let mut other = heading("Heading1", "First");
    all(&mut other, &|c| c.size = Some(31.0));
    let mut next = wordcraft_engine::Session::new(with(vec![other]));
    while next.rev() < rev {
        next.touch();
    }
    assert_eq!(next.rev(), rev);
    h.state_mut().app.session = next;
    press(&mut h, "styles:match2", 1);
    let list = panel(&mut h)["list"].clone();
    assert_eq!((&list["summary"], &list["rows"][0]["why"]), (&json!("1 of 1 looks different from its style"), &json!("Size 31")));
}

/// Two can be made to match, the third has a suggestion waiting: the button counts two and changes two.
#[test]
fn make_all_leaves_a_heading_with_a_suggestion_alone() {
    let mut doc = three();
    all(doc.para_mut(StoryRef::Body, &Path(vec![0])).unwrap(), &|c| {
        let old = CharProps { color: Some(RED), ..Default::default() };
        (c.size, c.fmt_change) = (Some(44.0), Some(Box::new(PropChange { rev: 0, old })));
    });
    let waiting = first(&doc).runs.clone();
    let mut h = opened(doc);
    h.get(By::new().label("Make 2 match"));
    press(&mut h, "styles:all", 1);
    assert_eq!(summary(&mut h), "1 of 4 looks different from its style");
    assert_eq!(first(&h.state().app.session.doc).runs, waiting);
}

#[test]
fn redo_makes_them_match_again() {
    let mut h = opened(three());
    press(&mut h, "styles:all", 1);
    undo(&mut h);
    pause(&mut h);
    assert_eq!(summary(&mut h), "3 of 4 look different from their style");
    keys(&mut h, Modifiers::COMMAND, Key::Y);
    pause(&mut h);
    assert_eq!(summary(&mut h), "All 4 look like their style");
}

/// The next heading moves up under the pointer: the second click isn't for it.
#[test]
fn a_double_click_changes_one_heading() {
    let mut h = opened(three());
    press(&mut h, "styles:match0", 2);
    assert_eq!(summary(&mut h), "2 of 4 look different from their style");
}

#[test]
fn show_puts_the_cursor_behind_the_heading_and_typing_goes_there() {
    let mut h = opened(three());
    press(&mut h, "styles:show1", 1);
    type_text(&mut h, "!");
    assert!(body_text(&mut h).contains("Second!"), "{}", body_text(&mut h));
    assert!(panel(&mut h)["list"]["fresh"] == json!(false), "it counts after a pause");
    pause(&mut h);
    assert_eq!(panel(&mut h)["list"]["rows"][1]["text"], "Second!");
}

/// The text changed between the drawing and the press: nothing is changed, and it counts again.
#[test]
fn a_press_on_an_old_list_changes_nothing() {
    let mut h = opened(three());
    let s = &mut h.state_mut().app.session;
    s.doc.para_mut(StoryRef::Body, &Path(vec![4])).unwrap().insert_text(0, "x", &CharProps::default()).unwrap();
    s.touch();
    press(&mut h, "styles:match0", 1);
    assert!(first(&h.state().app.session.doc).runs[0].props.color.is_some());
    assert_eq!(panel(&mut h)["list"]["fresh"], true);
}

#[test]
fn while_suggesting_the_buttons_are_grey_and_say_why() {
    let mut h = opened(three());
    h.state_mut().app.session.doc.settings.track_changes = true;
    h.state_mut().app.session.touch();
    pause(&mut h);
    h.get(By::new().label(SUGGESTING));
    press(&mut h, "styles:match0", 1);
    press(&mut h, "styles:all", 1);
    assert_eq!(summary(&mut h), "3 of 4 look different from their style");
}

/// Not only the grey button: the change itself.
#[test]
fn the_change_itself_refuses_where_the_text_is_not_to_be_changed() {
    let mut h = window(1400.0);
    put(&mut h, three());
    let app = &mut h.state_mut().app;
    let rows = count_all(&app.session.doc).rows;
    let locks: [fn(&mut wordcraft_ui_egui::WordApp, bool); 4] = [
        |a, on| a.session.doc.settings.track_changes = on,
        |a, on| a.session.doc.settings.protect_formatting = on,
        |a, on| a.session.view.viewing = on,
        |a, on| a.session.view.commenting = on,
    ];
    for lock in locks {
        lock(app, true);
        assert!(!crate::styles_panel::change(app, &rows));
        lock(app, false);
    }
    assert_eq!(count_all(&app.session.doc).rows, rows);
    assert!(crate::styles_panel::change(app, &rows));
}

#[test]
fn a_viewer_sees_the_list_and_can_only_go_there() {
    let mut h = opened(three());
    h.state_mut().app.session.view.viewing = true;
    steps(&mut h, 4);
    h.get(By::new().label(crate::spelling_panel::CANT_CHANGE));
    assert!(h.query_all(By::new().label("Make it match")).next().is_none());
    assert!(h.query_all(By::new().label("Make all 3 match")).next().is_none());
    assert!(h.query_all(By::new().label("Show")).next().is_some());
}

#[test]
fn saving_my_styles_says_what_was_left_out_and_show_opens_the_panel() {
    let mut h = window(1400.0);
    put(&mut h, three());
    menu(&mut h, &["Format", "Paragraph styles", "Options"]);
    assert!(!is_greyed(&h, "Save as my default styles"));
    entry(&h, "Save as my default styles").click();
    steps(&mut h, 3);
    let (said, action) = starbase_design::ui::message_bar::current(&h.ctx).map(|m| (m.text.clone(), m.action.clone())).unwrap();
    assert_eq!((said.as_str(), action.as_deref()), ("Saved. 3 headings changed by hand were not used.", Some("Show")));
}

/// One panel at a time in that place.
#[test]
fn spelling_and_styles_give_way_to_each_other() {
    let mut h = opened(three());
    keys(&mut h, Modifiers::NONE, Key::F7);
    steps(&mut h, 4);
    assert_eq!(panel(&mut h), json!({"open": false}));
    crate::styles_panel::ask(&h.ctx);
    steps(&mut h, 3);
    assert_eq!(panel(&mut h)["open"], true);
    assert_eq!(h.state_mut().state()["spelling"]["open"], false);
}
