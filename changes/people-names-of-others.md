### Fixed
- Photos › People: on a server with several accounts that have the same pictures, what one person hides or merges leaves the names another person gave alone. "Hide" and "Not a face" skip faces somebody else has named, and People tells you how many stayed. Nothing says who named them, or what.
- If you named a person yourself, you can still take a wrong face out, move it or mark it "Not a face", also when somebody else named that person too. "Not a face" for a whole person leaves the faces somebody else has named, as "Hide" does.
- Two people that somebody else gave two different names are not merged into one while they have a picture of the one that would lose its name.
- Undo leaves a face alone when somebody else has named its person since.
- When the same picture disappears from one account's folder and appears in another's at the same moment, that is no longer taken for one picture that moved.

Can now: tidy up your People without changing anybody else's.
Area: photos

Data checklist:
- Identity: a face belongs to an account when its picture, by thumbnail key or by content, lies in that account's own folder now.
- Ownership and access: an account's name on a person guards that person's faces in its own pictures; the guard is asked in the same save as the change, for every route.
- Undo scope: the record notes who had named the people when it was made; a face with a person somebody named since stays, and the answer counts it.
- Trusting the page: the page only shows the server's count; it can't switch the guard off.
- Paths: only the first folder of a path is compared; no files are read or written.
- Time: records go by order, never by the clock.
- Unavailable or empty: with one account, or when nobody else has named anybody, everything is as before.
- At the same time: the guard and the change happen under one lock, in one save.
- Partly failed: a merge or a fix is saved whole or not at all; sent again it gives the same numbers.
- Through the route: the tests call the server's own routes, also in random order with three accounts.
- Privacy: the answer has a number only, never an account or a name; removing an account takes it out of the records.
- Old data: no table changes; a record from before this version is undone as it was; the version before can open and use it.
