//! The book against a model: a person in one or two tabs, a server, and a seeded random order of everything
//! that can happen between them. Once all is settled the account must hold the person's LAST wish for each
//! word, unless a message named the word; another account never gets one.
#![allow(clippy::unwrap_used, reason = "tests")]
use std::collections::{BTreeMap, BTreeSet};

use super::tests::{Mem, id};
use super::*;

const TEXTS: [&str; 5] = ["Kita", "Wrld", "Fen", "WRLD", "Zed"];

/// xorshift: the same seed gives the same story.
struct Dice(u64);
impl Dice {
    fn roll(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % n as u64) as usize
    }
}

type Spelt = Option<String>;

struct Act {
    id: u64,
    at: usize,
    /// The words it was about: how each was spelt before and after.
    was: Vec<(String, Spelt, Spelt)>,
    /// The page showed them as they were wished then. Otherwise (its list isn't read yet, another tab)
    /// Undo is about what was really done, and only the server knows that.
    knew: bool,
}

#[derive(Default)]
struct Tab {
    book: Book,
    acts: Vec<Act>,
    /// Words this tab may still have to send something about.
    hot: BTreeSet<String>,
}

struct Model {
    dice: Dice,
    log: Vec<String>,
    ann: Words,
    bob: Words,
    signed: &'static str,
    mem: Mem,
    tabs: Vec<Tab>,
    now: f64,
    /// What was last asked for each word. `None` = nobody can say: two tabs at once, or the person was told.
    wish: BTreeMap<String, Option<Spelt>>,
    last: BTreeMap<String, usize>,
    /// Asked while the page didn't know the list as it is: a spelling that is there already stays.
    loose: BTreeSet<String>,
    /// The other tab saw these on the account and took them off the shelf, just when this one was taking them out
    /// and putting them back. Its next look at the shelf mends that; only closing before it doesn't.
    taken: BTreeSet<(usize, String)>,
    /// Refused for good, and not said yet.
    refused: BTreeSet<String>,
}

fn list(texts: &[&str]) -> Words {
    texts.iter().map(|t| (key(t), Entry::new(t))).collect()
}

fn spelt(words: &Words, k: &str) -> Spelt {
    words.get(k).map(|e| e.text.clone())
}

impl Model {
    fn new(seed: u64) -> Model {
        let mut dice = Dice(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
        for _ in 0..5 {
            dice.roll(2);
        }
        let ann = list(if seed & 2 > 0 { &["Kita", "Fen"] } else { &["Kita"] });
        let wish = TEXTS.iter().map(|t| (key(t), Some(spelt(&ann, &key(t))))).collect();
        let bob = list(&["Bobs"]);
        let tabs = (0..1 + seed % 2).map(|_| Tab::default()).collect();
        let last = TEXTS.iter().map(|t| (key(t), 0)).collect();
        let (loose, taken, refused, mem) = Default::default();
        let mut m = Model { dice, log: vec![], ann, bob, signed: "ann", mem, tabs, now: 0.0, wish, last, loose, taken, refused };
        (0..m.tabs.len()).for_each(|t| m.open(t));
        m
    }

    fn open(&mut self, t: usize) {
        self.tabs[t] = Tab::default();
        self.tabs[t].book.ask_read();
        self.tabs[t].book.next(&self.mem);
    }

    /// Something was asked in tab `t`: from now on `k` should be `to`.
    fn wants(&mut self, t: usize, k: &str, to: Option<Spelt>) {
        let clash = self.tabs.iter().enumerate().any(|(o, tab)| o != t && tab.hot.contains(k));
        self.wish.insert(k.into(), to.filter(|_| !clash));
        self.last.insert(k.into(), self.log.len());
        self.tabs[t].hot.insert(k.into());
        self.refused.remove(k);
    }

    /// The person does something in tab `t`; what it is about shows at once.
    fn act(&mut self, t: usize, what: &str, does: impl FnOnce(&mut Book, &Mem) -> Option<u64>, about: &[(String, Spelt)]) -> Result<(), String> {
        self.log.push(format!("{t}: {what}"));
        let before = self.tabs[t].book.words().clone();
        let Some(id) = does(&mut self.tabs[t].book, &self.mem) else { return Ok(()) };
        let (mut was, mut knew) = (vec![], true);
        for (k, to) in about {
            if spelt(self.tabs[t].book.words(), k) != *to {
                return Err(format!("{k} doesn't show at once as {to:?}"));
            }
            knew &= self.wish[k] == Some(spelt(&before, k)) && !self.loose.contains(k);
            was.push((k.clone(), spelt(&before, k), to.clone()));
        }
        for (k, _, to) in &was {
            if !knew {
                self.loose.insert(k.clone());
            }
            // A page that is behind the other tab can't tell what its person would say of the other's change.
            let behind = self.tabs.len() > 1 && self.loose.contains(k);
            self.wants(t, k, (!behind).then(|| to.clone()));
        }
        // Both tabs at once: which of the two was first is anybody's guess, so what Undo goes back to is too.
        knew &= was.iter().all(|(k, ..)| self.wish[k].is_some());
        let at = self.log.len();
        self.tabs[t].acts.push(Act { id, at, was, knew });
        Ok(())
    }

    fn undo(&mut self, t: usize) -> Result<(), String> {
        let n = self.tabs[t].acts.len();
        if n == 0 {
            return Ok(());
        }
        let back = self.dice.roll(3).min(n - 1);
        let a = self.tabs[t].acts.remove(n - 1 - back);
        self.log.push(format!("{t}: undo {:?}", a.was));
        // Nothing else was asked about its words since, and nobody was told that it failed.
        let clear = a.knew && a.was.iter().all(|(k, _, to)| self.last[k] == a.at && !self.refused.contains(k) && self.wish[k] == Some(to.clone()));
        let before = self.tabs[t].book.words().clone();
        let did = self.tabs[t].book.undo(a.id, &self.mem);
        if clear && !did && a.was.iter().any(|(_, from, to)| from != to) {
            return Err("Undo did nothing".into());
        }
        for (k, from, _) in &a.was {
            let unsaid = !did && self.refused.contains(k);
            let shows = spelt(self.tabs[t].book.words(), k);
            if clear && shows != *from {
                return Err(format!("Undo shows {k} as {shows:?}, not {from:?}"));
            }
            let behind = self.tabs.len() > 1 && self.wish[k] != Some(spelt(&before, k));
            let unknown = !clear && (!a.knew || behind || self.wish[k].is_none());
            self.wants(t, k, (!unknown).then_some(shows));
            // Nothing changed, so what is still to be said about the word is no older than this.
            if unsaid {
                self.refused.insert(k.clone());
            }
        }
        Ok(())
    }

    fn pump(&mut self, t: usize) {
        self.taken.retain(|(by, k)| *by == t || !self.tabs[t].hot.contains(k));
        if let Some(op) = self.tabs[t].book.next(&self.mem) {
            let what = match op {
                Op::Change { change, .. } => format!("{:?}", change_body("", &change)),
                op => format!("{op:?}"),
            };
            self.log.push(format!("{t}: sends {what}"));
        }
        self.news(t);
        self.at_rest(t);
    }

    /// The server does what is asked, for whoever is signed in.
    fn serve(&mut self, op: &Op) -> Answer {
        let who = self.signed;
        let words = if who == "bob" { &mut self.bob } else { &mut self.ann };
        let did = match op {
            Op::Change { who: w, .. } if w != who => {
                return Err(WordsError { status: 409, message: "Not yours".into(), who: Some(who.into()), damaged: false });
            }
            Op::Change { change, .. } => apply(words, change, Some("2026-12-26")),
            _ => Did::default(),
        };
        Ok(List { who: Some(who.into()), words: words.clone(), did, made: false })
    }

    /// The request that is out in tab `t` ends in one of the ways it can. 0 = well.
    fn answer(&mut self, t: usize, how: usize) {
        let Some(op) = self.tabs[t].book.out().cloned() else { return };
        // A page learns whose it is from its first answer: in this story it was opened by Ann.
        let signed = self.signed;
        if self.tabs[t].book.who().is_none() {
            self.signed = "ann";
        }
        let no =
            |status: u16, who: Option<&str>| Err(WordsError { status, message: format!("no {status}"), who: who.map(Into::into), damaged: false });
        let (a, how) = match (self.signed, how) {
            ("", _) => (no(401, None), "signed out"),
            ("bob", 1) => (no(crate::web::OTHER_PERSON, None), "for somebody else"),
            ("bob", _) => (self.serve(&op), "of somebody else"),
            (_, 1 | 2) => (no([0, 502][how - 1], None), "lost, not done"),
            (_, 3) => (self.serve(&op).and_then(|_| no(0, None)), "lost, but done"),
            (_, 4) if matches!(op, Op::Change { .. }) => (no(400, Some("ann")), "refused"),
            _ => (self.serve(&op), "well"),
        };
        self.log.push(format!("{t}: answered {how}"));
        if let (Op::Change { change, .. }, "refused") = (&op, how) {
            self.refused.extend(change.remove.iter().map(Take::key).chain(change.add.iter().map(Entry::key)));
        }
        let read = matches!(op, Op::Read);
        let kept_here = waiting(&self.mem, &id("ann")).unwrap();
        let shelf: Vec<String> = kept_here.keys().cloned().collect();
        let tab = &mut self.tabs[t];
        tab.book.opened_by("ann", Some(&id("ann")), &self.mem);
        tab.book.answered(a, &self.mem);
        if read {
            // Taken over from the other tab: which of the two really adds it is anybody's guess.
            let own: Vec<usize> = tab.acts.iter().map(|a| a.at).collect();
            self.last.iter_mut().filter(|(k, at)| kept_here.contains_key(*k) && !own.contains(at)).for_each(|(_, at)| *at = 0);
            tab.hot.extend(kept_here.into_keys());
        }
        self.signed = signed;
        if read && self.tabs.len() > 1 {
            let left = waiting(&self.mem, &id("ann")).unwrap();
            self.taken.extend(shelf.into_iter().filter(|k| !left.contains_key(k)).map(|k| (t, k)));
        }
        self.news(t);
    }

    /// What the person is told. A promise to go on trying is no excuse for losing something later.
    fn news(&mut self, t: usize) {
        let Some(news) = self.tabs[t].book.take_news() else { return };
        self.log.push(format!("{t}: says {news}"));
        let (small, wish, last) = (key(&news), &mut self.wish, &mut self.last);
        self.refused.retain(|k| {
            let named = small.contains(k.as_str()) || small.contains("words were not added");
            if named {
                wish.insert(k.clone(), None);
                last.insert(k.clone(), 0);
            }
            !named
        });
        if !news.contains("Keep this page open") {
            // Given up, and said: what was to be taken out or changed is where the server has it.
            let hot = &self.tabs[t].hot;
            self.wish.iter_mut().filter(|(k, w)| hot.contains(*k) && **w == Some(None)).for_each(|(_, w)| *w = None);
        }
    }

    /// Nothing more to send: what happens in another tab now comes after this one.
    fn at_rest(&mut self, t: usize) {
        let now = self.now;
        let b = &mut self.tabs[t].book;
        if b.out().is_none() && b.kept() == Kept::Server && b.due(now, false).is_none() {
            self.tabs[t].hot.clear();
        }
    }

    fn step(&mut self) -> Result<(), String> {
        let n = self.tabs.len();
        let t = self.dice.roll(n);
        let text = TEXTS[self.dice.roll(TEXTS.len())];
        let shown = self.tabs[t].book.texts();
        let one = (!shown.is_empty()).then(|| shown[self.dice.roll(shown.len())].clone());
        match (self.dice.roll(20), one) {
            (0..=3, _) => {
                let other = TEXTS[self.dice.roll(TEXTS.len() * 3) % TEXTS.len()];
                let mut texts = vec![text];
                if self.dice.roll(4) == 0 && key(other) != key(text) {
                    texts.push(other);
                }
                texts.retain(|x| !self.tabs[t].book.words().contains_key(&key(x)));
                let about: Vec<_> = texts.iter().map(|x| (key(x), Some(x.to_string()))).collect();
                let new: Vec<Entry> = texts.iter().map(|x| Entry::new(x)).collect();
                self.act(t, &format!("add {texts:?}"), |b, mem| b.add(&new, mem), &about)?;
            }
            (4..=6, Some(one)) => self.act(t, &format!("remove {one}"), |b, mem| b.remove(&one, mem), &[(key(&one), None)])?,
            (7, Some(one)) => {
                let there = spelt(self.tabs[t].book.words(), &key(text)).filter(|_| key(text) != key(&one));
                let mut about = vec![(key(text), Some(there.unwrap_or(text.into())))];
                if key(&one) != key(text) {
                    about.push((key(&one), None));
                }
                self.act(t, &format!("edit {one} to {text}"), |b, mem| b.edit(&one, text, mem), &about)?;
            }
            (8..=10, _) => self.undo(t)?,
            (11..=15, _) => {
                let how = self.dice.roll(8);
                self.answer(t, how);
            }
            (16, _) => {
                self.log.push(format!("{t}: time passes"));
                self.now += 100.0;
                self.tabs[t].book.due(self.now, false);
                self.now += 100.0;
                self.tabs[t].book.due(self.now, false);
            }
            (17, _) => {
                self.log.push(format!("{t}: looks again"));
                self.tabs[t].book.ask_read();
            }
            (18, _) => self.reload(t),
            (19, _) => {
                self.signed = ["ann", "ann", "bob", ""][self.dice.roll(4)];
                self.log.push(format!("signed in: {:?}", self.signed));
            }
            _ => {}
        }
        if self.dice.roll(4) > 0 {
            self.pump(t);
        }
        Ok(())
    }

    fn reload(&mut self, t: usize) {
        let asks = self.tabs[t].book.unsent();
        self.log.push(format!("{t}: reload, asked first: {asks}"));
        if let Some(op) = self.tabs[t].book.out().cloned()
            && self.dice.roll(2) == 0
            && !self.signed.is_empty()
        {
            self.log.push(format!("{t}: what was out is done"));
            let _ = self.serve(&op);
            // The other tab may have sent the word already that was added here after this removal: a known limit.
            if let (Op::Change { change, .. }, true) = (&op, self.tabs.len() > 1) {
                self.wish.extend(change.remove.iter().map(|t| (t.key(), None)));
            }
        }
        // Asked, the person chose to leave.
        let hot = std::mem::take(&mut self.tabs[t].hot);
        self.wish.extend(hot.iter().filter(|k| asks || self.taken.contains(&(t ^ 1, k.to_string()))).map(|k| (k.clone(), None)));
        self.open(t);
        self.tabs[t].hot = hot;
    }

    /// Ann is signed in, every answer comes: then the account has what was wished, and every page shows it.
    fn settle(&mut self) -> Result<(), String> {
        self.signed = "ann";
        self.log.push("all is well from here".into());
        for round in 0..3 {
            for t in 0..self.tabs.len() {
                if round > 0 || self.dice.roll(2) == 0 {
                    self.tabs[t].book.ask_read();
                }
                self.now += 200.0;
                self.tabs[t].book.due(self.now, true);
                for n in 0.. {
                    self.pump(t);
                    if self.tabs[t].book.out().is_none() {
                        break;
                    }
                    if n > 30 {
                        return Err("it never ends".into());
                    }
                    self.answer(t, 0);
                }
                self.news(t);
            }
        }
        for (k, wish) in &self.wish {
            let there = spelt(&self.ann, k);
            // Two tabs may each have spelt it their way.
            let same = |w: &Spelt| *w == there || ((self.tabs.len() > 1 || self.loose.contains(k)) && w.is_some() == there.is_some());
            if let Some(w) = wish.as_ref().filter(|w| !same(w)) {
                return Err(format!("{k}: the last wish was {w:?}, the account has {there:?}"));
            }
        }
        for tab in &mut self.tabs {
            if *tab.book.words() != self.ann {
                return Err(format!("the page shows {:?}, the account has {:?}", tab.book.texts(), self.ann.keys()));
            }
            if tab.book.unsent() {
                return Err("closing would ask, for nothing".into());
            }
            tab.hot.clear();
        }
        if !waiting(&self.mem, &id("ann")).unwrap().is_empty() {
            return Err("a word still waits in the browser".into());
        }
        if self.bob != list(&["Bobs"]) {
            return Err("another account was changed".into());
        }
        let ann = &self.ann;
        self.wish = self.wish.keys().map(|k| (k.clone(), Some(spelt(ann, k)))).collect();
        self.refused.clear();
        self.loose.clear();
        Ok(())
    }
}

/// Plays one story; gives its steps, or what went wrong and the story up to there.
fn play(seed: u64) -> Result<usize, (String, Vec<String>)> {
    let mut m = Model::new(seed);
    let mut steps = 0;
    for n in [3 + seed as usize % 13, 40] {
        for _ in 0..n {
            steps += 1;
            m.step().map_err(|e| (e, m.log.clone()))?;
        }
        m.settle().map_err(|e| (e, m.log.clone()))?;
    }
    Ok(steps)
}

#[test]
fn m634_the_account_ends_with_the_last_wish_in_every_order() {
    let (mut steps, mut bad) = (0, vec![]);
    // The last two are stories of a removal undone while nobody knew if an earlier one was done.
    for seed in (0..5000).chain([24_386, 61_684]) {
        match play(seed) {
            Ok(n) => steps += n,
            Err((why, log)) => bad.push((log.len(), seed, why, log)),
        }
    }
    bad.sort();
    let shortest: Vec<String> = bad.iter().take(12).map(|(_, seed, why, log)| format!("seed {seed}: {why} <- {}", log.join(" | "))).collect();
    assert!(bad.is_empty(), "{} stories went wrong; the shortest: {}", bad.len(), shortest.join(" ## "));
    assert!(steps >= 200_000, "only {steps} steps");
}
