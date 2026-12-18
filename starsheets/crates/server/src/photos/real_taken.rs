//! Card 368 S4a-4: is the date the photos index holds for a picture a real taken date, or
//! only the date its file was last saved? This commit holds only what the tests name (it
//! knows nothing yet, so the page still shows a saved date); the reader follows.

/// Tests only: how often the picture at `path` of the library at `root` was read for its date.
#[cfg(test)]
pub(super) fn reads(_root: &std::path::Path, _path: &str) -> usize {
    0
}

/// Tests only, until the reader is here: not known.
#[cfg(test)]
pub(super) fn saved_only(_st: &crate::store::Store, _r: &super::index::Row) -> Option<bool> {
    None
}
