//! Card 193 slice 5: skip the files I already have, and say which.
//!
//! Before a picked file is sent its bytes are fingerprinted here (SHA-256, a few MB per frame so
//! the page never freezes) and the fingerprints are asked about at `POST api/photos/have`, which
//! answers only from the caller's OWN library (never a folder shared with them, never someone
//! else's, never a bin: see crates/server/src/photos/have.rs). A file is a duplicate only when
//! the server names a file of mine with the same SHA-256 AND the same size. Anything else (an
//! error, an odd answer, a hash or size that does not match what was asked) means "not a
//! duplicate": the file is sent, as before. A duplicate is never skipped on its own: it waits on
//! a card ("Skip them" / "Upload anyway") and nothing is deleted or overwritten either way.
//! Files that came back from a reload (resume) are not asked about, and nor are files that could
//! not be fingerprinted.

use sha2::{Digest, Sha256};

use super::pause::{BREAKS, Halt};
use super::*;

/// Bytes fingerprinted per call (one frame).
pub(super) const HASH_BUDGET: usize = 4 * 1024 * 1024;
/// Most fingerprints in one question (the server's `MAX_ASKED`).
const ASK_AT_MOST: usize = 1000;
/// Most skipped files listed by name; the rest are counted.
pub(super) const LISTED: usize = 20;

#[cfg(test)]
pub(super) fn sha256_hex(b: &[u8]) -> String {
    hex(&Sha256::digest(b))
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// A file part way through being fingerprinted.
pub(super) struct Hashing {
    id: usize,
    h: Sha256,
    at: usize,
}

impl UploadBatch {
    /// Fingerprints waiting files, at most about `budget` bytes in this call.
    pub(super) fn hash_some(&mut self, mut budget: usize) {
        while budget > 0 {
            let cur = match self.hashing.take() {
                Some(c) => c,
                None => match self.items.iter().find(|u| u.status == Status::Checking && u.hash.is_none() && u.bytes.is_some()) {
                    Some(u) => Hashing { id: u.id, h: Sha256::new(), at: 0 },
                    None => return,
                },
            };
            let Some(u) = self.items.iter().find(|u| u.id == cur.id && u.status == Status::Checking) else { continue };
            let Some(bytes) = u.bytes.clone() else { continue };
            let mut cur = cur;
            let to = (cur.at + budget).min(bytes.len());
            cur.h.update(&bytes[cur.at..to]);
            budget = budget.saturating_sub((to - cur.at).max(1));
            cur.at = to;
            if cur.at < bytes.len() {
                self.hashing = Some(cur);
                return;
            }
            let hash = hex(&cur.h.finalize());
            self.hashed(cur.id, hash);
        }
    }

    /// File `id` has its fingerprint. The same bytes as an earlier file of this batch that is not
    /// finished: this one is not sent (that one is), and it is listed as such. In Drive only for the
    /// same folder and name: the same file in two folders, or under two names, is two files (card
    /// 675). Photos (`skip_dup`) keeps one copy of a picture, whatever its name (card 193).
    fn hashed(&mut self, id: usize, hash: String) {
        let Some(pos) = self.items.iter().position(|u| u.id == id) else { return };
        let u = &self.items[pos];
        let (size, photos) = (u.size, u.skip_dup);
        let twin = self.items[..pos]
            .iter()
            .find(|o| {
                o.twin.is_none()
                    && o.size == size
                    && (photos || (o.folder == u.folder && o.name == u.name))
                    && o.hash.as_deref() == Some(hash.as_str())
                    && matches!(o.status, Status::Checking | Status::Waiting | Status::Sending | Status::Duplicate)
            })
            .map(|o| o.id);
        let u = &mut self.items[pos];
        u.hash = Some(hash);
        if let Some(t) = twin {
            u.twin = Some(t);
            u.status = Status::Skipped;
        }
    }

    /// A file skipped because of a twin that then failed (or was removed) is sent after all.
    pub(super) fn free_twins(&mut self) {
        let piece = self.piece() as u64;
        let alive: Vec<(usize, bool)> = self.items.iter().map(|u| (u.id, !matches!(u.status, Status::Failed(_)))).collect();
        for u in &mut self.items {
            if let (Status::Skipped, Some(t)) = (&u.status, u.twin)
                && !alive.iter().any(|(id, ok)| *id == t && *ok)
            {
                u.twin = None;
                u.status = Status::Waiting;
                u.step = if u.size <= piece { Step::Whole } else { Step::Start };
            }
        }
    }

    /// Files are still being fingerprinted or asked about (the caller keeps drawing).
    pub(super) fn checking_pending(&self) -> bool {
        let up = !self.paused();
        self.items.iter().any(|u| u.status == Status::Checking && u.bytes.is_some() && (up || u.hash.is_none()))
    }

    /// The questions that may go out now: fingerprinted files not asked about yet, 1000 at a time
    /// (a lot goes out when it is full or when every file is fingerprinted).
    pub(super) fn questions(&mut self) -> Vec<Send> {
        let waiting_for_hash = self.items.iter().any(|u| u.status == Status::Checking && u.hash.is_none());
        let ready: Vec<usize> = self.items.iter().filter(|u| u.status == Status::Checking && u.hash.is_some() && !u.asked).map(|u| u.id).collect();
        let mut out = Vec::new();
        let mut rest = &ready[..];
        while rest.len() >= ASK_AT_MOST || (!waiting_for_hash && !rest.is_empty()) {
            let (lot, more) = rest.split_at(rest.len().min(ASK_AT_MOST));
            rest = more;
            let list: Vec<Json> = lot
                .iter()
                .filter_map(|id| self.items.iter().find(|u| u.id == *id))
                .map(|u| serde_json::json!({"sha256": u.hash, "size": u.size}))
                .collect();
            for u in &mut self.items {
                if lot.contains(&u.id) {
                    u.asked = true;
                }
            }
            let id = self.next_id;
            self.next_id += 1;
            self.asking.push((id, lot.to_vec()));
            out.push(Send { id, method: Method::Post, url: "api/photos/have".into(), body: Some(Json::Array(list).to_string().into_bytes()) });
        }
        out
    }

    /// The answer to a question: which of those files I already have. True when `id` was one.
    /// Without an answer (`halt`) it is asked again.
    pub(super) fn asked_answer(&mut self, id: usize, a: &Answer, halt: Option<&Halt>) -> bool {
        let Some(i) = self.asking.iter().position(|(q, _)| *q == id) else { return false };
        let (_, files) = self.asking.remove(i);
        if let Some(why) = halt {
            let lost = matches!(why, Halt::NoAnswer(_));
            for u in self.items.iter_mut().filter(|u| files.contains(&u.id) && u.status == Status::Checking) {
                u.breaks += u32::from(lost);
                // The question itself always breaks: it is sent unasked, as when Photos is off.
                if u.breaks < BREAKS {
                    u.asked = false;
                } else {
                    (u.status, u.breaks) = (Status::Waiting, 0);
                }
            }
            return true;
        }
        // (hash, size) -> (name, folder), only from a clean 200 with a list.
        let mut mine: Vec<(String, u64, String, String)> = Vec::new();
        if let Ok((200, body)) = a
            && let Ok(v) = serde_json::from_slice::<Json>(body)
            && let Some(list) = v["have"].as_array()
        {
            for e in list {
                if let (Some(h), Some(s)) = (e["sha256"].as_str(), e["size"].as_u64()) {
                    mine.push((
                        h.to_ascii_lowercase(),
                        s,
                        e["name"].as_str().unwrap_or("").to_string(),
                        e["folder"].as_str().unwrap_or("").to_string(),
                    ));
                }
            }
        }
        for u in &mut self.items {
            if !files.contains(&u.id) || u.status != Status::Checking {
                continue;
            }
            let found = mine.iter().find(|(h, s, ..)| u.hash.as_deref() == Some(h.as_str()) && *s == u.size);
            match found {
                Some((_, _, name, folder)) => {
                    u.have_at = Some((name.clone(), folder.clone()));
                    u.status = Status::Duplicate;
                }
                None => u.status = Status::Waiting,
            }
        }
        true
    }

    pub fn duplicates(&self) -> usize {
        self.count(|s| *s == Status::Duplicate)
    }

    /// "Skip them": the files I already have are not sent (they stay listed).
    pub fn skip_duplicates(&mut self) {
        for u in &mut self.items {
            if u.status == Status::Duplicate {
                u.status = Status::Skipped;
            }
        }
    }

    /// "Upload anyway": they are sent, under a free name (the server never writes over a file),
    /// without the server's own same-folder check.
    pub fn upload_duplicates_anyway(&mut self) {
        for u in &mut self.items {
            if u.status == Status::Duplicate {
                u.status = Status::Waiting;
                u.skip_dup = false;
                u.have_at = None;
            }
        }
    }

    /// The card: what is being checked, the files already in my library with the two answers, and
    /// afterwards which were skipped.
    pub(super) fn show_dups(&mut self, ui: &mut Ui) {
        let checking = self.count(|s| *s == Status::Checking);
        if checking > 0 {
            ui.label(RichText::new(format!("Checking {} against your library…", plural(checking))).size(house::NOTE).color(theme::text_dim()));
        }
        let n = self.duplicates();
        if n > 0 {
            ui.add_space(house::S);
            let head = if n == 1 {
                "1 of these is already in your library".to_string()
            } else {
                format!("{} of these are already in your library", commas(n))
            };
            ui.label(RichText::new(head).size(house::BODY).color(theme::text()));
            for u in self.items.iter().filter(|u| u.status == Status::Duplicate).take(LISTED) {
                ui.label(RichText::new(line_of(u)).size(house::NOTE).color(theme::text_dim()));
            }
            if n > LISTED {
                ui.label(RichText::new(format!("and {} more", commas(n - LISTED))).size(house::NOTE).color(theme::text_dim()));
            }
            ui.horizontal(|ui| {
                let r = ui.add(house::primary("Skip them"));
                house::target(ui.ctx(), "Skip them", r.rect);
                if r.clicked() {
                    self.skip_duplicates();
                }
                let r = ui.add(house::quiet("Upload anyway"));
                house::target(ui.ctx(), "Upload anyway", r.rect);
                if r.clicked() {
                    self.upload_duplicates_anyway();
                }
            });
        }
        let mine: Vec<&Item> = self.items.iter().filter(|u| u.status == Status::Skipped && u.have_at.is_some()).collect();
        if !mine.is_empty() {
            ui.add_space(house::S);
            ui.label(RichText::new("Skipped, already in your library").size(house::NOTE).color(theme::text()));
            for u in mine.iter().take(LISTED) {
                ui.label(RichText::new(line_of(u)).size(house::NOTE).color(theme::text_dim()));
            }
            if mine.len() > LISTED {
                ui.label(RichText::new(format!("and {} more", commas(mine.len() - LISTED))).size(house::NOTE).color(theme::text_dim()));
            }
        }
        let twins = self.items.iter().filter(|u| u.twin.is_some() && u.status == Status::Skipped).count();
        if twins > 0 {
            let words = format!(
                "{} the same as another file you picked, so sent once",
                if twins == 1 { "1 was".to_string() } else { format!("{} were", commas(twins)) }
            );
            ui.label(RichText::new(words).size(house::NOTE).color(theme::text_dim()));
        }
    }
}

fn plural(n: usize) -> String {
    if n == 1 { "1 file".to_string() } else { format!("{} files", commas(n)) }
}

/// "a.jpg: already there as hello.jpg in Holidays/2024".
fn line_of(u: &Item) -> String {
    match &u.have_at {
        Some((name, folder)) => {
            let place = if folder.is_empty() { "your files".to_string() } else { folder.clone() };
            if *name == u.name { format!("{} (in {place})", u.name) } else { format!("{} (as {name} in {place})", u.name) }
        }
        None => u.name.clone(),
    }
}
