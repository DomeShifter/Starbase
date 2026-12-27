//! How Drive's listing is ordered (card 348 H6a).

/// Home's sort order. Remembered per person as three digits ("110" = date, newest first, folders
/// at the top): `save_sort` writes it, `load_view` reads it. The default is name, A–Z, folders at
/// the top.
#[derive(Default)]
pub(super) struct Sort {
    /// 0 name, 1 date modified, 2 size.
    pub(super) sort_by: u8,
    /// Z–A / newest / largest first.
    pub(super) descending: bool,
    /// Folders are mixed in with files instead of kept at the top.
    pub(super) mixed: bool,
    /// Group by, a choice for each kind of page (grouping.rs), kept in a setting of its own.
    pub(super) group: super::grouping::GroupChoices,
}
