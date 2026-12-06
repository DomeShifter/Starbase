use super::*;

/// Notes as people really write them: Markdown, and the plain-text notes cards already hold.
const CORPUS: &[&str] = &[
    "",
    "Call Ben about the van",
    "Call Ben\n",
    "line one\nline two\n\nafter a blank\n\n\n",
    "# Title\n## Sub *heading* #\n### Third\n#### Fourth\n#hashtag not a heading\n",
    "Some **bold**, some *italic*, some _also italic_, ~~gone~~ and `code` and ***both***.\n",
    "snake_case_name and file_name_v2.txt stay as they are",
    "- one\n- two\n  - nested\n    - deeper\n- three\n",
    "* star item\n+ plus item\n",
    "1. first\n2. second\n   1. inner\n10. tenth\n",
    "4. starts at four\n5. five",
    "- [ ] call Ben\n- [x] book van\n* [X] done too\n- [ ]\n",
    "- item\n  continued on the next line\nnot part of it\n",
    "> quoted\n> still quoted\n>\n> > nested\n",
    "```rust\nfn main() {}\n\n    indented inside\n```\nafter\n",
    "~~~\nno closing fence\n",
    "Title\n---\nmore\n***\n___\n",
    "    four spaces is not code\n\tnor is a tab\n",
    "[Starbase](https://example.com/a_b) and <https://example.com> and <me@example.com>\n",
    "see https://example.com/path_(x). or (https://example.com/y) or mailto:a@b.co!\n",
    "[bad](javascript:alert(1)) stays text-ish\n",
    "| a | b |\n|---|---|\n| 1 | 2 |\nafter table\n",
    "<div>\nhtml block\n</div>\n\nafter html\n",
    "![picture](https://example.com/p.png)\n",
    "text with <b>inline html</b> & an &amp; entity\n",
    "1) paren list stays text\n- \n-\n",
    "[ref]: https://example.com\nnot a link [ref]\n",
    "windows\r\nline ends\r\n\r\n- item\r\n",
    "trailing spaces  \nand a backslash\\\nend",
    "Notes:\n- milk\n- eggs\n\nTODO\n1. this\n2. that\n* also\n",
    "émoji 🎉 and ünïcode — fine\n- ☐ already a box\n",
    "**unclosed bold and *unclosed italic\n",
    "a\\*b\\* \\# not heading \\- not item\n",
];

fn shape(n: &Note) -> Vec<(Kind, Vec<Run>)> {
    n.blocks().iter().map(|b| (b.kind.clone(), b.runs.clone())).collect()
}

#[test]
fn untouched_notes_come_back_byte_for_byte() {
    for src in CORPUS {
        assert_eq!(Note::parse(src).to_markdown(), *src, "round trip of {src:?}");
    }
}

#[test]
fn rewriting_every_block_reads_back_the_same() {
    for src in CORPUS {
        let before = Note::parse(src);
        let mut all = before.clone();
        for i in 0..all.blocks().len() {
            all.edit(i);
        }
        let md = all.to_markdown();
        assert_eq!(shape(&Note::parse(&md)), shape(&before), "rewritten {src:?} as {md:?}");
    }
}

#[test]
fn editing_one_block_changes_only_its_lines() {
    let src = "# Plan\n\n- [ ] call Ben\n- [ ] book van\n- [x] pay *deposit*\n\nThanks,\nJames";
    let mut note = Note::parse(src);
    let i = note.blocks().iter().position(|b| b.text() == "book van").expect("item");
    let b = note.edit(i);
    b.kind = Kind::Tick { indent: 0, marker: '-', done: true };
    b.runs = vec![Run::plain("book "), Run { text: "the".into(), style: Style { bold: true, ..Style::default() }, link: None }, Run::plain(" van")];
    assert_eq!(note.to_markdown(), "# Plan\n\n- [ ] call Ben\n- [x] book **the** van\n- [x] pay *deposit*\n\nThanks,\nJames");

    // New and removed blocks leave their neighbours alone too.
    let mut note = Note::parse(src);
    note.remove(2);
    note.insert(2, Block::new(Kind::Bullet { indent: 0, marker: '-' }, vec![Run::plain("a * star")]));
    assert_eq!(note.to_markdown(), "# Plan\n\n- a \\* star\n- [ ] book van\n- [x] pay *deposit*\n\nThanks,\nJames");
    let mut note = Note::parse("no newline at the end");
    note.insert(1, Block::new(Kind::Paragraph, vec![Run::plain("added")]));
    assert_eq!(note.to_markdown(), "no newline at the end\nadded");
}

#[test]
fn dialect() {
    let kinds = |s: &str| Note::parse(s).blocks().iter().map(|b| b.kind.clone()).collect::<Vec<_>>();
    // No setext headings: the dashes are a rule. No indented code. '#' needs a space.
    assert_eq!(kinds("Title\n---"), [Kind::Paragraph, Kind::Rule]);
    assert_eq!(kinds("    code?"), [Kind::Paragraph]);
    assert_eq!(kinds("#tag"), [Kind::Paragraph]);
    assert_eq!(kinds("# Head"), [Kind::Heading(1)]);
    // One Enter = one new line, inside one paragraph.
    let n = Note::parse("a\nb");
    assert_eq!(n.blocks()[0].text(), "a\nb");
    // No intraword underscore emphasis.
    let n = Note::parse("snake_case_name");
    assert_eq!(n.blocks()[0].runs, [Run::plain("snake_case_name")]);
    // Old plain-text notes: dash, star and number lines become list items.
    assert_eq!(
        kinds("- a\n* b\n1. c\n- [ ] d\n- [x] e"),
        [
            Kind::Bullet { indent: 0, marker: '-' },
            Kind::Bullet { indent: 0, marker: '*' },
            Kind::Numbered { indent: 0, number: 1 },
            Kind::Tick { indent: 0, marker: '-', done: false },
            Kind::Tick { indent: 0, marker: '-', done: true },
        ]
    );
    assert_eq!(kinds("- a\n  - b\n    1. c")[1..], [Kind::Bullet { indent: 2, marker: '-' }, Kind::Numbered { indent: 4, number: 1 }]);
    // Images, tables and HTML are kept, never fetched or run.
    assert_eq!(
        kinds("![x](https://e.com/p.png)\n\n| a |\n|---|\n\n<script>x</script>"),
        [Kind::Kept, Kind::Blank, Kind::Kept, Kind::Blank, Kind::Kept]
    );
}

#[test]
fn styles_and_links() {
    let runs = |s: &str| Note::parse(s).blocks()[0].runs.clone();
    let bold = Style { bold: true, ..Style::default() };
    assert_eq!(runs("a **b** c"), [Run::plain("a "), Run { text: "b".into(), style: bold, link: None }, Run::plain(" c")]);
    let r = runs("see https://example.com/a_(b). ok");
    assert_eq!(
        r[1],
        Run {
            text: "https://example.com/a_(b)".into(),
            style: Style::default(),
            link: Some(Link { url: "https://example.com/a_(b)".into(), bare: true })
        }
    );
    assert_eq!(r[2], Run::plain(". ok"));
    let r = runs("(https://example.com/x)");
    assert_eq!(r[1].text, "https://example.com/x");
    assert_eq!(runs("xhttps://nope.com")[0].link, None);
    let r = runs("[go](javascript:alert(1))");
    assert!(!safe_link(&r[0].link.as_ref().expect("link").url));
    let r = runs("[go](https://e.com) <mailto:a@b.co>");
    assert!(r.iter().filter_map(|r| r.link.as_ref()).all(|l| safe_link(&l.url)));
    assert!(safe_link("HTTPS://E.COM") && safe_link("mailto:x@y.z") && !safe_link("file:///etc") && !safe_link("data:text/html,x"));
}

#[test]
fn writer_escapes_symbols_typed_as_text() {
    for text in
        ["2 * 3 = 6", "# not a heading", "- not a list", "1. not a list", "> not a quote", "a_b _c_ [d] `e` ~f~ <g> &amp; \\ ![h]", "---", "| x |"]
    {
        let mut note = Note::default();
        note.insert(0, Block::new(Kind::Paragraph, vec![Run::plain(text)]));
        let md = note.to_markdown();
        let back = Note::parse(&md);
        assert_eq!(shape(&back), [(Kind::Paragraph, vec![Run::plain(text)])], "{text:?} written as {md:?}");
    }
    // Spaces at the edge of a bold run go outside the marks, so it stays bold.
    let mut note = Note::default();
    let bold = Style { bold: true, ..Style::default() };
    note.insert(0, Block::new(Kind::Paragraph, vec![Run::plain("a"), Run { text: " b ".into(), style: bold, link: None }, Run::plain("c")]));
    assert_eq!(note.to_markdown(), "a **b** c");
}

#[test]
fn board_face_preview_is_plain_text() {
    let src = "# Actions\n\n- [ ] call **Ben**\n- [x] book [van](https://e.com)\n1. one\n* two\n";
    assert_eq!(preview(src, 2), "Actions\n☐ call Ben");
    assert_eq!(Note::parse(src).plain_lines(9), ["Actions", "☐ call Ben", "☑ book van", "1. one", "• two"]);
    assert_eq!(preview("plain old note\nsecond line\nthird", 2), "plain old note\nsecond line");
    assert_eq!(preview("", 2), "");
    assert_eq!(preview("\n\n---\n`x`", 2), "x");
}

#[test]
fn trailing_spaces_come_back_and_nothing_else_changes() {
    // Card 171: the parser keeps a line's trailing spaces (the editor must reopen text exactly as typed).
    // The only change is those spaces: the same line without them parses to the same runs as before,
    // and with them to those runs plus the spaces as plain text at the end.
    let lines = [
        "plain words",
        "**bold** and *it* and ~~gone~~",
        "see https://example.com/a_b. ok",
        "`code` then text",
        "ends in `code`",
        "[a link](https://x.y)",
        "<b>html</b>",
        "# not a heading",
        "- not an item",
        "1. not a number",
        "tab\tinside",
        "**bold at the end**",
    ];
    for l in lines {
        let base = inline(l).unwrap();
        assert!(base.last().is_none_or(|r| !r.text.ends_with([' ', '\t'])), "{l:?}");
        for tail in [" ", "  ", "\t", " \t "] {
            let with = inline(&format!("{l}{tail}")).unwrap();
            let mut want = base.clone();
            push(&mut want, Run::plain(tail));
            assert_eq!(with, want, "{l:?} + {tail:?}");
        }
    }
    assert!(inline("   ").unwrap().is_empty());
    // Byte for byte still holds for a note with trailing spaces.
    let src = "line one  \nline two \n\n- item \n";
    assert_eq!(Note::parse(src).to_markdown(), src);
}
