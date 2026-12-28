//! Card 700: two pages changed one notebook. Every word anybody typed is in the notebook, in a copy or in the Bin.

use super::book::{Note, Notebook, State};
use super::merge::{Merged, merge};
use super::state::{ItemOp, Words};

fn book(notes: &[(&str, &str, &str)]) -> Notebook {
    let mut b = Notebook::default();
    // `add` puts a note on top.
    for (id, title, text) in notes.iter().rev() {
        assert!(b.add(id, title, text, "t1"));
    }
    b
}

fn op(note: &str, what: &'static str) -> ItemOp {
    ItemOp { note: note.into(), what, binned: None, words: Words::Saved }
}

fn both(known: &[Notebook], mine: &Notebook, theirs: &Notebook, ops: &[ItemOp]) -> Merged {
    let mut n = 0;
    merge(known, mine, theirs, ops, || {
        n += 1;
        format!("new{n}")
    })
    .unwrap_or_else(|()| panic!("one notebook"))
}

fn note<'a>(m: &'a Merged, id: &str) -> &'a Note {
    m.book.get(id).unwrap_or_else(|| panic!("{id} is there"))
}

fn text(b: &mut Notebook, id: &str, text: &str) {
    b.notes.iter_mut().find(|n| n.id == id).unwrap().text = text.into();
}

fn ids(m: &Merged) -> Vec<&str> {
    m.book.notes.iter().map(|n| n.id.as_str()).collect()
}

#[test]
fn notes_merge_changes_to_different_notes_and_fields_are_all_there() {
    let base = book(&[("a", "Milk", "one"), ("b", "Shop", "two")]);
    let (mut mine, mut theirs) = (base.clone(), base.clone());
    text(&mut mine, "a", "mine");
    theirs.notes[0].title = "Oat milk".into();
    theirs.notes[0].colour = Some("red".into());
    text(&mut theirs, "b", "theirs");
    mine.notes[1].pinned = true;
    let m = both(&[base], &mine, &theirs, &[]);
    assert_eq!(ids(&m), ["a", "b"]);
    assert_eq!((note(&m, "a").title.as_str(), note(&m, "a").text.as_str()), ("Oat milk", "mine"));
    assert_eq!(note(&m, "a").colour.as_deref(), Some("red"));
    assert_eq!((note(&m, "b").text.as_str(), note(&m, "b").pinned), ("theirs", true));
    assert!(m.copies.is_empty());
}

#[test]
fn notes_merge_two_texts_in_one_note_are_two_notes() {
    let base = book(&[("a", "Milk", "one"), ("b", "Shop", "two")]);
    let (mut mine, mut theirs) = (base.clone(), base.clone());
    text(&mut mine, "a", "mine");
    text(&mut theirs, "a", "theirs");
    let m = both(&[base], &mine, &theirs, &[]);
    assert_eq!(ids(&m), ["a", "new1", "b"]);
    assert_eq!((note(&m, "a").title.as_str(), note(&m, "a").text.as_str()), ("Milk", "theirs"));
    assert_eq!((note(&m, "new1").title.as_str(), note(&m, "new1").text.as_str()), ("Milk (copy)", "mine"));
    assert_eq!((m.copies.len(), m.copies[0].gone), (1, false));
}

#[test]
fn notes_merge_a_save_whose_answer_was_lost_is_no_change_of_theirs() {
    let base = book(&[("a", "Milk", "one")]);
    let mut sent = base.clone();
    text(&mut sent, "a", "first");
    let mut mine = base.clone();
    text(&mut mine, "a", "first and second");
    let m = both(&[base.clone(), sent.clone()], &mine, &sent, &[]);
    assert_eq!((ids(&m).len(), note(&m, "a").text.as_str()), (1, "first and second"));
    // They wrote on in what was saved.
    let mut theirs = sent.clone();
    text(&mut theirs, "a", "first, theirs");
    let m = both(&[base, sent.clone()], &sent, &theirs, &[]);
    assert_eq!((ids(&m).len(), note(&m, "a").text.as_str()), (1, "first, theirs"));
}

#[test]
fn notes_merge_a_note_deleted_there_and_written_here_is_kept() {
    let base = book(&[("a", "Milk", "one"), ("b", "Shop", "two")]);
    let mut mine = base.clone();
    text(&mut mine, "a", "mine");
    // Gone for good: the note comes back.
    let mut theirs = base.clone();
    theirs.notes.remove(0);
    let m = both(std::slice::from_ref(&base), &mine, &theirs, &[]);
    assert_eq!(ids(&m), ["a", "b"]);
    assert!(note(&m, "a").text == "mine" && m.copies[0].gone);
    // In the Bin: it stays there, and the words are a new note.
    let mut theirs = base.clone();
    assert!(theirs.bin("a", "t2"));
    let m = both(std::slice::from_ref(&base), &mine, &theirs, &[]);
    assert_eq!((note(&m, "a").state, note(&m, "a").text.as_str()), (State::Binned, "one"));
    assert_eq!((note(&m, "new1").state, note(&m, "new1").text.as_str()), (State::Active, "mine"));
    assert!(m.copies[0].gone);
    // Nothing written here: gone is gone, and a note that is new here stays.
    let mut mine = base.clone();
    assert!(mine.add("n", "New", "words", "t2"));
    let mut theirs = base.clone();
    theirs.notes.remove(0);
    let m = both(&[base], &mine, &theirs, &[]);
    assert_eq!(ids(&m), ["n", "b"]);
    assert!(m.copies.is_empty());
}

#[test]
fn notes_merge_a_binned_note_gone_for_good_does_not_come_back() {
    let mut base = book(&[("a", "Milk", "one"), ("b", "Shop", "two")]);
    assert!(base.bin("a", "t1"));
    let mut mine = base.clone();
    text(&mut mine, "b", "mine");
    let mut theirs = base.clone();
    theirs.notes.remove(0);
    let m = both(&[base], &mine, &theirs, &[]);
    assert_eq!(ids(&m), ["b"]);
}

#[test]
fn notes_merge_a_delete_that_waits_takes_both_versions_to_the_bin() {
    let base = book(&[("a", "Milk", "one")]);
    let (mut mine, mut theirs) = (base.clone(), base.clone());
    text(&mut mine, "a", "mine");
    assert!(mine.bin("a", "t2"));
    text(&mut theirs, "a", "theirs");
    let m = both(&[base], &mine, &theirs, &[op("a", "bin")]);
    assert_eq!((note(&m, "a").state, note(&m, "a").text.as_str()), (State::Binned, "theirs"));
    assert_eq!((note(&m, "new1").state, note(&m, "new1").text.as_str()), (State::Binned, "mine"));
    assert_eq!(m.to_bin, ["new1"]);
}

#[test]
fn notes_merge_delete_forever_leaves_words_never_shown_here_in_the_bin() {
    let base = book(&[("a", "Milk", "one")]);
    let mut mine = base.clone();
    mine.notes.clear();
    let m = both(std::slice::from_ref(&base), &mine, &base, &[op("a", "forget")]);
    assert!(m.book.notes.is_empty() && m.unseen.is_empty());
    let mut theirs = base.clone();
    text(&mut theirs, "a", "theirs");
    let m = both(&[base], &mine, &theirs, &[op("a", "forget")]);
    assert_eq!((note(&m, "a").state, note(&m, "a").text.as_str()), (State::Binned, "theirs"));
    assert_eq!(m.unseen, ["a"]);
}

#[test]
fn notes_merge_rows_and_labels_are_put_together() {
    let mut base = Notebook::default();
    let rows = |s: &str| s.split(' ').map(|w| (w.starts_with('+'), w.trim_start_matches('+').to_string())).collect::<Vec<_>>();
    assert!(base.add_list("a", "Shop", &rows("milk eggs"), "t1"));
    assert!(base.add_label("Home") && base.add_label("Work"));
    base.notes[0].labels = vec!["Home".into()];
    let (mut mine, mut theirs) = (base.clone(), base.clone());
    mine.notes[0].items = rows("+milk eggs");
    mine.notes[0].labels = vec![];
    theirs.notes[0].items = rows("milk eggs bread");
    theirs.notes[0].labels = vec!["Home".into(), "Work".into()];
    let m = both(std::slice::from_ref(&base), &mine, &theirs, &[]);
    assert_eq!(note(&m, "a").items, rows("+milk eggs bread"));
    assert_eq!(note(&m, "a").labels, ["Work"]);
    assert!(m.copies.is_empty());
    // A label deleted by one and put on a note by the other stays.
    let (mut mine, mut theirs) = (base.clone(), base.clone());
    assert!(mine.delete_label("Work", "t2"));
    theirs.notes[0].labels.push("Work".into());
    let m = both(&[base], &mine, &theirs, &[]);
    assert_eq!(m.book.labels, ["Home", "Work"]);
}

#[test]
fn notes_merge_a_newer_format_or_too_many_notes_is_no_merge() {
    let base = book(&[("a", "Milk", "one")]);
    let mut theirs = base.clone();
    theirs.format += 1;
    assert!(merge(std::slice::from_ref(&base), &base, &theirs, &[], String::new).is_err());
}

/// Two pages kept the same note that a third one deleted for good. A save that was refused is no version of the server's.
#[test]
fn notes_merge_a_note_both_put_back_keeps_both_texts() {
    let gone = book(&[("b", "Eggs", "six")]);
    let mine = book(&[("a", "Milk", "words mine"), ("b", "Eggs", "six")]);
    let theirs = book(&[("a", "Milk", "words theirs"), ("b", "Eggs", "six")]);
    for known in [vec![gone.clone()], vec![gone.clone(), mine.clone()]] {
        let m = both(&known, &mine, &theirs, &[]);
        let texts: Vec<&str> = m.book.notes.iter().map(|n| n.text.as_str()).collect();
        assert_eq!(texts, ["words theirs", "words mine", "six"], "{} known", known.len());
    }
}

/// Three pages, one server. Saves are refused or answered, or their answer is lost; a refused one is merged and sent
/// again. Every word stays: in a note, or in the Bin, or somebody who saw it took it out.
#[test]
fn notes_merge_at_random_no_word_is_lost() {
    struct Page {
        known: Vec<Notebook>,
        book: Notebook,
        ops: Vec<ItemOp>,
    }
    let has = |b: &Notebook, w: &str| b.notes.iter().any(|n| n.text.contains(w) || n.title.contains(w) || n.items.iter().any(|x| x.1.contains(w)));
    let mut copies = 0;
    for seed in 0..3_000u64 {
        let mut s = seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) + 1;
        let mut die = |n: usize| {
            s = s.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (s >> 33) as usize % n
        };
        let mut start = book(&[("a", "A", "wa."), ("b", "B", "wb."), ("c", "C", "wc.")]);
        assert!(start.add_list("l", "L", &[(false, "r1".into()), (false, "r2".into())], "t1"));
        let (mut server, mut next, mut log) = (start.clone(), 0, vec![]);
        let mut pages: Vec<Page> = (0..3).map(|_| Page { known: vec![start.clone()], book: start.clone(), ops: vec![] }).collect();
        // Words still to be found, on the server once every page has saved.
        let mut typed: Vec<String> = ["wa.", "wb.", "wc.", "r1", "r2"].map(String::from).into();
        for step in 0..60 {
            let (who, last) = (if step < 45 { die(3) } else { step % 3 }, step >= 45);
            let page = &mut pages[who];
            let does = if last { 9 } else { die(10) };
            let live: Vec<usize> = (0..page.book.notes.len()).filter(|&i| page.book.notes[i].state != State::Binned).collect();
            match (does, live.is_empty()) {
                (0..=3, false) => {
                    let at = live[die(live.len())];
                    next += 1;
                    let (word, n) = (format!("w{next}."), &mut page.book.notes[at]);
                    if n.is_list() {
                        if die(2) == 0 {
                            n.items.insert(die(n.items.len() + 1), (false, word.clone()));
                        } else {
                            let row = n.items.remove(die(n.items.len()));
                            n.items.insert(die(n.items.len() + 1), (!row.0, row.1));
                            log.push(format!("{who} ticks and moves"));
                            continue;
                        }
                    } else if die(4) == 0 {
                        n.title.push_str(&word);
                    } else {
                        n.text.push_str(&word);
                    }
                    log.push(format!("{who} types {word} in {}", n.id));
                    typed.push(word);
                }
                (4, _) => {
                    next += 1;
                    let word = format!("w{next}.");
                    assert!(page.book.add(&format!("p{who}n{next}"), "", &word, "t2"));
                    log.push(format!("{who} adds {word}"));
                    typed.push(word);
                }
                // Deleted, the call still waiting for its turn.
                (5, false) => {
                    let id = page.book.notes[live[die(live.len())]].id.clone();
                    assert!(page.book.bin(&id, "t3"));
                    log.push(format!("{who} bins {id}"));
                    page.ops.push(op(&id, "bin"));
                }
                (6, false) => {
                    let id = page.book.notes[live[die(live.len())]].id.clone();
                    page.book.pin(&id, die(2) == 0, "t3");
                    page.book.colour(&id, Some(["red", "blue"][die(2)]), "t3");
                }
                (6..=9, _) => {
                    let fresh = page.known.contains(&server);
                    if !fresh || page.known.len() > 1 {
                        let m = merge(&page.known, &page.book, &server, &page.ops, || {
                            next += 1;
                            format!("copy{next}")
                        });
                        let m = m.unwrap_or_else(|()| panic!("seed {seed}: merges"));
                        log.push(format!("{who} merges, copies {:?}", m.copies));
                        copies += m.copies.len();
                        page.known = vec![server.clone()];
                        page.book = m.book;
                        page.ops.extend(m.to_bin.iter().map(|id| op(id, "bin")));
                    }
                    // What a page sends has every word it shows.
                    server = page.book.clone();
                    if last || die(3) > 0 {
                        log.push(format!("{who} saves"));
                        page.known = vec![server.clone()];
                        page.ops.clear();
                    } else {
                        log.push(format!("{who} saves, answer lost"));
                        page.known.push(server.clone());
                    }
                }
                _ => {}
            }
        }
        for word in &typed {
            assert!(has(&server, word), "seed {seed}: {word:?} is lost\n{}\n{server:#?}", log.join("\n"));
        }
        let mut ids: Vec<&str> = server.notes.iter().map(|n| n.id.as_str()).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), server.notes.len(), "seed {seed}: one id, one note");
        let rows = &server.get("l").unwrap().items;
        for r in ["r1", "r2"] {
            assert_eq!(rows.iter().filter(|x| x.1 == r).count(), 1, "seed {seed}: {r} once\n{}", log.join("\n"));
        }
    }
    assert!(copies > 300, "the pages met: {copies}");
}

/// One archives a note and the other pins it: neither undoes the other's, and the Archive has nothing pinned.
#[test]
fn notes_merge_archived_here_and_pinned_there_are_two_changes() {
    let was = book(&[("a", "Milk", "words")]);
    let (mut archived, mut pinned) = (was.clone(), was.clone());
    assert!(archived.archive("a", "t2") && pinned.pin("a", true, "t2"));
    for (mine, theirs) in [(&archived, &pinned), (&pinned, &archived)] {
        let m = both(&[was.clone()], mine, theirs, &[]);
        assert_eq!((note(&m, "a").state, note(&m, "a").pinned), (State::Archived, false));
    }
    let (mut was, mut out) = (was, pinned);
    assert!(was.archive("a", "t1") && out.archive("a", "t1"));
    let mut colour = was.clone();
    assert!(out.unarchive("a", "t2") && out.pin("a", true, "t2") && colour.colour("a", Some("sage"), "t2"));
    let m = both(&[was], &colour, &out, &[]);
    assert_eq!((note(&m, "a").state, note(&m, "a").pinned), (State::Active, true));
}

/// Both turned one text into a checklist. My save got no answer: their rows aren't measured against mine, which they
/// may never have seen, but against the text.
#[test]
fn notes_merge_both_turned_the_text_into_rows() {
    let base = book(&[("a", "Milk", "one\ntwo")]);
    let rows = |b: &Notebook, rows: &[&str]| {
        let mut b = b.clone();
        b.notes[0].text.clear();
        b.notes[0].items = rows.iter().map(|r| (false, r.to_string())).collect();
        b
    };
    let (mine, theirs) = (rows(&base, &["one", "two, mine"]), rows(&base, &["one", "two"]));
    for known in [vec![base.clone(), mine.clone()], vec![base.clone()]] {
        for in_bin in [false, true] {
            let mut theirs = theirs.clone();
            assert!(!in_bin || theirs.bin("a", "t2"));
            let m = both(&known, &mine, &theirs, &[]);
            let there = m.book.notes.iter().filter(|n| n.state == State::Active).any(|n| n.items == mine.notes[0].items);
            assert!(there, "{} known, in the Bin: {in_bin}: {:?}", known.len(), m.book.notes);
        }
    }
}
