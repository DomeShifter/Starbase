//! "Upload folder" in the New menu: the files of a picked folder go into the matching folders in Drive.
//! All of them are on the upload bar from the pick on. Each is read by itself; when it is there, the
//! folders it needs are made, one after the other (each needs its parent's real path), and it is sent.
//! So a file that takes long, or can't be read, keeps no other file waiting (card 675).

use super::upload_batch::TRIES;
use super::upload_batch::pause::{BREAKS, Halt, last_word};
use super::*;
use std::collections::{BTreeMap, HashMap};

/// The folders a file needs, parents first: `["Pics", "Pics/2024"]` for `Pics/2024/a.jpg`.
fn dirs_needed(name: &str) -> Vec<String> {
    let parts: Vec<&str> = name.split('/').filter(|p| !p.is_empty()).collect();
    (1..parts.len()).map(|n| parts[..n].join("/")).collect()
}

/// A path split into its folder part and file name: `"Pics/2024/a.jpg"` is `("Pics/2024", "a.jpg")`.
pub(super) fn split_name(name: &str) -> (String, String) {
    let parts: Vec<&str> = name.split('/').filter(|p| !p.is_empty()).collect();
    match parts.split_last() {
        Some((leaf, dirs)) => (dirs.join("/"), (*leaf).to_string()),
        None => (String::new(), String::new()),
    }
}

struct PickedOne {
    /// Its path in the picked folder.
    path: String,
    /// Read, and waiting for its folder.
    bytes: Option<Vec<u8>>,
}

/// One picked folder on its way.
struct Job {
    /// The answers to its requests carry this.
    key: usize,
    base: String,
    /// Files on the upload bar that are still being read or wait for their folder, by their id there.
    files: BTreeMap<usize, PickedOne>,
    /// Each folder's path in Drive, once the server made it ("" is the folder uploaded into).
    made: HashMap<String, String>,
    /// Folders that could not be made, and why in the server's words.
    failed: Vec<(String, String)>,
    /// Each folder's number in its token, from the first time it was asked for. A count of the folders
    /// made won't do: one that was made, its answer lost, may be asked for again after another one.
    numbers: HashMap<String, usize>,
    /// A folder is being made.
    asking: bool,
    /// How often the answer about that folder was lost.
    breaks: u32,
    /// How often it was refused in a way that may pass.
    refusals: u32,
    /// Not before this time.
    ask_at: f64,
}

#[derive(Default)]
pub(super) struct Jobs {
    next: usize,
    jobs: Vec<Job>,
}

impl Job {
    /// Why a file with this path has no folder, once that is known.
    fn no_folder(&self, path: &str) -> Option<String> {
        let (dir, why) = self.failed.iter().find(|(f, _)| path.starts_with(&format!("{f}/")))?;
        Some(format!("the folder {dir} couldn't be made: {}", why.trim_end_matches('.')))
    }

    /// A file was read: it is sent when its folder is there, else it waits for it.
    fn file_read(&mut self, id: usize, bytes: crate::store::FileRead, batch: &mut upload_batch::UploadBatch) {
        let Some(mut file) = self.files.remove(&id) else { return };
        if bytes.is_none() || !batch.is_reading(id) {
            return batch.read(id, None, None);
        }
        if let Some(why) = self.no_folder(&file.path) {
            batch.give_up(id, why);
        } else if let Some(folder) = self.made.get(&split_name(&file.path).0) {
            batch.read(id, bytes, Some(folder));
        } else {
            file.bytes = bytes;
            self.files.insert(id, file);
        }
    }

    /// A folder was made or refused: the files that waited for it go, or are named with the reason.
    fn folder_answer(&mut self, dir: String, answer: crate::store::Answer, batch: &mut upload_batch::UploadBatch) {
        self.asking = false;
        let ids: Vec<usize> = match made_path(answer) {
            Ok(path) => {
                let ids = self.files.iter().filter(|(_, f)| f.bytes.is_some() && split_name(&f.path).0 == dir).map(|(id, _)| *id).collect();
                self.made.insert(dir, path);
                ids
            }
            // This branch stops here, also for its files that are still being read; the folders
            // beside it go on.
            Err(why) => {
                let below = format!("{dir}/");
                self.failed.push((dir, why));
                self.files.iter().filter(|(_, f)| f.path.starts_with(&below)).map(|(id, _)| *id).collect()
            }
        };
        for id in ids {
            let Some(path) = self.files.get(&id).map(|f| f.path.clone()) else { continue };
            match self.no_folder(&path) {
                Some(why) => {
                    self.files.remove(&id);
                    batch.give_up(id, why);
                }
                None => {
                    let bytes = self.files.get_mut(&id).and_then(|f| f.bytes.take());
                    self.file_read(id, bytes, batch);
                }
            }
        }
    }

    /// The next folder to make: the first one missing for a file that was read (and not cancelled).
    fn next_dir(&mut self, batch: &upload_batch::UploadBatch) -> Option<String> {
        loop {
            let (id, dirs) = self.files.iter().find(|(_, f)| f.bytes.is_some()).map(|(id, f)| (*id, dirs_needed(&f.path)))?;
            if batch.is_reading(id) {
                return dirs.into_iter().find(|d| !self.made.contains_key(d));
            }
            self.files.remove(&id);
        }
    }
}

impl Home {
    /// The files of a picked folder, for the folder `base`.
    pub(super) fn take_folder(&mut self, ctx: &egui::Context, base: &str, files: Vec<crate::store::PickedFile>) {
        self.folder_jobs.next += 1;
        let made = HashMap::from([(String::new(), base.to_string())]);
        let mut job = Job {
            key: self.folder_jobs.next,
            base: base.to_string(),
            files: BTreeMap::new(),
            made,
            failed: Vec::new(),
            numbers: HashMap::new(),
            asking: false,
            breaks: 0,
            refusals: 0,
            ask_at: 0.0,
        };
        let mut reads = Vec::new();
        for file in files {
            let (dir, leaf) = split_name(&file.name);
            let folder = if dir.is_empty() { base.to_string() } else { format!("{base}/{dir}") };
            if let Some(id) = self.uploads.expect(&folder, &leaf, &file.name, file.size, file.modified, false) {
                job.files.insert(id, PickedOne { path: file.name.clone(), bytes: None });
                reads.push((id, file));
            }
        }
        self.folder_jobs.jobs.push(job);
        for (id, file) in reads {
            self.read_file(ctx, id, file);
        }
    }

    /// Reads a file that is on the upload bar as `id`; [`Reply::Read`] brings its bytes.
    pub(super) fn read_file(&self, ctx: &egui::Context, id: usize, file: crate::store::PickedFile) {
        let (inbox, ctx) = (self.inbox.clone(), ctx.clone());
        file.read(Box::new(move |bytes| {
            inbox.borrow_mut().push(Reply::Read(id, bytes));
            ctx.request_repaint();
        }));
    }

    /// The bytes of file `id` on the upload bar are here, or it can't be read.
    pub(super) fn file_read(&mut self, ctx: &egui::Context, id: usize, bytes: crate::store::FileRead) {
        match self.folder_jobs.jobs.iter_mut().find(|j| j.files.contains_key(&id)) {
            Some(job) => job.file_read(id, bytes, &mut self.uploads),
            None => self.uploads.read(id, bytes, None),
        }
        self.make_folders(ctx);
    }

    pub(super) fn folder_made(&mut self, ctx: &egui::Context, key: usize, dir: String, answer: crate::store::Answer) {
        // No answer: it is asked for again, once there is a connection (or a sign-in). So is one refused
        // for the moment, or by a proxy: everything in it would be left out.
        let now = ctx.input(|i| i.time);
        let halt = self.uploads.held_up(&answer, now);
        if let Some(job) = self.folder_jobs.jobs.iter_mut().find(|j| j.key == key) {
            job.breaks += u32::from(matches!(halt, Some(Halt::NoAnswer(_))));
            let passing = halt.is_none() && matches!(&answer, Ok((code @ 400.., body)) if !last_word(*code, body));
            job.refusals += u32::from(passing);
            if halt.is_some() && job.breaks < BREAKS || passing && job.refusals < TRIES {
                job.asking = false;
                job.ask_at = now + 2.0 * f64::from(if passing { job.refusals } else { job.breaks });
                ctx.request_repaint_after(std::time::Duration::from_secs_f64(job.ask_at - now + 0.01));
            } else {
                (job.breaks, job.refusals, job.ask_at) = (0, 0, 0.0);
                job.folder_answer(dir, answer, &mut self.uploads);
            }
        }
        self.make_folders(ctx);
    }

    /// Asks for the next folder of each picked folder, one at a time.
    pub(super) fn make_folders(&mut self, ctx: &egui::Context) {
        if self.uploads.reading() == 0 {
            self.folder_jobs.jobs.clear(); // all are through, or cancelled
        }
        self.folder_jobs.jobs.retain(|j| !j.files.is_empty());
        if self.uploads.paused() {
            return; // uploads_pump asks again
        }
        let now = ctx.input(|i| i.time);
        for job in self.folder_jobs.jobs.iter_mut().filter(|j| !j.asking && j.ask_at <= now) {
            let Some(dir) = job.next_dir(&self.uploads) else { continue };
            job.asking = true;
            let (parent, leaf) = split_name(&dir);
            let parent = job.made.get(&parent).unwrap_or(&job.base);
            // The same token until it is answered: made once, however often it is asked for.
            let next = job.numbers.len();
            let n = *job.numbers.entry(dir.clone()).or_insert(next);
            let token = self.uploads.token(&format!("d{}.{n}", job.key));
            let url = format!("api/folders?path={}&name={}&once={token}", enc(parent), enc(&leaf));
            let (inbox, ctx2, key) = (self.inbox.clone(), ctx.clone(), job.key);
            let done = Box::new(move |answer| {
                inbox.borrow_mut().push(Reply::FolderMade(key, dir, answer));
                ctx2.request_repaint();
            });
            self.store.call(ctx, Method::Post, &url, None, done);
        }
    }
}

/// The path of the folder the server made, or why there is none (card 675: only a 200 or 201 that
/// names a folder counts; an upload to an empty path would land loose in My files).
fn made_path(answer: crate::store::Answer) -> Result<String, String> {
    let (status, body) = answer?;
    let v: Json = serde_json::from_slice(&body).unwrap_or_default();
    let text = |key: &str| v[key].as_str().filter(|s| !s.is_empty()).map(str::to_string);
    if matches!(status, 200 | 201) {
        return text("path").ok_or_else(|| "the server gave no folder".into());
    }
    Err(text("error").unwrap_or_else(|| format!("the server answered {status}")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folders_come_parents_first() {
        assert_eq!(dirs_needed("Pics/x/y/z.txt"), ["Pics", "Pics/x", "Pics/x/y"]);
        assert!(dirs_needed("loose.txt").is_empty());
    }

    #[test]
    fn names_split_into_folder_and_file() {
        assert_eq!(split_name("Pics/2024/a.jpg"), ("Pics/2024".into(), "a.jpg".into()));
        assert_eq!(split_name("a.jpg"), (String::new(), "a.jpg".into()));
    }
}
