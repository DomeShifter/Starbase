//! Card 704: the line above Drive's files that tells the server's owner that backups have stopped.
//! The server decides that (`GET api/backup/notice`); this asks now and then, and words it.

use super::*;
use starbase_design::days;

const ROUTE: &str = "api/backup/notice";
/// Seconds between two questions; sooner while the line shows, so that it goes once backups work.
const EVERY: i64 = 6 * 3600;
const WHILE_SHOWN: i64 = 60;

#[derive(Default)]
pub(super) struct BackupNotice {
    asked: Option<i64>,
    told: Option<Told>,
}

struct Told {
    last_ok: Option<i64>,
    never: bool,
    reason: String,
}

impl Told {
    fn read(v: &Json) -> Option<Told> {
        let v = &v["notice"];
        Some(Told { reason: v["reason"].as_str()?.to_string(), last_ok: v["last_ok"].as_i64(), never: v["never"] == true })
    }

    /// `now`: a date in another year than this one is said with its year.
    fn words(&self, now: i64) -> String {
        let why = &self.reason;
        if let Some(day) = self.last_ok.and_then(grouping::local_day) {
            let (y, m, d) = days::ymd(day);
            let this_year = grouping::local_day(now).map(|n| days::ymd(n).0);
            let year = if this_year == Some(y) { String::new() } else { format!(" {y}") };
            format!("Backups stopped. The last good one is from {d} {}{year}. {why}", days::MONTHS[(m - 1) as usize])
        } else if self.never {
            format!("Backups don\u{2019}t work. There is no good one yet. {why}")
        } else {
            format!("Backups stopped. {why}")
        }
    }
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
        let wait = if self.backup_notice.told.is_some() { WHILE_SHOWN } else { EVERY };
        // A clock set back asks too.
        if self.backup_notice.asked.is_some_and(|at| (at..at + wait).contains(&now)) {
            return;
        }
        self.backup_notice.asked = Some(now);
        call_any(&self.store, &self.inbox, ctx, Method::Get, ROUTE.into(), None, |r| {
            Reply::BackupNotice(r.ok().and_then(|b| serde_json::from_slice(&b).ok()))
        });
    }

    /// None = no answer: that shows nothing and takes nothing away.
    pub(super) fn backup_notice_arrived(&mut self, answer: Option<Json>) {
        if let Some(v) = answer {
            self.backup_notice.told = Told::read(&v);
        }
    }
}
