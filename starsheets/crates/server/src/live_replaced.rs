//! Card 682: the file of an open room is replaced through the files API: a version restored, a new one uploaded, or a
//! page without a live line saving it whole. The room looks at the file as it does for a change made in Excel
//! ([`super::Room::check_disk`]: unsaved typing goes into a copy first); here is what it says about it.

use std::collections::HashMap;
use std::sync::Mutex;

/// Who put a file there that the room didn't write.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum How {
    /// Nobody Starbase knows: Excel, a file share.
    Outside,
    Restored,
    Uploaded,
    /// A page saved it without a live line.
    Saved,
}

/// The last such file of each open room: its version, and how it came. Written before anybody else can look at the file,
/// so a room that finds it before it hears of it says what is true as well.
#[derive(Default)]
pub struct Replacements(Mutex<HashMap<String, Option<(String, How)>>>);

impl Replacements {
    fn all(&self) -> std::sync::MutexGuard<'_, HashMap<String, Option<(String, How)>>> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// A room opens or closes: only an open one has something to remember.
    pub(super) fn opens(&self, file: &str) {
        self.all().insert(file.to_string(), None);
    }

    pub(super) fn closes(&self, file: &str) {
        self.all().remove(file);
    }

    /// `file` was written through the files API and is `version` now. Call under the store lock that it was written under.
    pub fn note(&self, file: &str, version: &str, how: How) {
        if let Some(last) = self.all().get_mut(file) {
            *last = Some((version.to_string(), how));
        }
    }

    /// How `version` of `file` came.
    pub(super) fn how(&self, file: &str, version: Option<&str>) -> How {
        match self.all().get(file) {
            Some(Some((v, how))) if Some(v.as_str()) == version => *how,
            _ => How::Outside,
        }
    }
}

impl How {
    /// What happened to the file, as the start of a sentence.
    pub(super) fn said(self) -> &'static str {
        match self {
            How::Outside => "This file was changed outside Starbase",
            How::Restored => "An earlier version of this file was restored",
            How::Uploaded => "A new version of this file was uploaded",
            How::Saved => "This file was saved from another window or app",
        }
    }

    /// What everybody with the file open reads. `opened`: that version is on their screen now. `kept`: where the typing
    /// that wasn't saved yet is (None: there was none).
    pub(super) fn told(self, opened: bool, kept: Option<&str>) -> Option<String> {
        let what = self.said();
        let what = if self == How::Outside { format!("{what} (for example in Excel)") } else { what.to_string() };
        let kept = kept.map(|kept| format!("the changes made here that weren't saved yet are {kept}."));
        Some(match (opened, kept) {
            // Such saves come one after another while the other page is open.
            (true, None) if self == How::Saved => return None,
            (true, None) => format!("{what}, so it was opened again."),
            (true, Some(kept)) => format!("{what}. You're now seeing that version; {kept}"),
            (false, None) => format!("{what}, but Starbase can't open it. You still see the file as it was before."),
            (false, Some(kept)) => format!("{what}, but Starbase can't open it. You still see the file as it was before; {kept}"),
        })
    }
}
