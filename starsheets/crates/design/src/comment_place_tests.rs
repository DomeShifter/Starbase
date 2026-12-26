//! Card 495: where a comment goes when the text it is on has changed. The comment is marked with
//! [ ] in both texts, so each row shows what a person would see.
use crate::comment_place::{Found, Span, Spot, find};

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
    let rows: [Row; 35] = [
        (
            "a blank line below, and more changed under that",
            &["Intro", "Two of [these words] are here", "", "Last line here", "End"],
            &["Intro", "Two of [these words] are there", "", "Last line here, too", "End"],
        ),
        ("untouched", &["One", "Two [words] here"], &["One", "Two [words] here"]),
        ("only the end of a line", &["One", "Two words[", "]are here"], &["Zero", "One", "Two words[", "]are here"]),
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
        ("one put after a short last one", &["A", "[Two]"], &["A", "[Two]", "B"]),
        ("one put above equal ones", &["Yes", "[Yes]", "Yes"], &["New", "Yes", "[Yes]", "Yes"]),
        ("one put after an equal one further on", &["[Yes]", "A", "Yes"], &["[Yes]", "A", "Yes", "Yes"]),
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
    let rows: [Row; 7] = [
        ("its paragraph deleted", &["One", "Two [words] here", "End"], &["One", "End"]),
        ("its words deleted", &["One", "Two [words] here"], &["One", "Two  here"]),
        ("deleted with the words around it", &["One", "Two [words] here now"], &["One", "Two now"]),
        ("its paragraph emptied", &["One", "[Two words here]", "End"], &["One", "", "End"]),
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
    let rows: [Row; 41] = [
        (
            "a line below that is there twice, and more changed under that",
            &["Intro", "Two of [these words] are here", "Yes", "Last line here", "Yes", "End"],
            &["Intro", "Two of these words are there", "Yes", "Last line here, too", "Yes", "End"],
        ),
        ("equal ones, one too many", &["Yes", "[Yes]", "Yes"], &["Yes", "Yes"]),
        ("equal ones, one more", &["[Yes]", "Yes"], &["Yes", "Yes", "Yes"]),
        ("which of two words went", &["A", "very [very] good"], &["A", "very good"]),
        ("the first of two words, one went", &["A", "[very] very good"], &["A", "very good"]),
        ("one of two equal ones changed", &["Summary", "[Summary]"], &["Summary", "Intro"]),
        ("only the empty line before it is the same", &["A", "", "[Yes]"], &["B", "C", "", "Yes"]),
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
        ("two put after a short last one", &["A", "[Two]"], &["A", "Two", "B", "C"]),
        (
            "a list: its line deleted, a line moved there",
            &["Please pay invoice number 1021", "Please pay invoice number 1022", "[Please pay invoice number 1005]"],
            &["Please pay invoice number 1022", "Please pay invoice number 1021"],
        ),
        ("a list: the same with short lines", &["Step 21", "Step 22", "[Step 5]"], &["Step 22", "Step 21"]),
        ("a list: its line deleted, the next one twice", &["[Step 16]", "Step 14"], &["Step 14", "Step 14"]),
        (
            "a list: its line deleted, a new one among moved ones",
            &[
                "Please pay invoice number 1006",
                "Please pay invoice number 1019",
                "Please pay invoice number 1003",
                "[Please pay invoice number 1015]",
            ],
            &["Please pay invoice number 1003", "Please pay invoice number 1021", "Please pay invoice number 1006", "Please pay invoice number 1019"],
        ),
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
        // Something stands in its place: that may be its text, edited.
        ("replaced", &["One", "Two [words] here"], &["One", "Two stuff here"]),
        (
            "one word replaced before, inside and after it",
            &["A", "All participants met: two [participants in the group] slept, other participants read.", "B"],
            &["A", "All people met: two people in the group slept, other people read.", "B"],
        ),
        ("its capitals changed", &["A", "Two of [these words] are here", "B"], &["A", "Two of THESE WORDS are here", "B"]),
        ("deleted, and a word further on too", &["A", "Two of [these] words are here", "B"], &["A", "Two of words here", "B"]),
        ("only the end of a line, and that line edited", &["A", "Two words[", "]are here", "B"], &["A", "Two more", "are here", "B"]),
        ("only the end of a line, and a line put in there", &["A", "Two words[", "]are here", "B"], &["A", "Two words", "More", "are here", "B"]),
        ("only empty lines, one gone", &["A", "[", "]", "B"], &["A", "", "B"]),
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

/// The same numbers in every run.
struct Dice(u64);

impl Dice {
    fn roll(&mut self, sides: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        usize::try_from(self.0 % sides as u64).unwrap_or(0)
    }

    fn one<'a>(&mut self, of: &[&'a str]) -> &'a str {
        of[self.roll(of.len())]
    }
}

/// A text of rows; each has its place in the old text (none: it is new) and its cells.
type Rows = Vec<(Option<usize>, Vec<String>)>;

/// What became of the comments.
#[derive(Default)]
struct Tally {
    right: usize,
    /// Can't tell.
    lost: Vec<String>,
    /// Those of them that don't stand beside a new equal one.
    unclear: Vec<String>,
    wrong: Vec<String>,
}

impl Tally {
    /// A comment on a whole cell. Wrong is: another cell, unless a smallest change says so; ever the
    /// unchanged words of another old cell, when they are other words (an empty one has only its
    /// place to go by); gone while its cell is there. A long line that is there once, before and now,
    /// is the same line wherever it is (decided).
    fn add(&mut self, old: &Rows, new: &Rows, columns: usize, para: usize) {
        let flat = |t: &Rows| -> Vec<String> { t.iter().flat_map(|(_, c)| c.clone()).collect() };
        let (a, b) = (flat(old), flat(new));
        let (a, b): (Vec<&str>, Vec<&str>) = (a.iter().map(String::as_str).collect(), b.iter().map(String::as_str).collect());
        let own = new.iter().position(|(o, _)| *o == Some(para / columns)).map(|r| r * columns + para % columns);
        let another = |n: usize| new[n / columns].0.is_some_and(|o| a[o * columns + n % columns] == b[n]) && b[n] != a[para] && !a[para].is_empty();
        let times = |t: &[&str]| t.iter().filter(|x| **x == a[para]).count();
        let moved = |n: usize| b[n] == a[para] && a[para].chars().count() >= 20 && times(&a) == 1 && times(&b) == 1;
        let span = Span { start: Spot { para, at: 0 }, end: Spot { para, at: a[para].chars().count() } };
        match find(&a, &b, span) {
            Found::At(now) if own == Some(now.start.para) && now.end.para == now.start.para => self.right += 1,
            Found::At(Span { start, end }) if start.para == end.para && !another(start.para) && smallest_change(&a, &b, para, start.para) => {}
            Found::At(Span { start, end }) if start.para == end.para && moved(start.para) => {}
            Found::Gone if own.is_none_or(|own| b[own] != a[para]) => {}
            Found::Unsure => {
                self.lost.push(format!("{para} of {a:?} -> {b:?}"));
                if times(&b) != times(&a) + 1 {
                    self.unclear.push(format!("{para} of {a:?} -> {b:?}"));
                }
            }
            found => self.wrong.push(format!("{para} of {a:?} -> {found:?} of {b:?}")),
        }
    }

    fn check(&self) {
        assert!(self.wrong.is_empty(), "{} wrong, {} right, for example {:?}", self.wrong.len(), self.right, shortest(&self.wrong));
    }
}

fn shortest(of: &[String]) -> Option<&String> {
    of.iter().min_by_key(|w| w.len())
}

/// One change to whole rows.
fn change_rows(new: &mut Rows, change: &str, added: Vec<String>, dice: &mut Dice) {
    let at = dice.roll(new.len() + 1);
    match change {
        "add" => new.insert(at, (None, added)),
        _ if new.len() < 2 => {}
        "remove" => drop(new.remove(at.min(new.len() - 1))),
        _ => {
            let moved = new.remove(at.min(new.len() - 1));
            new.insert(dice.roll(new.len() + 1), moved);
        }
    }
}

/// 5000 small tables with one or two changes: a title in each row, an answer, sometimes an owner.
fn small_tables(changes: &[&str], most: usize) -> Tally {
    let (mut dice, mut tally) = (Dice(495), Tally::default());
    for _ in 0..5000 {
        let columns = 2 + dice.roll(2);
        let owners = [["James", "James"], ["James", "Mia"], ["James", ""]][dice.roll(3)];
        let line = |number: usize, dice: &mut Dice| {
            let cells = [format!("T{number}"), dice.one(&["Yes", "No", ""]).to_string(), dice.one(&owners).to_string()];
            cells[..columns].to_vec()
        };
        let old: Rows = (0..2 + dice.roll(4)).map(|i| (Some(i), line(i, &mut dice))).collect();
        let (row, column) = (dice.roll(old.len()), 1 + dice.roll(columns - 1));
        let mut new = old.clone();
        for change in 0..=dice.roll(most) {
            let at = dice.roll(new.len());
            match dice.one(changes) {
                "answer" => new[at].1[1] = dice.one(&["Yes", "No", ""]).to_string(),
                // Any cell but the comment's own, titles too.
                "other" => {
                    let cell = dice.roll(columns);
                    let cell = if at == row && cell == column { 0 } else { cell };
                    new[at].1[cell] = dice.one(&["Yes", "No", "", "James", "New"]).to_string();
                }
                rows => {
                    let added = line(100 + change, &mut dice);
                    change_rows(&mut new, rows, added, &mut dice);
                }
            }
        }
        tally.add(&old, &new, columns, row * columns + column);
    }
    tally
}

/// 5000 short lists of lines, with one to `most` changes. `kind`: how each line reads.
fn small_lists(kind: fn(&mut Dice) -> String, changes: &[&str], most: usize) -> Tally {
    let (mut dice, mut tally) = (Dice(495), Tally::default());
    for _ in 0..5000 {
        let old: Rows = (0..2 + dice.roll(6)).map(|i| (Some(i), vec![kind(&mut dice)])).collect();
        let mut new = old.clone();
        for _ in 0..=dice.roll(most) {
            match dice.one(changes) {
                "edit" => {
                    let at = dice.roll(new.len());
                    new[at].1[0].push_str(" more");
                }
                rows => {
                    let added = vec![kind(&mut dice)];
                    change_rows(&mut new, rows, added, &mut dice);
                }
            }
        }
        let para = dice.roll(old.len());
        tally.add(&old, &new, 1, para);
    }
    tally
}

/// Lines that are much alike, short and long, and ordinary ones.
const KINDS: [fn(&mut Dice) -> String; 3] = [
    |dice| format!("Step {}", 1 + dice.roll(29)),
    |dice| format!("Please pay invoice number {}", 1001 + dice.roll(29)),
    |dice| {
        dice.one(&["", "", "Yes", "No", "Intro", "To do", "Call Ann", "The first long line of text here", "We all agreed on this last week"])
            .to_string()
    },
];

#[test]
fn comment_place_small_tables_answers_changed() {
    let tally = small_tables(&["answer"], 2);
    tally.check();
    assert!(tally.right > 3500, "most are found: {}", tally.right);
}

#[test]
fn comment_place_small_tables_rows_changed() {
    let tally = small_tables(&["answer", "add", "remove", "move"], 2);
    tally.check();
    assert!(tally.right > 2500, "more than half are found: {}", tally.right);
}

/// What happens most: the writer changes one cell somewhere else. Every comment is followed.
#[test]
fn comment_place_small_tables_one_other_cell_changed() {
    let tally = small_tables(&["other"], 1);
    tally.check();
    assert_eq!(tally.right, 5000, "for example {:?}", shortest(&tally.lost));
}

#[test]
fn comment_place_small_lists_lines_changed() {
    for (kind, least) in KINDS.into_iter().zip([1500, 3000, 1500]) {
        let tally = small_lists(kind, &["add", "remove", "move", "edit"], 3);
        tally.check();
        assert!(tally.right > least, "found: {}", tally.right);
    }
}

/// The writer types one new line anywhere: only a comment beside a new equal line may be lost.
#[test]
fn comment_place_small_lists_one_new_line() {
    for kind in KINDS {
        let tally = small_lists(kind, &["add"], 1);
        tally.check();
        assert!(tally.unclear.is_empty(), "{} lost, for example {:?}", tally.unclear.len(), shortest(&tally.unclear));
        assert!(tally.right > 4600, "nearly all are found: {}", tally.right);
    }
}
