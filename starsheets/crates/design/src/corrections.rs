//! Card 627: what an app corrects while this person types, kept on the account (`corrections`) as one
//! object of short names with true or false. It holds only what was chosen; everything else is as
//! usual. No egui.

use serde_json::{Map, Value};
use std::cell::RefCell;

use crate::settings_sync;

/// The account setting.
pub const NAME: &str = "corrections";
/// Its row in the Settings window.
pub const ROW: &str = "docs.editing.corrections";
/// The switch over all the others.
pub const ON: &str = "on";
/// Most names in the object: this version's and a later one's.
pub const MOST: usize = 40;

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
    /// Its name on the account.
    pub name: &'static str,
    pub label: &'static str,
    pub example: &'static [(Piece, &'static str)],
    /// Without a choice.
    pub usual: bool,
}

const fn tick(name: &'static str, label: &'static str, example: &'static [(Piece, &'static str)], usual: bool) -> Correction {
    Correction { name, label, example, usual }
}

use Piece::{Bold, Italic, Link, Plain, Raised};

/// The ticks under the switch.
pub const FIRST: [Correction; 7] = [
    tick("quotes", "Curly quotes", &[(Plain, "\"garden\"  becomes  “garden”")], true),
    tick("sentences", "Capital at the start of a sentence", &[(Plain, "also at the start of a table cell")], true),
    tick("words", "Words and signs", &[(Plain, "teh  becomes  the,   (c)  becomes  ©")], true),
    tick("dashes", "Dashes", &[(Plain, "red - blue  becomes  red – blue")], true),
    tick("fractions", "Fractions", &[(Plain, "1/2  becomes  ½")], true),
    tick("links", "Web addresses become links", &[(Link, "www.example.org")], true),
    tick("lists", "Lists", &[(Plain, "* or 1. and a space, at the start of a line")], true),
];

/// The ticks under "More corrections".
pub const MORE: [Correction; 7] = [
    tick("two_capitals", "Two capitals", &[(Plain, "GArden  becomes  Garden")], true),
    tick("caps_lock", "Caps Lock left on", &[(Plain, "gARDEN  becomes  Garden")], true),
    tick("days", "Names of days", &[(Plain, "monday  becomes  Monday")], true),
    tick("raised", "Raised letters", &[(Plain, "1st  becomes  1"), (Raised, "st")], true),
    tick("lines", "Lines and tables", &[(Plain, "--- or +---+---+, then Enter")], true),
    tick(
        "emphasis",
        "Bold and italic",
        &[(Plain, "*garden*  becomes  "), (Bold, "garden"), (Plain, ",   _garden_  becomes  "), (Italic, "garden")],
        false,
    ),
    tick("full_stop", "Full stop from two spaces", &[(Plain, "two spaces after a word")], false),
];

/// What the account may hold: names with true or false. A name this version doesn't know is a later
/// version's: it is kept and left alone.
pub fn may_keep(v: &Value) -> bool {
    v.as_object().is_some_and(|o| o.len() <= MOST && o.iter().all(|(name, on)| on.is_boolean() && crate::settings::name_shape_ok(name)))
}

/// The choices in use.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Corrections(Map<String, Value>);

impl Corrections {
    fn read(v: Option<Value>) -> Corrections {
        match v {
            Some(Value::Object(o)) => Corrections(o),
            _ => Corrections::default(),
        }
    }

    /// Whether `name` is ticked, also while the switch over all is off.
    pub fn ticked(&self, name: &str) -> bool {
        let usual = || FIRST.iter().chain(&MORE).find(|c| c.name == name).is_none_or(|c| c.usual);
        self.0.get(name).and_then(Value::as_bool).unwrap_or_else(usual)
    }

    fn with(mut self, changes: &Map<String, Value>) -> Corrections {
        self.0.extend(changes.clone());
        self
    }
}

thread_local! {
    /// Ticks changed before the account answered: used at once, kept on the account when it does.
    static EARLY: RefCell<Map<String, Value>> = RefCell::new(Map::new());
}

/// Signing out: a choice made early on this page is never the next person's.
pub(crate) fn forget_early() {
    EARLY.with(|e| e.borrow_mut().clear());
}

/// Puts the changed names into what the account holds. Not before the account answered in this visit:
/// the copy in this browser may miss a tick changed on another computer, and all of them go together.
fn keep(changes: &Map<String, Value>) -> bool {
    crate::units::pages_own_account()
        && settings_sync::with_local(|l| l.is_fresh()).unwrap_or_default()
        && settings_sync::set(NAME, Value::Object(Corrections::read(settings_sync::get(NAME)).with(changes).0)).is_ok()
}

/// The choices in use. Before the account answers: those made on this page over the browser's copy.
pub fn chosen() -> Corrections {
    let early = EARLY.with(|e| e.borrow().clone());
    if !early.is_empty() && keep(&early) {
        forget_early();
    }
    Corrections::read(settings_sync::get_or_kept(NAME)).with(&early)
}

pub fn choose(name: &str, on: bool) {
    let mut changes = EARLY.with(|e| e.borrow().clone());
    changes.insert(name.to_string(), on.into());
    if keep(&changes) {
        changes.clear();
    }
    EARLY.with(|e| *e.borrow_mut() = changes);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::{check, merge, shown};
    use crate::settings_sync::{Local, stand_in};
    use serde_json::json;

    fn all() -> impl Iterator<Item = &'static Correction> {
        FIRST.iter().chain(&MORE)
    }

    #[test]
    fn names_with_true_or_false_are_kept_and_nothing_else() {
        for v in [json!({}), json!({"on": false}), json!({"quotes": true, "dashes": false}), json!({"something_later": true}), Value::Null] {
            assert!(check(NAME, &v).is_ok(), "{v}");
        }
        let many = |n: usize| Value::Object((0..n).map(|i| (format!("n{}", "x".repeat(i)), json!(true))).collect());
        assert!(may_keep(&many(40)) && !may_keep(&many(41)), "40 names, not 41");
        for v in [json!("off"), json!(1), json!(true), json!([]), json!(["on"]), many(41)] {
            assert!(check(NAME, &v).is_err(), "{v}");
        }
        for v in [json!({"on": 1}), json!({"on": "off"}), json!({"on": null}), json!({"on": {}}), json!({"My words": true}), json!({"": true})] {
            assert!(check(NAME, &v).is_err(), "{v}");
        }
        // Every tick of this version chosen, and as many again of a later one.
        let mut full: Map<String, Value> = all().map(|c| (c.name.to_string(), json!(false))).collect();
        full.insert(ON.into(), json!(false));
        for i in 0..15 {
            full.insert(format!("later_{}", "x".repeat(i)), json!(false));
        }
        assert!(check(NAME, &Value::Object(full)).is_ok());
    }

    #[test]
    fn each_name_is_there_once_and_without_a_choice_it_is_as_usual() {
        let names: Vec<&str> = all().map(|c| c.name).chain([ON]).collect();
        for (i, n) in names.iter().enumerate() {
            assert!(crate::settings::name_shape_ok(n) && !names[..i].contains(n), "{n}");
        }
        let c = Corrections::default();
        assert!(c.ticked(ON));
        let off: Vec<&str> = all().filter(|x| !c.ticked(x.name)).map(|x| x.name).collect();
        assert_eq!(off, ["emphasis", "full_stop"]);
    }

    /// The change of one tick leaves the others, and a later version's, as they are.
    #[test]
    fn one_tick_changes_one_name() {
        let now = Corrections::read(Some(json!({"quotes": false, "something_later": false})));
        let after = now.with(json!({"dashes": false}).as_object().unwrap());
        assert_eq!(Value::Object(after.0.clone()), json!({"quotes": false, "something_later": false, "dashes": false}));
        assert!(!after.ticked("quotes") && !after.ticked("dashes") && after.ticked("links"));
        let mut area = Map::from_iter([(NAME.to_string(), json!({"v": {"something_later": false}, "t": 5}))]);
        assert!(shown(&area).unwrap().contains_key(NAME), "this version's pages get it");
        merge(&mut area, &json!({NAME: {"v": after.0}}), 9).unwrap();
        assert_eq!(area[NAME]["v"]["something_later"], json!(false));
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
}
