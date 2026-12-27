### Fixed
- Photos › People (card 666): Undo after "Not Sam…", Hide, Not a face and "Yes, this is Sam" puts every face back exactly as it was. Before, a face the server had only guessed came back as if you had said it was Sam yourself, and new faces were then compared with it.
- Undo never touches a face that has changed since, for example because somebody else named it, and says how many it left alone.
- A face you confirmed with "Yes, this is Sam" stays with Sam when faces are grouped again. Taking it away or hiding it ends the Yes; Undo brings the Yes back too.
- "Sam isn't in these…" on the Photos tab: Undo now really undoes, or says that it couldn't. Before, it could say "Undone." while nothing was put back.
- Undo never puts a face with somebody when the merge, the move or the "Is this Sam?" answer that had put it there was taken back meanwhile, by anybody and in any order. If only your "Yes, this is Sam" still says so, the Yes stays and the bar tells you what takes the face out.
- After Undo of a merge the bar says how many faces stayed because they had changed since.
- After you edit a photo, "not Sam" still holds for the faces in it, and Undo still works on them.
- A "Yes, this is Sam" from before this version on a face that was only guessed is asked once more: it was not kept whom it was about.
- After you edit a photo, a face the server had only guessed is still a guess. Before, it counted as named by you, and new faces were compared with it.
- After a lost connection, Retry never does the same thing twice.

Can now: undo a mistake with faces and trust that everything is as it was.
Area: photos

Data checklist:
- Identity: a face is known by its number, its picture and its place in it, so a number used again for another face is never touched.
- Ownership and access: each account undoes only its own actions; the checks on whose faces they are did not change.
- Undo scope: only the faces the action really changed, and only those still as it left them; a face goes back to a person by hand only when the newest thing somebody said about it, and nobody asked to undo, says so; the rest stays, is counted and named.
- Trusting the page: the page names the action; what was there before is put down by the server.
- Paths: no files are read or written.
- Time: records go by order, never by the clock.
- Unavailable or empty: a refused or unanswered Undo says so and can be pressed again.
- At the same time: change and record are written under one lock; an action that arrives after its own Undo is not done.
- Partly failed: change and record are saved together or not at all; parts of a big action are undone one by one.
- Through the route: the tests press the page's buttons and call the server's own routes.
- Privacy: nothing new leaves the server; no face or name goes into a log.
- Old data: one column is added to a table, nothing is removed; a Yes from before counts on faces named by hand and is asked again on guesses; the version before can open and use it.
