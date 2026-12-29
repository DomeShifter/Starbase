//! Version history, the data half (card 163): everything the apps used to copy next to the shared
//! panel in [`version_history`](super::version_history). Reading the server's history reply, the
//! rows the panel draws, the date words, the requests the panel's clicks turn into, and the rules
//! for restore, naming and undo.
//!
//! No network and no editor here: each app keeps its own fetch (and the preview of an older
//! version) and carries out the [`Req`]s the [`Client`] hands it, using [`request`] for the URL.
//! The server's `can_restore` flag decides what a person may do; when a reply lacks it nobody may
//! (the server always sends it), so a Restore or Name from a viewer never leaves the client.

use serde_json::Value;

use super::version_history::{Action, HistoryState, Mark, VersionRow, Ymd};

/// The id of the file as it is now.
pub const CURRENT: &str = "current";
/// The `auto` mark the server puts on the version it keeps just before a restore.
pub const BEFORE_RESTORE: &str = "before-restore";
/// Who a version is shown as saved by when the server did not say.
pub const SOMEONE: &str = "Someone";

/// One version: [`CURRENT`] or the server's id for an earlier one.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Version {
    pub id: String,
    /// When this content was saved (Unix seconds).
    pub saved: i64,
    /// Who saved it (username; empty when unknown).
    pub author: String,
    /// The name given to it, if any.
    pub name: String,
    /// It was made by restoring the version saved then (Unix seconds).
    pub restored_from: Option<i64>,
    /// [`BEFORE_RESTORE`] for the version kept just before a restore.
    pub auto: String,
    /// "Edited 14 cells"; empty for versions saved before summaries existed.
    pub summary: String,
    /// Size of the file in bytes at this version (0 when the server did not say; Drive shows it).
    pub size: u64,
}

impl Version {
    pub fn from_json(id: &str, v: &Value) -> Self {
        // The server sends the author's saved account colour: the dot then matches their avatar.
        super::know_person(v["author"].as_str().unwrap_or(""), v["colour"].as_str().unwrap_or(""));
        let s = |k: &str| v[k].as_str().unwrap_or("").to_string();
        Version {
            id: id.to_string(),
            saved: v["saved"].as_i64().unwrap_or(0),
            author: s("author"),
            name: s("name"),
            restored_from: v["restored_from"].as_i64(),
            auto: s("auto"),
            summary: s("summary"),
            size: v["size"].as_u64().unwrap_or(0),
        }
    }

    /// The version as the panel shows it; `v` is its place in the list (0 = current).
    pub fn row(&self, v: u64) -> VersionRow {
        let (y, m, d, h, mi) = local(self.saved);
        let mark = if self.id == CURRENT {
            Mark::Current
        } else if self.auto == BEFORE_RESTORE {
            Mark::BeforeRestore
        } else if !self.name.is_empty() {
            Mark::Named
        } else {
            Mark::Saved
        };
        VersionRow {
            v,
            date: ymd(y, m, d),
            time: format!("{h:02}:{mi:02}"),
            who: if self.author.is_empty() { SOMEONE.into() } else { self.author.clone() },
            name: (!self.name.is_empty()).then(|| self.name.clone()),
            summary: (!self.summary.is_empty()).then(|| self.summary.clone()),
            mark,
        }
    }
}

/// One page of the server's history reply.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Listing {
    /// The current version first (first page only), then earlier ones, newest first.
    pub versions: Vec<Version>,
    /// Older versions are left (`history?before=`).
    pub more: bool,
    /// The person may restore and name versions (the server says so; absent means no).
    pub can_restore: bool,
}

impl Listing {
    /// Read the server's reply (`{current, versions: [{v, …}], more, can_restore}`).
    pub fn parse(v: &Value) -> Listing {
        let mut versions = vec![Version::from_json(CURRENT, &v["current"])];
        for e in v["versions"].as_array().into_iter().flatten() {
            if let Some(id) = e["v"].as_str() {
                versions.push(Version::from_json(id, e));
            }
        }
        Listing { versions, more: v["more"].as_bool().unwrap_or(false), can_restore: v["can_restore"].as_bool().unwrap_or(false) }
    }

    /// Read a reply's raw bytes (anything unreadable is an empty reply).
    pub fn parse_bytes(b: &[u8]) -> Listing {
        Listing::parse(&serde_json::from_slice(b).unwrap_or_default())
    }

    /// The version to restore to undo the last restore: the newest "Before restore" one.
    pub fn undo_target(&self) -> Option<&Version> {
        undo_target(&self.versions)
    }
}

/// The newest "Before restore" version of a list, newest first (what Undo puts back).
pub fn undo_target(list: &[Version]) -> Option<&Version> {
    list.iter().find(|v| v.auto == BEFORE_RESTORE)
}

/// What the client asks the app to do.
#[derive(Clone, Debug, PartialEq)]
pub enum Req {
    /// Fetch the list (first page).
    Load,
    /// Fetch the versions older than this one.
    More(String),
    /// Show this version (read only); [`CURRENT`] is the file as it is now (nothing to fetch).
    Show(String),
    Restore(String),
    /// Make a copy of this version as a new file.
    Copy(String),
    /// Name a version ([`CURRENT`] for the file as it is now); an empty name removes it.
    Name(String, String),
    /// Undo the last restore: fetch the list, then restore [`Listing::undo_target`].
    Undo,
    /// Back to editing.
    Close,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Method {
    Get,
    Post,
}

/// The server call for a request: method and URL under `api` (e.g. "api/files") for file `id`.
/// `None` for what needs no call ([`Req::Show`] of [`CURRENT`], [`Req::Close`]).
pub fn request(api: &str, id: &str, req: &Req) -> Option<(Method, String)> {
    let base = format!("{api}/{id}");
    Some(match req {
        Req::Load | Req::Undo => (Method::Get, format!("{base}/history")),
        Req::More(before) => (Method::Get, format!("{base}/history?before={}", enc(before))),
        Req::Show(v) | Req::Copy(v) if v == CURRENT => return None,
        Req::Show(v) | Req::Copy(v) => (Method::Get, format!("{base}/versions/{}", enc(v))),
        Req::Restore(v) => (Method::Post, format!("{base}/versions/{}/restore", enc(v))),
        Req::Name(v, name) => (Method::Post, format!("{base}/versions/{}/name?name={}", enc(v), enc(name))),
        Req::Close => return None,
    })
}

/// What the server always says with its "yes" to `req` ([`crate::browser_file::is_ours`]). A version's own bytes
/// ([`Req::Show`], [`Req::Copy`]) can be anything.
pub fn needs(req: &Req) -> &'static [&'static str] {
    match req {
        Req::Load | Req::More(_) | Req::Undo => &["versions"],
        Req::Restore(_) => &["version"],
        Req::Show(_) | Req::Copy(_) | Req::Name(..) | Req::Close => &[],
    }
}

/// The words for a failed call, when the server gave no reason of its own ("restore failed (500)").
pub fn failure_word(req: &Req) -> &'static str {
    match req {
        Req::Restore(_) => "restore failed",
        Req::Name(..) => "naming failed",
        Req::Undo => "undo failed",
        Req::Copy(_) => "copy failed",
        _ => "history failed",
    }
}

/// Percent-encode like JavaScript's `encodeURIComponent`.
pub fn enc(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b"-_.!~*'()".contains(&b) {
            out.push(char::from(b));
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// The history view's state between frames and the rules that turn the panel's clicks into
/// [`Req`]s. Apps add their preview and error text next to it.
pub struct Client {
    /// History mode is on.
    pub open: bool,
    /// `None` while loading; the current version first, then earlier ones.
    pub list: Option<Vec<Version>>,
    /// The version shown ([`CURRENT`] = the file as it is now).
    pub selected: String,
    /// The panel's state (selection by place in [`Self::list`]).
    pub panel: HistoryState,
    reqs: Vec<Req>,
}

impl Default for Client {
    fn default() -> Self {
        Client { open: false, list: None, selected: String::new(), panel: HistoryState::new(today()), reqs: Vec::new() }
    }
}

impl Client {
    /// Open history: load the list and show the file as it is now.
    pub fn show(&mut self) {
        let toast = self.panel.toast.take();
        *self = Client { open: true, selected: CURRENT.to_string(), reqs: vec![Req::Load, Req::Show(CURRENT.into())], ..Client::default() };
        self.panel.open = true;
        self.panel.selected = Some(0);
        self.panel.toast = toast;
    }

    /// The server's answer to [`Req::Load`] (`more` = false) or [`Req::More`] (`more` = true).
    /// Returns true when the shown version is gone and the file as it is now is shown instead.
    pub fn loaded(&mut self, page: Result<Listing, String>, more: bool) -> Option<String> {
        self.panel.error = false;
        match page {
            Ok(p) => {
                self.panel.has_more = p.more;
                self.panel.can_restore = p.can_restore;
                let list = match (more, self.list.take()) {
                    (true, Some(mut l)) => {
                        l.extend(p.versions.into_iter().filter(|v| v.id != CURRENT));
                        l
                    }
                    _ => p.versions,
                };
                self.list = Some(list);
                if !self.list.iter().flatten().any(|v| v.id == self.selected) {
                    self.select(CURRENT);
                }
                self.sync_selected();
                None
            }
            Err(e) => {
                if !more {
                    self.list = Some(Vec::new());
                }
                self.panel.error = true;
                Some(e)
            }
        }
    }

    /// What the view asked for since last time.
    pub fn take_reqs(&mut self) -> Vec<Req> {
        std::mem::take(&mut self.reqs)
    }

    pub fn push(&mut self, req: Req) {
        self.reqs.push(req);
    }

    /// The id Undo restores: the newest "Before restore" version of the loaded list.
    pub fn undo_id(&self) -> Option<String> {
        undo_target(self.list.as_deref()?).map(|v| v.id.clone())
    }

    /// The id of the version at this place in the list.
    pub fn id_of(&self, v: u64) -> Option<String> {
        self.list.as_ref()?.get(usize::try_from(v).ok()?).map(|x| x.id.clone())
    }

    pub fn sync_selected(&mut self) {
        let at = self.list.iter().flatten().position(|v| v.id == self.selected);
        self.panel.selected = at.map(|i| i as u64);
    }

    /// Show a version; asks the app to fetch it when it is a different one. Returns true then.
    pub fn select(&mut self, id: &str) -> bool {
        let changed = self.selected != id;
        if changed {
            self.selected = id.to_string();
            self.reqs.push(Req::Show(id.to_string()));
        }
        self.sync_selected();
        changed
    }

    pub fn close(&mut self) {
        self.open = false;
        self.panel.open = false;
        self.panel.preview = false;
        self.panel.menu = None;
        self.panel.naming = None;
        self.reqs.push(Req::Close);
    }

    /// A restore went through: back to editing, with "Restored … Undo" on the page. Returns the
    /// toast text so the app can keep it across the reload that follows.
    pub fn restored(&mut self, id: &str) -> String {
        let row = self.list.iter().flatten().position(|v| v.id == id).and_then(|i| self.list.as_ref().map(|l| l[i].row(i as u64)));
        self.close();
        self.reqs.clear();
        match row {
            Some(r) => self.panel.restored(&r),
            None => self.panel.toast = Some(String::new()),
        }
        self.panel.toast.clone().unwrap_or_default()
    }

    /// The panel's rows, newest first.
    pub fn rows(&self) -> Vec<VersionRow> {
        self.list.iter().flatten().enumerate().map(|(i, v)| v.row(i as u64)).collect()
    }

    /// Turn what the panel reported into requests. Returns true when a version was picked (the
    /// app drops its preview of the old one).
    pub fn act(&mut self, actions: Vec<Action>) -> bool {
        let mut picked = false;
        for a in actions {
            match a {
                Action::Select(v) | Action::Compare(v) => {
                    if let Some(id) = self.id_of(v) {
                        picked |= self.select(&id);
                    }
                    if matches!(a, Action::Compare(_)) {
                        self.panel.show_changes = true;
                    }
                }
                Action::Restore(v) if self.panel.can_restore => {
                    if let Some(id) = self.id_of(v).filter(|id| id != CURRENT) {
                        self.panel.restoring = true;
                        self.reqs.push(Req::Restore(id));
                    }
                }
                Action::Name(v, name) if self.panel.can_restore => {
                    if let Some(id) = self.id_of(v) {
                        self.reqs.push(Req::Name(id, name.trim().to_string()));
                    }
                }
                Action::Copy(v) => {
                    if let Some(id) = self.id_of(v) {
                        self.reqs.push(Req::Copy(id));
                    }
                }
                Action::Close => self.close(),
                Action::LoadMore => {
                    if let Some(last) = self.list.iter().flatten().last().filter(|v| v.id != CURRENT) {
                        self.reqs.push(Req::More(last.id.clone()));
                    }
                }
                Action::Retry => self.reqs.push(Req::Load),
                Action::Undo => {
                    self.panel.toast = None;
                    self.reqs.push(Req::Undo);
                }
                Action::ShowChanges(on) => self.panel.show_changes = on,
                // A viewer's Restore/Name never leaves the client.
                Action::Restore(_) | Action::Name(..) => {}
                // Upload/Download of a picked version are Drive-only.
                Action::Upload | Action::Download(_) => {}
            }
        }
        picked
    }
}

const MONTHS: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];

fn ymd(y: i64, m: i64, d: i64) -> Ymd {
    Ymd::new(i32::try_from(y).unwrap_or(1970), u8::try_from(m).unwrap_or(1), u8::try_from(d).unwrap_or(1))
}

/// (year, month 1-12, day, hour, minute) of Unix seconds in UTC (Howard Hinnant's algorithm).
pub fn civil(secs: i64) -> (i64, i64, i64, i64, i64) {
    let (days, rem) = (secs.div_euclid(86_400), secs.rem_euclid(86_400));
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + i64::from(m <= 2), m, d, rem / 3600, rem % 3600 / 60)
}

/// [`civil`] in the browser's time zone (UTC elsewhere).
pub fn local(secs: i64) -> (i64, i64, i64, i64, i64) {
    #[cfg(target_arch = "wasm32")]
    {
        let t = js_sys::Date::new(&wasm_bindgen::JsValue::from_f64(secs as f64 * 1000.0));
        (i64::from(t.get_full_year()), i64::from(t.get_month()) + 1, i64::from(t.get_date()), i64::from(t.get_hours()), i64::from(t.get_minutes()))
    }
    #[cfg(not(target_arch = "wasm32"))]
    civil(secs)
}

/// Now, in Unix seconds.
pub fn now() -> i64 {
    #[cfg(target_arch = "wasm32")]
    {
        (js_sys::Date::now() / 1000.0) as i64
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
    }
}

/// Today's date (local).
pub fn today() -> Ymd {
    let (y, m, d, ..) = local(now());
    ymd(y, m, d)
}

/// "25 November, 14:05" (the year too when it isn't this one), as a version is labelled.
pub fn when(secs: i64) -> String {
    when_at(secs, now())
}

fn when_at(secs: i64, now: i64) -> String {
    let (y, m, d, h, mi) = local(secs);
    let month = MONTHS.get(usize::try_from(m - 1).unwrap_or(0)).copied().unwrap_or("");
    if y == local(now).0 { format!("{d} {month}, {h:02}:{mi:02}") } else { format!("{d} {month} {y}, {h:02}:{mi:02}") }
}

/// When a comment was written, as the comment card shows it: "Today, 09:12", "Yesterday, 17:40",
/// else as [`when`] ("25 November, 14:05").
pub fn comment_when(secs: i64) -> String {
    comment_when_at(secs, now(), local)
}

/// Same, at `now`, with `zone` turning Unix seconds into local (year, month, day, hour, minute).
pub fn comment_when_at(secs: i64, now: i64, zone: fn(i64) -> (i64, i64, i64, i64, i64)) -> String {
    let (y, m, d, h, mi) = zone(secs);
    let day = |t: i64| {
        let (y, m, d, ..) = zone(t);
        (y, m, d)
    };
    if (y, m, d) == day(now) {
        format!("Today, {h:02}:{mi:02}")
    } else if (y, m, d) == day(now - 86_400) {
        format!("Yesterday, {h:02}:{mi:02}")
    } else {
        let month = MONTHS.get(usize::try_from(m - 1).unwrap_or(0)).copied().unwrap_or("");
        if y == zone(now).0 { format!("{d} {month}, {h:02}:{mi:02}") } else { format!("{d} {month} {y}, {h:02}:{mi:02}") }
    }
}

/// Unix seconds as the ISO 8601 UTC moment a file keeps ("2026-12-20T09:12:05Z", what an
/// .xlsx comment's `dT` holds).
pub fn iso_utc(secs: i64) -> String {
    let (y, m, d, h, mi) = civil(secs);
    format!("{y:04}-{m:02}-{d:02}T{h:02}:{mi:02}:{:02}Z", secs.rem_euclid(60))
}

/// An ISO 8601 moment ("2026-12-20T09:12:05", optional fraction, then "Z", "+01:00" or nothing,
/// read as UTC as Excel writes it) as Unix seconds. `None` when it is not one: callers show
/// nothing, never a guess.
pub fn iso_secs(iso: &str) -> Option<i64> {
    let b = iso.as_bytes();
    let num = |r: std::ops::Range<usize>| iso.get(r).and_then(num_of);
    if b.get(4) != Some(&b'-') || b.get(7) != Some(&b'-') || b.get(10) != Some(&b'T') || b.get(13) != Some(&b':') || b.get(16) != Some(&b':') {
        return None;
    }
    let (y, mo, d, h, mi, s) = (num(0..4)?, num(5..7)?, num(8..10)?, num(11..13)?, num(14..16)?, num(17..19)?);
    if !(1..=12).contains(&mo) || !(1..=31).contains(&d) || h > 23 || mi > 59 || s > 60 {
        return None;
    }
    let mut rest = &iso[19..];
    if let Some(frac) = rest.strip_prefix('.') {
        let n = frac.bytes().take_while(u8::is_ascii_digit).count();
        if n == 0 {
            return None;
        }
        rest = &frac[n..];
    }
    let offset = match rest {
        "" | "Z" => 0,
        _ => {
            let sign = match rest.as_bytes()[0] {
                b'+' => 1,
                b'-' => -1,
                _ => return None,
            };
            let t = &rest[1..];
            if t.len() != 5 || !t.is_ascii() || t.as_bytes()[2] != b':' {
                return None;
            }
            let (oh, om) = (num_of(&t[..2])?, num_of(&t[3..])?);
            sign * (oh * 3600 + om * 60)
        }
    };
    let days = crate::days::day(y, mo, d) - crate::days::UNIX_EPOCH_DAY;
    Some(days * 86_400 + h * 3600 + mi * 60 + s - offset)
}

fn num_of(s: &str) -> Option<i64> {
    if !s.is_empty() && s.bytes().all(|c| c.is_ascii_digit()) { s.parse().ok() } else { None }
}

/// A server day ("2026-12-04") as "4 Dec", with the year too when it isn't this one ("4 Dec 2025").
/// Empty when the day is not there or not a date: callers show nothing, never a guess (card 237).
pub fn iso_day_words(iso: &str) -> String {
    iso_day_words_at(iso, local(now()).0)
}

pub fn iso_day_words_at(iso: &str, this_year: i64) -> String {
    let mut it = iso.split('-').map(|p| p.parse::<i64>().ok());
    let (Some(Some(y)), Some(Some(m)), Some(Some(d)), None) = (it.next(), it.next(), it.next(), it.next()) else { return String::new() };
    day_words(y, m, d, this_year)
}

/// The LOCAL day of a moment the server sent as Unix seconds, as "4 Dec" / "4 Dec 2025": the
/// person's own day, so a share made 00:30 UK summer time shows that day, not the UTC one before.
pub fn secs_day_words(secs: f64) -> String {
    let (y, m, d, ..) = local(secs as i64);
    day_words(y, m, d, local(now()).0)
}

/// Same, for a fixed zone `offset` seconds east of UTC (what the test uses).
pub fn secs_day_words_at(secs: f64, offset: i64, this_year: i64) -> String {
    let (y, m, d, ..) = civil(secs as i64 + offset);
    day_words(y, m, d, this_year)
}

fn day_words(y: i64, m: i64, d: i64, this_year: i64) -> String {
    let Some(month) = usize::try_from(m - 1).ok().and_then(|i| MONTHS.get(i)) else { return String::new() };
    if !(1..=31).contains(&d) {
        return String::new();
    }
    let month = &month[..3];
    if y == this_year { format!("{d} {month}") } else { format!("{d} {month} {y}") }
}

/// The heading a version is grouped under: "Today", "Yesterday", else its month ("November 2026").
pub fn day_heading(secs: i64, now: i64) -> String {
    let day = |s: i64| {
        let (y, m, d, ..) = local(s);
        (y, m, d)
    };
    if day(secs) == day(now) {
        "Today".into()
    } else if day(secs) == day(now - 86_400) {
        "Yesterday".into()
    } else {
        let (y, m, _) = day(secs);
        format!("{} {y}", MONTHS.get(usize::try_from(m - 1).unwrap_or(0)).copied().unwrap_or(""))
    }
}

#[cfg(test)]
#[path = "version_client_tests.rs"]
mod tests;
