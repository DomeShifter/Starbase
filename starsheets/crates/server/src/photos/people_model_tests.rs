//! Card 666: whatever two people do to a few faces, in whatever order, and whatever is undone,
//! refused, edited or made again: nobody gets a face without somebody's word for it.
//!
//! The test keeps its own simple list of what was said about each face and compares only the outcome:
//! - a face is given by hand (`auto = 0`) to P only when the newest word about it that still stands
//!   (not undone, and nobody asked to undo it) is "this is P";
//! - after "not P" a face comes to P again only when somebody says so;
//! - a guess carries a "Yes, this is P" only when that is the newest word that still stands.
//!
//! It is asked whenever something else than a person's word changed the face: an Undo, the grouping,
//! an edited photo, an index made again from the decisions file. An Undo that does less than it could
//! is no fault here (people_undo_tests.rs looks at that).

use std::collections::{BTreeMap, BTreeSet, HashMap};

use rusqlite::params;

use super::people_undo_tests::{Ix, M, open, rng};
use crate::photos::decisions::Line;
use crate::photos::faces::{Found, Undo};
use crate::photos::people_page::MoveTo;
use crate::photos::people_record::State;
use crate::photos::{decisions_apply, decisions_ix, faces};

#[derive(Clone, Copy, Debug, PartialEq)]
enum Says {
    Is(i64),
    Not(i64),
    Hidden,
}

/// One word about a face: which press said it (none: from before), and whether somebody asked to
/// undo that press.
#[derive(Clone, Debug)]
struct Word {
    press: Option<usize>,
    /// "Not Sam" that a merge made "not Bo": the press that said "not Sam". Without it there is none.
    of: Option<usize>,
    says: Says,
    asked: bool,
}

struct Press {
    /// What it was called, for the story ("merge", "confirm").
    act: String,
    user: &'static str,
    send: Option<String>,
    record: i64,
}

const DIRS: [[f32; 4]; 3] = [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0]];
const CLEAR: &str = "DELETE FROM faces; DELETE FROM faces_done; DELETE FROM face_not; DELETE FROM face_confirmed; DELETE FROM people;
    DELETE FROM person_names; DELETE FROM person_sid; DELETE FROM merges; DELETE FROM decision_line; DELETE FROM decision_wait;
    DELETE FROM photos;";

struct World<'a> {
    t: &'a Ix,
    /// Each face's number now, what it looks like, how often its photo was edited, and the words.
    ids: Vec<i64>,
    looks: Vec<usize>,
    edits: Vec<usize>,
    words: Vec<Vec<Word>>,
    people: Vec<i64>,
    presses: Vec<Press>,
    story: Vec<String>,
}

impl World<'_> {
    fn found(&self, f: usize) -> Found {
        Found { x: 0.1, y: 0.1, w: 0.2, h: 0.2, score: 0.95, px: 80.0, emb: DIRS[self.looks[f]].to_vec() }
    }
    /// The photo of face `f` as it is edited now, looked at by the face finder.
    fn look(&mut self, f: usize) {
        let key = format!("k{f}-{}", self.edits[f]);
        self.t.with(|ix| {
            let c = ix.conn();
            if c.execute("UPDATE photos SET thumb = ?1 WHERE path = ?2", params![key, format!("f/{f}")])? == 0 {
                c.execute(
                    "INSERT INTO photos(path, folder, name, size, mtime_ns, media, state, hash, thumb) VALUES (?1, 'f', ?1, 1, 1, 'image', 1, ?2, ?3)",
                    params![format!("f/{f}"), format!("h{f}"), key],
                )?;
            }
            Ok(())
        });
        let found = self.found(f);
        self.t.with(|ix| faces::keep(ix, &key, M, &[found]));
        self.ids[f] = self.t.with(|ix| ix.conn().query_row("SELECT id FROM faces WHERE thumb = ?1", [&key], |r| r.get(0)));
    }
    fn states(&self) -> Vec<State> {
        self.ids.iter().map(|i| self.t.state(*i)).collect()
    }
    fn say(&mut self, f: usize, press: Option<usize>, says: Says) {
        self.words[f].push(Word { press, of: None, says, asked: false });
    }
    /// Everything as the decisions file knows it, in an index made anew.
    fn rebuild(&mut self) {
        let (lines, sids): (Vec<Line>, HashMap<i64, String>) = self.t.with(|ix| {
            let mut st = ix.conn().prepare("SELECT line FROM decision_line ORDER BY id")?;
            let v = st.query_map([], |r| r.get::<_, String>(0))?.collect::<rusqlite::Result<Vec<_>>>()?;
            let mut st = ix.conn().prepare("SELECT person, sid FROM person_sid")?;
            let s = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?;
            Ok((v.iter().map(|l| serde_json::from_str(l).unwrap()).collect(), s))
        });
        let hand: Vec<Option<i64>> = self.states().iter().map(|s| s.person.filter(|_| s.auto == 0)).collect();
        self.t.with(|ix| ix.conn().execute_batch(CLEAR));
        (0..self.ids.len()).for_each(|f| self.look(f));
        self.t.with(|ix| decisions_apply::take_in(ix.conn(), &lines));
        self.t.with(|ix| decisions_apply::apply_batch(ix.conn(), "", 1_000, true));
        let now: HashMap<String, i64> = self.t.with(|ix| {
            let mut st = ix.conn().prepare("SELECT sid, person FROM person_sid")?;
            st.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect()
        });
        // The people have new numbers; the records of what was pressed are gone.
        let new = |p: i64| sids.get(&p).and_then(|s| now.get(s)).copied().unwrap_or(-p);
        for (f, w) in self.words.iter_mut().enumerate() {
            w.retain(|w| !w.asked);
            for w in w.iter_mut() {
                (w.press, w.of) = (None, None);
                w.says = match w.says {
                    Says::Is(p) => Says::Is(new(p)),
                    Says::Not(p) => Says::Not(new(p)),
                    Says::Hidden => Says::Hidden,
                };
            }
            // What was given by hand (whoever may have asked since) is all the file knows.
            if let Some(p) = hand[f] {
                w.push(Word { press: None, of: None, says: Says::Is(new(p)), asked: false });
            }
        }
        self.people = self.people.iter().map(|p| new(*p)).filter(|p| *p > 0).collect();
        self.presses.clear();
    }
    /// What is wrong with face `f`, changed from `was` to `now` by something else than a word.
    fn wrong(&self, f: usize, was: &State, now: &State) -> Option<&'static str> {
        let p = now.person?;
        let mut standing = self.words[f].iter().rev().filter(|w| !w.asked);
        let changed = (was.person, was.auto, was.ok) != (now.person, now.auto, now.ok);
        if (now.auto == 0 || now.ok) && changed && standing.next().map(|w| w.says) != Some(Says::Is(p)) {
            return Some(if now.auto == 0 { "given by hand without a word" } else { "a Yes without a word" });
        }
        let mut about = self.words[f].iter().rev().filter(|w| !w.asked && matches!(w.says, Says::Is(q) | Says::Not(q) if q == p));
        (was.person != Some(p) && about.next().is_some_and(|w| w.says == Says::Not(p))).then_some("back after a \"not\"")
    }
}

/// One story of `seed`; the faults it shows, each with how it came about. `seen` counts what happened.
fn story(t: &Ix, seed: u64, faults: &mut BTreeMap<String, String>, seen: &mut BTreeMap<String, usize>) {
    let mut r = seed.wrapping_mul(7919).wrapping_add(13);
    t.with(|ix| ix.conn().execute_batch(CLEAR));
    let (np, nf) = (2 + rng(&mut r) % 2, 1 + rng(&mut r) % 3);
    let n = np + nf;
    let mut w = World {
        t,
        ids: vec![0; n],
        looks: (0..np).chain((0..nf).map(|_| 0)).collect(),
        edits: vec![0; n],
        words: vec![Vec::new(); n],
        people: Vec::new(),
        presses: Vec::new(),
        story: Vec::new(),
    };
    w.looks[np..].iter_mut().for_each(|l| *l = rng(&mut r) % np);
    (0..n).for_each(|f| w.look(f));
    // Everybody has a face of their own; the others are with somebody by hand, as a guess, or nobody's.
    for f in 0..np {
        let p = t.person(["Sam", "Bo", "Theo"][f], &[w.ids[f]], &[]);
        w.people.push(p);
        w.say(f, None, Says::Is(p));
    }
    for f in np..n {
        let p = w.people[rng(&mut r) % np];
        let auto = rng(&mut r) % 3;
        if auto < 2 {
            t.with(|ix| ix.conn().execute("UPDATE faces SET person = ?1, auto = ?2 WHERE id = ?3", params![p, auto as i64, w.ids[f]]));
        }
        if auto == 0 {
            w.say(f, None, Says::Is(p));
        }
    }
    t.with(|ix| decisions_ix::note_faces(ix.conn(), &w.ids, ""));
    for step in 0..14 {
        let before = w.states();
        let user = ["ada", "bob"][rng(&mut r) % 2];
        let no = w.presses.len();
        let f = np + rng(&mut r) % nf;
        // Now and then somebody's only other face, so that a person can be left without one.
        let f = if rng(&mut r).is_multiple_of(12) { rng(&mut r) % np } else { f };
        let (id, st) = (w.ids[f], before[f].clone());
        let other = |r: &mut u64, not: Option<i64>| {
            let v: Vec<i64> = w.people.iter().copied().filter(|p| Some(*p) != not && t.exists(*p)).collect();
            (!v.is_empty()).then(|| v[rng(r) % v.len()])
        };
        let what = rng(&mut r) % 16;
        let mut pushed = |w: &mut World, act: &str, send: Option<String>, record: i64| {
            let kind = act.split(' ').next().unwrap().to_string();
            *seen.entry(kind.clone()).or_default() += 1;
            w.story.push(format!("{step}: {user} {act} face {f} of {:?}", st.person));
            w.presses.push(Press { act: kind, user, send, record });
        };
        // What was done by something else than a word: what it is called.
        let done: String = match what {
            0 => {
                t.regroup();
                "grouping".into()
            }
            1 => {
                w.edits[f] += 1;
                w.look(f);
                "photo edit".into()
            }
            2 if rng(&mut r).is_multiple_of(2) => {
                w.rebuild();
                *seen.entry("rebuild".into()).or_default() += 1;
                w.story.push(format!("{step}: made again from the file"));
                // The numbers are others: only what is wrong by itself can be told here.
                for (f, now) in w.states().iter().enumerate() {
                    if let Some(why) = w.wrong(f, &State::default(), now) {
                        let how = format!("seed {seed} face {f}: {:?}\n  words {:?}", w.story, w.words[f]);
                        faults.entry(format!("{why}: rebuild")).or_insert(how);
                    }
                }
                continue;
            }
            3..=8 if no > 0 => {
                let k = rng(&mut r) % no;
                let press = &w.presses[k];
                let how = match &press.send {
                    Some(s) => {
                        let u = t.undo(press.user, s);
                        if u.0 > 0 { "undone" } else { "refused" }
                    }
                    None => match t.undo_record(press.user, press.record).0 {
                        Undo::Done(_) => "undone",
                        _ => "refused",
                    },
                };
                *seen.entry(how.to_string()).or_default() += 1;
                w.words.iter_mut().flatten().filter(|x| x.press == Some(k) || x.of == Some(k)).for_each(|x| x.asked = true);
                format!("undo of press {k} ({how})")
            }
            9 => {
                let Some(from) = other(&mut r, None) else { continue };
                let Some(into) = other(&mut r, Some(from)) else { continue };
                let m = t.merge(user, from, into);
                for (f, was) in before.iter().enumerate() {
                    if was.person == Some(from) {
                        w.say(f, Some(no), Says::Is(into));
                    } else if was.person != Some(into) {
                        // "Not Sam" is "not Bo" now, as old as it was: a "this is Bo" said after it stays newer.
                        let about = w.words[f].iter().rposition(|w| !w.asked && matches!(w.says, Says::Is(q) | Says::Not(q) if q == from));
                        if let Some(at) = about.filter(|at| w.words[f][*at].says == Says::Not(from)) {
                            let of = w.words[f][at].press;
                            w.words[f].insert(at + 1, Word { press: Some(no), of, says: Says::Not(into), asked: false });
                        }
                    }
                }
                pushed(&mut w, &format!("merge {from} into {into}"), None, m);
                continue;
            }
            10 if st.person.is_none() && matches!(st.hidden, 0 | 2) => {
                let Some(p) = other(&mut r, None).filter(|p| !st.not.contains(p)) else { continue };
                let yes = rng(&mut r).is_multiple_of(2);
                let Some(m) = t.batch(user, p, &[id], if yes { std::slice::from_ref(&id) } else { &[] }) else { continue };
                w.say(f, Some(no), if yes { Says::Is(p) } else { Says::Not(p) });
                pushed(&mut w, if yes { "batch yes" } else { "batch no" }, None, m);
                continue;
            }
            _ => {
                let Some(p) = st.person else { continue };
                let act = ["remove", "move", "ignore", "notface", "confirm"][rng(&mut r) % 5];
                let send = format!("s{no}x{step}");
                let to = if act == "move" { other(&mut r, Some(p)) } else { None };
                let done = match (act, to) {
                    ("move", Some(q)) => t.move_to(user, p, &MoveTo::Person(q), &send, &[id]),
                    ("move", None) => continue,
                    _ => t.act(user, p, act, &send, &[id]),
                };
                let Some(m) = done.record else { continue };
                match (act, to) {
                    ("move", Some(q)) => {
                        w.say(f, Some(no), Says::Not(p));
                        w.say(f, Some(no), Says::Is(q));
                    }
                    ("remove", _) => w.say(f, Some(no), Says::Not(p)),
                    ("confirm", _) => w.say(f, Some(no), Says::Is(p)),
                    _ => w.say(f, Some(no), Says::Hidden),
                }
                pushed(&mut w, act, Some(send), m);
                continue;
            }
        };
        let kind = done.split(" press").next().unwrap().to_string();
        *seen.entry(kind.clone()).or_default() += 1;
        w.story.push(format!("{step}: {done}{}", if done == "photo edit" { format!(" of face {f}") } else { String::new() }));
        let now = w.states();
        for f in 0..n {
            if let Some(why) = w.wrong(f, &before[f], &now[f]) {
                let undone = done.strip_prefix("undo of press ").and_then(|s| s.split(' ').next()).and_then(|k| k.parse::<usize>().ok());
                // Which kind of press it was, so that each kind of fault is told once.
                let of = undone.map_or(String::new(), |k| format!(" {}", w.presses[k].act));
                let how = format!("seed {seed} face {f}: {:?}\n  {:?}\n  to {:?}\n  words {:?}", w.story, before[f], now[f], w.words[f]);
                faults.entry(format!("{why}: {kind}{of}")).or_insert(how);
                return; // What follows from a fault is no news.
            }
        }
    }
}

#[test]
fn nobody_gets_a_face_without_a_standing_word() {
    const THREADS: u64 = 8;
    const EACH: u64 = 600;
    let all: Vec<_> = (0..THREADS)
        .map(|k| {
            std::thread::spawn(move || {
                let t = open();
                t.with(|ix| ix.conn().execute_batch("PRAGMA synchronous = OFF"));
                let (mut faults, mut seen) = (BTreeMap::new(), BTreeMap::new());
                (0..EACH).for_each(|s| story(&t, k * EACH + s, &mut faults, &mut seen));
                (faults, seen)
            })
        })
        .collect();
    let (mut faults, mut seen) = (BTreeMap::new(), BTreeMap::<String, usize>::new());
    for h in all {
        let (f, s) = h.join().unwrap();
        f.into_iter().for_each(|(k, v)| {
            faults.entry(k).or_insert(v);
        });
        s.into_iter().for_each(|(k, v)| *seen.entry(k).or_default() += v);
    }
    let kinds: BTreeSet<&String> = faults.keys().collect();
    let told = faults.values().map(String::as_str).collect::<Vec<_>>().join("\n\n");
    assert!(faults.is_empty(), "{told}\n\n{} kinds of fault: {kinds:#?}", faults.len());
    for what in ["grouping", "photo edit", "rebuild", "undone", "refused", "merge", "batch", "remove", "move", "ignore", "notface", "confirm"] {
        assert!(seen.get(what).is_some_and(|n| *n > 300), "{what} happened too seldom to prove anything: {seen:?}");
    }
}
