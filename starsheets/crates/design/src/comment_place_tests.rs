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
    let rows: [Row; 30] = [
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
        ("split inside it", &["A", "Two [long words] are here now", "B"], &["A", "Two [long", " words] are here now", "B"]),
        ("joined to the next", &["A", "Here are the first two [words]", "Three", "B"], &["A", "Here are the first two [words]Three", "B"]),
        ("equal ones, told apart by their neighbours", &["Ann", "[Yes]", "Bob", "Cid", "Yes", "Dan"], &["Cid", "Yes", "Dan", "Ann", "[Yes]", "Bob"]),
        ("the other equal one deleted", &["Ann", "Yes", "Bob", "[Yes]", "End"], &["Ann", "Bob", "[Yes]", "End"]),
        ("equal ones, one neighbour changed", &["Yes", "a", "[Yes]", "b", "Yes"], &["Yes", "a", "[Yes]", "d", "Yes"]),
        ("an empty cell among empty ones", &["Name", "", "[]", "", "Old"], &["Name", "", "[]", "", "New"]),
        ("an empty cell", &["Name", "", "Age", "[]"], &["Title", "Name", "", "Age", "[]"]),
        ("an empty cell that got text", &["Name", "[]", "Age"], &["Name", "[]Ann", "Age"]),
        ("emoji and accents before it", &["A", "\u{1F600}é [words]"], &["A", "\u{1F600}é\u{1F680} [words]"]),
        ("emoji in it", &["A", "Two [\u{1F600} words] here"], &["A", "Two [\u{1F600} words] there"]),
        ("over two paragraphs", &["A", "Two [long", "words] here", "B"], &["New", "A", "Two [long", "words] here", "B"]),
        (
            "over two paragraphs, one put between",
            &["A", "Two of the very [long", "words] that are standing here"],
            &["A", "Two of the very [long", "new", "words] that are standing here"],
        ),
        (
            "over two paragraphs, the first deleted",
            &["A", "Two [long", "words] that are standing here", "B"],
            &["A", "[words] that are standing here", "B"],
        ),
        ("over two paragraphs, the last changed", &["A", "Two [long", "words] here", "B"], &["A", "Two [long", "words] there", "B"]),
        (
            "over two paragraphs, joined",
            &["A", "Zwölf of the very [long", "words] that are standing here", "B"],
            &["A", "Zwölf of the very [longwords] that are standing here", "B"],
        ),
        ("the last paragraph", &["A", "[Two]"], &["New", "A", "[Two]"]),
        ("one other paragraph changed, all equal", &["Yes", "[Yes]", "Yes"], &["No", "[Yes]", "Yes"]),
        ("a table: its answer and one below changed", &["Ann", "[]", "Bob", "x"], &["Ann", "[]x", "Bob", ""]),
        ("a table: the title above it changed", &["Ann", "[Yes]", "Bob", "Yes"], &["Anna", "[Yes]", "Bob", "Yes"]),
        ("a line break before it", &["A", "Two\n[words] here"], &["A", "Two\n[words] there"]),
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
    assert!(matches!(go(&["One", "Two [words] here"], &["One", "Two words here"]).0, Found::At(_)));
}

#[test]
fn comment_place_never_guesses() {
    let rows: [Row; 27] = [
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
        ("equal ones, counted", &["Yes", "[Yes]", "Yes"], &["New", "Yes", "Yes", "Yes"]),
        ("a short last one, one put after it", &["A", "[Two]"], &["A", "Two", "B"]),
        ("a short one split", &["A", "Two [long words] here", "B"], &["A", "Two long", " words here", "B"]),
        ("a table: its row deleted, an equal answer in another", &["Ann", "", "Bob", "[Yes]"], &["Ann", "Yes"]),
        ("a table: a row put in between", &["Ann", "[No]", "Bob", ""], &["Ann", "Yes", "Cid", "No", "Bob", ""]),
        (
            "a table with an owner in every row: two cells changed",
            &["Roof", "[]", "James", "Door", "x", "James"],
            &["Roof", "x", "James", "Door", "", "James"],
        ),
        (
            "a table with an owner in every row: two answers swapped",
            &["Roof", "[Yes]", "James", "Door", "No", "James"],
            &["Roof", "No", "James", "Door", "Yes", "James"],
        ),
        (
            "another sentence that begins and ends the same",
            &["A", "[The plan is bad and must be stopped.]", "B"],
            &["A", "The cat sat on the mat.", "B"],
        ),
        ("another sentence that begins the same", &["A", "[We should not sell the house this year.]", "B"], &["A", "We had lunch", "B"]),
        ("another short word", &["A", "[Yes]", "B"], &["A", "Yak", "B"]),
        (
            "most of it deleted",
            &["A", "[Much longer than the other one here", "End] of it all still stands here", "B"],
            &["A", "End of it all still stands here", "B"],
        ),
        (
            "the second of its two sentences is another one",
            &["A", "[The first line is the same as before", "The plan is bad and must be stopped.]", "B"],
            &["A", "The first line is the same as before", "The cat sat on the mat.", "B"],
        ),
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

/// One row of a made-up table: its number, and its cells (a title first).
type Line = (usize, Vec<String>);

/// How many equal paragraphs, in the same order, the first `i` of `a` and the first `j` of `b` have.
fn equal_ones(a: &[&str], b: &[&str]) -> Vec<Vec<usize>> {
    let mut most = vec![vec![0; b.len() + 1]; a.len() + 1];
    for (i, x) in a.iter().enumerate() {
        for (j, y) in b.iter().enumerate() {
            most[i + 1][j + 1] = if x == y { most[i][j] + 1 } else { most[i][j + 1].max(most[i + 1][j]) };
        }
    }
    most
}

/// Whether a smallest change from `a` to `b` leaves `a[i]` at `b[j]`, unchanged or edited. Such an
/// answer is fair even if the table was changed in another way: the texts can't tell.
fn smallest_change(a: &[&str], b: &[&str], i: usize, j: usize) -> bool {
    let back = |t: &[&str]| t.iter().rev().map(ToString::to_string).collect::<Vec<_>>();
    let (ra, rb) = (back(a), back(b));
    let (ra, rb): (Vec<&str>, Vec<&str>) = (ra.iter().map(String::as_str).collect(), rb.iter().map(String::as_str).collect());
    let (front, end) = (equal_ones(a, b), equal_ones(&ra, &rb));
    front[i][j] + end[a.len() - 1 - i][b.len() - 1 - j] + usize::from(a[i] == b[j]) == front[a.len()][b.len()]
}

#[test]
fn comment_place_small_tables_know_a_fair_answer() {
    let (a, b) = (["T0", "", "Mia", "T1", "No", "Mia"], ["T0", "No", "Mia"]);
    assert!(smallest_change(&a, &b, 5, 2), "the row's beginning may have been deleted");
    assert!(!smallest_change(&["T0", "No", "T1", ""], &["T0", "Yes", "T2", "No", "T1", ""], 3, 1), "another row's cell");
}

/// Thousands of small tables, always the same ones, with one or two changes. A comment on a cell
/// never lands on a cell of another row or column (unless the texts can't tell), and is never
/// called gone while its cell is there.
fn small_tables(changes: &[&str]) {
    let mut seed = 495_u64;
    let mut dice = |sides: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        usize::try_from(seed % sides as u64).unwrap_or(0)
    };
    let one_other = changes == ["other"];
    let (mut right, mut wrong, mut lost) = (0, Vec::new(), Vec::new());
    for _ in 0..5000 {
        let columns = 2 + dice(2);
        let owners = [["James", "James"], ["James", "Mia"], ["James", ""]][dice(3)];
        let line = |number: usize, dice: &mut dyn FnMut(usize) -> usize| -> Line {
            let mut cells = vec![format!("T{number}"), ["Yes", "No", ""][dice(3)].to_string()];
            if columns == 3 {
                cells.push(owners[dice(2)].to_string());
            }
            (number, cells)
        };
        let old: Vec<Line> = (0..2 + dice(4)).map(|i| line(i, &mut dice)).collect();
        let (row, column) = (dice(old.len()), 1 + dice(columns - 1));
        let mut new = old.clone();
        for change in 0..=(if one_other { 0 } else { dice(2) }) {
            let at = dice(new.len());
            match changes[dice(changes.len())] {
                "answer" => new[at].1[1] = ["Yes", "No", ""][dice(3)].to_string(),
                // Any cell but the comment's own, titles too.
                "other" => {
                    let cell = dice(columns);
                    let cell = if at == row && cell == column { 0 } else { cell };
                    new[at].1[cell] = ["Yes", "No", "", "James", "New"][dice(5)].to_string();
                }
                "add" => new.insert(at + dice(2), line(100 + change, &mut dice)),
                "remove" if new.len() > 1 => drop(new.remove(at)),
                "remove" => {}
                _ => {
                    let moved = new.remove(at);
                    new.insert(dice(new.len() + 1), moved);
                }
            }
        }
        let cells = |t: &[Line]| -> Vec<String> { t.iter().flat_map(|(_, c)| c.clone()).collect() };
        let (a, b) = (cells(&old), cells(&new));
        let (a, b): (Vec<&str>, Vec<&str>) = (a.iter().map(String::as_str).collect(), b.iter().map(String::as_str).collect());
        let para = row * columns + column;
        let own = new.iter().position(|(n, _)| *n == old[row].0).map(|r| r * columns + column);
        let span = Span { start: Spot { para, at: 0 }, end: Spot { para, at: a[para].chars().count() } };
        match find(&a, &b, span) {
            Found::At(now) if own == Some(now.start.para) && now.end.para == now.start.para => right += 1,
            Found::At(now) if now.end.para == now.start.para && smallest_change(&a, &b, para, now.start.para) => {}
            Found::Gone if own.is_none_or(|own| b[own] != a[para]) => {}
            Found::Unsure => lost.push(format!("cell {para} of {a:?} -> {b:?}")),
            found => wrong.push(format!("cell {para} of {a:?} -> {found:?} of {b:?}")),
        }
    }
    let shortest = |of: &[String]| of.iter().min_by_key(|w| w.len()).cloned();
    assert!(wrong.is_empty(), "{} wrong, {right} right, for example {:?}", wrong.len(), shortest(&wrong));
    assert!(right > 2500, "more than half are found: {right}");
    assert!(!one_other || right == 5000, "one other cell changed: {right} of 5000, for example {:?}", shortest(&lost));
}

#[test]
fn comment_place_small_tables_answers_changed() {
    small_tables(&["answer"]);
}

#[test]
fn comment_place_small_tables_rows_changed() {
    small_tables(&["answer", "add", "remove", "move"]);
}

/// What happens most: the writer changes one cell somewhere else. Every comment is followed.
#[test]
fn comment_place_small_tables_one_other_cell_changed() {
    small_tables(&["other"]);
}
