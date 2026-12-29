//! What every app says beside a file's name about saving (card 640): one set of states, one text for
//! each, one "ago" and one way to write a date. An app hands over FACTS ([`Info`]: the state, when the
//! server last saved the file and who did it) and never words; `header` draws them.
//!
//! The time is the server's ([`LastSave::from_header`], [`LastSave::from_answer`]), never the moment the
//! page was opened. The words need no egui and take the time as an argument, so they are tested as they
//! are.

use crate::days;
use crate::save::{Reply, classify};
use crate::save_rules::Next;
use crate::unsent::Keeping;

/// What is said (after "Not saved: ") when a sign-in page or a proxy answered instead of the server.
pub const FOREIGN: &str = "something other than Starbase answered. Sign in on the home screen in another tab";

/// Whether the server itself can have said this `body` to a request that changes something. Its "yes" (2xx) is
/// always a JSON object or a list; a sign-in page or a gateway before the server says 200 with a page of its own.
pub fn said_yes(status: u16, body: &[u8]) -> bool {
    let body = body.trim_ascii();
    !(200..=299).contains(&status) || matches!((body.first(), body.last()), (Some(b'{'), Some(b'}')) | (Some(b'['), Some(b']')))
}

/// The reply header of `GET api/files/<id>`: when the file was last saved and by whom.
pub const HEADER: &str = "X-Last-Save";
/// The same in the answer to a save.
pub const FIELD: &str = "last_save";

/// Where saving stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Kind {
    /// Never saved: a new file with nothing in it.
    New,
    /// Being opened: nothing is written.
    Opening,
    /// Changed, and the save hasn't started yet.
    Unsaved,
    /// A save is on its way.
    Saving,
    #[default]
    Saved,
    /// The server can't be reached. Tried again by itself.
    Offline,
    /// Tried again by itself after signing in.
    SignedOut,
    /// The server couldn't save it ([`Info::said`]). Tried again by itself.
    Problem,
    /// This person may not change the file (any more).
    Refused,
    /// The file was put in the Bin or taken away from this person (the server gives both one answer).
    Gone,
    ViewOnly,
    /// May comment, not change, and no comment is on its way.
    CommentOnly,
}

impl Kind {
    pub const ALL: [Kind; 12] = [
        Kind::New,
        Kind::Opening,
        Kind::Unsaved,
        Kind::Saving,
        Kind::Saved,
        Kind::Offline,
        Kind::SignedOut,
        Kind::Problem,
        Kind::Refused,
        Kind::Gone,
        Kind::ViewOnly,
        Kind::CommentOnly,
    ];

    /// The word the apps' test hooks report.
    pub fn word(self) -> &'static str {
        match self {
            Kind::New => "new",
            Kind::Opening => "opening",
            Kind::Unsaved => "unsaved",
            Kind::Saving => "saving",
            Kind::Saved => "saved",
            Kind::Offline => "offline",
            Kind::SignedOut => "signedout",
            Kind::Problem => "problem",
            Kind::Refused => "refused",
            Kind::Gone => "gone",
            Kind::ViewOnly => "viewonly",
            Kind::CommentOnly => "commentonly",
        }
    }

    /// What a save that was not taken means: the server's answer (an HTTP status or a network error) and
    /// what [`crate::save_rules::next`] made of it. `None`: nothing is wrong. `first`: the save makes a new
    /// file, so a missing folder is not a missing file.
    pub fn trouble(answer: &Result<u16, String>, step: &Next, first: bool) -> Option<Kind> {
        match step {
            Next::Saved | Next::KeepCopy | Next::AwaitRestore => None,
            Next::SignedOut => Some(Kind::SignedOut),
            Next::NotAllowed => Some(Kind::Refused),
            Next::KeepHere => Some(Kind::Problem),
            // Something answered, only not the server: the words say what to do.
            Next::Offline(_) | Next::TryAgain(_) if matches!(answer, Err(why) if why == FOREIGN) => Some(Kind::Problem),
            Next::Offline(_) => Some(Kind::Offline),
            Next::TryAgain(_) if *answer == Ok(404) && !first => Some(Kind::Gone),
            // Slides words a lost connection as a failed save.
            Next::TryAgain(_) if matches!(classify(answer.clone(), ""), Reply::Offline(_)) => Some(Kind::Offline),
            Next::TryAgain(_) => Some(Kind::Problem),
        }
    }
}

/// Who made the last change.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum By {
    /// Not known (changed outside Starbase, or sign-in is off).
    #[default]
    Unknown,
    You,
    Name(String),
}

/// When the file was last saved (seconds since 1970, UTC, by the server) and by whom.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LastSave {
    pub at: i64,
    pub by: By,
}

impl LastSave {
    /// `at` 0 or less means the time isn't known.
    pub fn new(at: i64, by: By) -> Option<LastSave> {
        (at > 0).then_some(LastSave { at, by })
    }
}

#[cfg(feature = "settings")]
impl LastSave {
    /// From [`HEADER`]'s text.
    pub fn from_header(text: Option<&str>) -> Option<LastSave> {
        Self::read(&serde_json::from_str(text?).ok()?)
    }

    /// From a save's answer ([`FIELD`]).
    pub fn from_answer(answer: &serde_json::Value) -> Option<LastSave> {
        Self::read(&answer[FIELD])
    }

    fn read(v: &serde_json::Value) -> Option<LastSave> {
        let by = match v["by"].as_str() {
            _ if v["you"].as_bool() == Some(true) => By::You,
            Some(name) if !name.is_empty() => By::Name(name.into()),
            _ => By::Unknown,
        };
        Self::new(v["at"].as_i64()?, by)
    }
}

/// The facts an app hands over.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Info {
    pub kind: Kind,
    pub last: Option<LastSave>,
    /// Offline: what closing the tab would leave in this browser. `None`: no change is waiting.
    pub keeping: Option<Keeping>,
    /// [`Kind::Problem`]: the server's own short reason.
    pub said: String,
    /// [`Kind::ViewOnly`] inside a shared drive: [`crate::drive_reason::why_line`].
    pub why: String,
    /// A failed save is kept and can be sent now. The button shows only with [`Kind::Problem`].
    pub retry: bool,
    /// A file on this computer: no server, no time.
    pub local: bool,
    /// A click opens version history.
    pub history: bool,
}

impl Info {
    pub fn new(kind: Kind) -> Info {
        Info { kind, ..Default::default() }
    }

    /// Whether Retry shows: only where pressing it can help.
    pub fn can_retry(&self) -> bool {
        self.retry && self.kind == Kind::Problem
    }
}

/// What an open page knows about its file's saving, kept by the apps that save whole files (Docs, Slides).
#[derive(Clone, Debug, Default)]
pub struct Facts {
    pub last: Option<LastSave>,
    /// The file is in the Bin or was taken away: the server gave its page no answer but "no such file".
    pub gone: bool,
    /// The page, which could change the file, became read-only because it was gone.
    lost: bool,
    /// Why the newest save was not taken, and the server's own words.
    trouble: Option<(Kind, String)>,
    back: u32,
}

impl Facts {
    /// The file was read again.
    pub fn opened(&mut self, last: Option<LastSave>) {
        *self = Facts { last, back: self.back, ..Facts::default() };
    }

    /// The page asked after its file, and it is `there` or gone; `could_change`: the page may change it so
    /// far (a page that loses its file stays read-only until it is loaded again).
    pub fn asked(&mut self, there: bool, could_change: bool) {
        self.lost |= !there && could_change;
        self.gone = !there;
    }

    /// Why a read-only page is read-only when the file it lost is back ([`Info::why`]).
    pub fn back(&self) -> Option<&'static str> {
        (self.lost && !self.gone).then_some(BACK)
    }

    /// A save was answered.
    pub fn answered(&mut self, answer: &Result<u16, String>, step: &Next, said: &str, first: bool) {
        self.trouble = Kind::trouble(answer, step, first).map(|kind| (kind, said.to_string()));
    }

    /// The state of a page whose newest save failed; `why`: what the app said of it.
    pub fn failed(&self, why: &str) -> (Kind, String) {
        self.trouble.clone().unwrap_or_else(|| (Kind::Problem, plain(why).to_string()))
    }

    /// Something other than the server answered the newest save ([`FOREIGN`]).
    pub fn foreign(&self) -> bool {
        self.trouble.as_ref().is_some_and(|(_, said)| said == FOREIGN)
    }

    /// The browser said the network is back since the last call ([`times_back_online`]).
    pub fn back_online(&mut self, times: u32) -> bool {
        std::mem::replace(&mut self.back, times) != times
    }
}

/// Why a page is "View only" whose file could not be opened (card 647): it can't be read either.
pub const NOT_OPEN: &str = "This file isn't open";

/// A file came back from the Bin, or was shared again, while its page was open.
pub const BACK: &str = "This file is back. Load this page again to change it (first download a copy, File menu, if something wasn't saved)";

/// A failed save's words without the "Not saved:" they start with (the chip says that).
pub fn plain(why: &str) -> &str {
    why.strip_prefix("Not saved").map_or(why, |w| w.trim_start_matches([':', ' ']))
}

/// How long ago `at` was: "just now", "5 min ago", "3 h ago", then the date. A time in the future (the
/// clock of this computer is behind the server's) is "just now".
pub fn ago(at: i64, now: i64, offset_min: i32) -> String {
    match now.saturating_sub(at) {
        i64::MIN..=59 => "just now".into(),
        s @ 60..=3599 => format!("{} min ago", s / 60),
        s @ 3600..=86_399 => format!("{} h ago", s / 3600),
        _ => date(at, now, offset_min),
    }
}

fn local(at: i64, offset_min: i32) -> (i64, i64) {
    let t = at + i64::from(offset_min) * 60;
    (t.div_euclid(86_400) + days::UNIX_EPOCH_DAY, t.rem_euclid(86_400) / 60)
}

fn day_month(day: i64) -> (i64, String) {
    let (y, m, d) = days::ymd(day);
    (y, format!("{d} {}", &days::MONTHS[(m - 1) as usize][..3]))
}

/// "12 Dec", with the year when it isn't this one: "12 Dec 2025". `offset_min`: the local time's minutes
/// east of UTC.
pub fn date(at: i64, now: i64, offset_min: i32) -> String {
    let (year, text) = day_month(local(at, offset_min).0);
    if year == day_month(local(now, offset_min).0).0 { text } else { format!("{text} {year}") }
}

/// The exact time: "12 Dec 2026, 14:05".
pub fn date_time(at: i64, offset_min: i32) -> String {
    let (day, minutes) = local(at, offset_min);
    let (year, text) = day_month(day);
    format!("{text} {year}, {:02}:{:02}", minutes / 60, minutes % 60)
}

/// The short text beside the name.
pub fn chip(info: &Info, now: i64, offset_min: i32) -> String {
    match info.kind {
        Kind::New => "Not saved yet".into(),
        Kind::Opening => "Opening…".into(),
        Kind::Unsaved | Kind::Saving => "Saving…".into(),
        Kind::Saved if info.local => "Saved on this computer".into(),
        Kind::Saved => match &info.last {
            Some(last) => format!("Saved {}", ago(last.at, now, offset_min)),
            None => "Saved".into(),
        },
        Kind::Offline => "Offline".into(),
        Kind::SignedOut => "Signed out".into(),
        Kind::Problem | Kind::Refused | Kind::Gone => "Can't save".into(),
        Kind::ViewOnly => "View only".into(),
        Kind::CommentOnly => "Comment only".into(),
    }
}

/// What pointing at it says, a line each: what is wrong and what to do, then the exact time of the last
/// save and who made it.
pub fn hover(info: &Info, now: i64, offset_min: i32) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    match info.kind {
        Kind::New => lines.push("It saves by itself as soon as you change something.".into()),
        Kind::Opening | Kind::Saved => {}
        Kind::Unsaved | Kind::Saving => lines.push("Your latest changes are being saved.".into()),
        Kind::Offline => {
            lines.push(match info.keeping {
                None => "The server can't be reached. It is tried again by itself.".into(),
                Some(keeping) => crate::save::offline_detail(&crate::save::offline_words(keeping, now as f64, offset_min)).to_string(),
            });
        }
        Kind::SignedOut => lines.push("Sign in again in another tab. Keep this tab open: your changes are kept here and saved after that.".into()),
        Kind::Problem => {
            let said = info.said.trim().trim_end_matches('.');
            lines.push(if said.is_empty() { "It couldn't be saved.".into() } else { format!("It couldn't be saved: {said}.") });
            lines.push(if info.can_retry() {
                "Keep this tab open: your changes are kept here and it is tried again by itself.".into()
            } else {
                "Keep this tab open, or download a copy (File menu) to keep your latest changes.".into()
            });
        }
        Kind::Refused => lines.push("You can't change this file any more. To keep your latest changes, download a copy (File menu).".into()),
        Kind::Gone => {
            lines.push("This file can't be found where it was: it is in the Bin, it was moved, or it isn't shared with you any more.".into());
            lines.push("Your latest changes are kept in this tab until it is back, so keep the tab open. Is it in the Bin? Restore it there. You can also download a copy (File menu).".into());
        }
        Kind::ViewOnly if !info.why.is_empty() => lines.push(format!("{}.", info.why.trim_end_matches('.'))),
        Kind::ViewOnly => lines.push("You can read this file but not change it.".into()),
        Kind::CommentOnly => lines.push("You can comment on this file but not change it.".into()),
    }
    if let Some(last) = info.last.as_ref().filter(|_| !info.local) {
        let by = match &last.by {
            By::Unknown => String::new(),
            By::You => " by you".into(),
            By::Name(name) => format!(" by {name}"),
        };
        lines.push(format!("Last saved {}{by}", date_time(last.at, offset_min)));
    }
    if info.history {
        lines.push("Click for version history".into());
    }
    if lines.is_empty() {
        lines.push(chip(info, now, offset_min));
    }
    lines
}

/// The time now and the local time zone, for [`chip`] and [`hover`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Clock {
    pub now: i64,
    /// Minutes east of UTC; `None`: as this computer says, for the moment that is shown (summer time).
    pub offset_min: Option<i32>,
}

impl Clock {
    /// This computer's.
    pub fn here() -> Clock {
        #[cfg(target_arch = "wasm32")]
        let now = (js_sys::Date::now() / 1000.0) as i64;
        #[cfg(not(target_arch = "wasm32"))]
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64);
        Clock { now, offset_min: None }
    }

    /// The time zone's minutes east of UTC at `at`.
    pub fn offset(&self, at: i64) -> i32 {
        #[cfg(target_arch = "wasm32")]
        let here = -(js_sys::Date::new(&(at as f64 * 1000.0).into()).get_timezone_offset() as i32);
        #[cfg(not(target_arch = "wasm32"))]
        let here = {
            let _ = at;
            0
        };
        self.offset_min.unwrap_or(here)
    }

    /// For `info`: the time zone as it was when the file was last saved.
    pub fn for_info(&self, info: &Info) -> (i64, i32) {
        (self.now, self.offset(info.last.as_ref().map_or(self.now, |l| l.at)))
    }
}

/// How often the browser said that the network is back, since the page opened: a page that kept a failed
/// save sends it at once when this moves, instead of waiting out its pause. The first call starts
/// listening; `woken` runs at each event.
#[cfg(target_arch = "wasm32")]
pub fn times_back_online(woken: impl Fn() + 'static) -> u32 {
    use std::cell::Cell;
    use wasm_bindgen::JsCast as _;
    thread_local! {
        static BACK: Cell<Option<u32>> = const { Cell::new(None) };
    }
    if let Some(n) = BACK.get() {
        return n;
    }
    BACK.set(Some(0));
    let heard = wasm_bindgen::closure::Closure::<dyn FnMut()>::new(move || {
        BACK.set(Some(BACK.get().unwrap_or(0) + 1));
        woken();
    });
    if let Some(w) = web_sys::window() {
        let _ = w.add_event_listener_with_callback("online", heard.as_ref().unchecked_ref());
    }
    // It lives as long as the page.
    heard.forget();
    0
}

#[cfg(test)]
#[path = "saved_tests.rs"]
mod tests;
