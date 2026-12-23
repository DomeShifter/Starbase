//! Card 495: where a comment goes when the text it is on has changed. The comment is marked with
//! [ ] in both texts, so each row shows what a person would see.
use crate::comment_rule::comment_place::{Found, Span, Spot, find};

/// The text without its [ ], and where they were.
fn marked(paras: &[&str]) -> (Vec<String>, Option<Span>) {
    let (mut start, mut end) = (None, None);
    let mut out = Vec::new();
    for (para, p) in paras.iter().enumerate() {
        let mut text = String::new();
        for c in p.chars() {
            let here = Some(Spot { para, at: text.chars().count() });
            match c {
                '[' => start = here,
                ']' => end = here,
                c => text.push(c),
            }
        }
        out.push(text);
    }
    (out, start.zip(end).map(|(start, end)| Span { start, end }))
}

fn go(old: &[&str], new: &[&str]) -> (Found, Option<Span>) {
    let ((old, span), (new, want)) = (marked(old), marked(new));
    let (old, new): (Vec<&str>, Vec<&str>) = (old.iter().map(String::as_str).collect(), new.iter().map(String::as_str).collect());
    (find(&old, &new, span.unwrap_or(Span { start: Spot { para: 0, at: 0 }, end: Spot { para: 0, at: 0 } })), want)
}

type Row<'a> = (&'a str, &'a [&'a str], &'a [&'a str]);

#[test]
fn comment_place_follows_its_text() {
    let rows: [Row; 28] = [
        ("untouched", &["One", "Two [words] here"], &["One", "Two [words] here"]),
        ("a paragraph put in above", &["One", "Two [words] here"], &["Zero", "One", "Two [words] here"]),
        ("moved", &["Two [words] here, not a short one", "One", "Three"], &["One", "Three", "Two [words] here, not a short one"]),
        ("changed before it", &["One", "Two [words] here"], &["One", "Twenty [words] here"]),
        ("changed after it", &["One", "Two [words] here"], &["One", "Two [words] there"]),
        ("changed inside it", &["One", "Two [long words] here"], &["One", "Two [long green words] here"]),
        ("its beginning deleted", &["One", "Two [long words] here"], &["One", "Two [words] here"]),
        ("its end deleted", &["One", "Two [long words] here"], &["One", "Two [long] here"]),
        ("a letter added to its word", &["One", "Two [word] here"], &["One", "Two [word]s here"]),
        ("split before it", &["A", "Two of [these words] here", "B"], &["A", "Two of", " [these words] here", "B"]),
        ("split inside it", &["A", "Two [long words] here", "B"], &["A", "Two [long", " words] here", "B"]),
        ("joined to the next", &["A", "Two [words]", "Three", "B"], &["A", "Two [words]Three", "B"]),
        ("equal ones, told apart by their neighbours", &["Ann", "[Yes]", "Bob", "Cid", "Yes", "Dan"], &["Cid", "Yes", "Dan", "Ann", "[Yes]", "Bob"]),
        ("the other equal one deleted", &["Ann", "Yes", "Bob", "[Yes]", "End"], &["Ann", "Bob", "[Yes]", "End"]),
        ("equal ones, counted", &["Yes", "[Yes]", "Yes"], &["New", "Yes", "[Yes]", "Yes"]),
        ("equal ones, one neighbour changed", &["Yes", "a", "[Yes]", "b", "Yes"], &["Yes", "a", "[Yes]", "d", "Yes"]),
        ("an empty cell among empty ones", &["Name", "", "[]", "", "Old"], &["Name", "", "[]", "", "New"]),
        ("an empty cell", &["Name", "", "Age", "[]"], &["Title", "Name", "", "Age", "[]"]),
        ("an empty cell that got text", &["Name", "[]", "Age"], &["Name", "[]Ann", "Age"]),
        ("emoji and accents before it", &["A", "\u{1F600}é [words]"], &["A", "\u{1F600}é\u{1F680} [words]"]),
        ("emoji in it", &["A", "Two [\u{1F600} words] here"], &["A", "Two [\u{1F600} words] there"]),
        ("over two paragraphs", &["A", "Two [long", "words] here", "B"], &["New", "A", "Two [long", "words] here", "B"]),
        ("over two paragraphs, one put between", &["A", "Two [long", "words] here"], &["A", "Two [long", "new", "words] here"]),
        ("over two paragraphs, the first deleted", &["A", "Two [long", "words] here", "B"], &["A", "[words] here", "B"]),
        ("over two paragraphs, the last changed", &["A", "Two [long", "words] here", "B"], &["A", "Two [long", "words] there", "B"]),
        ("over two paragraphs, joined", &["A", "Zwölf [long", "words] here", "B"], &["A", "Zwölf [longwords] here", "B"]),
        ("a line break before it", &["A", "Two\n[words] here"], &["A", "Two\n[words] there"]),
        ("the last paragraph", &["A", "[Two]"], &["A", "[Two]", "B"]),
    ];
    for (what, old, new) in rows {
        let (got, want) = go(old, new);
        assert_eq!(got, want.map_or(Found::Unsure, Found::At), "{what}: {old:?} -> {new:?}");
    }
}

#[test]
fn comment_place_says_when_its_text_is_gone() {
    let rows: [Row; 6] = [
        ("its paragraph deleted", &["One", "Two [words] here", "End"], &["One", "End"]),
        ("its words deleted", &["One", "Two [words] here"], &["One", "Two  here"]),
        ("replaced", &["One", "Two [words] here"], &["One", "Two stuff here"]),
        ("everything deleted", &["Two [words] here"], &[""]),
        ("an empty cell's row deleted", &["Name", "[]", "Age"], &["Name", "Age"]),
        ("both its paragraphs deleted", &["A", "[Two", "Three]", "B"], &["A", "B"]),
    ];
    for (what, old, new) in rows {
        assert_eq!(go(old, new).0, Found::Gone, "{what}: {old:?} -> {new:?}");
    }
    // The same call finds a text that is there.
    assert!(matches!(go(&["One", "Two [words] here"], &["Two words here"]).0, Found::At(_)));
}

#[test]
fn comment_place_never_guesses() {
    let rows: [Row; 20] = [
        ("equal ones, one too many", &["Yes", "[Yes]", "Yes"], &["Yes", "Yes"]),
        ("equal ones, one more", &["[Yes]", "Yes"], &["Yes", "Yes", "Yes"]),
        ("which of two words went", &["A", "very [very] good"], &["A", "very good"]),
        ("the paragraph above changed too", &["A", "One", "Two [words] here"], &["A", "One more", "Two words there"]),
        ("changed on both sides", &["A", "Two [words] here"], &["A", "Three words there"]),
        ("cut and put in another paragraph", &["A", "Two [words] here", "B", "C"], &["A", "Two here", "B", "C words"]),
        ("other text with the same first letter", &["A", "[Buy milk]", "B"], &["A", "Bring food", "B"]),
        ("its two paragraphs changed places", &["[A", "B]"], &["B", "A"]),
        (
            "a stranger moved in between",
            &["Cid has a long line too", "[Ann has a long line here", "Bob has a long line here]"],
            &["Ann has a long line here", "Cid has a long line too", "Bob has a long line here"],
        ),
        ("one of its paragraphs moved", &["C", "[A", "B]"], &["A", "C", "B"]),
        ("equal ones, both neighbours changed", &["Yes", "a", "[Yes]", "b"], &["Yes", "c", "Yes", "d"]),
        ("a table: two answers changed", &["Ann", "[Yes]", "Bob", "Yes", "Cid", "No"], &["Ann", "No", "Bob", "Yes", "Cid", "Yes"]),
        ("a table: two answers swapped", &["Ann", "[Yes]", "Bob", "No"], &["Ann", "No", "Bob", "Yes"]),
        ("a table: the empty cell is another one", &["Ann", "[]", "Bob", "x"], &["Ann", "x", "Bob", ""]),
        (
            "another sentence that begins and ends the same",
            &["A", "[The plan is bad and must be stopped.]", "B"],
            &["A", "The cat sat on the mat.", "B"],
        ),
        ("another sentence that begins the same", &["A", "[We should not sell the house this year.]", "B"], &["A", "We had lunch", "B"]),
        ("another short word", &["A", "[Yes]", "B"], &["A", "Yak", "B"]),
        ("most of it deleted", &["A", "[Much longer than the other one", "End] here", "B"], &["A", "End here", "B"]),
        ("a paragraph's end inside one", &["A", "\u{2029}[words]"], &["A", "\u{2029}words"]),
        ("half of a joined emoji", &["A", "[\u{1F44D}\u{1F3FB}]", "B"], &["A", "\u{1F44D}\u{1F3FD}", "B"]),
    ];
    for (what, old, new) in rows {
        assert_eq!(go(old, new).0, Found::Unsure, "{what}: {old:?} -> {new:?}");
    }
    // A place that isn't in the old text.
    let bad = Span { start: Spot { para: 0, at: 0 }, end: Spot { para: 0, at: 9 } };
    assert_eq!(find(&["One"], &["One"], bad), Found::Unsure);
    assert_eq!(find(&["One"], &["One"], Span { end: Spot { para: 4, at: 0 }, ..bad }), Found::Unsure);
    assert!(matches!(find(&["One"], &["One"], Span { end: Spot { para: 0, at: 3 }, ..bad }), Found::At(_)));
}
