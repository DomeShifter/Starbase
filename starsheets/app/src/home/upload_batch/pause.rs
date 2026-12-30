//! Card 701: what an upload does when the connection breaks or the sign-in ended. The file that got
//! no answer goes back in line with that try not counted, nothing new is sent, and the list of
//! unfinished uploads is asked for until the server answers; then everything goes on. A file that
//! breaks again and again while the server does answer in between doesn't keep the others waiting.

use super::*;

/// How often one file (or folder) may lose its answer, with other answers in between.
pub(in crate::home) const BREAKS: u32 = 10;
/// The server is asked again this long after it didn't answer (s). In the browser `retrying.rs` holds
/// the question and asks again by itself, sooner.
const ASK_AGAIN: f64 = 15.0;
/// The server leaves a part out of the list for 120 s after its page last sent some of it.
const LIST_AGAIN: f64 = 125.0;
/// While others' uploads have all the places at the server: the files here go on after this long (s).
const BUSY_AGAIN: f64 = 5.0;
/// Why a file failed whose answers name no file.
pub(super) const NOT_UNDERSTOOD: &str = "the server's answer was not understood";

/// Whether requests can go out now.
#[derive(Debug, Default, PartialEq)]
pub(super) enum Link {
    #[default]
    Up,
    /// No answer: the list is asked for at this time.
    Lost(f64),
    /// Until the page's person is signed in again.
    SignedOut,
}

/// An answer that says nothing about the request itself.
pub(in crate::home) enum Halt {
    /// Why, in words.
    NoAnswer(String),
    /// Signed out, or somebody else is signed in now.
    SignedOut,
}

/// The server's own words, or its number.
pub(super) fn said(code: u16, body: &[u8]) -> String {
    let v: Json = serde_json::from_slice(body).unwrap_or_default();
    v["error"].as_str().map_or_else(|| format!("the server said {code}"), str::to_string)
}

/// The answer has the server's own reason (a proxy's error page has none).
pub(super) fn own_words(body: &[u8]) -> bool {
    serde_json::from_slice::<Json>(body).is_ok_and(|v| v["error"].is_string())
}

/// A no to a file or a folder that no later try changes: the server's own, and not for the moment only (409,
/// 422; 423: another tab sends it; 425, 429; and what [`UploadBatch::halt`] takes).
pub(in crate::home) fn last_word(code: u16, body: &[u8]) -> bool {
    (code == 507 || (400..500).contains(&code) && !matches!(code, 401 | 408 | 409 | 422 | 423 | 425 | 429)) && own_words(body)
}

/// The desktop: this computer was taken off the server. No later try changes that.
#[cfg(not(target_arch = "wasm32"))]
pub(super) fn cut_off(e: &str) -> bool {
    e == crate::remote::DISCONNECTED
}
#[cfg(target_arch = "wasm32")]
pub(super) fn cut_off(_: &str) -> bool {
    false
}

/// The sign-in box, for a request that needs somebody signed in.
fn ask_sign_in(a: &Answer) {
    #[cfg(target_arch = "wasm32")]
    if matches!(a, Ok((401, _))) {
        crate::account::ask_sign_in();
    }
    #[cfg(not(target_arch = "wasm32"))]
    let _ = a;
}

impl UploadBatch {
    pub(super) fn halt(&self, a: &Answer) -> Option<Halt> {
        match a {
            // The folder on this computer has no connection to lose: what it says is about the file.
            _ if self.whole_only => None,
            Err(e) if cut_off(e) => None,
            Err(e) => Some(Halt::NoAnswer(e.clone())),
            Ok((401, _)) => Some(Halt::SignedOut),
            Ok((code, body)) if crate::signin_again::says_other_person(*code, body) => Some(Halt::SignedOut),
            // 502 and on: a proxy without its server (520 to 524 are Cloudflare's); 511: a network's sign-in.
            Ok((code @ (408 | 502..=504 | 511 | 520..=524), body)) => Some(Halt::NoAnswer(said(*code, body))),
            // The Wi-Fi's own sign-in page answers everything with 200. The server says what it did.
            Ok((200 | 201, body)) if !serde_json::from_slice::<Json>(body).is_ok_and(|v| v.is_object()) => {
                Some(Halt::NoAnswer(NOT_UNDERSTOOD.into()))
            }
            Ok(_) => None,
        }
    }

    pub(super) fn halted(&mut self, why: &Halt, now: f64) {
        match why {
            Halt::SignedOut => self.link = Link::SignedOut,
            Halt::NoAnswer(_) if self.link == Link::Up => self.link = Link::Lost(now),
            Halt::NoAnswer(_) => {}
        }
    }

    /// The server answered something: the connection is there.
    pub(super) fn answered(&mut self, now: f64) {
        if matches!(self.link, Link::Lost(_)) {
            self.link = Link::Up;
            self.list_at = Some(now + LIST_AGAIN);
        }
    }

    /// For a request of the page that belongs to an upload (a folder to make): why it must be sent
    /// again later, if it must.
    pub fn held_up(&mut self, a: &Answer, now: f64) -> Option<Halt> {
        let halt = self.halt(a);
        match &halt {
            Some(why) => {
                ask_sign_in(a);
                self.halted(why, now);
            }
            None => self.answered(now),
        }
        halt
    }

    /// Nothing new is sent now.
    pub fn paused(&self) -> bool {
        self.link != Link::Up
    }

    /// `times`: how often the page's person came back (`account::came_back`). Then it goes on.
    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code, reason = "signing in again is the web page's"))]
    pub fn signed_in(&mut self, times: u32) {
        if std::mem::replace(&mut self.came_back, times) != times && self.link == Link::SignedOut {
            self.link = Link::Up;
        }
    }

    /// Something waits for a sign-in.
    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code, reason = "signing in again is the web page's"))]
    pub fn waits_for_sign_in(&self) -> bool {
        self.link == Link::SignedOut && (self.held() > 0 || !self.drops.is_empty())
    }

    /// The request of file `id` was not answered, or not as this page's person.
    pub(super) fn broke(&mut self, id: usize, why: Halt, now: f64) {
        self.halted(&why, now);
        let piece = self.piece() as u64;
        let Some(u) = self.items.iter_mut().find(|u| u.id == id && u.status == Status::Sending) else { return };
        u.tries = u.tries.saturating_sub(1);
        // What went out last can have made the file, and only its answer got lost.
        let finishes = match &u.step {
            Step::Whole => Some(String::new()),
            Step::Piece(up, at) if at + piece >= u.size => Some(up.clone()),
            _ => None,
        };
        if matches!(why, Halt::NoAnswer(_)) && u.maybe_there.is_none() {
            u.maybe_there = finishes;
        }
        // The answer may be lost and not the bytes: the server is asked how far it got.
        if matches!(u.step, Step::Piece(..) | Step::Check(..)) {
            u.step = Step::Start;
        }
        u.status = Status::Waiting;
        u.retry_at = now;
        let Halt::NoAnswer(why) = why else { return };
        u.breaks += 1;
        // The others go first.
        u.retry_at = now + 2.0 * f64::from(u.breaks);
        if u.breaks < BREAKS {
            return;
        }
        u.breaks = 0;
        if u.step == Step::Whole {
            u.status = Status::Failed(why);
        } else {
            u.status = Status::WaitingToResume;
            u.retry_at = now + PARKED_RETRY;
            u.error = Some(why);
        }
    }

    /// The question for the list of unfinished uploads, when it is time for it.
    pub(super) fn ask_list(&mut self, now: f64) -> bool {
        let due = match self.link {
            _ if self.list_out => false,
            Link::Lost(at) => at <= now,
            Link::SignedOut => false,
            Link::Up => !self.listed || self.list_at.is_some_and(|t| t <= now),
        };
        if due {
            // Once more later: just after a reload the old page's parts are not in it yet.
            self.list_at = (self.link == Link::Up && !self.listed && !self.whole_only).then_some(now + LIST_AGAIN);
            (self.listed, self.list_out) = (true, true);
        }
        due
    }

    /// Seconds until the list is to be asked for, unless an answer to it is on its way.
    pub(super) fn list_wait(&self, now: f64) -> Option<f64> {
        let at = match self.link {
            _ if self.list_out => None,
            Link::Lost(at) => Some(at),
            Link::SignedOut => None,
            Link::Up => self.list_at,
        };
        at.map(|t| (t - now).max(0.1))
    }

    /// The server's unfinished uploads: each waits to resume, unless it is here. A line from an
    /// earlier list goes when it is not in this one: it was finished, removed, or another page sends it.
    pub(super) fn listed_answer(&mut self, a: Answer, now: f64) {
        self.list_out = false;
        match self.halt(&a) {
            Some(Halt::NoAnswer(_)) => {
                match &mut self.link {
                    Link::Lost(at) => *at = now + ASK_AGAIN,
                    _ => self.list_at = Some(now + LIST_AGAIN),
                }
                return;
            }
            Some(why) => {
                if self.held() > 0 || !self.drops.is_empty() {
                    ask_sign_in(&a);
                    self.halted(&why, now);
                } else if let Link::Lost(at) = &mut self.link {
                    // Nothing here needs the sign-in.
                    *at = now + ASK_AGAIN;
                }
                return;
            }
            None => self.answered(now),
        }
        let Ok((200, b)) = a else { return };
        let Ok(v) = serde_json::from_slice::<Json>(&b) else { return };
        if v["busy"] == true && self.items.iter().any(|u| u.breaks > 0) {
            // Card 693: others are uploading and there was no place. That is no fault of a file, so it
            // never ends one, however long it goes on.
            for u in self.items.iter_mut().filter(|u| u.status == Status::Waiting) {
                u.breaks = 0;
                u.retry_at = u.retry_at.max(now + BUSY_AGAIN);
            }
        }
        let Some(list) = v["uploads"].as_array() else { return };
        self.items.retain(|u| !u.left_behind() || list.iter().any(|x| x["upload"].as_str() == u.upload.as_deref()));
        for x in list {
            let (Some(up), Some(size)) = (x["upload"].as_str(), x["size"].as_u64()) else { continue };
            let server_key = x["key"].as_str().unwrap_or("").to_string();
            let known = |s: &String| s == up || (!server_key.is_empty() && *s == server_key);
            if self.items.iter().any(|u| u.upload.as_deref() == Some(up) || (!server_key.is_empty() && u.server_key == server_key))
                || self.through.iter().any(known)
            {
                continue;
            }
            if self.cancelled.iter().any(known) {
                // Cancelled here before the server had named its part.
                self.through.push(up.to_string());
                self.drops.push(PartDrop { up: up.to_string(), at: now, tries: 0 });
                continue;
            }
            let id = self.next_id;
            self.next_id += 1;
            self.items.push(Item {
                sent: x["offset"].as_u64().unwrap_or(0).min(size),
                status: Status::WaitingToResume,
                earlier: true,
                key: base_key(&server_key).to_string(),
                server_key,
                upload: Some(up.to_string()),
                step: Step::Start,
                ..Item::new(id, x["folder"].as_str().unwrap_or(""), x["name"].as_str().unwrap_or("").to_string(), size)
            });
        }
    }

    /// Drive and Photos each have a batch. What `other` is sending (or sent, or cancelled) is no line
    /// "waiting to resume" here: its Cancel would delete the part under the running upload.
    pub fn leave_to(&mut self, other: &UploadBatch) {
        if !self.items.iter().any(Item::left_behind) {
            return;
        }
        self.items.retain(|u| {
            let same = |s: &String| u.upload.as_ref() == Some(s) || (!u.server_key.is_empty() && u.server_key == *s);
            !(u.left_behind()
                && (other.items.iter().any(|o| !o.left_behind() && (o.upload.as_ref().is_some_and(same) || same(&o.server_key)))
                    || other.through.iter().any(same)
                    || other.cancelled.iter().any(same)))
        });
    }

    /// What the bar says while nothing is sent.
    pub(super) fn pause_words(&self) -> &'static str {
        match self.link {
            Link::Up => "",
            Link::Lost(_) => " · waiting for the connection, goes on by itself",
            Link::SignedOut => " · sign in to go on",
        }
    }

    /// The token of one thing to make (card 701, `store/once.rs`): asked for twice, it is made once.
    /// `what` starts with a letter of its own for folders and for files.
    pub fn token(&mut self, what: &str) -> String {
        if self.tab.is_empty() {
            self.tab = new_tab();
        }
        format!("{what}.{}", self.tab)
    }
}

impl Item {
    /// Waits to resume, and only the person can bring its file: an earlier page had it.
    pub(super) fn left_behind(&self) -> bool {
        self.status == Status::WaitingToResume && self.earlier
    }

    /// Its tries count from the start again.
    pub(super) fn fresh(&mut self) {
        (self.tries, self.retry_at, self.restarts, self.breaks, self.refusals) = (0, 0.0, 0, 0, 0);
    }
}
