//! Card 627: what an app corrects while this person types, kept on the account: each choice under a name
//! of its own (`corrections.quotes`), true or false. Only what was chosen is there; everything else is
//! as usual. No egui.

use std::cell::RefCell;
use std::collections::BTreeMap;

use crate::settings_sync;

/// How the names on the account begin.
pub const ACCOUNT: &str = "corrections.";
/// Its row in the Settings window.
pub const ROW: &str = "docs.editing.corrections";
/// The switch over all the others.
pub const ON: &str = "on";
const ACCOUNT_ON: &str = "corrections.on";

/// How a piece of an example is shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Piece {
    Plain,
    Bold,
    Italic,
    Raised,
    Link,
}

/// One tick.
pub struct Correction {
    pub name: &'static str,
    /// Its name on the account.
    pub account: &'static str,
    pub label: &'static str,
    pub example: &'static [(Piece, &'static str)],
    /// Without a choice.
    pub usual: bool,
}

macro_rules! tick {
    ($name:literal, $label:literal, $example:expr, $usual:literal $(,)?) => {
        Correction { name: $name, account: concat!("corrections.", $name), label: $label, example: $example, usual: $usual }
    };
}

use Piece::{Bold, Italic, Link, Plain, Raised};

/// The ticks under the switch.
pub const FIRST: [Correction; 7] = [
    tick!("quotes", "Curly quotes", &[(Plain, "\"garden\"  becomes  “garden”")], true),
    tick!("sentences", "Capital at the start of a sentence", &[(Plain, "also at the start of a table cell")], true),
    tick!("words", "Words and signs", &[(Plain, "teh  becomes  the,   (c)  becomes  ©")], true),
    tick!("dashes", "Dashes", &[(Plain, "red - blue  becomes  red – blue")], true),
    tick!("fractions", "Fractions", &[(Plain, "1/2  becomes  ½")], true),
    tick!("links", "Web addresses become links", &[(Link, "www.example.org")], true),
    tick!("lists", "Lists", &[(Plain, "* or 1. and a space, at the start of a line")], true),
];

/// The ticks under "More corrections".
pub const MORE: [Correction; 7] = [
    tick!("two_capitals", "Two capitals", &[(Plain, "GArden  becomes  Garden")], true),
    tick!("caps_lock", "Caps Lock left on", &[(Plain, "gARDEN  becomes  Garden")], true),
    tick!("days", "Names of days", &[(Plain, "monday  becomes  Monday")], true),
    tick!("raised", "Raised letters", &[(Plain, "1st  becomes  1"), (Raised, "st")], true),
    tick!("lines", "Lines and tables", &[(Plain, "--- or +---+---+, then Enter")], true),
    tick!(
        "emphasis",
        "Bold and italic",
        &[(Plain, "*garden*  becomes  "), (Bold, "garden"), (Plain, ",   _garden_  becomes  "), (Italic, "garden")],
        false,
    ),
    tick!("full_stop", "Full stop from two spaces", &[(Plain, "two spaces after a word")], false),
];

/// Every choice there is: its name, its name on the account, and what it is without a choice.
fn all() -> impl Iterator<Item = (&'static str, &'static str, bool)> {
    FIRST.iter().chain(&MORE).map(|c| (c.name, c.account, c.usual)).chain([(ON, ACCOUNT_ON, true)])
}

/// The choices in use, by their names.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Corrections(BTreeMap<&'static str, bool>);

impl Corrections {
    /// Whether `name` is ticked, also while the switch over all is off.
    pub fn ticked(&self, name: &str) -> bool {
        let usual = || all().find(|c| c.0 == name).is_none_or(|c| c.2);
        self.0.get(name).copied().unwrap_or_else(usual)
    }
}

thread_local! {
    /// Ticks changed before it was known who is signed in: used at once, kept on the account when it is.
    static EARLY: RefCell<BTreeMap<&'static str, bool>> = const { RefCell::new(BTreeMap::new()) };
}

/// Signing out: a choice made early on this page is never the next person's.
pub(crate) fn forget_early() {
    EARLY.with(|e| e.borrow_mut().clear());
}

/// Puts one choice on the account, by a name of its own: no other choice goes with it, so an older one
/// that this page still holds never comes back.
fn keep(name: &str, on: bool) -> bool {
    let Some((_, account, _)) = all().find(|c| c.0 == name) else { return false };
    crate::units::pages_own_account() && settings_sync::set(account, on.into()).is_ok()
}

/// The choices in use. Before the account answers: those made on this page over the browser's copy.
pub fn chosen() -> Corrections {
    let early = EARLY.with(|e| {
        let now = e.borrow().clone();
        e.borrow_mut().retain(|name, on| !keep(name, *on));
        now
    });
    let mut c = Corrections(all().filter_map(|(name, account, _)| Some((name, settings_sync::get_or_kept(account)?.as_bool()?))).collect());
    c.0.extend(early);
    c
}

pub fn choose(name: &str, on: bool) {
    let Some((name, ..)) = all().find(|c| c.0 == name) else { return };
    // The last click is the one that counts, also when an earlier one still waits.
    let waits = !keep(name, on);
    EARLY.with(|e| if waits { e.borrow_mut().insert(name, on) } else { e.borrow_mut().remove(name) });
}

/// Whether a choice waits because the account could not be read or didn't take it.
pub fn stuck() -> bool {
    let early = !EARLY.with(|e| e.borrow().is_empty());
    (early && settings_sync::unanswered()) || all().any(|(_, account, _)| settings_sync::stuck(account))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::{check, merge, shown};
    use crate::settings_sync::{Local, stand_in};
    use serde_json::{Map, Value, json};

    /// Every choice has a name of its own on the account, which takes true or false and nothing else.
    #[test]
    fn each_choice_is_one_name_on_the_account() {
        let on_account: Vec<&str> = crate::settings::NAMES.iter().map(|(n, _)| *n).filter(|n| n.starts_with(ACCOUNT)).collect();
        assert_eq!(on_account.len(), all().count());
        for (name, account, _) in all() {
            assert_eq!(account, format!("{ACCOUNT}{name}"));
            assert_eq!(on_account.iter().filter(|n| **n == account).count(), 1, "{account}");
            for v in [json!(true), json!(false), Value::Null] {
                assert!(check(account, &v).is_ok(), "{account} {v}");
            }
            for v in [json!("off"), json!(1), json!([true]), json!({"on": true})] {
                assert!(check(account, &v).is_err(), "{account} {v}");
            }
        }
    }

    #[test]
    fn without_a_choice_it_is_as_usual() {
        let c = Corrections::default();
        assert!(c.ticked(ON));
        let off: Vec<&str> = all().map(|x| x.0).filter(|n| !c.ticked(n)).collect();
        assert_eq!(off, ["emphasis", "full_stop"]);
    }

    #[test]
    fn a_choice_is_used_before_the_account_answers() {
        assert_eq!(chosen(), Corrections::default());
        choose("quotes", false);
        choose("emphasis", true);
        assert!(!chosen().ticked("quotes") && chosen().ticked("emphasis") && chosen().ticked("dashes"));
        choose("quotes", true);
        assert!(chosen().ticked("quotes") && chosen().ticked("emphasis"), "the last click counts, the other stays");
        settings_sync::forget();
        assert_eq!(chosen(), Corrections::default(), "signed out: not the next person's");
    }

    /// The account on the server, and pages of ann's that each hold a copy of their own.
    #[derive(Default)]
    struct Account(Map<String, Value>, u64);

    impl Account {
        /// A page that has just been opened and has read the account.
        fn page(&self) -> Local {
            let mut l = Local::new("ann");
            l.fetched(&Value::Object(shown(&self.0).unwrap())).unwrap();
            l
        }

        /// On `page`: the clicks, and the save a moment later.
        fn click(&mut self, page: &mut Local, clicks: &[(&str, bool)]) {
            self.1 += 1000;
            stand_in::set_time(self.1);
            assert!(stand_in::put(Some(page.clone())).is_none());
            for (name, on) in clicks {
                choose(name, *on);
                assert_eq!(chosen().ticked(name), *on, "{name}: used at once");
            }
            *page = stand_in::put(None).unwrap();
            let save = page.save_due(self.1, true).expect("a click is saved");
            merge(&mut self.0, &save["changes"], self.1).unwrap();
            page.sent(200, Some(&json!({"settings": shown(&self.0).unwrap()})), self.1);
            assert!(page.pending().is_empty());
        }

        /// What `page` uses.
        fn on(page: &Local) -> Corrections {
            stand_in::put(Some(page.clone()));
            let c = chosen();
            stand_in::put(None);
            c
        }
    }

    /// Two pages that read the account before either click: each choice stays, and none comes back.
    #[test]
    fn a_choice_in_one_tab_never_brings_another_one_back() {
        let mut account = Account::default();
        let (mut one, mut two) = (account.page(), account.page());
        account.click(&mut one, &[("dashes", false), ("emphasis", true)]);
        account.click(&mut two, &[("quotes", false)]);
        for c in [Account::on(&two), Account::on(&account.page())] {
            assert!(!c.ticked("dashes") && c.ticked("emphasis") && !c.ticked("quotes") && c.ticked("words"));
        }
        // The first one still doesn't know about the quotes; it switches the dashes on again.
        account.click(&mut one, &[("dashes", true)]);
        let c = Account::on(&account.page());
        assert!(c.ticked("dashes") && c.ticked("emphasis") && !c.ticked("quotes"));
        // The same tick on both: the later click counts.
        account.click(&mut two, &[(ON, false)]);
        account.click(&mut one, &[(ON, true)]);
        assert!(Account::on(&account.page()).ticked(ON));
    }

    /// Clicked before it was known who is signed in: kept on the account when that is known.
    #[test]
    fn an_early_choice_is_kept_when_the_account_answers() {
        let mut account = Account::default();
        account.click(&mut account.page(), &[("dashes", false)]);
        choose("quotes", false);
        assert!(!chosen().ticked("quotes") && chosen().ticked("dashes"), "the account hasn't answered");
        stand_in::set_time(5000);
        stand_in::put(Some(account.page()));
        assert!(!chosen().ticked("quotes") && !chosen().ticked("dashes"));
        let mut l = stand_in::put(None).unwrap();
        let save = l.save_due(5000, true).expect("it is sent now");
        merge(&mut account.0, &save["changes"], 5000).unwrap();
        let c = Account::on(&account.page());
        assert!(!c.ticked("quotes") && !c.ticked("dashes") && c.ticked("words"));
        assert_eq!(chosen(), Corrections::default(), "it waits no longer");
    }

    /// Two pages, clicks in any order, answers that are lost or refused, a page that is loaded again: when
    /// everything has arrived the account holds the last click on each tick.
    #[test]
    fn the_last_click_on_each_tick_is_what_stays() {
        let names: Vec<&str> = all().map(|c| c.0).collect();
        for seed in 1..400u64 {
            let mut x = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15);
            let mut roll = |n: usize| {
                x ^= x << 13;
                x ^= x >> 7;
                x ^= x << 17;
                (x % n as u64) as usize
            };
            let mut account = Account::default();
            let mut pages = [account.page(), account.page()];
            let mut last = BTreeMap::new();
            let mut steps = Vec::new();
            for _ in 0..30 {
                account.1 += 40_000;
                let (now, which, what) = (account.1, roll(2), roll(6));
                let page = &mut pages[which];
                steps.push((which, what));
                match what {
                    0..3 => {
                        let (name, on) = (names[roll(4)], roll(2) == 0);
                        stand_in::set_time(now);
                        stand_in::put(Some(page.clone()));
                        choose(name, on);
                        *page = stand_in::put(None).unwrap();
                        last.insert(name, on);
                    }
                    3 => {
                        if let Some(save) = page.save_due(now, true) {
                            match roll(3) {
                                0 => page.sent(503, None, now),
                                // The server took it, and its answer is lost.
                                1 => {
                                    merge(&mut account.0, &save["changes"], now).unwrap();
                                    page.sent(0, None, now);
                                }
                                _ => {
                                    merge(&mut account.0, &save["changes"], now).unwrap();
                                    page.sent(200, Some(&json!({"settings": shown(&account.0).unwrap()})), now);
                                }
                            }
                        }
                    }
                    4 => page.fetched(&Value::Object(shown(&account.0).unwrap())).unwrap(),
                    _ => {
                        // Loaded again: the browser's copy, then the account's answer.
                        *page = Local::from_cache(Some(&page.to_cache()), "ann");
                        page.fetched(&Value::Object(shown(&account.0).unwrap())).unwrap();
                    }
                }
            }
            for page in &mut pages {
                account.1 += 40_000;
                if let Some(save) = page.save_due(account.1, true) {
                    merge(&mut account.0, &save["changes"], account.1).unwrap();
                }
            }
            let c = Account::on(&account.page());
            for (name, on) in &last {
                assert_eq!(c.ticked(name), *on, "seed {seed}, {name}: {steps:?}");
            }
        }
    }
}
