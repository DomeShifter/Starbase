use super::*;
use crate::note::Note;

fn p(b: usize, c: usize) -> Pos {
    Pos::new(b, c)
}

fn md(src: &str, f: impl FnOnce(&mut Note)) -> String {
    let mut n = Note::parse(src);
    f(&mut n);
    n.to_markdown()
}

#[test]
fn bold_toggles_on_then_off() {
    let once = md("Budget is 2400\n", |n| assert!(toggle_mark(n, p(0, 10), p(0, 14), Mark::Bold)));
    assert_eq!(once, "Budget is **2400**\n");
    let twice = md(&once, |n| assert!(toggle_mark(n, p(0, 10), p(0, 14), Mark::Bold)));
    assert_eq!(twice, "Budget is 2400\n");
}

#[test]
fn italic_and_strike_across_two_blocks() {
    let out = md("- one\n- two\n", |n| {
        toggle_mark(n, p(0, 1), p(1, 2), Mark::Italic);
    });
    assert_eq!(out, "- o*ne*\n- *tw*o\n");
    let out = md("ab cd\n", |n| {
        toggle_mark(n, p(0, 0), p(0, 5), Mark::Strike);
    });
    assert_eq!(out, "~~ab cd~~\n");
}

#[test]
fn mixed_selection_makes_all_bold() {
    let out = md("**ab**cd\n", |n| {
        toggle_mark(n, p(0, 0), p(0, 4), Mark::Bold);
    });
    assert_eq!(out, "**abcd**\n");
}

#[test]
fn caret_only_toggle_does_nothing_but_reports_marks() {
    let mut n = Note::parse("**ab**cd\n");
    assert!(!toggle_mark(&mut n, p(0, 1), p(0, 1), Mark::Bold));
    assert!(marks_in(&n, p(0, 1), p(0, 1)).bold);
    assert!(!marks_in(&n, p(0, 3), p(0, 3)).bold);
    assert!(marks_in(&n, p(0, 0), p(0, 2)).bold);
    assert!(!marks_in(&n, p(0, 0), p(0, 3)).bold);
}

#[test]
fn heading_levels_and_back_to_normal() {
    for (l, want) in [(1u8, "# Plan\n"), (2, "## Plan\n"), (3, "### Plan\n")] {
        assert_eq!(md("Plan\n", |n| _ = set_para(n, p(0, 2), p(0, 2), Para::Heading(l))), want);
    }
    assert_eq!(md("## Plan\n", |n| _ = set_para(n, p(0, 0), p(0, 0), Para::Normal)), "Plan\n");
    let n = Note::parse("#### Deep\n");
    assert_eq!(para_at(&n, p(0, 0)), Para::Heading(3));
    assert_eq!(Para::Heading(2).label(), "Heading 2");
}

#[test]
fn list_toggles_only_the_chosen_line() {
    let out = md("one\ntwo\nthree\n", |n| _ = toggle_list(n, p(0, 5), p(0, 5), Para::Bullet));
    // One line = one line: only "two" becomes an item, no blank lines are added around it.
    assert_eq!(out, "one\n- two\nthree\n");
}

#[test]
fn list_buttons_toggle_on_and_off() {
    assert_eq!(md("a\n", |n| _ = toggle_list(n, p(0, 0), p(0, 0), Para::Bullet)), "- a\n");
    assert_eq!(md("- a\n", |n| _ = toggle_list(n, p(0, 0), p(0, 0), Para::Bullet)), "a\n");
    assert_eq!(md("- a\n- b\n", |n| _ = toggle_list(n, p(0, 0), p(1, 1), Para::Numbered)), "1. a\n2. b\n");
    assert_eq!(md("- a\n", |n| _ = toggle_list(n, p(0, 0), p(0, 0), Para::Tick)), "- [ ] a\n");
}

#[test]
fn ticks_flip_and_save_as_markdown() {
    assert_eq!(md("- [ ] Call\n", |n| assert!(flip_tick(n, 0))), "- [x] Call\n");
    assert_eq!(md("- [x] Call\n", |n| assert!(flip_tick(n, 0))), "- [ ] Call\n");
    let mut n = Note::parse("plain\n");
    assert!(!flip_tick(&mut n, 0));
}

#[test]
fn clear_formatting_keeps_links_and_text() {
    let out = md("## **Big** [site](https://a.example)\n", |n| _ = clear(n, p(0, 0), p(0, 8)));
    assert_eq!(out, "Big [site](https://a.example)\n");
}

#[test]
fn indent_and_outdent() {
    assert_eq!(md("- a\n", |n| assert!(indent(n, p(0, 0), p(0, 0), true))), "  - a\n");
    assert_eq!(md("  - a\n", |n| assert!(indent(n, p(0, 0), p(0, 0), false))), "- a\n");
    let mut n = Note::parse("plain\n");
    assert!(!indent(&mut n, p(0, 0), p(0, 0), true));
}

#[test]
fn autoformat_starts_each_list() {
    for (typed, want) in [("- ", "- x"), ("* ", "* x"), ("1. ", "1. x"), ("[] ", "- [ ] x")] {
        // An empty note has no line end, and a new note keeps it that way (as the writer does for any note).
        let mut n = Note::parse("");
        super::super::ensure_block(&mut n);
        let c = super::super::insert(&mut n, p(0, 0), typed);
        let c = autoformat(&mut n, c).expect(typed);
        assert_eq!(c, p(0, 0));
        super::super::insert(&mut n, c, "x");
        assert_eq!(n.to_markdown(), want, "{typed}");
    }
    let mut n = Note::parse("a - \n");
    assert!(autoformat(&mut n, p(0, 4)).is_none());
}

#[test]
fn autoformat_on_a_second_line_of_a_paragraph() {
    let mut n = Note::parse("Intro\n");
    let c = super::super::insert(&mut n, p(0, 5), "\n- ");
    let c = autoformat(&mut n, c).expect("second line");
    assert_eq!(c, p(1, 0));
    super::super::insert(&mut n, c, "item");
    assert_eq!(n.to_markdown(), "Intro\n- item\n");
}

#[test]
fn enter_on_empty_item_ends_the_list() {
    let mut n = Note::parse("- a\n");
    let c = super::super::enter(&mut n, p(0, 1));
    assert_eq!(c, p(1, 0));
    assert!(end_list_item(&mut n, c).is_some());
    assert_eq!(para_at(&n, c), Para::Normal);
    assert_eq!(n.to_markdown(), "- a\n\n");
    let mut n = Note::parse("- a\n");
    assert!(end_list_item(&mut n, p(0, 1)).is_none());
}

#[test]
fn untouched_blocks_keep_their_bytes() {
    let src = "Intro  with  spaces\n\n*  odd   bullet\n\nlast  line\n";
    let out = md(src, |n| {
        toggle_mark(n, p(4, 0), p(4, 4), Mark::Bold);
    });
    assert_eq!(out, "Intro  with  spaces\n\n*  odd   bullet\n\n**last**  line\n");
}

#[test]
fn heading_drops_bold_marks() {
    assert_eq!(md("**Plan**\n", |n| _ = set_para(n, p(0, 2), p(0, 2), Para::Heading(2))), "## Plan\n");
}
