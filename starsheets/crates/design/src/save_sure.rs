//! A save whose answer never came (card 402): the rule every app follows, on top of
//! [`SaveLoop`](crate::save::SaveLoop). Pure: no egui, no browser, no clock of its own.
//!
//! After an unclear save the file may hold what was sent, or may still get it later. So the app
//! first asks the server what the file holds ([`Step::Ask`]) and then saves over exactly the version
//! the server names ([`Step::Put`]). A "(conflicted copy)" is made only when the file holds something
//! this tab never sent ([`Step::Conflict`]).
//!
//! An app opts in by driving each try with [`SaveLoop::begin`], [`SaveLoop::told`] and
//! [`SaveLoop::heard`]; an app that calls none of them saves as it always did. A try ends in `Saved`,
//! `Conflict` or `Not`, and the app hands that to [`SaveLoop::answered`] as before. While a try is under
//! way the app stops waiting after [`SaveLoop::save_limit`] / [`SaveLoop::ask_limit`], counted by a
//! [`Watch`]. Not for boards: the server changes what it stores, so nothing would ever match.

use crate::save::{Reply, SaveLoop, classify};
use sha2::{Digest, Sha256};
use std::cell::OnceCell;

/// Most fingerprints in one question (the server's cap); the oldest goes first, at worst an extra copy.
pub const MOST_SENT: usize = 16;
/// Refusals (409) in one try before it waits for the next one, should the file change after each.
pub const MOST_REFUSALS: u32 = 3;
/// Saves under this many bytes are "small": sent in one go, able to outlive the page.
pub const SMALL: usize = 60_000;
/// Seconds a small save may take in all.
pub const SMALL_SECS: f64 = 20.0;
/// Seconds a larger save may go without any progress while it is being sent.
pub const STALL_SECS: f64 = 45.0;
/// Seconds to wait for the answer once a larger save is sent, plus one per million bytes.
pub const ANSWER_SECS: f64 = 30.0;
/// Seconds for the question, and for a rename.
pub const ASK_SECS: f64 = 15.0;
/// No limit grows past this (the server's own limit for one request).
pub const MOST_SECS: f64 = 600.0;
/// Two looks at the clock further apart than this: the computer slept or the tab was paused. Hidden
/// tabs look about once a minute, which still counts as awake.
pub const SLEPT_SECS: f64 = 65.0;

/// What one content is known by: its length and SHA-256. The browser's own hashing needs https, so
/// this one is used everywhere.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Fingerprint {
    len: usize,
    sha: [u8; 32],
}

impl Fingerprint {
    pub fn of(bytes: &[u8]) -> Self {
        #[cfg(test)]
        tests::HASHED.with(|n| n.set(n.get() + 1));
        Fingerprint { len: bytes.len(), sha: Sha256::digest(bytes).into() }
    }

    /// As the question carries it: `<length>-<sha256 in small hex>`.
    pub fn to_text(&self) -> String {
        let hex: String = self.sha.iter().map(|b| format!("{b:02x}")).collect();
        format!("{}-{hex}", self.len)
    }

    /// Reads [`Fingerprint::to_text`] back; `None` for anything else.
    pub fn from_text(text: &str) -> Option<Self> {
        let (len, hex) = text.split_once('-')?;
        if hex.len() != 64 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        let mut sha = [0; 32];
        for (i, b) in sha.iter_mut().enumerate() {
            *b = u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).ok()?;
        }
        Some(Fingerprint { len: len.parse().ok()?, sha })
    }
}

/// What an app using this rule saves: the file's bytes, which never change, and their fingerprint
/// once it was needed. Hashing a large file takes a while on the page's only thread, so it is done
/// once, also for the tries after; a save that just works needs none.
#[derive(Clone, Debug)]
pub struct Content {
    bytes: Vec<u8>,
    print: OnceCell<Fingerprint>,
}

impl From<Vec<u8>> for Content {
    fn from(bytes: Vec<u8>) -> Self {
        Content { bytes, print: OnceCell::new() }
    }
}

impl Content {
    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }

    pub fn print(&self) -> Fingerprint {
        self.print.get_or_init(|| Fingerprint::of(&self.bytes)).clone()
    }
}

/// A save that was sent and not heard to be stored, and the version it named (`If-Match`).
#[derive(Clone, Debug, PartialEq, Eq)]
struct Sent {
    print: Fingerprint,
    named: String,
}

/// A save refused with a 409: the version it named, and what the refusal means if nobody changed the file.
#[derive(Clone, Debug)]
struct Refused {
    named: String,
    why: Reply,
}

/// Why there was no answer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NoAnswer {
    /// The app stopped waiting.
    Limit,
    /// The connection failed, in the browser's words.
    Network(String),
}

impl NoAnswer {
    fn why(self) -> String {
        match self {
            NoAnswer::Limit => "no answer".into(),
            NoAnswer::Network(why) => why,
        }
    }
}

/// The server's answer to the question.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Told {
    /// The file's version now, and which of the asked contents it holds, if any.
    Is { version: String, holds: Option<Fingerprint> },
    /// Refused: signed out, not allowed, in the Bin.
    Refused(Reply),
    /// A server from before the question existed.
    OldServer,
    /// No answer, or one that can't be read.
    Nothing(NoAnswer),
}

impl Told {
    /// Any answer to the question but a readable 200. `marked`: the reply says it comes from the
    /// question's own route, so a 404 means the file and not the route.
    pub fn refused(status: u16, marked: bool, reason: &str) -> Told {
        match status {
            404 if !marked => Told::OldServer,
            401 | 403 | 404 => Told::Refused(classify(Ok(status), reason)),
            _ => Told::Nothing(NoAnswer::Network(reason.to_string())),
        }
    }
}

/// What the app does next in this try.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Step {
    /// Ask the server which of these the file holds, then [`SaveLoop::told`].
    Ask(Vec<Fingerprint>),
    /// Send the content with `If-Match:` this version, then [`SaveLoop::heard`].
    Put(String),
    /// It is on the server, as this version.
    Saved(String),
    /// Someone else changed the file: the app's own rule (conflicted copy, merge).
    Conflict,
    /// Not saved, or not known; what it means for [`SaveLoop::answered`].
    Not(Reply),
}

/// A version no save may name: nothing, or "replace whatever is there".
fn blind(version: &str) -> bool {
    matches!(version.trim(), "" | "*")
}

/// The rule. `newest` is what the tab wants stored, `sent` its unclear saves, `known` the version it
/// started from, `refused` this try's last 409.
fn next_step(newest: &Fingerprint, sent: &[Sent], known: &str, told: Told, refused: Option<&Refused>) -> Step {
    let (version, holds) = match told {
        Told::Is { version, holds } if !blind(&version) => (version, holds),
        Told::Is { .. } => return Step::Not(Reply::Offline("the answer had no version".into())),
        Told::Refused(reply) => return Step::Not(reply),
        Told::Nothing(why) => return Step::Not(Reply::Offline(why.why())),
        // Without the question: as it was before there was one.
        Told::OldServer if refused.is_some() || blind(known) => return Step::Conflict,
        Told::OldServer => return Step::Put(known.to_string()),
    };
    // Still a version one of our saves names: that save can yet arrive and be let in. Saving over it
    // shuts it out, so this holds even when the file already has the newest content (typed A, undone).
    if version == known || sent.iter().any(|s| s.named == version) {
        return match refused {
            // Refused over this very version, so not for a change ("being moved"): sent again at
            // once, the whole file would only be refused again.
            Some(r) if r.named == version => Step::Not(r.why.clone()),
            _ => Step::Put(version),
        };
    }
    match holds {
        Some(h) if h == *newest => Step::Saved(version),
        Some(h) if sent.iter().any(|s| s.print == h) => Step::Put(version),
        _ => Step::Conflict,
    }
}

/// What a save's answer says about the file.
enum Outcome {
    Stored(String),
    Refused,
    NotStored,
    Unknown,
}

fn outcome(status: Option<u16>, version: Option<&str>) -> Outcome {
    match (status, version) {
        (Some(200..=299), Some(v)) if !blind(v) => Outcome::Stored(v.to_string()),
        (Some(409), _) => Outcome::Refused,
        (Some(401 | 403 | 404 | 408 | 413 | 422 | 428), _) => Outcome::NotStored,
        // 500, a proxy's 502-504, a 2xx that can't be read, anything unheard of: it may be there.
        _ => Outcome::Unknown,
    }
}

/// A time limit that doubles each time it is reached in a row.
#[derive(Clone, Debug, Default)]
struct Patience(u32);

impl Patience {
    fn limit(&self, base: f64) -> f64 {
        (base * 2f64.powi(self.0.min(16) as i32)).min(MOST_SECS)
    }

    fn reached(&mut self) {
        self.0 += 1;
    }

    fn reset(&mut self) {
        self.0 = 0;
    }
}

/// The part of a [`SaveLoop`] that only an app using this rule fills.
#[derive(Clone, Debug, Default)]
pub(crate) struct Sure {
    sent: Vec<Sent>,
    /// One of them may be on the server: ask before the next save.
    unclear: bool,
    /// 409s in this try.
    refusals: u32,
    /// The last of them.
    refused: Option<Refused>,
    saves: Patience,
    asks: Patience,
}

impl Sure {
    /// Every save sent so far is stored, or can't be any more.
    fn settled(&mut self) {
        self.sent.clear();
        self.unclear = false;
    }

    fn remember(&mut self, print: Fingerprint, named: &str) {
        let new = Sent { print, named: named.to_string() };
        self.sent.retain(|s| *s != new);
        self.sent.push(new);
        // One place is kept for the newest content, which every question names too.
        if self.sent.len() >= MOST_SENT {
            self.sent.remove(0);
        }
    }

    fn ask(&self, newest: Fingerprint) -> Step {
        let mut prints = vec![newest];
        for s in self.sent.iter().rev() {
            if !prints.contains(&s.print) {
                prints.push(s.print.clone());
            }
        }
        Step::Ask(prints)
    }
}

impl SaveLoop<Content> {
    /// Starts a try to save `bytes` over `version`, the version this tab's content was made from.
    pub fn begin(&mut self, bytes: &Content, version: &str) -> Step {
        self.sure.refusals = 0;
        self.sure.refused = None;
        if !self.sure.unclear && !blind(version) {
            return Step::Put(version.to_string());
        }
        self.sure.ask(bytes.print())
    }

    /// The question's answer.
    pub fn told(&mut self, bytes: &Content, version: &str, told: Told) -> Step {
        // Never touches the save's limit: the question does not queue behind uploads, a save does.
        match &told {
            Told::Nothing(NoAnswer::Limit) => self.sure.asks.reached(),
            Told::Nothing(_) => {}
            _ => self.sure.asks.reset(),
        }
        let step = next_step(&bytes.print(), &self.sure.sent, version, told, self.sure.refused.as_ref());
        if matches!(step, Step::Saved(_)) {
            self.sure.settled();
        }
        step
    }

    /// The answer to the save that named `named`: its status, the new version if one could be read,
    /// and the server's short words for a refusal.
    pub fn heard(&mut self, bytes: &Content, named: &str, answer: Result<u16, NoAnswer>, version: Option<&str>, reason: &str) -> Step {
        match &answer {
            Err(NoAnswer::Limit) => self.sure.saves.reached(),
            // A proxy speaking for the server is not the server's answer.
            Err(_) | Ok(0 | 502..=504) => {}
            Ok(_) => self.sure.saves.reset(),
        }
        let status = answer.as_ref().ok().copied();
        let not = match classify(answer.map_err(NoAnswer::why), reason) {
            Reply::Saved => Reply::Offline("the answer had no version".into()),
            Reply::Changed => Reply::Failed(reason.to_string()),
            other => other,
        };
        match outcome(status, version) {
            Outcome::Stored(v) => {
                // Every other save on its way names a version that is gone now.
                self.sure.settled();
                Step::Saved(v)
            }
            // No question for this one, but it is remembered: the browser or a proxy may have sent it
            // twice, and the other one may be in.
            Outcome::NotStored => {
                self.sure.remember(bytes.print(), named);
                Step::Not(not)
            }
            Outcome::Unknown => {
                self.sure.remember(bytes.print(), named);
                self.sure.unclear = true;
                Step::Not(not)
            }
            // Always looked into, also with nothing unclear before it: it may be the second of a save
            // sent twice, refused because the first is in.
            Outcome::Refused => {
                let newest = bytes.print();
                self.sure.remember(newest.clone(), named);
                self.sure.unclear = true;
                self.sure.refusals += 1;
                self.sure.refused = Some(Refused { named: named.to_string(), why: not.clone() });
                if self.sure.refusals > MOST_REFUSALS { Step::Not(not) } else { self.sure.ask(newest) }
            }
        }
    }

    /// The tab is on another file from now on (a conflicted copy, a new file). `tried`: the contents
    /// sent to make it, when the server says it was already made; the first save then asks which of
    /// them it holds (start that one with version `""`). Reading the same file again needs no call:
    /// a save sent before can still arrive.
    pub fn on_new_file(&mut self, tried: Vec<Fingerprint>) {
        self.sure.settled();
        for print in tried {
            self.sure.unclear = true;
            self.sure.remember(print, "");
        }
    }

    /// The [`Watch`] limit for a save of `len` bytes, `all_sent` once only the answer is missing.
    pub fn save_limit(&self, len: usize, all_sent: bool) -> f64 {
        self.sure.saves.limit(match (len < SMALL, all_sent) {
            (true, _) => SMALL_SECS,
            (false, false) => STALL_SECS,
            (false, true) => ANSWER_SECS + len as f64 / 1e6,
        })
    }

    /// The [`Watch`] limit for the question.
    pub fn ask_limit(&self) -> f64 {
        self.sure.asks.limit(ASK_SECS)
    }
}

/// Counts how long a request has been waited for, by the clock and not by beats. Look about once a
/// second; time asleep is not counted.
#[derive(Clone, Debug)]
pub struct Watch {
    since: f64,
    looked: f64,
    /// Bytes gone out so far (larger saves only).
    out: usize,
}

impl Watch {
    pub fn start(now: f64) -> Self {
        Watch { since: now, looked: now, out: 0 }
    }

    /// `out` of `len` bytes have gone out: for a larger save the wait starts again whenever that grew.
    pub fn progress(&mut self, out: usize, len: usize, now: f64) {
        if len >= SMALL && out > self.out {
            self.out = out;
            self.since = now;
        }
    }

    /// Whether `limit` seconds have passed. After sleep, or a clock set back, the count starts again.
    pub fn over(&mut self, limit: f64, now: f64) -> bool {
        if !(0.0..=SLEPT_SECS).contains(&(now - self.looked)) {
            self.since = now;
        }
        self.looked = now;
        now - self.since >= limit
    }
}

#[cfg(test)]
#[path = "save_sure_tests.rs"]
mod tests;
