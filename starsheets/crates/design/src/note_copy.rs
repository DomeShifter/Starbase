//! Notes (card 680), "Save my text as a copy": what a copy of somebody's changed notes still lacks. One rule answers both
//! "what has to be sent" and "is everything there", on the notes as they stand in the notebook's file.
//!
//! Only what a note says counts, and whether it is in the Bin: the server gives times and Bin fields of its own, and a note
//! whose id is taken gets another one.

use std::collections::{HashMap, HashSet};

use serde_json::{Value, json};

/// A note this page sent to the copy.
#[derive(Clone, Debug, PartialEq)]
pub struct Sent {
    /// Its id in the notebook it comes from.
    pub note: String,
    /// The id it got in the copy.
    pub there: String,
    /// What it said then ([`says`]).
    pub says: String,
}

/// What to save in the copy next.
#[derive(Clone, Debug, PartialEq)]
pub struct Next {
    /// All its notes. One that is left out would go to the Bin.
    pub notes: Vec<Value>,
    /// What this save adds to what was sent. To be remembered before its answer comes: that can be lost.
    pub sent: Vec<Sent>,
}

/// What a note says, to compare. A field that isn't there is the same as an empty one.
pub fn says(note: &Value) -> String {
    let or = |key: &str, empty: Value| note.get(key).filter(|v| !v.is_null()).cloned().unwrap_or(empty);
    json!([
        or("title", json!("")),
        or("text", json!("")),
        or("items", json!([])),
        note.get("colour"),
        or("labels", json!([])),
        or("pinned", json!(false)),
        in_bin(note)
    ])
    .to_string()
}

fn in_bin(note: &Value) -> bool {
    note["state"] == "binned"
}

fn id(note: &Value) -> &str {
    note["id"].as_str().unwrap_or("")
}

/// What to save so that `copy` (its notes as just read) has all of `mine`. `None`: it has them, counted one to one: two notes
/// that say the same need two there.
///
/// Every note of `copy` stays. Only one that still says what this page sent is replaced by what its note says now: with other
/// words somebody wrote in it, and a save never changes a note that is in the Bin there. All else is added, under a new id
/// if its own is taken.
pub fn still_to_send(mine: &[Value], copy: &[Value], sent: &[Sent], mut new_id: impl FnMut() -> String) -> Option<Next> {
    let mut before: HashMap<&str, Vec<&Sent>> = HashMap::new();
    for s in sent {
        before.entry(&s.note).or_default().push(s);
    }
    let sent_as = |note: &Value| before.get(id(note)).map_or(&[][..], Vec::as_slice);
    let at: HashMap<&str, usize> = copy.iter().enumerate().map(|(i, n)| (id(n), i)).collect();
    let (ours, theirs): (Vec<String>, Vec<String>) = (mine.iter().map(says).collect(), copy.iter().map(says).collect());

    // Which note of the copy stands for which of ours: first by its id, so that one that says the same by chance stays free.
    let (mut free, mut found) = (vec![true; copy.len()], vec![false; mine.len()]);
    for (i, note) in mine.iter().enumerate() {
        let ids = std::iter::once(id(note)).chain(sent_as(note).iter().map(|s| s.there.as_str()));
        if let Some(j) = ids.filter_map(|id| at.get(id).copied()).find(|&j| free[j] && theirs[j] == ours[i]) {
            (free[j], found[i]) = (false, true);
        }
    }
    let mut same: HashMap<&str, Vec<usize>> = HashMap::new();
    for j in (0..copy.len()).rev().filter(|&j| free[j]) {
        same.entry(&theirs[j]).or_default().push(j);
    }
    for i in 0..mine.len() {
        if !found[i]
            && let Some(j) = same.get_mut(ours[i].as_str()).and_then(Vec::pop)
        {
            (free[j], found[i]) = (false, true);
        }
    }
    if found.iter().all(|f| *f) {
        return None;
    }

    let mut taken: HashSet<String> = copy.iter().chain(mine).map(|n| id(n).to_string()).collect();
    let (mut added, mut notes, mut sends) = (vec![], copy.to_vec(), vec![]);
    let mut used: HashSet<&str> = at.keys().copied().collect();
    for (i, note) in mine.iter().enumerate().filter(|(i, _)| !found[*i]) {
        let mut note = note.clone();
        let old = sent_as(&mine[i]).iter().find_map(|s| {
            let j = *at.get(s.there.as_str())?;
            (free[j] && !in_bin(&copy[j]) && theirs[j] == s.says).then_some(j)
        });
        let there = match old {
            Some(j) => {
                free[j] = false;
                id(&copy[j]).to_string()
            }
            None if !id(&note).is_empty() && used.insert(id(&mine[i])) => id(&note).to_string(),
            None => loop {
                let new = new_id();
                if !new.is_empty() && taken.insert(new.clone()) {
                    break new;
                }
            },
        };
        note["id"] = json!(there);
        sends.push(Sent { note: id(&mine[i]).into(), there, says: ours[i].clone() });
        match old {
            Some(j) => notes[j] = note,
            None => added.push(note),
        }
    }
    added.append(&mut notes);
    Some(Next { notes: added, sent: sends })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn note(id: &str, text: &str) -> Value {
        json!({ "id": id, "title": "", "text": text, "state": "active", "modified": "now" })
    }

    fn binned(id: &str, text: &str) -> Value {
        json!({ "id": id, "title": "", "text": text, "state": "binned", "binned": "then", "deleted_by": "x" })
    }

    fn next(mine: &[Value], copy: &[Value], sent: &[Sent]) -> Option<Next> {
        let mut n = 0;
        still_to_send(mine, copy, sent, || {
            n += 1;
            format!("new{n}")
        })
    }

    fn texts(notes: &[Value]) -> Vec<(&str, &str)> {
        notes.iter().map(|n| (id(n), n["text"].as_str().unwrap())).collect()
    }

    #[test]
    fn note_copy_all_is_there_whatever_the_server_changed_around_the_words() {
        assert_eq!(next(&[], &[], &[]), None);
        let there = json!({ "id": "x", "text": "milk", "title": "", "items": [], "labels": [], "pinned": false, "state": "archived" });
        assert_eq!(next(&[note("a", "milk")], &[there], &[]), None, "another id, other times, empty fields");
        assert_eq!(next(&[binned("a", "milk")], &[json!({ "id": "a", "text": "milk", "state": "binned", "binned": "server's" })], &[]), None);
        let first = next(&[note("a", "milk")], &[note("b", "eggs")], &[]).unwrap();
        assert_eq!(texts(&first.notes), [("a", "milk"), ("b", "eggs")], "what is there stays");
        assert_eq!(next(&[note("a", "milk")], &first.notes, &first.sent), None);
    }

    #[test]
    fn note_copy_each_field_and_the_bin_count() {
        for change in [
            json!({ "title": "t" }),
            json!({ "text": "t" }),
            json!({ "items": [[true, "t"]] }),
            json!({ "colour": "red" }),
            json!({ "labels": ["t"] }),
            json!({ "pinned": true }),
            json!({ "state": "binned" }),
        ] {
            let mut mine = note("a", "milk");
            mine.as_object_mut().unwrap().extend(change.as_object().unwrap().clone());
            assert!(next(&[mine], &[note("a", "milk")], &[]).is_some(), "{change}");
        }
    }

    #[test]
    fn note_copy_two_notes_that_say_the_same_are_two() {
        let mine = [note("a", "milk"), note("b", "milk")];
        let more = next(&mine, &[note("a", "milk")], &[]).unwrap();
        assert_eq!(texts(&more.notes), [("b", "milk"), ("a", "milk")]);
        assert_eq!(next(&mine, &more.notes, &[]), None);
        assert_eq!(
            texts(&next(&mine, &[note("x", "milk")], &[]).unwrap().notes),
            [("b", "milk"), ("x", "milk")],
            "one there under another id is one"
        );
        // One of them was changed: the other one keeps its own, and no third note comes.
        let sent = next(&mine, &[note("a", "other")], &[]).unwrap();
        assert_eq!((sent.sent[0].note.as_str(), sent.sent[0].there.as_str()), ("a", "new1"));
        let typed = next(&[note("a", "milk and eggs"), note("b", "milk")], &sent.notes, &sent.sent).unwrap();
        assert_eq!(texts(&typed.notes), [("new1", "milk and eggs"), ("b", "milk"), ("a", "other")]);
    }

    #[test]
    fn note_copy_only_what_this_page_sent_is_replaced() {
        let sent = [Sent { note: "a".into(), there: "a".into(), says: says(&note("a", "milk")) }];
        let mine = [note("a", "milk and eggs")];
        assert_eq!(texts(&next(&mine, &[note("a", "milk")], &sent).unwrap().notes), [("a", "milk and eggs")]);
        // Somebody wrote in it, it is in the Bin, or it never was ours: that stays, and ours is added.
        for (there, known) in [(note("a", "milk, bread"), &sent[..]), (binned("a", "milk"), &sent[..]), (note("a", "milk"), &[][..])] {
            let more = next(&mine, std::slice::from_ref(&there), known).unwrap();
            assert_eq!(more.notes[1], there);
            assert_eq!(texts(&more.notes)[0], ("new1", "milk and eggs"));
            assert_eq!(more.sent, [Sent { note: "a".into(), there: "new1".into(), says: says(&mine[0]) }]);
        }
    }

    #[test]
    fn note_copy_a_new_id_is_never_one_that_is_taken() {
        let more = next(&[note("a", "1"), note("new2", "2")], &[note("a", "x"), note("new1", "y")], &[]).unwrap();
        assert_eq!(texts(&more.notes), [("new3", "1"), ("new2", "2"), ("a", "x"), ("new1", "y")]);
    }
}
