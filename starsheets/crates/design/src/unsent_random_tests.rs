//! Card 647: tabs, accounts and names in a random order (fixed seeds). After every step: each kept word is in
//! the browser, on the server or was discarded; and each copy is listed for the account that kept it, only.
use super::*;
use std::collections::BTreeSet;

/// Fixed-seed random numbers (xorshift).
struct Rng(u64);

impl Rng {
    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        ((self.0 >> 11) % n as u64) as usize
    }
}

type Words = BTreeSet<String>;

struct Tab {
    /// The account's number; `known`: the page heard its id.
    account: usize,
    known: bool,
    whose: Whose,
    page: Kept,
    text: Words,
    /// Saves not answered yet.
    out: Vec<(Made, Words)>,
}

#[derive(Default)]
struct World {
    /// The account that has each of the two names now.
    has: [usize; 2],
    accounts: usize,
    typed: usize,
    tabs: Vec<Tab>,
    kept: Words,
    server: Words,
    discarded: Words,
    /// How often a copy was offered whose account had lost its name; and one without an account.
    met: [usize; 2],
}

fn split(u: &Unsent) -> Words {
    words(u).split(' ').map(str::to_string).collect()
}

impl World {
    fn whose(&self, name: usize, known: bool) -> Whose {
        account(&if known { format!("n{}", self.has[name]) } else { String::new() }, ["ann", "ben"][name])
    }

    /// `version` says which account's page wrote the copy.
    fn save(&mut self, store: &Fake, i: usize, fails: bool) {
        let t = &mut self.tabs[i];
        let made = t.page.made(T + self.typed as f64);
        t.out.push((made, t.text.clone()));
        if fails {
            let text = t.text.iter().cloned().collect::<Vec<_>>().join(" ");
            let u = Unsent { version: format!("{}{}", if t.known { "" } else { "?" }, t.account), ..copy(&text, T + self.typed as f64) };
            t.page.answered(true);
            t.page.keep(store, Some(&t.whose), &u, made);
            self.kept.extend(t.text.iter().cloned());
        }
    }

    fn step(&mut self, store: &Fake, rng: &mut Rng) {
        let what = rng.below(10);
        if self.tabs.is_empty() || what == 0 {
            let (name, known) = (rng.below(2), rng.below(5) > 0);
            let whose = self.whose(name, known);
            let mut page = Kept::default();
            page.look(store, &whose);
            self.tabs.push(Tab { account: self.has[name], known, whose, page, text: Words::new(), out: Vec::new() });
            return;
        }
        let i = rng.below(self.tabs.len());
        match what {
            1 => drop(self.tabs.swap_remove(i)),
            // Another account; open pages stay who they are.
            2 => {
                self.accounts += 1;
                self.has[rng.below(2)] = self.accounts;
            }
            3 => {
                let t = &mut self.tabs[i];
                if let Some((key, u)) = t.page.offered.clone()
                    && read_as(store, &key).as_ref() == Some(&u)
                {
                    self.discarded.extend(split(&u));
                }
                t.page.discard(store);
            }
            4 if self.tabs[i].out.is_empty() => {
                let Some(u) = self.tabs[i].page.take(store) else { return };
                if rng.below(4) == 0 {
                    return self.tabs[i].page.give_back();
                }
                self.tabs[i].page.on_page();
                self.tabs[i].text = split(&u);
                self.save(store, i, rng.below(2) == 0);
            }
            // An answer, not always the newest save's.
            5 | 6 if !self.tabs[i].out.is_empty() => {
                let t = &mut self.tabs[i];
                let (made, text) = t.out[rng.below(t.out.len())].clone();
                self.server.extend(text);
                t.page.confirmed(store, made.turn);
                t.out.retain(|o| o.0.turn > made.turn);
            }
            7 => drop(self.tabs[i].page.changed(store)),
            _ => {
                self.typed += 1;
                let word = format!("w{}", self.typed);
                self.tabs[i].text.insert(word);
                self.save(store, i, true);
            }
        }
    }

    fn check(&mut self, store: &Fake) -> Result<(), String> {
        let copies: Vec<Unsent> = store.map.borrow().values().map(|t| Unsent::parse(t).unwrap()).collect();
        let held: Words = copies.iter().flat_map(split).collect();
        if let Some(w) = self.kept.iter().find(|w| !held.contains(*w) && !self.server.contains(*w) && !self.discarded.contains(*w)) {
            return Err(format!("{w} is lost"));
        }
        for (n, name) in (0..=self.accounts).flat_map(|n| [(n, "ann"), (n, "ben")]) {
            let mut listed: Vec<String> = Kept::all(store, &account(&format!("n{n}"), name)).iter().map(words).collect();
            let mut its: Vec<String> = copies.iter().filter(|u| u.version == n.to_string()).map(words).collect();
            listed.sort();
            its.sort();
            if listed != its {
                return Err(format!("account {n} as {name}: listed {listed:?}, kept {its:?}"));
            }
            if !Kept::all(store, &account("", name)).is_empty() {
                return Err(format!("listed without an id: {name}"));
            }
        }
        for t in &self.tabs {
            let Some((_, u)) = &t.page.offered else { continue };
            let nameless = u.version.starts_with('?');
            if !nameless && (!t.known || u.version != t.account.to_string()) {
                return Err(format!("account {} was offered a copy of {}", t.account, u.version));
            }
            self.met[usize::from(nameless)] += usize::from(nameless || !self.has.contains(&t.account));
        }
        Ok(())
    }
}

fn read_as(store: &Fake, key: &str) -> Option<Unsent> {
    store.get(key).and_then(|t| Unsent::parse(&t))
}

#[test]
fn kept_copies_in_any_order_are_never_lost_and_never_another_accounts() {
    let mut met = [0; 2];
    for seed in 1..=400_u64 {
        let mut rng = Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
        let store = Fake::new();
        let mut world = World { has: [0, 1], accounts: 1, ..World::default() };
        for step in 0..60 {
            world.step(&store, &mut rng);
            world.check(&store).unwrap_or_else(|e| panic!("seed {seed}, step {step}: {e}"));
        }
        met = [met[0] + world.met[0], met[1] + world.met[1]];
    }
    assert!(met.iter().all(|n| *n > 50), "the cases this is about came up: {met:?}");
}
