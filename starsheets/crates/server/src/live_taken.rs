//! Card 401: what a room remembers of each tab's changes (`sync::taken`), so that one sent again
//! after a lost answer is not done twice.

use starsheets_sync::taken::{Done, MAX_NUMBER, MAX_TABS, Taken};

/// Refusals kept for a tab that may not have heard of them; of older ones it is told that the
/// server can't tell.
const MAX_REFUSED: usize = 20;

struct Mark {
    tab: String,
    /// The number of its last change that was answered. Answers go out in the order of the
    /// numbers, so everything below was answered too.
    last: u64,
    unsure_to: u64,
    refused: Vec<Refused>,
}

struct Refused {
    cseq: u64,
    why: String,
    /// The first revision that shows, when the tab names it, that it has heard.
    at: u64,
}

pub(super) struct Marks {
    /// See `Taken::forgot`.
    forgot: u64,
    /// The one used longest ago first.
    tabs: Vec<Mark>,
}

/// The name of a tab here and in the file: a short hash of whose tab it is (the username and the
/// tab's random id), as a spreadsheet goes to other people.
pub(super) fn name(tab: &str) -> String {
    use sha2::Digest as _;
    sha2::Sha256::digest(tab.as_bytes()).iter().take(8).map(|b| format!("{b:02x}")).collect()
}

impl Marks {
    /// As the opened file has it. None: it can't tell, so neither can the room, for every change
    /// made up to now (tabs number from the clock).
    pub(super) fn of(taken: Option<Taken>) -> Marks {
        match taken {
            Some(t) => {
                let mark = |(tab, last)| Mark { tab, last, unsure_to: 0, refused: Vec::new() };
                Marks { forgot: t.forgot, tabs: t.tabs.into_iter().map(mark).collect() }
            }
            None => {
                let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_millis();
                Marks { forgot: u64::try_from(now).unwrap_or(MAX_NUMBER).min(MAX_NUMBER), tabs: Vec::new() }
            }
        }
    }

    /// Change `cseq` of `tab` was answered; `refused`: with why, and `Refused::at`. `open`: whether
    /// a tab has the file open now (that one is never forgotten).
    pub(super) fn answered(&mut self, tab: &str, cseq: u64, refused: Option<(&str, u64)>, open: impl Fn(&str) -> bool) {
        let mut mark = match self.tabs.iter().position(|m| m.tab == tab) {
            Some(i) => self.tabs.remove(i),
            None => Mark { tab: tab.into(), last: 0, unsure_to: 0, refused: Vec::new() },
        };
        mark.last = cseq;
        if let Some((why, at)) = refused {
            mark.refused.push(Refused { cseq, why: why.into(), at });
            if mark.refused.len() > MAX_REFUSED {
                mark.unsure_to = mark.refused.remove(0).cseq;
            }
        }
        self.tabs.push(mark);
        while self.tabs.len() > MAX_TABS
            && let Some(i) = self.tabs.iter().position(|m| !open(&m.tab))
        {
            self.forgot = self.forgot.max(self.tabs.remove(i).last);
        }
    }

    /// The tab made something on revision `base`: it has heard everything up to there.
    pub(super) fn heard(&mut self, tab: &str, base: u64) {
        if let Some(m) = self.tabs.iter_mut().find(|m| m.tab == tab) {
            m.refused.retain(|r| r.at > base);
        }
    }

    pub(super) fn done(&self, tab: &str) -> Done {
        match self.tabs.iter().find(|m| m.tab == tab) {
            Some(m) => Done { upto: m.last, unsure_to: m.unsure_to, refused: m.refused.iter().map(|r| (r.cseq, r.why.clone())).collect() },
            None => Done { upto: self.forgot, unsure_to: self.forgot, refused: Vec::new() },
        }
    }

    /// The number of the last change of `tab` that was answered (0: none known).
    pub(super) fn last(&self, tab: &str) -> u64 {
        self.tabs.iter().find(|m| m.tab == tab).map_or(0, |m| m.last)
    }

    /// For the file. A tab that may not have heard of a refusal is left out, as forgotten: the
    /// number alone would say that the refused change is in the file.
    pub(super) fn to_save(&self) -> Taken {
        let (sure, not): (Vec<&Mark>, Vec<&Mark>) = self.tabs.iter().partition(|m| m.refused.is_empty() && m.unsure_to == 0);
        let (old, kept) = sure.split_at(sure.len().saturating_sub(MAX_TABS));
        let forgot = not.iter().chain(old).map(|m| m.last).max().unwrap_or(0).max(self.forgot);
        Taken { forgot, tabs: kept.iter().map(|m| (m.tab.clone(), m.last)).collect() }
    }
}
