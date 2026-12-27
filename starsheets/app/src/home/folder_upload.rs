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
    made: HashMap<String, String>,
    files: crate::store::PickedFolder,
}

/// Makes the folders one after the other (each needs its parent's real path), then uploads the files.
pub(super) fn start(store: Backend, inbox: Rc<RefCell<Vec<Reply>>>, ctx: egui::Context, base: String, files: crate::store::PickedFolder) {
    let mut todo = dirs_needed(files.iter().map(|(n, ..)| n.as_str()));
    todo.reverse();
    step(Rc::new(RefCell::new(Job { store, inbox, ctx, base, todo, made: HashMap::new(), files })));
}

fn step(job: Rc<RefCell<Job>>) {
    let next = job.borrow_mut().todo.pop();
    let Some(dir) = next else { return upload(&job.borrow()) };
    let (store, ctx, url) = {
        let j = job.borrow();
        let (parent, leaf) = split_name(&dir);
        let parent = j.made.get(&parent).cloned().unwrap_or_else(|| j.base.clone());
        (j.store.clone(), j.ctx.clone(), format!("api/folders?path={}&name={}", enc(&parent), enc(&leaf)))
    };
    let job2 = job.clone();
    store.call(
        &ctx,
        Method::Post,
        &url,
        None,
        Box::new(move |answer| {
            let Ok((_, body)) = answer else {
                // One folder failed: show the error and stop, rather than scatter files elsewhere.
                let j = job2.borrow();
                j.inbox.borrow_mut().push(Reply::Error("Could not make a folder for the upload.".into()));
                j.ctx.request_repaint();
                return;
            };
            let v: Json = serde_json::from_slice(&body).unwrap_or_default();
            job2.borrow_mut().made.insert(dir, v["path"].as_str().unwrap_or("").to_string());
            step(job2);
        }),
    );
}

/// The files join Drive's one upload bar (home/upload_batch.rs), each into its folder.
fn upload(j: &Job) {
    let files = j
        .files
        .iter()
        .filter_map(|(name, bytes, modified)| {
            let (dir, leaf) = split_name(name);
            Some((j.made.get(&dir).cloned().unwrap_or_else(|| j.base.clone()), leaf, bytes.clone()?, *modified))
        })
        .collect();
    j.inbox.borrow_mut().push(Reply::UploadFiles(files));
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
