//! PDFs whose picture couldn't be made are not drawn again each time somebody looks at their folder: they
//! are remembered here, in memory only. A file that changed is drawn at once, any other after an hour or
//! a restart: the machine may only have been busy or short of memory.

use std::collections::HashMap;
use std::fs::Metadata;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

use crate::store::Store;

const AGAIN_AFTER: Duration = Duration::from_secs(3600);
/// The most files remembered; the oldest goes first.
const MOST: usize = 1000;

static FILES: LazyLock<Mutex<Files>> = LazyLock::new(Default::default);

/// What a file looked like: its version, and when the disk last changed anything about it (a
/// repaired copy can have the size and the date of the damaged one).
type Look = (String, i64, i64);

fn look(m: &Metadata) -> Look {
    (Store::file_version(m), m.ctime(), m.ctime_nsec())
}

/// By the server's folder and the file's id.
#[derive(Default)]
struct Files(HashMap<(PathBuf, String), (Look, Instant)>);

impl Files {
    fn add(&mut self, root: &Path, id: &str, look: Look, now: Instant) {
        let key = (root.to_path_buf(), id.to_string());
        if self.0.len() >= MOST
            && !self.0.contains_key(&key)
            && let Some(oldest) = self.0.iter().min_by_key(|(_, (_, at))| *at).map(|(k, _)| k.clone())
        {
            self.0.remove(&oldest);
        }
        self.0.insert(key, (look, now));
    }

    fn has(&self, root: &Path, id: &str, look: &Look, now: Instant) -> bool {
        let kept = self.0.get(&(root.to_path_buf(), id.to_string()));
        kept.is_some_and(|(l, at)| l == look && now.saturating_duration_since(*at) < AGAIN_AFTER)
    }
}

/// The file `id`, as `m` shows it, could not be drawn. `m` is read before the drawing starts.
pub(crate) fn remember(store: &Store, id: &str, m: &Metadata) {
    FILES.lock().unwrap_or_else(|e| e.into_inner()).add(&store.root, id, look(m), Instant::now());
}

/// Whether the file `id`, as `m` shows it, could not be drawn a short time ago.
pub(crate) fn known(store: &Store, id: &str, m: &Metadata) -> bool {
    FILES.lock().unwrap_or_else(|e| e.into_inner()).has(&store.root, id, &look(m), Instant::now())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_gets_another_try_when_it_changed_or_after_an_hour() {
        let (mut files, t) = (Files::default(), Instant::now());
        let (root, was) = (Path::new("/a"), ("1-10".to_string(), 5, 0));
        files.add(root, "x", was.clone(), t);
        assert!(files.has(root, "x", &was, t + Duration::from_secs(3599)));
        assert!(!files.has(root, "x", &was, t + Duration::from_secs(3600)), "an hour later");
        assert!(!files.has(root, "x", &("2-10".into(), 5, 0), t), "another version");
        assert!(!files.has(root, "x", &("1-10".into(), 5, 1), t), "replaced with the same size and date");
        assert!(!files.has(root, "y", &was, t), "another file");
        assert!(!files.has(Path::new("/b"), "x", &was, t), "another server's folder");
    }

    #[test]
    fn only_so_many_are_remembered() {
        let (mut files, t) = (Files::default(), Instant::now());
        let (root, look) = (Path::new("/a"), ("1-10".to_string(), 5, 0));
        for i in 0..=MOST {
            files.add(root, &i.to_string(), look.clone(), t + Duration::from_millis(i as u64));
        }
        assert_eq!(files.0.len(), MOST);
        let now = t + Duration::from_secs(2);
        assert!(!files.has(root, "0", &look, now), "the oldest went");
        assert!(files.has(root, "1", &look, now) && files.has(root, &MOST.to_string(), &look, now));
    }
}
