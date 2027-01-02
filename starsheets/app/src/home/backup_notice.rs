//! Card 704: the line above Drive's files that tells the server's owner that backups have stopped.
//! The server decides that (`GET api/backup/notice`); this asks now and then, and words it.

use super::*;
use starbase_design::days;

const ROUTE: &str = "api/backup/notice";
/// Seconds between two questions; sooner while the line shows, so that it goes once backups work.
const EVERY: i64 = 6 * 3600;
const WHILE_SHOWN: i64 = 60;
const FAILED: i64 = 300;

#[derive(Default)]
pub(super) struct BackupNotice {
    asked: Option<i64>,
    /// The last question had no answer.
    failed: bool,
    told: Option<Told>,
}

struct Told {
    last_ok: Option<i64>,
    never: bool,
    why: Why,
}

enum Why {
    /// A sentence of the server's.
    Stopped(String),
    /// A backup goes on, since then.
    Running(i64),
}

impl Told {
    fn read(v: &Json) -> Option<Told> {
        let v = &v["notice"];
        let why = match v["running"].as_i64() {
            Some(since) => Why::Running(since),
            None => Why::Stopped(v["reason"].as_str()?.to_string()),
        };
        Some(Told { why, last_ok: v["last_ok"].as_i64(), never: v["never"] == true })
    }

    fn words(&self, now: i64) -> String {
        let last_ok = self.last_ok.and_then(|t| day_words(t, now));
        match (&self.why, last_ok) {
            (Why::Stopped(why), Some(day)) => format!("Backups stopped. The last good one is from {day}. {why}"),
            (Why::Stopped(why), None) if self.never => format!("Backups don\u{2019}t work. There is no good one yet. {why}"),
            (Why::Stopped(why), None) => format!("Backups stopped. {why}"),
            (Why::Running(since), last_ok) => {
                // No date only when the page's time zone can't be told.
                let since = day_words(*since, now).unwrap_or_else(|| "an earlier day".into());
                match last_ok {
                    Some(day) => format!("The backup that started on {since} is still running. The last good one is from {day}."),
                    None if self.never => format!("The first backup is still running, since {since}."),
                    None => format!("The backup that started on {since} is still running."),
                }
            }
        }
    }
}

/// The line's words for the `notice` in an answer of the server's, for the backup settings too.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code, reason = "the Settings dialog that calls it is browser-only"))]
pub(crate) fn sentence(answer: &Json) -> Option<String> {
    Told::read(answer).map(|t| t.words(filters::now_unix()))
}

/// The day of a moment as the server writes it, in the same words.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code, reason = "the Settings dialog that calls it is browser-only"))]
pub(crate) fn day_of(iso: &str) -> Option<String> {
    day_words(starbase_design::ui::version_client::iso_secs(iso)?, filters::now_unix())
}

/// "14 December", where the person is; a day in another year than this one with its year.
fn day_words(t: i64, now: i64) -> Option<String> {
    let (y, m, d) = days::ymd(grouping::local_day(t)?);
    let this_year = grouping::local_day(now).map(|n| days::ymd(n).0);
    let year = if this_year == Some(y) { String::new() } else { format!(" {y}") };
    Some(format!("{d} {}{year}", days::MONTHS[(m - 1) as usize]))
}

impl Home {
    /// The line, when there is something to tell. Returns its words, for the test hook.
    pub(super) fn backup_notice_ui(&mut self, ui: &mut Ui) -> Option<String> {
        if !self.admin {
            return None;
        }
        let now = filters::now_unix();
        self.ask_backup_notice(ui.ctx(), now);
        let words = self.backup_notice.told.as_ref()?.words(now);
        ui.add_space(house::S);
        let (look, icon) = (theme::look(), crate::icons::icon("warning"));
        // With sign-in off Settings has no Backups page.
        let place = if self.accounts {
            let (place, clicked) = starbase_design::ui::notice_strip_button(ui, look, icon, &words, "Open Settings");
            if clicked {
                ui.ctx().data_mut(|m| m.insert_temp(egui::Id::unique(house::ACCOUNT_REQUEST), "backups".to_string()));
            }
            place
        } else {
            starbase_design::ui::notice_strip(ui, look, icon, &words).rect
        };
        house::target(ui.ctx(), "drive:head:backups", place);
        Some(words)
    }

    fn ask_backup_notice(&mut self, ctx: &egui::Context, now: i64) {
        let wait = match &self.backup_notice {
            n if n.told.is_some() => WHILE_SHOWN,
            n if n.failed => FAILED,
            _ => EVERY,
        };
        // A clock set back asks too.
        if self.backup_notice.asked.is_some_and(|at| (at..at + wait).contains(&now)) {
            return;
        }
        self.backup_notice.asked = Some(now);
        call_any(&self.store, &self.inbox, ctx, Method::Get, ROUTE.into(), None, |r| {
            Reply::BackupNotice(match r {
                Ok(b) => serde_json::from_slice(&b).ok(),
                // An older server, that knows no such question: no use asking soon again.
                Err((404, _)) => Some(Json::Null),
                Err(_) => None,
            })
        });
    }

    /// None = no answer: that shows nothing and takes nothing away, and nor does an older server's (null).
    pub(super) fn backup_notice_arrived(&mut self, answer: Option<Json>) {
        self.backup_notice.failed = answer.is_none();
        if let Some(v) = answer.filter(|v| !v.is_null()) {
            self.backup_notice.told = Told::read(&v);
        }
    }
}
