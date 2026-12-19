### Changed
- Photos > Look-alikes (nothing changes in the app yet: it does not send the date-replacing flag until a later slice): when Keep replaces a kept copy's later "date taken" with an earlier one, the earlier date may now also come from your own kept copy of ANOTHER version, not only from a copy going to the Bin. So every version's kept copy ends on the group's earliest date taken: one winner. Someone else's copy never gives its date this way, and no date moves between two pictures marked "Not duplicates" (or the versions they head). The date of a kept copy of the same version is never used for this, nor that of a moment photo or a copy still being read. A date you typed is still never replaced, dates on the same day are left alone, and file save times on the disk are never changed. Which copy is kept does not change; one default can: a copy going to the Bin whose earlier date a read-only kept copy can't take is no longer held back when an even earlier date is safe on your own kept copy of another version. Undo puts the old date back.

Data checklist:
- 1 Identity: the giver and the receiver are worked out by the server from the files read again from the disk under the Keep lock (`keep_fill::live`, the shared rule `lookalike_arrive::arriving_all` the page previews as `v3.plan`); the page's list is only compared (s12_a_kept_copy_of_the_same_version_never_replaces refuses a forged same-version replace).
- 2 Ownership: only my own kept copy's one file is written; only my own kept copy of another version gives its date; someone else's never gives and is never written (s12_someone_elses_kept_copy_never_gives_or_gets).
- 3 Undo scope: unchanged S9 record ("was"); Undo takes out only the replaced date, the giver is never written (s12_version_1s_earlier_date_replaces_version_2s).
- 4 Trusting the client: no value of the request is written; the giver's date is the one read from the disk now.
- 5 Paths and links: no new path handling or file reads.
- 6 Time: the same S9 limits (usable, earlier, not the same written day, never typed) apply to a kept giver (design s12_the_s9_limits_hold_for_a_kept_giver).
- 7 Unavailable vs empty: a file or details file that can't be read refuses the Keep before this rule (unchanged D2 path); a column still being read never gives.
- 8 Concurrency: under the person's Keep lock; a giver changed on disk after the page read it refuses the Keep whole (s12_a_givers_date_changed_on_disk_refuses_the_keep).
- 9 Partial failure: unchanged all-or-nothing write; a refused Keep writes nothing, bins nothing, leaves no undo record (`refused_whole`).
- 10 Through the route: every server test goes through POST /api/photos/duplicates/keep and /undo.
- 11 Privacy: a giver that is not mine is named by its owner only (unchanged M3).
