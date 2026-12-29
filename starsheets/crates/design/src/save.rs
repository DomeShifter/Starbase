//! One way of saving for every app (card 174 step 2a, card 160): the save loop, its words, the
//! "Offline" handling with its retries, the 409 hook and the unsent-changes store. No egui and no
//! browser here, so it is unit-tested natively; each app keeps only its request and its model's
//! bytes (Docs first, Slides next). The bar the words go on is
//! [`ui::message_bar::choice_bar`](crate::ui) / the app-wide message bar.
//!
//! - Saves go one at a time; a save made while one is on its way waits, and only the newest
//!   waiting one is sent ([`SaveLoop::queue`]).
//! - A save that failed is tried again by itself after 2, 4, 8, 16, then every 30 s
//!   ([`RETRY_SECS`]), until it goes through or a newer save replaces it.
//! - The server can't be reached: the status says "Offline" and the bar what is kept in the browser
//!   ([`offline_words`]; what is kept there, and when it goes: [`crate::unsent`]).
//! - Someone else saved first (409): [`Reply::Changed`], which each app handles its own way
//!   (Docs and Slides keep a "(conflicted copy)", Kanban and Notes merge).
//! - Next visit with unsent changes: "Unsent changes found, up to today 14:05. Discard / Send"
//!   ([`unsent_words`]), for the same signed-in person and file only, however old.

/// Waits before each try again, in seconds; the last one repeats.
pub const RETRY_SECS: [f64; 5] = [2.0, 4.0, 8.0, 16.0, 30.0];
/// The status word while the server can't be reached.
pub const OFFLINE_STATUS: &str = "Offline";
/// The unsent-changes bar's buttons, in the mockup's order.
pub const UNSENT_DISCARD: &str = "Discard";
pub const UNSENT_SEND: &str = "Send";
/// Every unsent-changes key starts with this. Signing out leaves them (card 542).
pub const UNSENT_PREFIX: &str = "starbase.unsent.";

/// What a save's answer means for the loop.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Reply {
    /// On the server.
    Saved,
    /// Someone else saved first (409): the app's own rule (conflicted copy, merge).
    Changed,
    /// Signed out (401): kept and tried again.
    SignedOut,
    /// Not allowed (403): trying again can't help.
    NotAllowed(String),
    /// The server couldn't be reached: kept, "Offline", tried again.
    Offline(String),
    /// Any other refusal (5xx, 413…): kept and tried again.
    Failed(String),
}

/// A save's answer: an HTTP status (`Ok`) or a network error (`Err`); `reason` is the server's
/// short words for a refusal.
pub fn classify(answer: Result<u16, String>, reason: &str) -> Reply {
    match answer {
        Ok(200..=299) => Reply::Saved,
        Ok(409) => Reply::Changed,
        Ok(401) => Reply::SignedOut,
        Ok(403) => Reply::NotAllowed(reason.to_string()),
        // A proxy's "server not there" answers mean the same as no answer.
        Ok(502..=504) | Ok(0) => Reply::Offline(reason.to_string()),
        Ok(_) => Reply::Failed(reason.to_string()),
        Err(e) => Reply::Offline(e),
    }
}

/// Where saving stands, for the status word and the test hook.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Status {
    #[default]
    Nothing,
    Saving,
    Saved,
    /// Not reachable; kept and tried again.
    Offline,
    /// Not saved, with the words that say why.
    Failed(String),
}

impl Status {
    /// The word the apps' test hooks report.
    pub fn word(&self) -> String {
        match self {
            Status::Nothing => "nothing".into(),
            Status::Saving => "saving".into(),
            Status::Saved => "saved".into(),
            Status::Offline => "offline".into(),
            Status::Failed(why) => format!("failed: {why}"),
        }
    }
}

/// What the app does after a save's answer.
#[derive(Clone, Debug, PartialEq)]
pub enum After<B> {
    /// Send this next (a save that waited); the loop stays busy.
    Send(B),
    /// Nothing more to send now.
    Idle,
}

/// One file's saves, one at a time, with tries again. `B` is the payload (the file's bytes).
#[derive(Clone, Debug)]
pub struct SaveLoop<B> {
    busy: bool,
    waiting: Option<B>,
    /// A save that failed, and when to try it again (seconds).
    retry: Option<(B, f64)>,
    /// Failed tries in a row (picks the next wait from `waits`).
    tries: usize,
    /// Seconds before each try again; the last one repeats.
    waits: &'static [f64],
    status: Status,
    /// Saves whose answer never came ([`crate::save_sure`]); empty unless the app uses that rule.
    pub(crate) sure: crate::save_sure::Sure,
}

impl<B> Default for SaveLoop<B> {
    fn default() -> Self {
        Self::with_waits(&RETRY_SECS)
    }
}

impl<B> SaveLoop<B> {
    /// With other waits between tries than the house's [`RETRY_SECS`] (Slides, card 349).
    pub fn with_waits(waits: &'static [f64]) -> Self {
        SaveLoop { busy: false, waiting: None, retry: None, tries: 0, waits, status: Status::Nothing, sure: Default::default() }
    }

    pub fn status(&self) -> &Status {
        &self.status
    }

    /// Sets the status (an app's own outcome, such as a 403 said in its words).
    pub fn set_status(&mut self, status: Status) {
        self.status = status;
    }

    /// Anything not yet on the server (leaving the page asks first).
    pub fn unsaved(&self) -> bool {
        self.busy || self.waiting.is_some() || self.retry.is_some()
    }

    pub fn busy(&self) -> bool {
        self.busy
    }

    /// Seconds until the next try again, if one is waiting.
    pub fn retry_at(&self) -> Option<f64> {
        self.retry.as_ref().map(|r| r.1)
    }

    /// The save that goes after the one on its way.
    pub fn waiting(&self) -> Option<&B> {
        self.waiting.as_ref()
    }

    /// The failed save waiting to be tried again.
    pub fn kept(&self) -> Option<&B> {
        self.retry.as_ref().map(|r| &r.0)
    }

    /// A new save. `Some` = send it now (the loop is then busy); `None` = it waits for the one on
    /// its way, replacing any older waiting one. A newer save replaces one that failed.
    pub fn queue(&mut self, bytes: B) -> Option<B> {
        self.status = Status::Saving;
        self.retry = None;
        if self.busy {
            self.waiting = Some(bytes);
            return None;
        }
        self.busy = true;
        Some(bytes)
    }

    /// The save on its way has its answer at `now` (seconds). `Err(bytes)` hands a failed save
    /// back with what it means (anything but [`Reply::Saved`] / [`Reply::Changed`] handled /
    /// [`Reply::NotAllowed`]): it is tried again later unless a waiting save replaces it.
    pub fn answered(&mut self, result: Result<(), (B, Reply)>, now: f64) -> After<B> {
        match result {
            Ok(()) => {
                self.tries = 0;
                if !matches!(self.status, Status::Failed(_)) || self.waiting.is_some() {
                    self.status = Status::Saving;
                }
            }
            Err((_, Reply::NotAllowed(why))) => self.status = Status::Failed(why),
            Err((bytes, reply)) => {
                self.status = match &reply {
                    Reply::Offline(_) => Status::Offline,
                    Reply::Failed(why) | Reply::NotAllowed(why) => Status::Failed(why.clone()),
                    Reply::SignedOut => Status::Failed("signed out".into()),
                    Reply::Saved | Reply::Changed => Status::Saving,
                };
                let wait = self.waits.get(self.tries).or(self.waits.last()).copied().unwrap_or(30.0);
                self.tries += 1;
                self.retry = Some((bytes, now + wait));
            }
        }
        if let Some(next) = self.waiting.take() {
            // A newer save goes: one that failed before it is out of date.
            self.retry = None;
            self.status = Status::Saving;
            return After::Send(next);
        }
        self.busy = false;
        if self.status == Status::Saving && self.retry.is_none() {
            self.status = Status::Saved;
        }
        After::Idle
    }

    /// The failed save to try again now, if its time has come (the loop is then busy).
    pub fn due(&mut self, now: f64) -> Option<B> {
        if self.busy || self.retry.as_ref().is_none_or(|r| now < r.1) {
            return None;
        }
        // The tries so far are kept in `tries` for the next wait, should this one fail too.
        let (bytes, _) = self.retry.take()?;
        self.busy = true;
        // On its way again: what the last try said is over (its success would keep a "not saved").
        self.status = Status::Saving;
        Some(bytes)
    }

    /// Drops what waits or failed (the file was read again, so they are out of date).
    pub fn drop_pending(&mut self) {
        self.waiting = None;
        self.retry = None;
    }
}

// ------------------------------------------------------------------ unsent changes

/// Changes kept in the browser because they couldn't be sent: whose, which file, from when, the
/// version they were made on (sending names it, so a file changed since is never overwritten) and
/// the payload.
#[derive(Clone, Debug, PartialEq)]
pub struct Unsent {
    /// When they were typed: the save they are from was made then (seconds since 1970, UTC).
    pub at: f64,
    /// The file's version they were made on.
    pub version: String,
    /// The file's name then.
    pub name: String,
    pub bytes: Vec<u8>,
    /// Their person could only comment on the file (Docs, card 495).
    pub comments_only: bool,
}

/// The one key versions before card 546 kept `user`'s unsent changes of `file` under. Still read; the
/// keys of today are [`crate::unsent`]'s.
pub fn unsent_key(app: &str, user: &str, file: &str) -> String {
    format!("{UNSENT_PREFIX}{app}.{user}.{file}")
}

impl Unsent {
    /// As text for the browser's store.
    pub fn to_text(&self) -> String {
        let v = if self.comments_only { "v1 comments" } else { "v1" };
        format!("{v}\n{}\n{}\n{}\n{}", self.at, self.version.replace('\n', " "), self.name.replace('\n', " "), base64_encode(&self.bytes))
    }

    /// Read back; `None` for anything unreadable.
    pub fn parse(text: &str) -> Option<Unsent> {
        let mut it = text.splitn(5, '\n');
        let comments_only = match it.next()? {
            "v1" => false,
            "v1 comments" => true,
            _ => return None,
        };
        let at: f64 = it.next()?.parse().ok()?;
        let version = it.next()?.to_string();
        let name = it.next()?.to_string();
        let bytes = base64_decode(it.next()?)?;
        at.is_finite().then_some(Unsent { at, version, name, bytes, comments_only })
    }
}

const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];

/// `at` in local time: "14:05" (today: with `today` before it), "yesterday 14:05", "12 Nov 14:05". `at`
/// and `now` are seconds since 1970 (UTC); `offset_min` the local time zone's offset east of UTC.
fn clock(at: f64, now: f64, offset_min: i32, today: &str) -> String {
    let minutes = |t: f64| (t / 60.0).floor() as i64 + i64::from(offset_min);
    let (m, d) = (minutes(at), minutes(at).div_euclid(1440));
    let day = match minutes(now).div_euclid(1440) - d {
        0 => today.to_string(),
        1 => "yesterday ".to_string(),
        _ => {
            let (_, month, dd) = civil(d);
            format!("{dd} {} ", MONTHS[(month - 1) as usize])
        }
    };
    format!("{day}{:02}:{:02}", m.rem_euclid(1440) / 60, m.rem_euclid(60))
}

/// The bar while the server can't be reached: what closing the tab would leave in this browser, and
/// nothing more. Nothing is sent from a closed tab, so all of them say to keep it open.
pub fn offline_words(keeping: crate::unsent::Keeping, now: f64, offset_min: i32) -> String {
    use crate::unsent::Keeping;
    match keeping {
        Keeping::All => "Offline. Your changes are kept in this browser. Keep this tab open to send them.".into(),
        Keeping::UpTo(at) => {
            format!("Offline. Changes up to {} are kept in this browser, newer ones only in this tab. Keep it open.", clock(at, now, offset_min, ""))
        }
        Keeping::Nothing => "Offline. Your changes are only in this tab. Keep it open until they're sent.".into(),
    }
}

/// [`offline_words`] for the save icon's hover card, whose first line is [`OFFLINE_STATUS`] already.
pub fn offline_detail(words: &str) -> &str {
    words.strip_prefix(OFFLINE_STATUS).map_or(words, |w| w.trim_start_matches(['.', ' ']))
}

/// [`offline_words`] while the title row gives the reason already and sends the person to another tab
/// ([`crate::saved::FOREIGN`]): only what this browser does not keep, for that is lost with this tab.
pub fn beside_reason(words: &str) -> Option<String> {
    (words != offline_words(crate::unsent::Keeping::All, 0.0, 0)).then(|| offline_detail(words).to_string())
}

/// The unsent-changes bar's words, beside Discard and Send.
pub fn unsent_words(at: f64, now: f64, offset_min: i32) -> String {
    format!("Unsent changes found, up to {}.", clock(at, now, offset_min, "today "))
}

/// Beside a kept copy of a file that can't be opened, with its Download button.
pub fn kept_words(name: &str, at: f64, now: f64, offset_min: i32) -> String {
    format!("Your unsent changes to {name}, up to {}", clock(at, now, offset_min, "today "))
}

/// Year, month, day of a day number since 1970-01-01 (Howard Hinnant's civil_from_days).
fn civil(z: i64) -> (i64, i64, i64) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + i64::from(m <= 2), m, d)
}

const B64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// Standard base64 with padding (the store keeps text).
pub fn base64_encode(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for c in bytes.chunks(3) {
        let n = (u32::from(c[0]) << 16) | (u32::from(*c.get(1).unwrap_or(&0)) << 8) | u32::from(*c.get(2).unwrap_or(&0));
        for i in 0..4 {
            if i <= c.len() {
                out.push(B64[((n >> (18 - 6 * i)) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

/// Reads [`base64_encode`]'s text back; `None` if it isn't base64.
pub fn base64_decode(text: &str) -> Option<Vec<u8>> {
    let t = text.trim_end_matches('=').as_bytes();
    let mut out = Vec::with_capacity(t.len() * 3 / 4);
    let (mut acc, mut bits) = (0u32, 0u32);
    for &ch in t {
        let v = B64.iter().position(|&b| b == ch)? as u32;
        acc = (acc << 6) | v;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
            acc &= (1 << bits) - 1;
        }
    }
    Some(out)
}

#[cfg(test)]
#[path = "save_tests.rs"]
mod tests;
