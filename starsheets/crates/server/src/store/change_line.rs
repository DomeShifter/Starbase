//! Card 693: the line in version history that says what a save changed ("Edited 14 cells"). STUB: still
//! worked out during the save; the tests beside this fail on it.

/// What going from `old` to `new` changed ([`crate::summary::summarize`]).
pub(super) fn compare(old: &[u8], new: &[u8], ext: &str) -> Option<String> {
    #[cfg(test)]
    super::change_line_tests::comparing(new);
    crate::summary::summarize(old, new, ext)
}

#[cfg(test)]
pub(super) fn work_off(_store: &super::Store) {}

#[cfg(test)]
pub(super) fn forget(_store: &super::Store) {}
