//! Card 536: three tabs and an old one do things at random to one board, save, get refused, and lose
//! answers. No text is ever lost, no name or limit goes without a word, every card is in the column it
//! was put in, and in the end all tabs show one board. (From the review of the columns' ids.)

use serde_json::{Value, json};
use starsheets_sync::boardcolumns::keep_ids;

use super::kanban_model::{Board, Card, Column, merge::merge, new_uid};
use super::kanban_save::Unanswered;

fn column(uid: u64, name: &str, cards: &[Value]) -> Value {
    json!({"uid": uid, "name": name, "limit": null, "cards": cards})
}
fn b(columns: &[Value]) -> Value {
    json!({"columns": columns, "numbering": false, "last_number": 0, "archive": []})
}
fn read(v: &Value) -> Board {
    Board::from_file(&serde_json::to_vec(v).unwrap()).unwrap()
}
fn text(b: &Board) -> String {
    serde_json::to_string(b).unwrap()
}

struct Rng(u64);
impl Rng {
    fn n(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as usize % n.max(1)
    }
}

/// One thing a person does. Few names, so that names clash. Returns a text that must never be lost.
fn act(r: &mut Rng, b: &mut Board, k: usize) -> Option<String> {
    let name = |r: &mut Rng| format!("N{}", r.n(6));
    let n = b.columns.len();
    let c = r.n(n);
    match r.n(9) {
        0 => b.columns[c].name = name(r),
        1 => b.columns[c].limit = Some(r.n(9) + 1),
        2 => {
            let to = r.n(n);
            b.columns.swap(c, to);
        }
        3 if n < 7 => b.columns.push(Column { uid: new_uid(), name: name(r), ..Column::default() }),
        4 if n > 1 && b.columns[c].cards.is_empty() => drop(b.columns.remove(c)),
        5 | 6 => {
            let t = format!("<card{k}>");
            b.columns[c].cards.push(Card { uid: new_uid(), title: t.clone(), ..Card::default() });
            return Some(t);
        }
        7 if !b.columns[c].cards.is_empty() => {
            let i = r.n(b.columns[c].cards.len());
            let t = format!("<text{k}>");
            b.columns[c].cards[i].description.push_str(&format!("\n{t}"));
            return Some(t);
        }
        8 if !b.columns[c].cards.is_empty() => {
            let i = r.n(b.columns[c].cards.len());
            let k = b.columns[c].cards.remove(i);
            let to = r.n(n);
            b.columns[to].cards.push(k);
        }
        _ => {}
    }
    None
}

struct Tab {
    base: Board,
    mine: Board,
    version: u64,
    lost: Unanswered,
}

fn home(b: &Board, uid: u64) -> Option<(u64, String)> {
    b.columns.iter().find(|c| c.cards.iter().any(|k| k.uid == uid)).map(|c| (c.uid, c.name.clone()))
}

/// What one merge may do to what somebody typed.
fn check(base: &Board, mine: &Board, theirs: &Board, out: &Board, notes: &str) -> Result<(), String> {
    let by = |b: &Board, id: u64| b.columns.iter().find(|c| c.uid == id).cloned();
    let mut ids: Vec<u64> = out.columns.iter().map(|c| c.uid).collect();
    ids.sort_unstable();
    ids.dedup();
    if ids.len() != out.columns.len() || ids.contains(&0) || ids.is_empty() {
        return Err("column ids".into());
    }
    for c in &mine.columns {
        let was = by(base, c.uid);
        let now = by(out, c.uid);
        if was.as_ref().is_none_or(|w| w.name != c.name) {
            let there = now.as_ref().is_some_and(|n| n.name == c.name) || (was.is_none() && out.columns.iter().any(|o| o.name == c.name));
            if !there && !notes.contains(&format!("\u{201c}{}\u{201d}", c.name)) {
                return Err(format!("my name {} lost without a word", c.name));
            }
        }
        if let Some(was) = was
            && was.limit != c.limit
            && now.as_ref().is_none_or(|n| n.limit != c.limit)
            && !notes.contains("Your limit")
        {
            return Err(format!("my limit on {} lost without a word", c.name));
        }
        for k in &c.cards {
            let (Some(at), was_at, their_at) = (home(out, k.uid), home(base, k.uid), home(theirs, k.uid)) else {
                return Err(format!("card {} gone", k.title));
            };
            let moved = was_at.as_ref().is_none_or(|w| w.0 != c.uid);
            let they_left = their_at.as_ref().map(|w| w.0) == was_at.as_ref().map(|w| w.0);
            if moved && they_left && at.0 != c.uid && !(by(base, c.uid).is_none() && at.1 == c.name) {
                return Err(format!("my card {} went to {at:?} and not to {}", k.title, c.name));
            }
        }
    }
    for c in &theirs.columns {
        let Some(was) = by(base, c.uid) else { continue };
        if (&was.name, was.limit) != (&c.name, c.limit)
            && by(out, c.uid).is_none_or(|n| (was.name != c.name && n.name != c.name) || (was.limit != c.limit && n.limit != c.limit))
        {
            return Err(format!("their setting on {} was undone", c.name));
        }
        for k in &c.cards {
            if home(out, k.uid).is_none() {
                return Err(format!("their card {} gone", k.title));
            }
        }
    }
    Ok(())
}

fn run(seed: u64, lost_answers: bool) -> Result<(), String> {
    let mut r = Rng(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1);
    let mut start = b(&[column(0, "N0", &[]), column(0, "N1", &[]), column(0, "N1", &[])]);
    if r.n(2) == 0 {
        start = b(&[column(11, "N0", &[]), column(12, "N1", &[]), column(13, "N2", &[])]);
    }
    let strip = |v: &mut Value| v["columns"].as_array_mut().unwrap().iter_mut().for_each(|c| drop(c.as_object_mut().unwrap().remove("uid")));
    if start["columns"][0]["uid"] == 0 {
        strip(&mut start);
    }
    let (mut file, mut version) = (start, 1u64);
    let mut tabs: Vec<Tab> = (0..3).map(|_| Tab { base: read(&file), mine: read(&file), version, lost: Unanswered::default() }).collect();
    let mut keep = Vec::new();
    for step in 0..40 {
        let quiet = step >= 30;
        if !quiet && r.n(5) == 0 {
            // A tab from before ids: reads, does one thing, saves.
            let mut old = read(&file);
            keep.extend(act(&mut r, &mut old, step));
            let mut sent = serde_json::to_value(&old).unwrap();
            strip(&mut sent);
            keep_ids(&file, &mut sent);
            (file, version) = (sent, version + 1);
            continue;
        }
        let i = if quiet { step % 3 } else { r.n(3) };
        let t = &mut tabs[i];
        if !quiet {
            for j in 0..=r.n(2) {
                keep.extend(act(&mut r, &mut t.mine, step * 10 + j));
            }
        }
        if !quiet && r.n(3) == 0 {
            continue;
        }
        if t.version != version {
            let theirs = read(&file);
            t.base = t.lost.base(t.base.clone(), &theirs);
            let m = merge(&t.base, &t.mine, &theirs);
            let said = m.notes.join("|");
            check(&t.base, &t.mine, &theirs, &m.board, &said).map_err(|e| {
                let show = |b: &Board| {
                    b.columns
                        .iter()
                        .map(|c| format!("{}={}[{}]", c.uid % 1000, c.name, c.cards.iter().map(|k| k.title.as_str()).collect::<String>()))
                        .collect::<Vec<_>>()
                        .join(" ")
                };
                format!(
                    "seed {seed} step {step}: {e}\n base {}\n mine {}\n theirs {}\n out {}\n said {said}",
                    show(&t.base),
                    show(&t.mine),
                    show(&theirs),
                    show(&m.board)
                )
            })?;
            t.lost.clear();
            (t.base, t.mine, t.version) = (theirs, m.board, version);
        }
        let mut sent = serde_json::to_value(&t.mine).unwrap();
        if text(&t.mine) == text(&read(&file)) {
            t.base = t.mine.clone();
            continue;
        }
        if step >= 37 {
            return Err(format!("seed {seed}: still not at rest at step {step}"));
        }
        keep_ids(&file, &mut sent);
        (file, version) = (sent, version + 1);
        if lost_answers && !quiet && r.n(4) == 0 {
            t.lost.sent(&t.mine);
            continue;
        }
        t.lost.clear();
        (t.base, t.version) = (t.mine.clone(), version);
    }
    let end = file.to_string();
    for t in &keep {
        if !end.contains(t.as_str()) {
            return Err(format!("seed {seed}: {t} is gone"));
        }
    }
    for t in &tabs {
        if text(&t.mine) != text(&read(&file)) {
            return Err(format!("seed {seed}: two tabs show different boards"));
        }
    }
    Ok(())
}

fn many(lost_answers: bool) {
    let bad: Vec<String> = (1..1500).filter_map(|seed| run(seed, lost_answers).err()).collect();
    assert!(bad.is_empty(), "{} of 1499, the first: {}", bad.len(), bad[0]);
}

#[test]
fn random_people_lose_nothing() {
    many(false);
}

#[test]
fn random_people_with_lost_answers_lose_nothing() {
    many(true);
}
