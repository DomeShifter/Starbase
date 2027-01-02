//! The browser's copy of the settings that follow the account (card 142 slice 2), shared by
//! Sheets/Drive, Docs and Slides. [`Local`] is the whole engine and does no I/O, so it is tested
//! as plain data; the browser glue at the bottom only moves its requests and answers.
//!
//! - A choice made here is used at once, kept in this browser (`starbase.settings`, stamped with
//!   the account it belongs to) and sent a moment later ([`DEBOUNCE_MS`]), so a run of changes is
//!   one save. Until the server has answered it stays "pending" and wins locally.
//! - Coming back to the page (focus) asks the server again, so a choice made on another computer
//!   shows here; anything still pending is sent again at the same time.
//! - A server that is starting or busy, or that doesn't answer in time, is asked again by itself ([`Question`]).
//!   No answer is never "no settings", and a late one never undoes what was chosen here meanwhile.
//! - Every answer is read with the same rules as the server ([`crate::settings`]); an answer that
//!   is not what the server sends (or a cache from another account) is thrown away, never guessed
//!   at. Signing out forgets the copy ([`forget`]).

use crate::reconnect::{LOAD_RETRY_MAX, load_retry_secs, spread};
use crate::saved::FOREIGN;
use crate::settings::{Entry, check, tidy};
use serde_json::{Map, Value, json};

/// Where the copy lives in the browser.
pub const CACHE_KEY: &str = "starbase.settings";
/// How long after the last change the save is sent.
pub const DEBOUNCE_MS: u64 = 800;
/// How long to wait before trying again after a save the server could not take.
pub const RETRY_MS: u64 = 30_000;

/// Whether `info`, the answer to `api/info`, is the server's: it always says whether somebody is signed in.
/// Here and not in `browser_file`, which the server's build leaves out.
pub fn tells_who(info: &serde_json::Value) -> bool {
    info["signed_in"].is_boolean()
}

const UNREADABLE: &str = "The settings answer did not read cleanly.";

/// When the question who is signed in, and what their settings are (`api/info`), goes out: when the page opens, when
/// its focus comes back, and after each failure again ([`load_retry_secs`]) until the server itself has answered.
#[derive(Clone, Debug, PartialEq)]
pub struct Question {
    open: bool,
    failures: u32,
    next_at: u64,
}

impl Question {
    /// The page has just opened.
    pub const OPENED: Question = Question { open: true, failures: 0, next_at: 0 };

    /// Ask now, also while waiting after a failure.
    pub fn ask(&mut self) {
        (self.open, self.next_at) = (true, 0);
    }

    /// Whether to ask at `now` (millis). A clock that was set back never makes the wait longer.
    pub fn due(&self, now: u64) -> bool {
        self.open && (now >= self.next_at || self.next_at - now > (LOAD_RETRY_MAX * 1000.0) as u64)
    }

    /// The question was `answered`, or not: then how many seconds to wait before the next try.
    pub fn heard(&mut self, answered: bool, now: u64) -> Option<f64> {
        if answered {
            (self.open, self.failures) = (false, 0);
            return None;
        }
        self.failures = self.failures.saturating_add(1);
        let wait = spread(load_retry_secs(self.failures));
        (self.open, self.next_at) = (true, now + (wait * 1000.0) as u64);
        Some(wait)
    }
}

/// Takes the `answer` to the question into `copy` (`None` = nobody known yet; then `kept` is the browser's own text).
/// False = ask again: no answer, something other than the server, or settings the server couldn't read just now. The
/// copy then stays as it is; without one there still is none, or only what the browser kept for this person.
pub fn take_answer(copy: &mut Option<Local>, answer: Option<&Value>, kept: impl FnOnce() -> Option<String>) -> bool {
    let Some(info) = answer.filter(|info| tells_who(info)) else { return false };
    if copy.is_none() {
        let Some(who) = info["user"]["username"].as_str().filter(|u| !u.is_empty()) else { return true };
        // Another person's (or a damaged) text reads as empty and is written over.
        *copy = Some(Local::from_cache(kept().as_deref(), who));
    }
    let Some(l) = copy else { return true };
    let taken = l.caught_up(info).is_ok();
    taken || l.dropped()
}

/// This browser's copy of one person's settings.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Local {
    owner: String,
    /// The server's last answer, `{name: {"v", "t"}}`.
    known: Map<String, Value>,
    /// Chosen here, not yet taken by the server, `{name: {"v", "t"}}`.
    pending: Map<String, Value>,
    /// What the save on its way holds (none on its way = `None`).
    sending: Option<Map<String, Value>>,
    last_edit: u64,
    retry_after: u64,
    focused: bool,
    /// The server has answered a read in this page's life (a cached copy alone is not enough to
    /// reset from: it may miss choices made elsewhere since).
    fresh: bool,
    /// The server didn't take the last save.
    failed: bool,
    /// Why the server didn't take the last choice of Sheets' formats, in its words, and whether that is still to be told.
    refusal: Option<(String, bool)>,
    /// What was pending the question last went out: anything else was chosen since.
    asked: Option<Map<String, Value>>,
}

/// Reads `{name: {"v", "t"}}` strictly: `None` if anything in it is not a valid entry.
fn read_area(x: &Value) -> Option<Map<String, Value>> {
    let o = x.as_object()?;
    for (name, e) in o {
        check(name, &Entry::read(e)?.v).ok()?;
    }
    Some(o.clone())
}

fn time_of(area: &Map<String, Value>, name: &str) -> Option<u64> {
    area.get(name).and_then(Entry::read).map(|e| e.t)
}

impl Local {
    /// An empty copy for `owner`.
    pub fn new(owner: &str) -> Local {
        Local { owner: owner.to_string(), focused: true, ..Local::default() }
    }

    /// The copy kept in this browser, if it belongs to `owner` and reads cleanly; else empty (the
    /// server's answer fills it). Another person's copy is never used.
    pub fn from_cache(text: Option<&str>, owner: &str) -> Local {
        let mut l = Local::new(owner);
        let Some(c) = text.and_then(|t| serde_json::from_str::<Value>(t).ok()) else { return l };
        if owner.is_empty() || c["owner"].as_str() != Some(owner) {
            return l;
        }
        if let (Some(known), Some(pending)) = (read_area(&c["known"]), read_area(&c["pending"])) {
            l.known = known;
            l.pending = pending;
        }
        l
    }

    /// What to keep in the browser.
    pub fn to_cache(&self) -> String {
        json!({ "owner": self.owner, "known": self.known, "pending": self.pending }).to_string()
    }

    pub fn owner(&self) -> &str {
        &self.owner
    }

    /// The server has answered a read in this page's life (card 142 slice 4 waits for it).
    pub fn is_fresh(&self) -> bool {
        self.fresh
    }

    /// The value in use for `name`: a pending choice, else the server's; `None` = the default.
    pub fn get(&self, name: &str) -> Option<Value> {
        let e = self.pending.get(name).or_else(|| self.known.get(name)).and_then(Entry::read)?;
        (!e.v.is_null()).then_some(e.v)
    }

    /// What this copy holds for `name`, the reset (`Null`) included: `None` = no choice was ever
    /// made for it on the account (or nothing is known yet).
    pub fn raw(&self, name: &str) -> Option<Value> {
        self.pending.get(name).or_else(|| self.known.get(name)).and_then(Entry::read).map(|e| e.v)
    }

    /// Reset my settings to the defaults (card 142 slice 3b): every name that has a value gets
    /// a dated `Null` at `now`, so other computers follow. Returns what was in use (for Undo).
    /// Refused, with nothing changed, until the server has answered a read in this page (a
    /// cached copy may miss choices made elsewhere, which Undo could then not put back).
    pub fn reset(&mut self, now: u64) -> Result<Map<String, Value>, String> {
        if self.owner.is_empty() || !self.fresh {
            return Err("Your settings have not been read from the server yet, so nothing was reset. Try again in a moment.".into());
        }
        let before: Map<String, Value> = crate::settings::NAMES.iter().filter_map(|(n, _)| self.get(n).map(|v| (n.to_string(), v))).collect();
        for n in before.keys() {
            self.set(n, Value::Null, now)?;
        }
        Ok(before)
    }

    /// Undo for [`Local::reset`]: puts back each value from `before` that is still at the
    /// default; a name chosen again since (here or on another computer) is left as it is.
    /// Returns the names put back; `Err` (nothing changed) when this copy is not `owner`'s, the
    /// person whose reset it was.
    pub fn undo_reset(&mut self, owner: &str, before: &Map<String, Value>, now: u64) -> Result<Vec<String>, String> {
        if owner.is_empty() || self.owner != owner {
            return Err("Someone else is signed in now, so nothing was put back.".into());
        }
        let mut back = Vec::new();
        for (n, v) in before {
            if self.get(n).is_none() && self.set(n, v.clone(), now).is_ok() {
                back.push(n.clone());
            }
        }
        Ok(back)
    }

    /// Names chosen here and not yet taken by the server.
    pub fn pending(&self) -> Vec<&str> {
        self.pending.keys().map(String::as_str).collect()
    }

    /// Whether a choice for `name` waits because the account could not be read or the last save failed,
    /// not only because its save is about to go.
    pub fn stuck(&self, name: &str) -> bool {
        self.pending.contains_key(name) && (self.failed || !self.fresh)
    }

    /// Chooses `v` for `name` (`Value::Null` = back to the default) at `now` (millis). Refused,
    /// with nothing changed, if the server would refuse it.
    pub fn set(&mut self, name: &str, v: Value, now: u64) -> Result<(), String> {
        let v = tidy(name, &v);
        check(name, &v)?;
        // Never older than what this copy already holds for it (a clock that stepped back).
        let t = now.max(time_of(&self.pending, name).or(time_of(&self.known, name)).map_or(0, |t| t + 1));
        self.pending.insert(name.to_string(), Entry { v, t }.to_value());
        self.last_edit = now;
        Ok(())
    }

    /// The save to send now (`{"changes": ..}`), if one is due: something is pending, nothing is
    /// on its way, the last change is [`DEBOUNCE_MS`] old (or the page just lost focus) and no
    /// failed save is waiting out [`RETRY_MS`].
    pub fn save_due(&mut self, now: u64, leaving: bool) -> Option<Value> {
        if self.pending.is_empty() || self.sending.is_some() || now < self.retry_after {
            return None;
        }
        if !leaving && now < self.last_edit + DEBOUNCE_MS {
            return None;
        }
        self.sending = Some(self.pending.clone());
        // Stamped with whose choices these are: the server refuses it if another person is
        // signed in by now (409), so a tab left open across a sign-out saves nothing for them.
        Some(json!({ "for": self.owner, "changes": self.pending }))
    }

    /// When (millis) what waits here can be saved: a frame must be drawn then, also on a page nobody touches. `None`:
    /// nothing waits, or its save is on its way.
    pub fn save_at(&self) -> Option<u64> {
        let waits = !self.pending.is_empty() && self.sending.is_none();
        waits.then(|| self.retry_after.max(self.last_edit + DEBOUNCE_MS))
    }

    /// Checks the copy still belongs to `who`, the person this browser last knew to be signed in.
    /// If not, the copy and everything pending is dropped at once (nothing is sent for them).
    pub fn owned_by(&mut self, who: &str) -> bool {
        if self.owner == who {
            return true;
        }
        self.drop_all();
        false
    }

    fn drop_all(&mut self) {
        *self = Local::default();
        self.focused = true;
    }

    /// True once the copy has been dropped (another person is signed in): ask who it is again.
    pub fn dropped(&self) -> bool {
        self.owner.is_empty()
    }

    /// The page's focus this frame. True when it just came back: ask the server again
    /// ([`Local::fetched`]); a failed save waits no longer.
    pub fn focus(&mut self, focused: bool) -> bool {
        let back = focused && !self.focused;
        self.focused = focused;
        if back {
            self.retry_after = 0;
        }
        back
    }

    /// The server's answer to a read (`GET api/me/settings`, or `api/info`'s `settings`). An
    /// answer that does not read cleanly changes nothing (`Err`).
    pub fn fetched(&mut self, settings: &Value) -> Result<(), String> {
        let area = read_area(settings).ok_or(UNREADABLE)?;
        self.known = area;
        self.fresh = true;
        // A pending choice the server already has something as new as stays only if newer.
        let known = &self.known;
        self.pending.retain(|n, e| Entry::read(e).is_some_and(|e| time_of(known, n).is_none_or(|k| e.t > k)));
        Ok(())
    }

    /// The question goes out; each try is a new one. Only what is chosen after it is surely newer than its answer: a
    /// choice made before, on a computer that was offline, may be older than one made elsewhere, so there the times decide.
    pub fn asking(&mut self) {
        self.asked = Some(self.pending.clone());
    }

    /// [`Local::fetched`] for the answer to the question: what was chosen here since it was asked stays, also when this
    /// computer's clock is behind and the server's own choice looks newer.
    fn answered(&mut self, settings: &Value) -> Result<(), String> {
        let area = read_area(settings).ok_or(UNREADABLE)?;
        if let Some(asked) = self.asked.take() {
            for (name, e) in self.pending.iter_mut().filter(|(name, e)| asked.get(*name) != Some(&**e)) {
                if let (Some(mine), Some(t)) = (Entry::read(e), time_of(&area, name))
                    && mine.t <= t
                {
                    *e = Entry { v: mine.v, t: t + 1 }.to_value();
                }
            }
        }
        self.fetched(settings)
    }

    /// The focus catch-up's answer (`GET api/info`): its `settings` are taken only once the reply
    /// says this copy's owner is still the one signed in. Another person drops the copy (nothing
    /// of theirs is stored under this owner); a reply with nobody in it drops the copy too (signed out
    /// elsewhere); no readable settings, or an answer that isn't the server's, changes nothing (`Err`).
    pub fn caught_up(&mut self, info: &Value) -> Result<(), String> {
        if !tells_who(info) {
            return Err(FOREIGN.into());
        }
        let Some(who) = info["user"]["username"].as_str().filter(|u| !u.is_empty()) else {
            // Nobody is signed in any more (signed out in another tab): store nothing of this copy.
            self.drop_all();
            return Err("Nobody is signed in now.".into());
        };
        if !self.owned_by(who) {
            return Err("Someone else is signed in now.".into());
        }
        self.answered(&info["settings"])
    }

    /// The server's answer to the save on its way: `status` and its JSON. 200: the server's merge
    /// is the truth; what was sent and not changed since is no longer pending. 400 (refused): the
    /// sent choices are dropped (sending them again cannot work). 409 (another person is signed in): the whole copy is dropped. Anything else (offline, 503,
    /// a damaged answer): everything stays pending and is tried again after [`RETRY_MS`].
    pub fn sent(&mut self, status: u16, body: Option<&Value>, now: u64) {
        let Some(sent) = self.sending.take() else { return };
        if status == 409 {
            // "Signed in as someone else": nothing was saved; this copy is not theirs.
            self.drop_all();
            return;
        }
        self.failed = false;
        let unchanged = |p: &Map<String, Value>, n: &str, e: &Value| p.get(n) == Some(e);
        match (status, body.map(|b| &b["settings"])) {
            (200, Some(s)) if read_area(s).is_some() => {
                for (n, e) in &sent {
                    if unchanged(&self.pending, n, e) {
                        self.pending.remove(n);
                    }
                }
                let _ = self.fetched(s);
            }
            (400, _) => {
                for (n, e) in &sent {
                    if unchanged(&self.pending, n, e) {
                        self.pending.remove(n);
                    }
                }
            }
            _ => {
                (self.failed, self.retry_after) = (true, now + RETRY_MS);
                // Each try may end the same way: told once.
                let why = body.and_then(|b| b["error"].as_str()).filter(|_| sent.contains_key("sheets.formats"));
                let told = why.is_some_and(|why| self.refusal.as_ref().is_some_and(|(before, tell)| before == why && !tell));
                self.refusal = why.map(|why| (why.to_string(), !told));
                return;
            }
        }
        self.refusal = None;
    }

    /// What the person is to be told about the last save (card 691): the server's words, once.
    pub fn take_refusal(&mut self) -> Option<String> {
        let (why, tell) = self.refusal.as_mut()?;
        std::mem::take(tell).then(|| why.clone())
    }
}

/// Signing out: forget this browser's copy, so the next person never sees it.
pub fn forget() {
    crate::settings_view::forget_early();
    crate::units::forget_early();
    crate::corrections::forget_early();
    #[cfg(target_arch = "wasm32")]
    web::forget();
    #[cfg(all(test, not(target_arch = "wasm32")))]
    stand_in::put(None);
}

/// Off the browser there is no copy, except the one a test puts here: [`get`], [`set`], [`owner`] and
/// [`with_local`] then work on it as on the browser's.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) mod stand_in {
    use super::Local;

    #[cfg(test)]
    thread_local! {
        static LOCAL: std::cell::RefCell<(Option<Local>, u64)> = const { std::cell::RefCell::new((None, 0)) };
    }

    /// Puts `l` in place of the copy that was there, which it gives back.
    #[cfg(test)]
    pub fn put(l: Option<Local>) -> Option<Local> {
        LOCAL.with(|x| std::mem::replace(&mut x.borrow_mut().0, l))
    }

    /// The time from now on.
    #[cfg(test)]
    pub fn set_time(now: u64) {
        LOCAL.with(|x| x.borrow_mut().1 = now);
    }

    /// Runs `f` on the copy and the time.
    pub fn with<R>(f: impl FnOnce(&mut Local, u64) -> R) -> Option<R> {
        #[cfg(test)]
        return LOCAL.with(|x| {
            let (l, now) = &mut *x.borrow_mut();
            l.as_mut().map(|l| f(l, *now))
        });
        #[cfg(not(test))]
        {
            let _ = f;
            None
        }
    }
}

/// The value in use for `name` for the person signed in here (`None` = default or not known yet).
pub fn get(name: &str) -> Option<Value> {
    #[cfg(target_arch = "wasm32")]
    return web::with(|l| l.get(name)).flatten();
    #[cfg(not(target_arch = "wasm32"))]
    stand_in::with(|l, _| l.get(name)).flatten()
}

/// [`get`], and until it is known who is signed in the copy kept in this browser (cleared on signing
/// out), for a look that must be right in the first frame. Never for anything that is saved.
pub fn get_or_kept(name: &str) -> Option<Value> {
    #[cfg(target_arch = "wasm32")]
    return web::with(|l| l.get(name)).unwrap_or_else(|| web::kept(name));
    #[cfg(not(target_arch = "wasm32"))]
    get(name)
}

/// What the account holds for `name`, a reset (`Null`) included; `None` = never chosen, or not
/// known yet. See [`Local::raw`].
pub fn raw(name: &str) -> Option<Value> {
    #[cfg(target_arch = "wasm32")]
    return web::with(|l| l.raw(name)).flatten();
    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = name;
        None
    }
}

/// See [`Local::stuck`].
pub fn stuck(name: &str) -> bool {
    with_local(|l| l.stuck(name)).unwrap_or(false)
}

/// Whether the question who is signed in here got no answer (offline, or the server had a fault).
pub fn unanswered() -> bool {
    #[cfg(target_arch = "wasm32")]
    return web::unanswered();
    #[cfg(not(target_arch = "wasm32"))]
    false
}

/// Runs `f` on the copy of the person signed in here (`None` = no copy yet, or off the browser).
pub fn with_local<R>(f: impl FnOnce(&mut Local) -> R) -> Option<R> {
    #[cfg(target_arch = "wasm32")]
    return web::with(f);
    #[cfg(not(target_arch = "wasm32"))]
    stand_in::with(|l, _| f(l))
}

/// Keeps the copy in this browser now (after a change made through [`with_local`]).
pub fn keep_now() {
    #[cfg(target_arch = "wasm32")]
    web::keep();
}

/// Who this browser's copy belongs to (`None` = nobody known yet).
pub fn owner() -> Option<String> {
    #[cfg(target_arch = "wasm32")]
    return web::with(|l| l.owner().to_string()).filter(|o| !o.is_empty());
    #[cfg(not(target_arch = "wasm32"))]
    stand_in::with(|l, _| l.owner().to_string()).filter(|o| !o.is_empty())
}

/// Resets every setting of the person signed in here (see [`Local::reset`]); the values that
/// were in use come back for Undo. `Err` = nothing was reset.
pub fn reset_all() -> Result<Map<String, Value>, String> {
    #[cfg(target_arch = "wasm32")]
    return web::reset_all();
    #[cfg(not(target_arch = "wasm32"))]
    Err("Settings are kept by the browser build.".into())
}

/// Undo for [`reset_all`] (see [`Local::undo_reset`]). `Err` = nobody is signed in here now.
pub fn undo_reset(owner: &str, before: &Map<String, Value>) -> Result<Vec<String>, String> {
    #[cfg(target_arch = "wasm32")]
    return web::undo_reset(owner, before);
    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = (owner, before);
        Err("Settings are kept by the browser build.".into())
    }
}

/// Chooses a setting for the person signed in here (used at once, saved shortly). `Err` when it
/// is refused or nobody is known to be signed in yet.
pub fn set(name: &str, v: Value) -> Result<(), String> {
    #[cfg(target_arch = "wasm32")]
    return web::set(name, v);
    #[cfg(not(target_arch = "wasm32"))]
    stand_in::with(|l, now| l.set(name, v, now)).unwrap_or_else(|| Err("Settings are kept by the browser build.".into()))
}

/// Call every frame from each app: `base` is the way to the server's `api/` from this page
/// (`""` for Drive/Sheets, `"../"` for Docs and Slides); `focused` is whether the page has focus.
/// Learns who is signed in, sends due saves and asks again when focus comes back or the server didn't answer.
/// `wake` draws a frame: after an answer, and when it is time to save or to ask again.
pub fn tick(base: &str, focused: bool, wake: impl Fn() + 'static) {
    #[cfg(target_arch = "wasm32")]
    web::tick(base, focused, wake);
    #[cfg(not(target_arch = "wasm32"))]
    let _ = (base, focused, wake);
}

/// [`Local::take_refusal`] for the person signed in here.
pub fn take_refusal() -> Option<String> {
    #[cfg(target_arch = "wasm32")]
    return web::with(Local::take_refusal).flatten();
    #[cfg(not(target_arch = "wasm32"))]
    stand_in::with(|l, _| l.take_refusal()).flatten()
}

/// Test hook support (`?test` pages only): `settings:set` `{name, value}` chooses a setting as
/// the person signed in here would. `None` = not a settings command.
pub fn test_run(id: &str, params: &Value) -> Option<Result<Value, String>> {
    if id != "settings:set" {
        return None;
    }
    let Some(name) = params["name"].as_str() else { return Some(Err("settings:set needs `name`".into())) };
    Some(set(name, params["value"].clone()).map(|()| json!({ "set": name })))
}

/// Test hook support: adds `settings` (who this copy belongs to, the value in use for each name,
/// the names still waiting to be saved) to a snapshot object.
pub fn test_state(snapshot: &mut Value) {
    #[cfg(target_arch = "wasm32")]
    {
        let s = web::with(|l| {
            let names = ["scheme", "compact"];
            let values: Map<String, Value> = names.iter().filter_map(|n| l.get(n).map(|v| (n.to_string(), v))).collect();
            json!({ "owner": l.owner(), "values": values, "pending": l.pending() })
        });
        if let Some(o) = snapshot.as_object_mut() {
            o.insert("settings".into(), s.unwrap_or(Value::Null));
            o.insert("settings_ask".into(), crate::settings_ask::test_state());
        }
    }
    #[cfg(not(target_arch = "wasm32"))]
    let _ = snapshot;
}

#[cfg(target_arch = "wasm32")]
mod web {
    use super::{CACHE_KEY, Local, Question, take_answer};
    use serde_json::Value;
    use std::cell::{Cell, RefCell};
    use wasm_bindgen::JsCast;

    /// How long the question may take, and a save (a busy server may still be writing it).
    const QUESTION_MS: i32 = 10_000;
    const SAVE_MS: i32 = 30_000;

    thread_local! {
        static LOCAL: RefCell<Option<Local>> = const { RefCell::new(None) };
        /// A request (who am I, a read, a save) is on its way.
        static BUSY: Cell<bool> = const { Cell::new(false) };
        static QUESTION: RefCell<Question> = const { RefCell::new(Question::OPENED) };
        /// How often somebody signed out here: an answer to a question from before that is not used.
        static SIGNED_OUT: Cell<u32> = const { Cell::new(0) };
        /// The time ([`Local::save_at`]) a frame has been asked for.
        static SAVE_WAKE: Cell<u64> = const { Cell::new(0) };
        static WAS_FOCUSED: Cell<bool> = const { Cell::new(true) };
        /// Who `api/info` last said is signed in here.
        static KNOWN: RefCell<String> = const { RefCell::new(String::new()) };
        /// The last `api/info` that asked who is signed in got no answer.
        static UNANSWERED: Cell<bool> = const { Cell::new(false) };
    }

    pub fn unanswered() -> bool {
        UNANSWERED.with(Cell::get)
    }

    fn now() -> u64 {
        js_sys::Date::now() as u64
    }

    fn storage() -> Option<web_sys::Storage> {
        web_sys::window()?.local_storage().ok().flatten()
    }

    pub fn forget() {
        SIGNED_OUT.with(|n| n.set(n.get() + 1));
        LOCAL.with(|l| *l.borrow_mut() = None);
        KNOWN.with(|k| k.borrow_mut().clear());
        if let Some(s) = storage() {
            let _ = s.remove_item(CACHE_KEY);
        }
    }

    pub fn with<R>(f: impl FnOnce(&mut Local) -> R) -> Option<R> {
        LOCAL.with(|l| l.borrow_mut().as_mut().map(f))
    }

    pub fn kept(name: &str) -> Option<Value> {
        thread_local! {
            /// As the browser had it when this page started: asked for in every frame.
            static AT_START: Option<Local> = storage().and_then(|s| s.get_item(CACHE_KEY).ok().flatten()).and_then(|text| {
                let c: Value = serde_json::from_str(&text).ok()?;
                Some(Local::from_cache(Some(&text), c["owner"].as_str()?))
            });
        }
        AT_START.with(|l| l.as_ref()?.get(name))
    }

    /// Drops a copy that is not the known person's, or one the server said is not theirs, and
    /// makes the next tick ask who is signed in. True = the copy is fine.
    fn check_owner() -> bool {
        let who = KNOWN.with(|k| k.borrow().clone());
        let ok = with(|l| !l.dropped() && l.owned_by(&who)).unwrap_or(false);
        if !ok {
            LOCAL.with(|l| *l.borrow_mut() = None);
            KNOWN.with(|k| k.borrow_mut().clear());
            QUESTION.with(|q| q.borrow_mut().ask());
            if let Some(s) = storage() {
                let _ = s.remove_item(CACHE_KEY);
            }
        }
        ok
    }

    /// Keeps the copy in the browser, never one stamped for someone but the known person.
    pub fn keep() {
        if !check_owner() {
            return;
        }
        if let (Some(text), Some(s)) = (with(|l| l.to_cache()), storage()) {
            let _ = s.set_item(CACHE_KEY, &text);
        }
    }

    pub fn set(name: &str, v: Value) -> Result<(), String> {
        with(|l| l.set(name, v, now())).ok_or("Not signed in yet.")??;
        keep();
        Ok(())
    }

    pub fn reset_all() -> Result<serde_json::Map<String, Value>, String> {
        if !check_owner() {
            return Err("Not signed in yet, so nothing was reset.".into());
        }
        let out = with(|l| l.reset(now())).ok_or("Not signed in yet, so nothing was reset.")??;
        keep();
        Ok(out)
    }

    pub fn undo_reset(owner: &str, before: &serde_json::Map<String, Value>) -> Result<Vec<String>, String> {
        if !check_owner() {
            return Err("Someone else is signed in now, so nothing was put back.".into());
        }
        let out = with(|l| l.undo_reset(owner, before, now())).ok_or("Not signed in now, so nothing was put back.")??;
        keep();
        Ok(out)
    }

    /// The answer, or `Err` when there is none within `limit_ms`: then the request is ended.
    async fn call(method: &str, url: String, body: Option<String>, limit_ms: i32) -> Result<(u16, Option<Value>), String> {
        let w = web_sys::window().ok_or("no window")?;
        let init = web_sys::RequestInit::new();
        let ending = web_sys::AbortController::new().map_err(|e| format!("{e:?}"))?;
        init.set_signal(Some(&ending.signal()));
        let end = wasm_bindgen::closure::Closure::once_into_js(move || ending.abort());
        let timer = w.set_timeout_with_callback_and_timeout_and_arguments_0(end.unchecked_ref(), limit_ms).map_err(|e| format!("{e:?}"))?;
        let answer = send(&w, &init, method, url, body).await;
        w.clear_timeout_with_handle(timer);
        answer
    }

    async fn send(
        w: &web_sys::Window,
        init: &web_sys::RequestInit,
        method: &str,
        url: String,
        body: Option<String>,
    ) -> Result<(u16, Option<Value>), String> {
        init.set_method(method);
        init.set_credentials(web_sys::RequestCredentials::SameOrigin);
        // Chromium lets a question wait for the answer to an earlier one for the same address, in case it can be kept.
        let _ = js_sys::Reflect::set(init, &"cache".into(), &"no-store".into());
        if let Some(b) = &body {
            init.set_body(&b.into());
        }
        let req = web_sys::Request::new_with_str_and_init(&url, init).map_err(|e| format!("{e:?}"))?;
        let resp: web_sys::Response = wasm_bindgen_futures::JsFuture::from(w.fetch_with_request(&req))
            .await
            .map_err(|_| "offline".to_string())?
            .dyn_into()
            .map_err(|_| "bad reply".to_string())?;
        let text = match resp.text() {
            Ok(p) => wasm_bindgen_futures::JsFuture::from(p).await.ok().and_then(|t| t.as_string()).unwrap_or_default(),
            Err(_) => String::new(),
        };
        Ok((resp.status(), serde_json::from_str(&text).ok()))
    }

    /// Runs one request; it gives how many seconds to wait before the question is asked again, if it is.
    fn spawn(f: impl Future<Output = Option<f64>> + 'static, wake: impl Fn() + 'static) {
        BUSY.with(|b| b.set(true));
        wasm_bindgen_futures::spawn_local(async move {
            let wait = f.await;
            // Saves go on while the question waits.
            BUSY.with(|b| b.set(false));
            wake();
            if let Some(secs) = wait {
                // A little longer, so that it is time by then.
                crate::reconnect::pause(secs + 0.05).await;
                wake();
            }
        });
    }

    /// Who is signed in, and their settings: `api/info` and not `api/me/settings`, because the answer must say whose
    /// settings these are before they are stored (card 142 step 2 review, item 2).
    async fn ask(url: String) -> Option<f64> {
        with(Local::asking);
        let before = SIGNED_OUT.with(Cell::get);
        let answer = match call("GET", url, None, QUESTION_MS).await {
            Ok((200, info)) => info,
            _ => None,
        };
        if SIGNED_OUT.with(Cell::get) != before {
            // Whose answer this is says nothing any more. The question stays open and goes out again.
            return None;
        }
        let mut copy = LOCAL.with(|l| l.borrow_mut().take());
        let first = copy.is_none();
        let answered = take_answer(&mut copy, answer.as_ref(), || storage()?.get_item(CACHE_KEY).ok().flatten());
        if first && let Some(l) = &copy {
            KNOWN.with(|k| *k.borrow_mut() = l.owner().to_string());
        }
        let known = copy.is_some();
        LOCAL.with(|l| *l.borrow_mut() = copy);
        UNANSWERED.with(|u| u.set(!answered));
        let wait = QUESTION.with(|q| q.borrow_mut().heard(answered, now()));
        if known && answer.is_some() {
            // Someone else's answer dropped the copy: forget it here and ask again.
            keep();
        }
        wait
    }

    pub fn tick(base: &str, focused: bool, wake: impl Fn() + 'static) {
        if !WAS_FOCUSED.with(|w| w.replace(focused)) && focused {
            QUESTION.with(|q| q.borrow_mut().ask());
        }
        if BUSY.with(Cell::get) {
            return;
        }
        // The copy must be the known person's before anything is sent.
        if LOCAL.with(|l| l.borrow().is_some()) {
            check_owner();
        }
        let t = now();
        let save = with(|l| {
            l.focus(focused);
            l.save_due(t, !focused)
        });
        if let Some(body) = save.flatten() {
            let url = format!("{base}api/me/settings");
            let save = async move {
                let r = call("POST", url, Some(body.to_string()), SAVE_MS).await;
                let (status, json) = r.unwrap_or((0, None));
                with(|l| l.sent(status, json.as_ref(), now()));
                // A 409 dropped the copy: forget it here too and ask who is signed in again.
                keep();
                None
            };
            spawn(save, wake);
        } else if QUESTION.with(|q| q.borrow().due(t)) {
            spawn(ask(format!("{base}api/info")), wake);
        } else if let Some(at) = with(|l| l.save_at()).flatten()
            && SAVE_WAKE.with(|w| w.replace(at)) != at
        {
            wasm_bindgen_futures::spawn_local(async move {
                crate::reconnect::pause(at.saturating_sub(t) as f64 / 1000.0 + 0.05).await;
                wake();
            });
        }
    }
}

#[cfg(test)]
#[path = "settings_sync_tests.rs"]
mod tests;
