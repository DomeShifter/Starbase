### Changed
- Photos > Look-alikes (nothing changes in the app yet: it does not send the new flag until a later slice): when you tick a copy for the Bin whose date (or place or camera) can reach no copy you keep, for example because the kept copy is in a read-only folder, Keep now bins it only if the page warned you that the detail goes to the Bin with it. If the page did not show that warning, nothing is binned and the group is shown again. The reply names what went to the Bin. A copy like this stays by default, as before ("Keep that copy").
- Exact copies: a Keep that also replaces a later date with an earlier one is now tested there too.

Data checklist:
- 1 Identity: what goes is worked out by the server from the files read again from the disk under the Keep lock (`keep_fill::live`, the same shared rule the page uses: `lookalike_route::lost_for_ticks`); the page's list is only compared.
- 2 Ownership: only my own kept copies count as places a detail can reach; someone else's kept copy lacking a date never triggers the warning (test e14_bens_kept_copy_lacking_a_date_does_not_trigger_it).
- 3 Undo scope: unchanged; a copy binned with its warning comes back on Undo (e14_ticked_anyway_goes_only_with_the_warning_and_the_reply_names_it).
- 4 Trusting the client: the request's `lost` list is only compared, never acted on; a missing list counts as "warned of nothing", a malformed one refuses.
- 5 Paths and links: no new path handling or file reads.
- 6 Time: the shared rule decides which date is usable and which is earlier (unchanged).
- 7 Unavailable vs empty: a file or details file that can't be read refuses the Keep before this check (unchanged D2 path).
- 8 Concurrency: under the person's Keep lock; a folder that became read-only after the page loaded changes who may write and refuses the Keep (existing check), so the warning is always about the disk as it is.
- 9 Partial failure: the check runs before any write or bin; a refused Keep writes nothing, bins nothing and leaves no undo record (`refused_whole` in every refusal test).
- 10 Through the route: every test goes through POST /api/photos/duplicates/keep and /undo.
- 11 Privacy: the reply names copies by id and field only.
