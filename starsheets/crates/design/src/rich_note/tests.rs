use super::*;
use egui_kittest::{Harness, kittest::Queryable};

fn model(src: &str) -> Vec<Line> {
    render_model(&Note::parse(src))
}

/// Notes as people write them on cards (plain text and the Markdown Claude writes), plus every block kind.
const CORPUS: &[&str] = &[
    "",
    "Call Ben about the van",
    "line one\nline two\n\nafter a blank\n\n\n",
    "## Summary\n- Sam has the **final list**: 60 people.\n- The printer quotes **£84**, see [the quote](https://quotes.example.org/q1).\n- Ready by *Friday 12 Dec*.\n\n## Next steps\n1. Check the spelling\n2. Order\n- [x] Pick a badge design\n- [ ] Ask about lanyards\n\nQuestions for Sam: large print?\n",
    "# Title\n## Sub *heading* #\n### Third\n#### Fourth\n#hashtag not a heading\n",
    "Some **bold**, some *italic*, ~~gone~~ and `code` and ***both***.\n",
    "snake_case_name and file_name_v2.txt stay as they are",
    "- one\n- two\n  - nested\n    - deeper\n- three\n",
    "1. first\n2. second\n   1. inner\n10. tenth\n",
    "1. Open Photos, then People. 2. Look at the faces. 3. Done.",
    "- [ ] call Ben\n- [x] book van\n* [X] done too\n- [ ]\n",
    "- item\n  continued on the next line\nnot part of it\n",
    "> quoted\n> still quoted\n>\n> > nested\n",
    "```rust\nfn main() {}\n\n    indented inside\n```\nafter\n",
    "~~~\nno closing fence\n",
    "Title\n---\nmore\n***\n",
    "[Starbase](https://example.com/a_b) and <https://example.com> and <me@example.com>\n",
    "see https://example.com/path_(x). or (https://example.com/y) or mailto:a@b.co!\n",
    "[bad](javascript:alert(1)) and [worse](data:text/html,hi) stay text\n",
    "| a | b |\n|---|---|\n| 1 | 2 |\nafter table\n",
    "<div>\nhtml block\n</div>\n\nafter html\n",
    "![picture](https://example.com/p.png)\n",
    "**Priority:** high. `cargo test` runs it.\n",
];

/// Letters and digits in reading order: what a person reads, with every mark removed.
fn words(s: &str) -> Vec<char> {
    s.chars().filter(|c| c.is_alphanumeric()).collect()
}

/// Everything the page shows (text, list numbers, link addresses in the hover hint, code info).
fn shown(lines: &[Line]) -> String {
    let mut out = String::new();
    for l in lines {
        if let Lead::Number(n) = l.lead {
            out.push_str(&format!("{n}. "));
        }
        for s in &l.spans {
            out.push_str(&s.text);
            if let Some(u) = &s.link {
                out.push_str(u);
            }
        }
        out.push('\n');
    }
    out
}

/// Nothing a person wrote is lost: every letter and digit of the stored note appears, in order, on
/// the page (or in a link's address). Code fence info strings are the one thing not shown.
fn nothing_lost(src: &str) -> Result<(), String> {
    let note = Note::parse(src);
    let mut want = String::new();
    for b in note.blocks() {
        match (&b.kind, b.raw()) {
            (Kind::Code { .. }, _) => want.push_str(&b.text()),
            (_, Some(raw)) => want.push_str(&raw.replace("[x]", " ").replace("[X]", " ").replace("[ ]", " ")),
            _ => {}
        }
    }
    let have = words(&shown(&render_model(&note)));
    let mut it = have.iter();
    for c in words(&want) {
        if !it.any(|h| *h == c) {
            return Err(format!("lost {c:?} from {src:?}"));
        }
    }
    Ok(())
}

#[test]
fn every_block_kind_has_its_own_line() {
    let m = model(CORPUS[3]);
    assert_eq!(m.len(), Note::parse(CORPUS[3]).blocks().len(), "one line per block");
    assert_eq!((m[0].level, m[0].text().as_str()), (2, "Summary"), "heading, no #");
    assert_eq!(m[1].lead, Lead::Bullet);
    assert!(m[1].spans.iter().any(|s| s.bold && s.text == "final list"), "bold, no stars: {:?}", m[1]);
    let link = m[2].spans.iter().find(|s| s.link.is_some()).expect("a link");
    assert_eq!((link.text.as_str(), link.link.as_deref()), ("the quote", Some("https://quotes.example.org/q1")));
    assert!(m[3].spans.iter().any(|s| s.italic && s.text == "Friday 12 Dec"));
    assert_eq!(m[4].lead, Lead::Gap);
    assert_eq!(m[6].lead, Lead::Number(1));
    assert_eq!(m[7].lead, Lead::Number(2));
    assert_eq!(m[8].lead, Lead::Tick(true));
    assert!(m[8].spans.iter().all(|s| s.strike && s.dim), "a done tick is struck through and greyed");
    assert_eq!(m[9].lead, Lead::Tick(false));
    assert!(m[9].spans.iter().all(|s| !s.strike));
    for l in &m {
        let t = l.text();
        assert!(!t.contains('#') && !t.contains("**") && !t.contains("[ ]") && !t.contains("]("), "a mark shows: {t:?}");
    }
}

#[test]
fn quotes_code_rules_and_kept_blocks() {
    let m = model(CORPUS[12]);
    assert!(m.iter().filter(|l| l.lead == Lead::Quote).all(|l| l.spans.iter().all(|s| s.dim)));
    let m = model(CORPUS[13]);
    assert_eq!(m[0].lead, Lead::Code);
    assert!(m[0].text().contains("    indented inside"), "code keeps its spaces");
    assert!(model(CORPUS[15]).iter().any(|l| l.lead == Lead::Rule));
    let m = model(CORPUS[19]);
    assert!(m[0].text().contains("| 1 | 2 |"), "a table shows as its text: {:?}", m[0]);
    assert!(model(CORPUS[21])[0].text().contains("![picture]"), "an image is never fetched, its text shows");
    let nested = model(CORPUS[7]);
    assert_eq!(nested.iter().map(|l| l.nest).collect::<Vec<_>>(), [0, 0, 1, 2, 0]);
}

#[test]
fn only_web_and_mail_links_open() {
    let m = model(CORPUS[18]);
    assert!(m.iter().flat_map(|l| &l.spans).all(|s| s.link.is_none()), "javascript: and data: never clickable: {m:?}");
    let m = model(CORPUS[17]);
    let links: Vec<_> = m.iter().flat_map(|l| &l.spans).filter_map(|s| s.link.clone()).collect();
    assert!(links.iter().all(|u| safe_link(u)) && links.len() >= 2, "{links:?}");
    assert_eq!(link_host("https://quotes.example.org/q1?a"), "quotes.example.org");
    assert_eq!(link_host("mailto:a@b.co"), "a@b.co");
}

#[test]
fn nothing_written_is_lost_on_the_page() {
    for src in CORPUS {
        nothing_lost(src).unwrap();
    }
}

/// The real cards' notes (private, never in the repo): `STARBASE_NOTE_CORPUS=<file>` holding a JSON
/// array of note strings, or a Kanban board file. `cargo test -p starbase-design --features egui,note
/// -- --ignored real_cards`.
#[test]
#[ignore]
fn real_cards_lose_nothing() {
    let Ok(path) = std::env::var("STARBASE_NOTE_CORPUS") else { return };
    let text = std::fs::read_to_string(path).unwrap();
    let mut notes = Vec::new();
    for part in text.split("\"description\":").skip(1) {
        notes.push(part.trim_start().trim_start_matches('"').split("\",").next().unwrap_or("").replace("\\n", "\n").replace("\\\"", "\""));
    }
    if notes.is_empty() {
        notes = text.split("\u{1e}").map(str::to_string).collect();
    }
    for n in &notes {
        nothing_lost(n).unwrap();
    }
    eprintln!("{} notes checked", notes.len());
}

fn settle(h: &mut Harness<'static, RichNoteOut>) {
    for _ in 0..3 {
        h.step();
    }
}

fn harness(src: &'static str, size: egui::Vec2) -> Harness<'static, RichNoteOut> {
    Harness::builder().with_size(size).build_ui_state(
        move |ui, out: &mut RichNoteOut| {
            egui::ScrollArea::vertical().show(ui, |ui| {
                let o = rich_note(ui, "t", src, &Look::DARK, true);
                let opened = out.opened.clone().or(o.opened.clone());
                *out = RichNoteOut { opened, ..o };
            });
        },
        RichNoteOut { rect: egui::Rect::NOTHING, links: vec![], ticks: vec![], opened: None, blocks: 0, painted: 0 },
    )
}

#[test]
fn a_click_on_a_link_opens_it_and_text_is_readable() {
    let mut h = harness(CORPUS[3], vec2(600.0, 400.0));
    settle(&mut h);
    let out = h.state().clone();
    assert_eq!(out.links.len(), 1, "{:?}", out.links);
    assert_eq!(out.ticks.len(), 2);
    assert!(out.rect.height() > 10.0 * BODY, "headings, items and gaps all take room: {:?}", out.rect);
    h.get_by_label("the quote").click();
    settle(&mut h);
    assert_eq!(h.state().opened.as_deref(), Some("https://quotes.example.org/q1"));
    assert!(BODY >= 12.0 && heading_size(6) >= 12.0);
}

#[test]
fn a_long_note_paints_only_what_shows() {
    static LONG: std::sync::LazyLock<String> = std::sync::LazyLock::new(|| (0..10_000).map(|i| format!("- line {i} with **bold**\n")).collect());
    let mut h = harness(LONG.as_str(), vec2(600.0, 400.0));
    let t = std::time::Instant::now();
    settle(&mut h);
    let first = t.elapsed();
    let out = h.state().clone();
    assert_eq!(out.blocks, 10_000);
    assert!(out.painted < 60, "painted {} of 10,000", out.painted);
    let t = std::time::Instant::now();
    settle(&mut h);
    let again = t.elapsed();
    // Debug build on a shared box: generous, but a relayout every frame would blow it.
    assert!(first.as_secs_f32() < 20.0 && again.as_secs_f32() < 2.0, "first {first:?}, again {again:?}");
}

#[test]
fn the_board_face_shows_plain_lines() {
    let ctx = egui::Context::default();
    let (text, more) = face_lines(&ctx, CORPUS[3], 2);
    assert_eq!(text, "Summary\n• Sam has the final list: 60 people.");
    assert!(more);
    let (text, more) = face_lines(&ctx, "Call Ben", 2);
    assert_eq!((text.as_str(), more), ("Call Ben", false));
}
