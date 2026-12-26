### Fixed
- Photos › People (card 666): Undo after "Not Sam…", Hide, Not a face and "Yes, this is Sam" puts every face back exactly as it was. Before, a face the server had only guessed came back as if you had said it was Sam yourself, and new faces were then compared with it.
- Undo never touches a face that has changed since, for example because somebody else named it, and says how many it left alone.
- A face you confirmed with "Yes, this is Sam" stays with Sam when faces are grouped again. Taking it away or hiding it ends the Yes; Undo brings the Yes back too.
- "Sam isn't in these…" on the Photos tab: Undo now really undoes, or says that it couldn't. Before, it could say "Undone." while nothing was put back.
- Undo never puts a face with somebody because of a merge, a move or an "Is this Sam?" answer that was itself undone meanwhile.
- A "Yes, this is Sam" from before this version on a face that was only guessed is asked once more: it was not kept whom it was about.
- After you edit a photo, a face the server had only guessed is still a guess. Before, it counted as named by you, and new faces were compared with it.
- After a lost connection, Retry never does the same thing twice.

Can now: undo a mistake with faces and trust that everything is as it was.
Area: photos

Data checklist:
- Identity: a face is known by its number, its picture and its place in it, so a number used again for another face is never touched.
- Ownership and access: each account undoes only its own actions; the checks on whose faces they are did not change.
- Undo scope: only the faces the action really changed, and only those still as it left them, and never to a person whom only a change undone meanwhile gave them; the rest is counted and named.
- Trusting the page: the page names the action; what was there before is put down by the server.
- Paths: no files are read or written.
- Time: records go by order, never by the clock.
- Unavailable or empty: a refused or unanswered Undo says so and can be pressed again.
- At the same time: change and record are written under one lock; an action that arrives after its own Undo is not done.
- Partly failed: change and record are saved together or not at all; parts of a big action are undone one by one.
- Through the route: the tests press the page's buttons and call the server's own routes.
- Privacy: nothing new leaves the server; no face or name goes into a log.
- Old data: one column is added to a table, nothing is removed; a Yes from before counts on faces named by hand and is asked again on guesses; the version before can open and use it.
