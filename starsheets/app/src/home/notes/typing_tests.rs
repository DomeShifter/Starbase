//! Card 700, part 7: the open note is written into the notebook while somebody types, so that a page that ends loses the
//! last seconds at most.

use super::book::{Item, State};
use super::state::{Closing, Eyes, Notes, Response, TYPED_IS_NEW};
use super::unsaved_tests::{Line, Server, answer, done, frame, look, open_note, page, settle};

/// One frame of the page as it runs.
pub(super) fn tick(n: &mut Notes, s: &mut Server, line: Line, now: f64) -> &'static str {
    n.write_open(now, Eyes::Here);
    frame(n, s, line, now)
}

/// The page runs from `from` for `secs`.
pub(super) fn run(n: &mut Notes, s: &mut Server, from: f64, secs: usize) -> Vec<&'static str> {
    (0..secs * 5).map(|i| tick(n, s, Line::Fine, from + i as f64 / 5.0)).filter(|w| !w.is_empty()).collect()
}

fn write(n: &mut Notes, text: &str) {
    n.editor.as_mut().unwrap().text = text.into();
}

fn opened() -> (Notes, Server) {
    let (mut n, s) = page();
    open_note(&mut n, "a");
    (n, s)
}

fn row(words: &str) -> Item {
    (false, words.into())
}

/// Note "a" as a checklist, open.
fn opened_list(rows: &[&str]) -> (Notes, Server) {
    let (mut n, mut s) = page();
    let rows: Vec<Item> = rows.iter().map(|r| row(r)).collect();
    assert!(n.book.as_mut().unwrap().edit_list("a", "Milk", &rows, "t2"));
    n.dirty = true;
    settle(&mut n, &mut s);
    open_note(&mut n, "a");
    (n, s)
}

/// (title, text or rows) of every note that isn't in the Bin.
pub(super) fn all(s: &Server) -> Vec<String> {
    let words = |v: &serde_json::Value| match v["items"].as_array().filter(|i| !i.is_empty()) {
        Some(rows) => rows.iter().map(|r| r[1].as_str().unwrap()).collect::<Vec<_>>().join("|"),
        None => v["text"].as_str().unwrap().to_string(),
    };
    s.notes().iter().filter(|x| x["state"] != "binned").map(|x| format!("{}: {}", x["title"].as_str().unwrap(), words(x))).collect()
}

#[test]
fn notes_typing_is_saved_at_a_pause_and_the_note_stays_as_it_is() {
    let (mut n, mut s) = opened();
    write(&mut n, "words and more ");
    for t in [0.0, 0.5, 1.4] {
        assert_eq!(tick(&mut n, &mut s, Line::Fine, t), "", "{t}");
    }
    assert!(n.unsaved_work());
    assert_eq!(tick(&mut n, &mut s, Line::Fine, 1.6), "save");
    assert_eq!(s.text("a").as_deref(), Some("words and more"));
    let e = n.editor.as_ref().unwrap();
    assert_eq!((e.text.as_str(), e.fields), ("words and more ", (0, 0)), "still open, the space and Ctrl+Z are there");
    assert!(!n.unsaved_work(), "nothing to lose: closing doesn't ask");
    assert_eq!(run(&mut n, &mut s, 2.0, 30), [""; 0], "once");
    done(&mut n, &mut s);
    assert_eq!(all(&s), ["Milk: words and more", "Eggs: six"]);
}

#[test]
fn notes_typing_without_a_pause_is_saved_every_ten_seconds() {
    let (mut n, mut s) = opened();
    let (mut text, mut saves) = ("words".to_string(), 0);
    for i in 0..200 {
        text.push_str("abcdefghij".get(i % 10..=i % 10).unwrap());
        write(&mut n, &text);
        saves += usize::from(tick(&mut n, &mut s, Line::Fine, i as f64 / 5.0) == "save");
        assert!(text.len() - s.text("a").unwrap().len() <= 51, "more than ten seconds are not saved");
    }
    assert!((3..=4).contains(&saves), "{saves} saves in 40 seconds");
}

/// Another tab: at once.
#[test]
fn notes_typing_is_saved_when_the_tab_is_hidden() {
    let (mut n, mut s) = opened();
    write(&mut n, "words!");
    n.write_open(0.0, Eyes::Hidden);
    assert_eq!(frame(&mut n, &mut s, Line::Fine, 0.0), "save");
    assert_eq!(s.text("a").as_deref(), Some("words!"));
}

/// A hidden tab draws nothing: what the last frame said of the pointer and the keys stands still.
#[test]
fn notes_typing_a_hidden_tab_saves_and_takes_answers() {
    let ctx = egui::Context::default();
    let (mut n, mut s) = opened_list(&["one", "two"]);
    n.busy = true;
    let e = n.editor.as_mut().unwrap();
    e.items[0].1 = "one!".into();
    e.new_item = "three".into();
    s.other(|b| b.notes[1].text = "theirs".into());
    let version = n.version.clone();
    let (_, save, _) = n.unseen(&ctx, vec![], 0.0);
    let refused = s.put(&version, save.expect("goes at once"));
    assert!(matches!(refused, Response::Newer(..)));
    let version = s.book.clone();
    let (_, save, _) = n.unseen(&ctx, vec![("f1".into(), refused)], 1.0);
    let saved = s.put(&version, save.expect("with theirs"));
    n.unseen(&ctx, vec![("f1".into(), saved)], 2.0);
    assert_eq!(all(&s), ["Milk: one!|two|three", "Eggs: theirs"]);
    assert!(!n.unsaved_work());
}

/// Words in "List item" are no row until Enter or Done, except when the tab is hidden: then they are entered, as with Enter.
#[test]
fn notes_typing_a_row_not_entered_is_only_saved_when_the_tab_is_hidden() {
    let ctx = egui::Context::default();
    let hide = |n: &mut Notes, s: &mut Server| {
        let mut answers = vec![];
        for t in 0..5 {
            let (_, save, _) = n.unseen(&ctx, std::mem::take(&mut answers), f64::from(t));
            // `n.version` is the one the save was made from, also after a refused one.
            answers.extend(save.map(|save| ("f1".to_string(), s.put(&n.version.clone(), save))));
        }
    };
    let of = |n: &Notes| {
        let e = n.editor.as_ref().unwrap();
        (e.new_item.clone(), e.items.iter().map(|i| i.1.clone()).collect::<Vec<_>>().join("|"))
    };
    for theirs in [false, true] {
        let (mut n, mut s) = opened_list(&["one"]);
        n.editor.as_mut().unwrap().new_item = "mil".into();
        assert_eq!(run(&mut n, &mut s, 0.0, 15), [""; 0], "looked at: it waits for Enter");
        assert!(n.unsaved_work(), "leaving asks");
        if theirs {
            s.other(|b| b.notes[0].items.push(row("bread")));
        }
        hide(&mut n, &mut s);
        let rows = if theirs { "one|bread|mil" } else { "one|mil" };
        assert_eq!((all(&s)[0].clone(), of(&n)), (format!("Milk: {rows}"), (String::new(), rows.into())));
        assert!(!n.unsaved_work());
        done(&mut n, &mut s);
        assert_eq!(all(&s)[0], format!("Milk: {rows}"));
    }
    // One being composed is left alone, and so is one that is too long or for which there is no room: leaving asks.
    use super::book::{MAX_ITEM, MAX_ITEMS};
    let full = vec!["one"; MAX_ITEMS];
    let cases: [(&[&str], String, bool); 3] =
        [(&["one"], "mil".into(), true), (&["one"], "é".repeat(MAX_ITEM + 1), false), (&full, "mil".into(), false)];
    for (rows, words, composing) in cases {
        let (mut n, mut s) = opened_list(rows);
        n.editor.as_mut().unwrap().new_item.clone_from(&words);
        n.composing = composing;
        hide(&mut n, &mut s);
        assert_eq!(all(&s)[0], format!("Milk: {}", rows.join("|")));
        assert!(of(&n) == (words, rows.join("|")) && n.unsaved_work());
    }
}

/// M1: their title came in while a row was half typed, so the open note doesn't show it yet. My next words don't undo it.
#[test]
fn notes_typing_never_puts_an_old_title_over_theirs() {
    let (mut n, mut s) = opened_list(&["one", "two"]);
    let e = n.editor.as_mut().unwrap();
    e.items[0].1 = "one!".into();
    e.new_item = "thr".into();
    s.other(|b| b.notes[0].title = "Oat milk".into());
    look(&mut n, &s);
    run(&mut n, &mut s, 0.0, 5);
    assert_eq!(all(&s)[0], "Oat milk: one!|two");
    for (i, words) in ["one!!", "one!!!"].into_iter().enumerate() {
        n.editor.as_mut().unwrap().items[0].1 = words.into();
        run(&mut n, &mut s, 10.0 * (i + 1) as f64, 5);
        assert_eq!(all(&s), [format!("Oat milk: {words}|two"), "Eggs: six".into()]);
    }
}

/// M2: saved at a pause, then deleted by somebody who hadn't seen it.
#[test]
fn notes_typing_in_a_note_deleted_after_a_pause_is_a_new_note() {
    for gone in [false, true] {
        let (mut n, mut s) = opened();
        write(&mut n, "words and more");
        run(&mut n, &mut s, 0.0, 5);
        s.other(|b| if gone { b.notes.retain(|x| x.id != "a") } else { b.notes[0].state = State::Binned });
        look(&mut n, &s);
        n.said = None;
        done(&mut n, &mut s);
        assert_eq!(all(&s).iter().filter(|x| *x == "Milk: words and more").count(), 1, "gone {gone}: {:?}", all(&s));
        assert_eq!(n.said.as_deref(), Some(TYPED_IS_NEW), "gone {gone}");
    }
}

/// M3: a slip (everything selected, one letter typed) is not saved by itself.
#[test]
fn notes_typing_a_note_that_lost_most_of_its_words_waits_for_done() {
    for (words, after) in [("", None), ("x", Some("x")), ("wo", Some("wo"))] {
        for eyes in [Eyes::Here, Eyes::Hidden] {
            let (mut n, mut s) = page();
            super::unsaved_tests::type_in(&mut n, "a", "one two three four five");
            settle(&mut n, &mut s);
            open_note(&mut n, "a");
            write(&mut n, "one two three four five, six");
            run(&mut n, &mut s, 0.0, 5);
            let e = n.editor.as_mut().unwrap();
            e.text = words.into();
            if words.is_empty() {
                e.title.clear();
            }
            for t in 10..60 {
                n.write_open(t.into(), eyes);
                assert_eq!(frame(&mut n, &mut s, Line::Fine, t.into()), "", "{words:?} {eyes:?}");
            }
            assert!(n.unsaved_work(), "closing the page asks: {words:?} {eyes:?}");
            assert_eq!(s.text("a").as_deref(), Some("one two three four five, six"));
            done(&mut n, &mut s);
            assert_eq!(s.text("a").as_deref(), after, "{words:?} {eyes:?}");
        }
    }
    // Written anew in other words, or rows in another order: that is typing.
    let (mut n, mut s) = opened_list(&["one two three", "four five six"]);
    n.editor.as_mut().unwrap().items.reverse();
    run(&mut n, &mut s, 0.0, 5);
    assert_eq!(all(&s)[0], "Milk: four five six|one two three");
}

/// M3: a slip is still one when the save before it is refused: it is not laid into the merged notebook.
#[test]
fn notes_typing_a_slip_does_not_go_along_with_a_refused_save() {
    let (mut n, mut s) = opened();
    write(&mut n, "words and a long list of things for the week");
    s.other(|b| b.notes[1].text = "theirs".into());
    n.write_open(0.0, Eyes::Here);
    n.write_open(2.0, Eyes::Here);
    let version = n.version.clone();
    let save = n.unseen(&egui::Context::default(), vec![], 2.0).1.expect("the words before the slip");
    write(&mut n, "x");
    let refused = s.put(&version, save);
    assert!(matches!(refused, Response::Newer(..)));
    answer(&mut n, refused);
    run(&mut n, &mut s, 3.0, 20);
    assert_eq!(all(&s), ["Milk: words and a long list of things for the week", "Eggs: theirs"]);
    assert!(n.unsaved_work(), "closing the page asks");
    done(&mut n, &mut s);
    assert_eq!(all(&s), ["Milk: x", "Eggs: theirs"]);
}

/// M3: these are no slips, and are saved by themselves: taking words out step by step, and writing anew at length.
#[test]
fn notes_typing_what_is_no_slip_is_saved() {
    let long = "one two three four five six seven eight nine ten";
    let steps: [&[&str]; 2] = [
        &["one two three four five six seven", "one two three four", "one two three"],
        &["Bread, butter, a kilo of flour, yeast, salt and jam for Sunday"],
    ];
    for steps in steps {
        let (mut n, mut s) = page();
        super::unsaved_tests::type_in(&mut n, "a", long);
        settle(&mut n, &mut s);
        open_note(&mut n, "a");
        for (i, text) in steps.iter().enumerate() {
            write(&mut n, text);
            run(&mut n, &mut s, 100.0 * i as f64, 5);
            assert_eq!(s.text("a").as_deref(), Some(text.trim()), "{text}");
        }
    }
    // A shorter title is no slip, and doesn't hold back the rest of the note.
    let (mut n, mut s) = opened();
    n.editor.as_mut().unwrap().title = "Oat".into();
    write(&mut n, "words and more");
    run(&mut n, &mut s, 0.0, 5);
    assert_eq!(all(&s)[0], "Oat: words and more");
}

/// M3: a long paste was saved and then undone: what is typed after that is saved too.
#[test]
fn notes_typing_goes_on_being_saved_after_an_undone_paste() {
    let (mut n, mut s) = opened();
    let pasted = format!("words {}", "pasted lines ".repeat(20));
    write(&mut n, &pasted);
    run(&mut n, &mut s, 0.0, 5);
    assert_eq!(s.text("a").as_deref(), Some(pasted.trim()));
    write(&mut n, "words");
    run(&mut n, &mut s, 100.0, 5);
    write(&mut n, "words and a good sentence after it");
    run(&mut n, &mut s, 200.0, 20);
    assert_eq!(s.text("a").as_deref(), Some("words and a good sentence after it"));
}

/// An emptied note goes to the Bin with the most that was in the notebook since it was opened, or since
/// somebody else's words came in: older words never stand over their newer ones.
#[test]
fn notes_typing_an_emptied_note_is_in_the_bin_with_its_fullest_text() {
    let three = "Milk and bread for the week\n\nFlour, yeast and salt\n\nJam for Sunday";
    let two = "Milk and bread for the week\n\nFlour, yeast and salt";
    for theirs in [false, true] {
        let (mut n, mut s) = opened();
        for (i, text) in [three, two, "Milk and bread for the week", "Milk and bread"].into_iter().enumerate() {
            write(&mut n, text);
            run(&mut n, &mut s, 100.0 * i as f64, 5);
            assert_eq!(s.text("a").as_deref(), Some(text));
        }
        if theirs {
            s.other(|b| b.notes[0].text = "Milk!".into());
            look(&mut n, &s);
            assert_eq!(n.editor.as_ref().unwrap().text, "Milk!");
        }
        let e = n.editor.as_mut().unwrap();
        (e.title, e.text) = Default::default();
        done(&mut n, &mut s);
        let note = s.notes().into_iter().find(|x| x["id"] == "a").unwrap();
        assert_eq!(
            (&note["state"], &note["title"], &note["text"]),
            (&"binned".into(), &"Milk".into(), &(if theirs { "Milk!" } else { three }).into()),
            "theirs {theirs}"
        );
    }
}

/// Both wrote in the text and the dialog goes on in the copy: emptied, the copy is in the Bin with its own words.
#[test]
fn notes_typing_an_emptied_copy_is_in_the_bin_with_its_own_words() {
    let (mut n, mut s) = opened();
    write(&mut n, "words and a long list of things for the week");
    run(&mut n, &mut s, 0.0, 5);
    write(&mut n, "words and a long list of things");
    s.other(|b| b.notes[0].text = "theirs".into());
    run(&mut n, &mut s, 100.0, 5);
    let e = n.editor.as_mut().unwrap();
    assert!(e.id != "a" && e.text == "words and a long list of things", "{} {}", e.id, e.text);
    let id = e.id.clone();
    (e.title, e.text) = Default::default();
    done(&mut n, &mut s);
    let note = s.notes().into_iter().find(|x| x["id"] == *id).unwrap();
    assert_eq!((&note["state"], &note["text"]), (&"binned".into(), &"words and a long list of things".into()));
    assert_eq!(s.text("a").as_deref(), Some("theirs"));
}

/// M4: a note emptied bit by bit, with pauses: the Bin has the words it was opened with, or theirs if those were more.
#[test]
fn notes_typing_an_emptied_note_is_in_the_bin_as_it_was_opened() {
    for delete in [false, true] {
        for theirs in [false, true] {
            let (mut n, mut s) = page();
            super::unsaved_tests::type_in(&mut n, "a", "one two three");
            settle(&mut n, &mut s);
            open_note(&mut n, "a");
            write(&mut n, "one two");
            run(&mut n, &mut s, 0.0, 5);
            if theirs {
                s.other(|b| b.notes[0].text = "one two, theirs".into());
                look(&mut n, &s);
            }
            let e = n.editor.as_mut().unwrap();
            (e.title, e.text) = Default::default();
            n.dirty = false;
            assert!(n.close_note(if delete { Closing::Delete } else { Closing::Done }));
            settle(&mut n, &mut s);
            let note = s.notes().into_iter().find(|x| x["id"] == "a").unwrap();
            let words = if theirs { "one two, theirs" } else { "one two three" };
            assert_eq!(
                (&note["state"], &note["title"], &note["text"]),
                (&"binned".into(), &"Milk".into(), &words.into()),
                "delete {delete}, theirs {theirs}"
            );
            assert!(!n.unsaved_work() && n.problem().is_none());
        }
    }
}

/// A row or a label not entered yet doesn't hold back the rest of the note.
#[test]
fn notes_typing_goes_on_beside_a_row_that_is_half_typed() {
    let (mut n, mut s) = opened_list(&["one"]);
    let e = n.editor.as_mut().unwrap();
    e.items[0].1 = "one!".into();
    (e.new_item, e.new_label) = ("tw".into(), "ho".into());
    run(&mut n, &mut s, 0.0, 5);
    assert_eq!(all(&s)[0], "Milk: one!");
    let e = n.editor.as_ref().unwrap();
    assert_eq!((e.new_item.as_str(), e.new_label.as_str()), ("tw", "ho"));
    assert!(n.unsaved_work(), "those are only here");
}

/// A space at the end or an empty row is no change, and no reason for a copy.
#[test]
fn notes_typing_a_space_at_the_end_is_no_change() {
    let (mut n, mut s) = opened();
    write(&mut n, "words \n");
    assert!(!n.unsaved_work());
    assert_eq!(run(&mut n, &mut s, 0.0, 5), [""; 0]);
    s.other(|b| b.notes[0].text = "theirs".into());
    look(&mut n, &s);
    done(&mut n, &mut s);
    assert_eq!(all(&s), ["Milk: theirs", "Eggs: six"]);
    let (mut n, mut s) = opened_list(&["one"]);
    n.editor.as_mut().unwrap().items.push(row(" "));
    assert!(!n.unsaved_work());
    assert_eq!(run(&mut n, &mut s, 0.0, 5), [""; 0]);
}

/// Both write in the same text, with pauses: one copy, not one for each pause.
#[test]
fn notes_typing_against_somebody_else_makes_one_copy() {
    let (mut n, mut s) = opened();
    let (mut mine, mut theirs) = ("words".to_string(), "words".to_string());
    for i in 0..20 {
        theirs.push_str(&format!(" t{i}"));
        s.other(|b| b.notes[0].text.clone_from(&theirs));
        mine.push_str(&format!(" m{i}"));
        write(&mut n, &mine);
        run(&mut n, &mut s, 10.0 * f64::from(i), 5);
    }
    assert_eq!(all(&s), [format!("Milk: {theirs}"), format!("Milk (copy): {mine}"), "Eggs: six".into()]);
    done(&mut n, &mut s);
    assert_eq!(s.notes().len(), 3);
}

/// Two pages type in one note, neither ever pauses.
#[test]
fn notes_typing_two_people_without_a_pause_lose_nothing() {
    let (mut a, mut s) = opened();
    let (mut b, _) = opened();
    let mut texts = ["words".to_string(), "words".to_string()];
    for i in 0..600 {
        for (who, n) in [&mut a, &mut b].into_iter().enumerate() {
            texts[who].push_str(&format!(" {}{i}", ["a", "b"][who]));
            write(n, &texts[who]);
            tick(n, &mut s, Line::Fine, f64::from(i) / 5.0 + who as f64);
        }
    }
    for n in [&mut a, &mut b] {
        run(n, &mut s, 200.0, 5);
        done(n, &mut s);
    }
    let [one, two] = texts;
    let mut want = [one, two].map(|t| all(&s).iter().filter(|x| x.ends_with(&format!(": {t}"))).count());
    want.sort_unstable();
    assert_eq!((want, s.notes().len()), ([1, 1], 3), "one copy, all words");
}

/// A label made in the open note is put in the list once: deleted by somebody else, it stays away.
#[test]
fn notes_typing_does_not_bring_back_a_label_they_deleted() {
    let (mut n, mut s) = opened();
    let e = n.editor.as_mut().unwrap();
    (e.labels, e.created) = (vec!["home".into()], vec!["home".into()]);
    run(&mut n, &mut s, 0.0, 5);
    assert!(s.book.contains("home"));
    // A row is half typed: the open note doesn't take theirs in yet.
    n.editor.as_mut().unwrap().new_label = "x".into();
    s.other(|b| assert!(b.delete_label("home", "t9")));
    look(&mut n, &s);
    write(&mut n, "words!");
    run(&mut n, &mut s, 10.0, 5);
    assert!(!s.book.contains("home"), "{}", s.book);
}

/// A large notebook is sent whole each time: not more often than every 30 seconds.
#[test]
fn notes_typing_in_a_large_notebook_is_saved_less_often() {
    let (mut n, mut s) = page();
    for i in 0..12 {
        assert!(n.book.as_mut().unwrap().add(&format!("x{i}"), "", &"x".repeat(99_000), "t1"));
    }
    n.dirty = true;
    settle(&mut n, &mut s);
    open_note(&mut n, "a");
    let mut saves = vec![];
    for i in 0..180 {
        let t = f64::from(i) / 2.0;
        // A pause now and then.
        if i % 6 == 0 {
            n.editor.as_mut().unwrap().text.push('x');
        }
        if tick(&mut n, &mut s, Line::Fine, t) == "save" {
            saves.push(t);
        }
    }
    assert!((3..=4).contains(&saves.len()) && saves.windows(2).all(|w| w[1] - w[0] >= 29.0), "{saves:?}");
}

/// A long time without the server: what is remembered of each try is what it changed, not the whole notebook.
#[test]
fn notes_typing_without_a_server_fills_no_memory() {
    let (mut n, mut s) = page();
    for i in 0..30 {
        assert!(n.book.as_mut().unwrap().add(&format!("x{i}"), "", &"x".repeat(99_000), "t1"));
    }
    n.dirty = true;
    settle(&mut n, &mut s);
    let whole = s.book.len();
    open_note(&mut n, "a");
    for i in 0..30 {
        write(&mut n, &format!("words {i}"));
        // One of them arrives, and only the answer is lost.
        let line = if i == 10 { Line::Lost } else { Line::Away };
        for t in 0..4 {
            tick(&mut n, &mut s, line, 100.0 * f64::from(i) + 20.0 * f64::from(t));
        }
    }
    let held: usize = n.known.iter().map(|k| k.0.len()).sum();
    assert!(held < whole * 5 / 2, "{held} bytes for a notebook of {whole}");
    run(&mut n, &mut s, 9000.0, 60);
    done(&mut n, &mut s);
    assert_eq!((s.text("a").as_deref(), s.notes().len()), (Some("words 29"), 32), "known as its own: no copy");
}

/// Pages that type, pause, lose answers and end at any moment: what a page called saved is there.
#[test]
fn notes_typing_pages_that_end_lose_only_what_was_not_saved() {
    for seed in 1..=60u32 {
        let mut dice = seed.wrapping_mul(2_654_435_761);
        let mut roll = |of: u32| {
            dice ^= dice << 13;
            dice ^= dice >> 17;
            dice ^= dice << 5;
            dice % of
        };
        let (_, mut s) = page();
        let mut words = 0;
        let fresh = |s: &Server| {
            let mut n = page().0;
            let book = super::book::Notebook::parse(s.book.as_bytes()).unwrap();
            answer(&mut n, Response::Opened(book, s.book.clone()));
            let id = n.book.as_ref().unwrap().active().next().map(|x| x.id.clone());
            if let Some(id) = id {
                open_note(&mut n, &id);
            }
            n
        };
        let mut pages = [(fresh(&s), vec![]), (fresh(&s), vec![])];
        for step in 0..400 {
            let who = roll(2) as usize;
            let (n, typed) = &mut pages[who];
            let now = f64::from(step) * 0.7;
            match roll(12) {
                0..=4 => {
                    if let Some(e) = &mut n.editor {
                        words += 1;
                        let word = format!("w{words}w");
                        if e.list {
                            e.new_item = word.clone()
                        } else {
                            e.text.push_str(&format!(" {word}"))
                        }
                        typed.push(word);
                    }
                }
                5 => look(n, &s),
                6 if roll(3) == 0 => {
                    n.close_note(Closing::Done);
                }
                7 if roll(6) == 0 => {
                    pages[who] = (fresh(&s), vec![]);
                    continue;
                }
                _ => {}
            }
            let (n, typed) = &mut pages[who];
            let line = [Line::Fine, Line::Fine, Line::Fine, Line::Away, Line::Lost][roll(5) as usize];
            tick(n, &mut s, line, now);
            if !n.unsaved_work() && n.arrived.is_none() {
                for word in typed.iter() {
                    assert!(s.book.contains(word.as_str()), "seed {seed}, step {step}: {word} was called saved");
                }
            }
        }
    }
}
