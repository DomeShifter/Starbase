### Changed
- Photos > Look-alikes (nothing changes in the app yet: it does not send the new flag until a later slice): Keep can now replace a kept copy's later date with the earlier date of a copy going to the Bin ("the earliest date is the most likely to be the correct date"). Only the date (never the place or camera), only from your own copy that really goes in that Keep, never a date you typed, never a later date or one of the same day. Info keeps the date it replaced ("was"), the message after Keep says "Date changed on 1 file.", and Undo puts the old date back exactly. If either date is not what the page showed, nothing is written or binned (card 368).

Data checklist:
- 1 Identity: the receiver is the stack's one file (`stack_keeper`), checked equal to the receiver the page showed; both dates are read from the disk under the Keep lock and must equal what the page showed (`keep_fill::live`).
- 2 Ownership: the rule only replaces from a file that is mine and that I may bin (`goes`), onto a file that can take details (`takes`); someone else's file is neither giver nor receiver.
- 3 Undo scope: unchanged machinery: the undo record with every details file's bytes is saved before any write; Undo restores per detail only where the date is still the one this Keep wrote, else "left" (test q4_undo_leaves_a_date_he_changed_since_and_says_left).
- 4 Trusting the client: only the flag and the shown list (with "was") are read, and only compared; the new date is read by the server from the giver (q4_the_shown_replace_must_match).
- 5 Paths and links: no new path handling (same reads as "fill": 2).
- 6 Time: the shared rule (S3b): compared as moments, same calendar day never replaced, unset-clock and future dates never win (rule table tests).
- 7 Unavailable vs empty: a file or details file that can't be read refuses the Keep (unchanged D2 path).
- 8 Concurrency: under the person's Keep lock; a date changed in another tab refuses the Keep (q4_the_old_date_changed_in_another_tab_refuses_the_keep).
- 9 Partial failure: a failed write puts back every written details file and bins nothing (q4_the_write_fails_then_nothing_is_binned_and_the_old_date_is_there).
- 10 Through the route: every test goes through POST /api/photos/duplicates/keep and /undo.
- 11 Privacy: a replace giver is always my own copy, named by its folder as today.
