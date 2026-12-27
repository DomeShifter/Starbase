//! "Upload folder" in the New menu: a picked folder is made in Drive (every sub-folder too), then its
//! files go into the matching folders.

#![cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]

use super::*;
use std::collections::HashMap;

/// The folders a picked folder needs, parents first: `["Pics", "Pics/2024"]` for `Pics/2024/a.jpg`.
pub(super) fn dirs_needed<'a>(names: impl IntoIterator<Item = &'a str>) -> Vec<String> {
    let mut dirs: Vec<String> = Vec::new();
    for name in names {
        let parts: Vec<&str> = name.split('/').filter(|p| !p.is_empty()).collect();
        for n in 1..parts.len() {
            let dir = parts[..n].join("/");
            if !dirs.contains(&dir) {
                dirs.push(dir);
            }
        }
    }
    dirs.sort_by_key(|d| d.matches('/').count());
    dirs
}

/// A path split into its folder part and file name: `"Pics/2024/a.jpg"` is `("Pics/2024", "a.jpg")`.
pub(super) fn split_name(name: &str) -> (String, String) {
    let parts: Vec<&str> = name.split('/').filter(|p| !p.is_empty()).collect();
    match parts.split_last() {
        Some((leaf, dirs)) => (dirs.join("/"), (*leaf).to_string()),
        None => (String::new(), String::new()),
    }
}

struct Job {
    store: Backend,
    inbox: Rc<RefCell<Vec<Reply>>>,
    ctx: egui::Context,
    base: String,
    todo: Vec<String>,
    /// Each folder's path in Drive, once the server made it ("" is the folder uploaded into).
    made: HashMap<String, String>,
    /// Folders that could not be made, and why in the server's words.
    failed: Vec<(String, String)>,
    files: crate::store::PickedFolder,
}

/// Makes the folders one after the other (each needs its parent's real path), then uploads the files.
pub(super) fn start(store: Backend, inbox: Rc<RefCell<Vec<Reply>>>, ctx: egui::Context, base: String, files: crate::store::PickedFolder) {
    // Only for files there is something of to put in them.
    let mut todo = dirs_needed(files.iter().filter(|(_, bytes, _)| bytes.is_some()).map(|(n, ..)| n.as_str()));
    todo.reverse();
    let made = HashMap::from([(String::new(), base.clone())]);
    step(Rc::new(RefCell::new(Job { store, inbox, ctx, base, todo, made, failed: Vec::new(), files })));
}

fn step(job: Rc<RefCell<Job>>) {
    let next = job.borrow_mut().todo.pop();
    let Some(dir) = next else { return upload(&mut job.borrow_mut()) };
    let (store, ctx, url) = {
        let j = job.borrow();
        let (parent, leaf) = split_name(&dir);
        // A folder that could not be made took everything below it off the list.
        let parent = j.made.get(&parent).unwrap_or(&j.base);
        (j.store.clone(), j.ctx.clone(), format!("api/folders?path={}&name={}", enc(parent), enc(&leaf)))
    };
    let job2 = job.clone();
    store.call(
        &ctx,
        Method::Post,
        &url,
        None,
        Box::new(move |answer| {
            {
                let mut j = job2.borrow_mut();
                match made_path(answer) {
                    Ok(path) => {
                        j.made.insert(dir, path);
                    }
                    // This branch stops here; the folders beside it go on.
                    Err(why) => {
                        let below = format!("{dir}/");
                        j.todo.retain(|d| !d.starts_with(&below));
                        j.failed.push((dir, why));
                    }
                }
            }
            step(job2);
        }),
    );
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

/// The files join Drive's one upload bar (home/upload_batch.rs), each into its folder; those that
/// can't be read or have no folder to go to are named there, by their path in the picked folder.
fn upload(j: &mut Job) {
    let (mut files, mut left) = (Vec::new(), Vec::new());
    for (name, bytes, modified) in std::mem::take(&mut j.files) {
        let (dir, leaf) = split_name(&name);
        match (bytes, j.made.get(&dir)) {
            (None, _) => left.push((name, upload_batch::UNREAD.to_string())),
            (Some(bytes), Some(folder)) => files.push((folder.clone(), leaf, bytes, modified)),
            (Some(_), None) => {
                let failed = j.failed.iter().find(|(f, _)| dir == *f || dir.starts_with(&format!("{f}/")));
                let why = failed.map(|(f, why)| format!("the folder {f} couldn't be made: {}", why.trim_end_matches('.')));
                left.push((name, why.unwrap_or_else(|| "its folder couldn't be made".into())));
            }
        }
    }
    let mut inbox = j.inbox.borrow_mut();
    inbox.push(Reply::UploadFiles(files));
    inbox.push(Reply::NotUploaded(left));
    j.ctx.request_repaint();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folders_come_parents_first() {
        let d = dirs_needed(["Pics/2024/a.jpg", "Pics/b.jpg", "Pics/2024/c.jpg", "Pics/x/y/z.txt"]);
        assert_eq!(d, ["Pics", "Pics/2024", "Pics/x", "Pics/x/y"]);
        assert!(dirs_needed(["loose.txt"]).is_empty());
    }

    #[test]
    fn names_split_into_folder_and_file() {
        assert_eq!(split_name("Pics/2024/a.jpg"), ("Pics/2024".into(), "a.jpg".into()));
        assert_eq!(split_name("a.jpg"), (String::new(), "a.jpg".into()));
    }
}
