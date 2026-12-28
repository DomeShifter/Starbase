//! Card 694: the sentences by themselves. Whether they are true of what the server did: `removal_tests.rs`.
use serde_json::json;

use super::*;

pub(crate) fn full() -> Json {
    json!({"username": "ann", "name": "Ann", "id": "a1", "notebooks": 12, "albums": 3, "album_pictures_left": 40, "albums_damaged": false,
        "links": 4, "links_in_bin": 2, "drives": 2, "drives_unread": ["+a1"],
        "drives_left": {"names": ["Plans", "Trips", "Taxes", "Garden"], "to": "olga", "to_name": "Olga"}})
}

fn with(changes: &Json) -> Preview {
    let mut v = full();
    for (k, x) in changes.as_object().unwrap() {
        v[k] = x.clone();
    }
    Preview::read(&v).expect("readable")
}

fn text(lines: &[Line]) -> String {
    let one = |l: &Line| match l {
        Head(t) => format!("# {t}"),
        Names(n) => n.join(", "),
        Item(t) | Small(t) | Text(t) | Dim(t) => t.clone(),
    };
    lines.iter().map(one).collect::<Vec<_>>().join("\n")
}

/// A count that is missing is never shown as none.
#[test]
fn an_answer_with_something_missing_says_nothing() {
    assert!(Preview::read(&full()).is_some());
    for key in full().as_object().unwrap().keys() {
        let mut v = full();
        v.as_object_mut().unwrap().remove(key);
        assert_eq!(Preview::read(&v), None, "without {key}");
    }
    let refused = json!({"username": "ann", "name": "Ann", "id": "a1", "why": "Not now."});
    assert_eq!(Preview::read(&refused).and_then(|p| p.why).as_deref(), Some("Not now."));
}

#[test]
fn the_links_stand_under_what_happens_to_them() {
    let p = with(&json!({}));
    let part = |end: bool, head: &str| {
        let all = text(&p.lines("ada", end));
        all.split("# ").find(|part| part.starts_with(head)).unwrap_or_default().to_string()
    };
    assert!(part(false, "Stays").contains("4 public links to Ann's files") && !part(false, "Ends").contains("4 public links"));
    assert!(part(true, "Ends").contains("4 public links to Ann's files") && !part(true, "Stays").contains("4 public links"));
    assert!(part(false, "Stays").contains("2 more are for something in the Bin: they open again if you put that back."));

    let of = |links: u64, bin: u64| with(&json!({"links": links, "links_in_bin": bin})).switch();
    assert_eq!(of(0, 0), None, "nothing to stop");
    let (label, hint) = of(4, 0).unwrap();
    assert_eq!((label.as_str(), hint.as_str()), ("Stop 4 public links", "Links that open Ann's files without an account. This can't be undone."));
    let (label, hint) = of(1, 0).unwrap();
    assert_eq!((label.as_str(), hint.as_str()), ("Stop 1 public link", "A link that opens Ann's files without an account. This can't be undone."));
    assert!(of(4, 2).unwrap().1.ends_with("Also stops 2 for something in the Bin."));
    assert_eq!(of(0, 1).unwrap().0, "Stop 1 public link to something in the Bin");
}

/// Nobody's pronoun is known.
#[test]
fn nobody_is_called_he_or_she() {
    let mut all = vec![first_lines("Ann"), locked("Ann"), put_away_does("ann")];
    for links in [0, 1, 4] {
        for n in [0_usize, 1, 3] {
            let p = with(
                &json!({"links": links, "links_in_bin": n, "notebooks": n, "albums": n, "album_pictures_left": n, "drives": n, "drives_unread": vec!["+a1"; n]}),
            );
            all.extend([text(&p.lines("ada", false)), text(&p.lines("ada", true))]);
            all.extend(p.switch().map(|(a, b)| format!("{a} {b}")));
        }
    }
    let ends = [cant("Ann", "x"), still_there("Ann", "x", true), no_answer("Ann"), maybe("Ann", None), nobody("Ann", "ann"), half("Ann", None)];
    all.extend(ends.iter().map(|(title, lines)| format!("{title} {}", text(lines))));
    for said in &all {
        for word in said.split(|c: char| !c.is_alphabetic()) {
            assert!(!["he", "she", "his", "her", "hers", "him"].contains(&word.to_lowercase().as_str()), "{word}: {said}");
        }
    }
}

/// Who gets the drives, and whose Bin has what was deleted, by name.
#[test]
fn who_has_it_now_is_said() {
    let p = with(&json!({}));
    assert!(
        text(&p.lines("ada", false))
            .contains("# Goes to Olga, the first owner\n4 shared drives with nobody else in them:\nPlans, Trips, Taxes, Garden")
    );
    assert!(!text(&p.lines("olga", false)).contains("first owner"), "it is the one who asks");

    let done = json!({"ok": true, "folder": "ada/Removed – ann", "bin_to": ["ada", "sam"], "notebooks": 1, "albums": 0, "drives_left": 2,
        "drives_to": {"username": "olga", "name": "Olga"}});
    let r = Report::read(&done).unwrap();
    let said = text(&r.removed("Ann", "ada", None, &|u| if u == "sam" { "Sam".into() } else { u.into() }));
    for part in [
        "Files: in “Removed – ann” in your Drive",
        "1 notebook: with yours, marked “(from Ann)”",
        "2 shared drives: now with Olga",
        "What was in Ann's Bin: in your Bin and Sam's Bin, until",
    ] {
        assert!(said.contains(part), "{part}: {said}");
    }
    assert!(!said.contains("Public links"), "there were none: {said}");
    assert!(Report::read(&json!({"error": "no"})).is_none() && Report::read(&Json::Null).is_none());
}

/// "Put away" by one owner, while another one has the files: nothing says "you", or where that owner keeps it.
#[test]
fn what_another_owner_has_is_not_called_yours() {
    let mut v = json!({"ok": true, "to": {"username": "ada", "name": "Ada"}, "folder": null, "folder_of": {"username": "ada", "name": "Ada"},
        "bin_to": ["ada"], "stayed": ["1 deleted item"], "albums": 2, "album_pictures_left": 1, "albums_names_off": 1});
    let of = |v: &Json, me: &str| text(&Report::read(v).unwrap().put_away(me, &|_| "Ada".into()));
    let said = of(&v, "sam");
    for part in [
        "Ada had the files already, so the rest went to Ada too.",
        "Files: in Ada's Drive",
        "2 albums: with Ada's",
        "1 picture dropped out of them: it is another person's, and Ada may not pass it on.",
        "in 1 shared album that came to Ada.",
        "What was in the Bin: in Ada's Bin, until",
        "These could not go to a Bin and stay deleted:\n1 deleted item",
    ] {
        assert!(said.contains(part), "{part}: {said}");
    }
    assert!(!said.contains("you"), "{said}");

    // On a shared drive, or with somebody who is no owner any more: no place at all.
    v["to"] = json!({"username": "sam", "name": "Sam"});
    v["folder_of"] = Json::Null;
    let said = of(&v, "sam");
    assert!(said.contains("2 albums: with yours") && !said.contains("Files:") && !said.contains("already"), "{said}");
}

/// The window's title says it already; the beginning is the server's.
#[test]
fn what_the_title_says_is_not_said_twice() {
    let server = [include_str!("../../../crates/server/src/spaces.rs"), include_str!("../../../crates/server/src/removal.rs")].concat();
    for start in [HALF, NOT_YET] {
        assert!(server.contains(start.trim_end()), "the server says it otherwise now: {start}");
        assert_eq!(reason(&format!("{start}The disk is full.")), "The disk is full.");
    }
    assert_eq!(reason("The disk is full."), "The disk is full.");
}
