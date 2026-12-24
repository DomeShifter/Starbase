# Changelog

Changes to Starbase as a whole that people running it would notice, newest first. A suite
version (tag `vX.Y.Z`) is one Docker image, `ghcr.io/domeshifter/starbase`, holding Starbase Drive,
Sheets, Docs, Slides, Photos, Kanban, Notes and the file server; the release notes are this file's section for that version.
Details of each app: [Starbase Sheets' changelog](starsheets/CHANGELOG.md).

New entries are not written here: each pull request adds a file to [changes/](changes/), and a
release gathers them into its section (see [CONTRIBUTING.md](CONTRIBUTING.md#changelog)).

Versions follow [semantic versioning](https://semver.org): while we're below 1.0, the middle
number goes up for new features and the last one for fixes.

## [Unreleased]

## [0.5.0] - 2026-12-24

Starbase 0.5.0 is mostly about keeping your work safe when things go wrong: a dropped connection,
two people in one file, a restart, a sign-in that ran out. What you will notice first:

- **Shared spreadsheets are safer.** A dropped connection no longer puts a row in twice, and a paste or an undo no longer
  goes over what somebody else just did. When somebody else inserts, deletes or sorts rows while you are typing in a
  cell, your text is no longer written into another row: if its place changed, Sheets shows it to you instead.
- **A restart doesn't cost you typing in Sheets.** When the server stops for an update it first saves every open spreadsheet.
- **Late saves can't undo newer work.** A save in Docs or Slides that failed and is tried again never
  replaces a newer or restored version: it becomes a separate "(conflicted copy)".
- **Signing in again keeps what you typed.** When your sign-in ends, your text stays on the page until you are back, and it is
  not saved under the name of somebody else who signs in on that browser.
- **Docs: suggestions you can work through.** Click one to accept or reject it, see them all in the Comments
  panel, or take them all at once.
- **Docs opens old Word (.doc) and Rich Text (.rtf) files**, saves them as a .docx beside the original, and
  keeps tables, lists and formatting when you paste from Word, Excel or a web page.
- **Sheets explains itself.** Rest the pointer on almost any menu row to read what it does, or search the menus by what you want to do.
  Settings is one searchable window, and Smart Fill speaks up only when there is a real pattern.
- **The Bin deletes only what you saw.** Deleting for good is refused when the Bin has changed since the page was read.
- **Photos is lighter on big libraries**, Look-alikes opens faster, and the names you gave people come back
  if the photo index is ever lost.
- **Shares and accounts survive a storage hiccup.** When the server can't read one of its own lists for a moment, it says that your change
  was not saved instead of writing over the list.
- **Copying says when it didn't work**, instead of pasting something older later, and copying from Slides works on a plain http address too.
- **Backups are easier to set**, with one Save button, and restoring everyone's files leaves out shared drives you are not in.

What this version can't do yet is listed under [Known limits](https://github.com/DomeShifter/Starbase/blob/v0.5.0/README.md#known-limits) in the README.

Updating from 0.4.0: first wait until every open spreadsheet says Saved, then close it (0.4.0 can lose the last thing typed when it is stopped; from 0.5.0 on, Starbase saves open spreadsheets itself). Then pull the new image and start it with the same command. Your settings and folders stay as they are.

### Added
- Docs: `.doc` (Word 97-2003) and `.rtf` files open from Drive. They are never written over: the first Save makes a `.docx` beside the original (or in your own files when you can't add to that folder), and you can rename it or pick its folder first.
- Docs: click a suggestion's removed or added text and a card opens beside the page with who, when and what changed, a tick to accept and a cross to reject. The Comments panel lists suggestions too, with Accept all and Reject all, each one Undo step. People who can only view or comment see them without the buttons.
- Drive: Word files with macros (`.docm`) and Word templates (`.dotx`, `.dotm`) open in Docs, and PowerPoint templates (`.potx`) and shows (`.ppsx`) open in Slides, instead of being offered as downloads.
- Sheets: rest the pointer on almost any menu row and a short plain sentence says what it does. Search the menus (Alt+/) searches those sentences too, so "totals" finds SUM and Pivot table.
- Sheets: File > Settings is a new window with a list of sections, a search box, a short explanation for each setting and a count of changes waiting for Save. A choice you haven't saved is kept while you look at another section.
- Sheets: switches in File > Settings > Suggestions turn off Smart Fill, completing what you type from the column, and the function list in formulas. They follow your account.
- Sheets: comments and replies show when they were written, and keep that date in the `.xlsx` as Excel's own.
- Photos: when someone adds you to an album you get the "shared with you" notice, and Open takes you to that album.
- Every app: if Starbase crashes in the browser, the page says so and offers a Reload button. Before, it just stopped.

### Changed
- Sheets: the comment card names the cell it belongs to, has a round tick to resolve, and folds a resolved thread to one line with Re-open. Typing "@" lists the people the file is shared with, each with icon and username.
- Sheets: Smart Fill offers itself only when two entries fit a pattern, and stays quiet in a column where you passed it by. Ctrl+Alt+Y still calls it.
- Docs: Tools > Accept / Reject suggestion takes a whole suggestion (the removed and the added text together) in one step, with one Undo.
- Docs and Slides: a "(conflicted copy)" goes to the folder the file is in now, also when the file was moved while you had it open.
- Photos: a picture shared with you on its own now shows only in Shared with me, no longer also in your All photos, Moments, Places, People or Duplicates. Shared folders already worked this way.
- Photos: the names and choices you make in People are also kept in a safe file with Starbase's settings, and come back by themselves when the photo index is lost or put back from an older copy. A line says "Putting back your People choices…" while that happens.
- Photos > Look-alikes: file size now counts before people tags, place, title and folder when the best copy is chosen, and the last check is the earliest date taken instead of the newest file. Some groups pick another best copy, and a few reviewed groups may show once more.
- Photos > Look-alikes > Compare details is easier to read: numbered checks, one block per version, "wins" only where copies really differ, and "stays" or "to the Bin" on every file. When nothing tells the copies apart it says "No difference between these copies".
- Photos > Look-alikes: a copy that holds a date, place or camera which can't be passed on, because the copy you keep is in a read-only folder, is now set to Keep.
- Photos: Look-alikes remembers what it read from each picture, so it opens faster the second time and after a restart.
- Photos on big libraries: All photos, Albums, Places, Moments and Locked no longer work through the whole library on every visit, and the server uses less memory for them. In our test with 100,000 pictures the server needed 742 MB instead of 1.34 GB; the container now sets `MALLOC_ARENA_MAX=2` for this, and a value you set yourself still wins.
- Drive: the file list, the Bin's hourly clean-up and Photos hold up other people's requests less on big libraries and slow network storage.
- Drive: the Bin and an album's "Add photos" window scroll smoothly with thousands of entries, and "Add photos" shows previews for every picture, not only the first 120.
- Every app: a new file's name can be at most 200 characters. Files with longer names keep working.
- Backups: restoring everyone's files leaves out the shared drives you are not in, also for the server's owner, and says how many were left out. The owner can restore a drive they manage into a new folder inside it.
- Backups: a new backup folder has to lie outside the files Starbase shows. One chosen before keeps working, and Settings > Backups says so.

### Fixed
- Sheets, with several people in one file: a paste, auto-fit, format painter, picture or macro made just before someone else's change reached you no longer takes their change away. It is refused with "Change not saved", so you can do it again.
- Sheets, with several people in one file: when the connection drops just as you change something, the change is made once, not twice. Ctrl+Z and Ctrl+Y work while offline for what you did since, and a paste made offline no longer goes over newer work. If Starbase can't tell whether something you typed arrived, it lists the cells.
- Sheets, with several people in one file: what you are typing in a cell is no longer thrown away when somebody else pastes or undoes something, and no longer written into another row when they insert, delete or sort. If your cell's place changed, or Sheets can't tell, Enter writes nothing and a box shows what you typed, to copy.
- Sheets: "Not saved" stays in the title row with the reason until saving works again, also after you reload the file.
- Sheets: typing done in the last seconds before the server restarts is saved.
- Sheets: Smart Fill, the pivot table editor and fonts follow other people's changes and your own undo at once.
- Sheets: writing or deleting a note, pasting, or moving cells can no longer wipe out a comment thread on that cell. A resolved comment can be deleted without re-opening it.
- Sheets: merging cells asks before anything is lost, whichever way you start it. Split text to columns leaves formulas alone and asks before it replaces cells to the right.
- Sheets: File > Download > Web page and Comma-separated values work again. The web page leaves out hidden rows and columns, a CSV opens in Excel with accented letters right, a dot in a spreadsheet's name is kept, and each row says whether it holds this sheet or all sheets.
- Docs and Slides: a save that failed is tried again only over the version it was typed on. If the file changed meanwhile your text becomes a conflicted copy, with a message. Typing done while a folder is being moved is saved after the move.
- Docs and Slides: pressing Ctrl+O or dropping a file on an open document no longer puts that file into the one that is open.
- Docs: a damaged or locked file shows why it can't be opened and is never written over.
- Docs: deleting the text a comment is on deletes the comment with it, and Undo brings both back. The comment no longer jumps to the text before it.
- Docs: a comment on a reference, a citation, a date or a link written as a field stays on its words when a Word file is opened and saved. Before, it moved to an empty place in front of the field. A comment on some of a field's words covers the whole field.
- Docs: a comment by somebody who may only comment is no longer lost while the page reads "Saved". When its place in the text can't be told, the comment is kept without one and the page says so. It no longer lands on another picture, date or empty paragraph when the document has changed.
- Docs: when you may only comment and something in your save was not taken, the page says "Not saved" and why. If you were made a commenter while typing, what you typed stays on your screen so you can copy it.
- Docs: commenting on text that starts or ends with a no-break space no longer takes that space away in some Word files. A Word file in which two comments have the same number takes no comments from people who may only comment, and says why.
- Docs: a table pasted from Excel, Google Sheets, Word, LibreOffice or a web page keeps its column widths, lists pasted from Word are real lists, and Paste from the menu keeps formatting like Ctrl+V. Ctrl+Shift+V pastes plain text.
- Docs: a new document starts with British spelling unless you chose American in Settings, and in Roboto 11. Documents you already have don't change.
- Docs: before Docs first saves over a Word file that came from outside, the file is kept in Version history as "As it came", and that version is never cleared away.
- Slides: Ctrl+X takes only the chosen slide, shape or text, and Ctrl+V pastes it once. Copying works on a plain http address, for other programs too.
- Every app: when the browser refuses a copy or cut, a message says so. Copy link says "Copied" only when the link is on the clipboard, and otherwise shows it to copy by hand.
- Every app: when your sign-in ends while you type, your text stays on the page and is saved once you sign in again. The sign-in box waits for a pause in your typing.
- Notes: closing the tab with something not saved yet asks first.
- Kanban: a due date typed without a year means the nearest one to today, so "5 Jan" typed in December is next January.
- Server: when it couldn't read one of its own lists for a moment (the storage away) while somebody shared something, made an account or a public link, signed in or binned a file, the new list could replace the old one and the other entries were lost. Now nothing is written after such a read: you are told it wasn't saved, and can try again.
- Drive: renaming or moving a file or folder, and putting something back from the Bin, happen whole or not at all when a list can't be read or saved. Putting back many files that a restart cut off waits for the next start when the Bin can't be read.
- Accounts: making or removing one is refused, with nothing changed, when a list it needs can't be read. A new password or a removed single sign-on link says so when your other devices couldn't be signed out.
- Drive: the Bin page never shows, restores or deletes another Bin's files when you go between your own Bin and a shared drive's. A slow Bin says so with Try again instead of loading for ever.
- Drive: a "Stop sharing?" or "Turn off the public link?" question closes when you open another file's details, so it can't be answered for the wrong one.
- Drive: an empty page no longer flashes to "Loading" each time the list is read again.
- Photos: when the server can't read its picture index it says "try again shortly" instead of showing an empty library.
- Photos > Look-alikes: a group you marked as reviewed stays hidden when its best copy changes. "Keep all" is refused with "This group changed" when the group is no longer what the page showed.
- Settings > Backups: one Cancel and one Save for the folder, the daily switch and the time. The question before a backup is deleted can be read whole.
- Symbols such as the close cross, ticks and "more" dots no longer show as empty boxes on computers without a symbol font, and Docs' emoji picker offers only emoji it can draw.
- Server: the line it writes in its log when it starts names the version you installed.
- Docker Compose guide: it now makes the `photos-cache` folder too, so Photos starts. If Photos can't write there, the owner is told why.
- Privacy page: it now lists the model downloads, map tiles and grammar service the server can use.

### Security
- When somebody else signs in on the same browser, a page you left open no longer saves or deletes under their name.
- Drive's Bin: the server deletes something for good only when it is what the page showed.
- Shared drives: several lists, jobs, messages and downloads could show folder names or files of a drive you are not in, to the server's owner too. They no longer do.
- Photos: descriptive search only answers about pictures you can see in your own All photos.
- Every request the server answers now needs a rule that says who may make it; one without a rule is refused.

## [0.4.0] - 2026-12-16

### Added
- Sheets and Drive now use the same Share window as Docs, with the public link and "keep location" settings inside it.
- Moving a big folder between two server folders now shows a progress card at the bottom left of Drive: "Moving <name> to <place>" with a Cancel button, then "<name> moved to <place>" with Undo. Undo puts it back as a job too, after checking there is enough free space. If the move cannot finish, the reason shows with Try again (card 177, slice 1 of 3).
- Drive: a folder being moved between server folders stays in its old place, greyed, with "Moving to <folder>"; everything in it is read-only for everyone until the move ends, and clicking it says why (card 177).
- Server: making a new folder inside a folder that is being moved is now refused, like every other change to it.
- Docs and Slides: a file open inside a folder that is being moved shows a band under the toolbar, "This file is being moved. Changes are paused until the move ends.", and is read-only until the move ends.
- Sheets, Notes and Kanban: a file open inside a folder that is being moved shows the same band under its toolbar, "This file is being moved. Changes are paused until the move ends.", and cannot be changed until the move ends.
- Drive: several big moves at once now show as ONE card at the bottom left ("Moving 3 items", "2 moves run at a time"), one line per move with its progress or "Waiting to move" and its own Cancel (card 177). A single move looks as before.
- Many files to the Bin as one server job (card 189, slice 2 of 5): `POST api/files/batch {"op": "bin", "ids": [...]}` starts a background job that bins the files in chunks of 200 (one save of the Bin and file lists per chunk), with status, cancel (what is done stays in the Bin) and carry-on after a server restart. A file you may not change, or one that is gone, fails alone with its reason. Each binned file gets the same "moved it to the bin" Activity entry as binning it on its own. Server only: the app starts using it in a later slice.
- Drive and Photos: moving more than 20 files to the Bin is now one job on the server, shown on a job bar at the bottom left (progress, Cancel, then Undo; refused files listed; comes back after a page reload). One Undo puts them all back (card 189 slice 5).
- Server: uploads in pieces that carry on after a break (`POST api/files/uploads`, `PUT api/files/uploads/ID?offset=N`). The bytes wait in a hidden file until the last piece arrives; the file then appears whole under a free name (never over another file) with one new id. Only the person who started an upload can add to it; uploads left for a day are removed. Largest file 20 GB (one constant, not final). The single-request upload is unchanged; no app changes yet.
- Review 1 fixes: where an upload's file goes is written down before it is linked there (a crash between the two no longer leaves a second copy); on a disk without hard links a retry never renames over a file saved meanwhile; bytes that went missing mid-upload are an error, never an empty file carried on; the free-space check counts what the other open uploads still need, at the start and for every piece; part files left in a folder moved mid-upload are removed a day later; the day-old sweep also runs daily, not only at start.
- N1: after a 410 at the link, the same key starts a fresh upload (no 'done' that the last piece then refuses).
- Uploads resume after a dropped connection or a page reload (card 193 step 4). Files bigger than one 8 MB piece go in pieces through the resumable upload API; after a break each file asks the server how far it got and carries on from there. The server's part must match the file's size before anything is added; if its bytes differ, the part is deleted and that file starts again from 0. After a reload, "n uploads waiting to resume" shows with Resume (pick the same files again) and Cancel (the server's parts are deleted). Files over 20 GB are left out before sending, with a plain message. Drive's Upload button now uses the shared upload bar as well.
- Server: `GET api/files/uploads` lists your own unfinished uploads. Resuming after a crash between naming the file and linking it now carries on from the complete part instead of sending it all again, and a dropped record no longer counts towards the 50-upload limit.
- Resume only carries on the same file: same folder, name, size and last-modified date; before adding to bytes the server already holds from another page, it asks for parts of them again and compares, and a different file starts again from 0. Only one tab sends a given file at a time; another waits.
- Resume is stricter (data review 2): every resume, also from the same page, first sends parts of what the server holds again to be compared; a dropped file in the browser now keeps its own modified date; a file whose date is unknown never resumes (it starts again from 0); two files with the same name and size in one drop each get their own upload.
- Drive and Photos folder tree: right-click a folder for a menu with Star / Remove star and Rename (Drive shows the folder card's full menu); Rename edits the name in the row, Enter saves it (cards 229).
- Drive folder tree: drag files onto a folder row to move them there; the row is outlined while you hover; the folder they are already in refuses them (card 230).
- A small details bar at the bottom of the page: "Page 2 of 5 · 1,204 words" on the left (with a selection, "11 of 1,204 words"; click for Tools › Word count) and "Spelling: English (UK)" on the right, a menu that sets this document's spelling language. View › "Show details bar" replaces "Show word count"; it is on unless you had turned the word count off.
- The word count follows Google Docs: titles, headings, lists and tables count; footnotes, headers and footers don't.
- Each document keeps its own spelling language; the Starbase setting is the language for new documents.
- Tools › Word count: choose Words or Characters for the bar.
- Docs: double-click a word while editing (or suggesting) shows a one-row strip of synonyms under it; choosing one swaps the word in one Undo step, with "Replaced … with …" and Undo in the message bar. Down moves into the strip; "More ›" shows the list by meaning and can turn the feature off (Tools › Synonyms on double-click turns it back on). No strip in Viewing or Commenting, or for words without an entry. The word list (`starsheets/crates/spell/data/thesaurus/en.tsv`) is a 20-word test list for now (card 239).
- Server: `POST api/new` makes a new Document, Spreadsheet, Presentation, Kanban board or notebook from its kind, name, folder and an optional template, with blank files kept on the server; pressing Create twice or retrying makes one file (card 293).
- Card 293 step 3: the shared "New" popup (design crate `ui::new_dialog`): name pre-filled and selected, Enter creates, Save in + Change… (folder picker "Save in" / "Save here"), Start from template cards (Docs/Sheets/Slides only), clash and view-only notes, Cancel/✕/Esc make nothing, slow/offline messages keep what you typed, fills a narrow window. Not wired into the apps yet (S5/S6/S8/S9).
- Bin: each item now says who deleted it and how many days are left, and the Bin calls can page, search and work on many items at once. A co-editor's Undo works (it used to say "not found"). Only the owner of a space deletes in its Bin for good, and someone who deleted there may put it back only while they still have edit access to where it was. The confirm for Delete forever can ask the server for the count and size. Card 148, step 1.
- Slides Share now opens the shared Share window (the same one as Docs, Sheets and Drive); the roles (Viewer, Commenter, Editor), the General access choices and who the server lets share are unchanged.
- Server: a folder change source (card 26-A, first part). On a local disk the server is told of changes as they happen (stable for 2 s, one report per folder at a time) and drops only that store's kept file lists; a network share is marked "checking every few seconds" with no watcher; a missing folder or mount is "unavailable". The owner can read each folder's method at `GET /api/storage/watch` (for Settings > Storage later).
- Photos: the server can now list everything shared with you in Photos terms (shared folders, albums and single pictures), ready for the Photos "Shared with me" page (card 316).
- Photos: the "Shared with me" heading in the side menu now opens a page listing the folders, albums and single pictures shared with you; pictures open in the viewer for looking only (card 316 step 4).
- Behind the scenes only: the file format that will keep People names and Keep decisions safe on the NAS (one line per decision, a torn last line is skipped, a newer format is left alone). Nothing uses it yet, so nothing changes for anyone (card 332, slice 1 of 6).
- Behind the scenes only: the photo index gets the tables that will hold People names and Keep decisions and tell which face a decision belongs to (by picture and box, never by a number that can be reused). Nothing writes to them yet, so nothing changes for anyone (card 332, slice 2 of 6).
- The server can now tell the app which of a list of pictures you already have in your own folders and where (for example "already in Holidays/2024"), so a big upload can skip them. It looks only at your own folders, never at folders shared with you or other people's pictures.
- Shared drives, first server step (card 303): the server can now keep shared drives, folders that belong to the drive rather than to one person, with named members as Manager, Editor or Viewer. Nothing shows in the apps yet. When an account is removed, its name is noted so that a later account with the same name never inherits a place in a drive.
- Shared drives (card 303 step 3, server): each drive has its own Bin (Editors see and restore, only Managers delete for good or empty it), members can leave, and a Manager can delete an empty drive. A deleted drive is kept hidden for 30 days first. A drive whose folder can't be read is never treated as empty.
- Sharing (card 355 S2): when someone is given access to a file, folder or notebook, they get a Starbase notice "<owner> shared <item> with you" (server part; the app shows it in a later slice). No notice for a role change, a removal, General access, the owner or an Undo. A notice disappears if access goes away before it is read.
- A public Slides link opens in Slides itself, read-only: the file name, a View only badge or a Download button, one slide with arrows and Full screen, and the slide's comments with their authors. A .pptx link downloads the file when View only is off.
- Tests only: an access table listing every server route with the role it needs, a check that fails when the router and the table disagree, and a sweep that people below a route's role are refused (card 356, slice 1). Nothing the server does changes.
- Photos albums now use the same Share window as Docs, Sheets and Drive. Nothing changes in what it does: the roles Viewer, Editor and Manager, who may share (as before), and the "Anyone signed in with the link can view" switch with Copy link.
- Drive Sharing panel: shows when each person, the link and the public link were shared ("Shared 4 Dec") and when a public link ends ("Link ends 31 Dec"). The server now records the date a share is made; shares made earlier show no date.
- Drive: "Shared with me" now opens its own page (FOLDERS and FILES, an item count, and loading / empty / can't-load messages) when you click its heading in the side menu. Drive's separate "Shared with me" row below the line is gone; every old way to it (Go menu, path, first screen) leads to the page.
- Photos editor: Colour mix in the Colour tool. Eight colour ranges (red to magenta), each with Hue, Saturation and Brightness; Pick from photo chooses the range under the pointer, then switches off (Esc stops it). Each range has its own Reset (with Undo); the rail's dot lists changed ranges. Stored in the edits sidecar (also as Lightroom's HSL fields), so thumbnails and Save copy match the preview.
- Photos editor: Light has a Curve view (All / Red / Green / Blue tone curve: click the line to add a point, drag it, double-click to remove; Reset curve with Undo). The Colour panel fits without a scroll.
- Drive: open folders update by themselves when files change (card 296 part 2): each open Drive tab tells the server which folders it shows over a socket and re-reads only a folder the server says changed.
- Kanban: someone who can only view a board reads card notes as a page (headings, bold, lists, greyed ticks, links that open in a new tab), with a "View only" badge and a Close button; the board face shows notes without Markdown marks (card 171 slice 1).
- Card 171 slice 4: Kanban card notes now show a link chip (Open, Edit, Remove link) under the caret, Ctrl+K and a toolbar Link button, spell underlines with a right-click menu, and the page editor is on for everyone.
- Pasting formatted text (from a web page, mail or Docs) into a Kanban card's notes now keeps its headings, bold, italics, lists and links, and copying formatted notes text puts the formatting on the clipboard too. Ctrl+Shift+V still pastes plain text.
- Kanban: cards save themselves (card 94). Typing in a card is saved after a short pause (at most every 10 s), when you leave a field, and however the card closes (Done, X, Escape, clicking outside, switching app). The bottom-right button is now "Done"; a quiet note beside it says "All changes saved", "Saving…", offline or a save problem with Retry. Closing a changed card shows "Changes saved · Undo". If someone else archives the card you are typing in, you choose "Keep as new card" or "Discard my changes" before anything is saved. Closing the tab with unsaved typing shows the browser's "Leave page?" warning.
- Photos People: the server can now hand out a person's faces and pictures a page at a time (least sure first, newest or oldest), with totals and a "how sure" value per face, choose a person's profile face, and fix many faces at once (not this person, hide, not a face, or move to a named person in one step). The app still uses the old answer until the next part switches it over (card 240).
- Photos' side menu has a Bin row above Storage, with the count, opening the Bin (card 316).
- Docs: the font list now has Word's fonts by their Word names (Calibri, Cambria, Arial, Times New Roman, Courier New, Georgia, drawn in look-alikes with the same letter widths) and popular Google Docs fonts (Lato, Open Sans, Merriweather, Montserrat, Roboto Slab, Playfair Display, Noto Serif). Weights such as Inter SemiBold are no longer listed as separate fonts; Noto Emoji is hidden. The box names the document's font; a font Starbase lacks is listed first as "<Name> (not available, shown as <stand-in>)". Font files load only when a document or a menu choice needs them.
- Photos > Duplicates > Look-alikes: the server can now "Keep all" files of a group. Nothing goes to the Bin and no file is changed; the group is marked as looked at and stays hidden until a new copy or a new best copy joins it. Undo shows it again. The app button comes later (card 319, slice S5c).
- Docs opens a public link (`/docs/?view=public#pl=...`) read-only: the file name, a "View only" badge or a Download button, the document in Viewing mode with its comments, no menus and no ruler. With View only on, copying and printing give nothing. It asks the server only for the link's meta and content.
- Sheets opens a public link (`/?view=public#pl=...`) in a read-only viewer: the file's name, a "View only" badge or a Download button, the grid with its formula bar and the sheet tabs. It asks the server only for the link's meta and content, re-checks every minute and when the tab comes back, and clears the document when the link is turned off or expires.
- Sheets, Docs and Slides now show the "Ada shared Budget.xlsx with you" message too, in the same bar as Drive, with Open and Dismiss. A share notice for something an app cannot open (such as a photo album) shows only Dismiss, and the share notice and the "added you to a shared drive" notice now wait for each other instead of one pushing the other off the screen. (card 355 S6b)
- Tests only: every notebook and album route is now checked against the access table, role by role, and someone without access gets the same answer for a real notebook or album as for one that does not exist (card 356, slice 3a). Nothing the server does changes.
- Uploads (Photos, Drive Upload, Upload folder): before anything is sent, each picked file is compared by its content (SHA-256) with the pictures you already have in your own library. Files you already have wait on a card that lists them with "Skip them" and "Upload anyway"; skipped files stay listed afterwards. The same file picked twice in one go is sent once. Nothing is deleted or overwritten, and if the check fails everything uploads as before.

### Changed
- At most 2 big moves run at a time on the whole server. A third one now waits its turn: its card says "Waiting to move. 2 big moves run at a time, so it starts by itself when one ends." and can be cancelled. Waiting moves start in the order they were asked for, and a move still waiting when the server restarts starts again by itself instead of failing (card 177, slice 3 of 3).
- Moving files to the Bin now goes through one server step that can take many items at once
  (card 189, part 1 of 5). For one item nothing changes; for many, the Bin list, the file ids and
  the folder ids are each saved once per 200 items instead of once per item, so other people's
  views are not rebuilt after every single file. Each file still gets its own Bin entry.
- Photos upload, Drive Upload and Drive Upload folder now share one overall progress bar ("Uploading 4,210 of 15,000", bytes sent, only the files being sent and the failed ones listed by name, Retry, Cancel, Clear). Drive uploads used to show no progress at all.
- Photos > Duplicates (Exact copies and Look-alikes) now searches the whole library, every folder Photos is on for, not just the open folder; each copy says which folder it is in; 100 groups at a time with Show next 100 (card 218).
- Grids now fill the window: each card size (Compact, Medium, Large) in Drive, and the album and people cards in Photos, is a range of widths, so cards widen to use the space at the right instead of leaving a gap; pictures grow with them (card 231).
- Kanban now opens on the same home page as Sheets and Docs: your boards as cards, newest first, with a New board button; one click opens a board and Back returns to the page. On every app home (Sheets, Docs, Slides, Kanban) one click now opens a file (card 235).
- Kanban boards now show a small picture on the home page and in Drive (their columns and card titles), like a sheet's, drawn by the server each time the board is saved (card 235).
- Drive: Details and Sharing now live in one side panel (tabs Sharing, Details, Activity, Versions) that opens next to the file list; on narrow windows it opens as a bottom sheet. Change someone's access, turn off a public link or stop sharing with everyone from the panel; each change can be undone (card 236).
- Drive: the Sharing page lists shared items in columns (name, who has access, your access) without buttons on each row; click a row to open its panel (card 236).
- Every dialog now uses one background colour (card 293, slice 1): confirm, choice, pick, folder chooser, Share, Settings, Shortcuts and the Drive dialogs fill with the shared dialog token, white in light and navy in dark, the same as the app switcher. Fields and buttons inside keep their own colour.
- The folder chooser's browsing state (where you are, the folder list, the selection, the keys) moved into the shared design crate (card 293, slice 4), so Docs and Slides can use it next. Drive's Move and Settings choosers work exactly as before.
- The New popup now shows the templates (CV, Letter, Meeting notes, budget, to-do tracker, deck) as picture cards, so the separate templates page and its menu row are gone (card 293, step 7). A name of "." or ".." gives the default name, and a retry with a changed name, folder or template is treated as a new request.
- File > New in the Sheets editor and in Docs now opens the same New popup as Drive (name, Save in, starting template), in a new tab; old ?new=1 links go to Drive's popup, and the New from a template row is gone (card 293 step 8).
- On the desktop app, "From a template" in a spreadsheet now opens Starbase Drive with the same New popup (name, Save in, starting template) instead of the old template gallery (card 293 step 9, desktop part).
- Photos: a Look-alikes group's header counts the files Keep really bins, and every tile's link now reads "Make this the best copy".
- Notes: when a note goes to a notebook's Bin, the server now records when (its own clock, never the browser's), who deleted it and whether it came from the Archive; later saves can't change these (card 148 step 2a). Notes binned before this change are counted from their next save, so they get a full 30 days.
- Folder colours now show on the folder icons in the Drive and Photos folder trees (card 251).
- Behind the scenes only: every People change (names, merges and their Undo, "not this person", taken out / Ignored / Not a face, "Yes, this is", chosen picture, move to someone, Delete all face data) also writes a small decision record in the same step; if that record can't be written the change isn't kept. Records stay inside the photo index for now (card 332, slice 3 of 6).
- Behind the scenes only: "Not duplicates" and "Keep all" also write a small decision record in the same step (not kept if the record can't be written), and those marks are no longer cleaned away when their pictures are missing, so a restore brings every choice back. Only groups that exist now count towards the Keep-all limit (card 332, slice 4 of 6).
- Behind the scenes only: a check that can copy every People and Keep decision into its own decision record and prove nothing was lost or swapped (names, merges, "not this person", Not duplicates, Keep all), plus a server command that runs it on a copy of the photo index and writes nothing. It is not switched on yet (card 332, slice 5a).
- Behind the scenes only: the step that moves every People and Keep decision into its own decision record on the NAS, with a checked backup of the photo index first, a read-back and a full check before anything is put in place; if anything does not match, nothing is moved and Photos keeps working as today. It is not switched on yet (card 332, slice 5b).
- Settings (card 142): Drive's view choices (list or grid, sort order, which list columns show, grid cards, and the folder tree's "This folder / Include subfolders") now follow your account, so every computer you sign in on shows Drive the same way. Dragged column widths stay on each computer. A computer's older Drive choices are offered once in the "Which settings do you want to use?" question; with no saved choices on your account you start from the defaults. Reset in Settings resets these too.
- Settings (card 142): compact mode ("Hide the menus") now follows your account, one setting for Sheets, Docs and Slides, so every computer you sign in on shows the menus the same way. A computer that had the menus hidden before is asked about it once, only if it differs from your account. A Drive view or compact choice made while your settings are still loading, or while the one-time question is open, is kept and saved to your account instead of being lost. The "Settings reset" message now closes after 8 seconds even with the pointer over it, since its Undo stops working then.
- Settings (card 142): Photos' order (newest or oldest first) now follows your account, so every computer you sign in on lists your pictures the same way. A computer that had its own order before is asked about it once, only if it differs from your account. An order picked while your settings are still loading is kept and saved to your account.
- Settings (card 142): spelling (check spelling on or off, British or US English, and Docs' grammar switch) now follows your account, one choice for Sheets, Docs and Slides, so every computer you sign in on checks spelling the same way. A computer that had its own spelling choice before is asked about it once, only if it differs from your account. A spelling choice made while your settings are still loading is kept and saved to your account.
- Sheets' number and date formats (Settings > This spreadsheet) now follow your account, for new spreadsheets: a spreadsheet already open keeps the formats it opened with, and every computer you sign in to starts new ones with the same formats (card 142).
- Docs' default styles (Format > Paragraph styles > Options > Save as my default styles), Synonyms on double-click and the View choices (details bar, pages side by side, comments) now follow your account to every computer you sign in to. Default styles are used for new documents only: a document already open never changes (card 142).
- Notes: a note in the Bin for more than 30 days is now deleted for good by the server's hourly clean-up (and when the notes list opens), counted from the server's own Bin date, never the browser's or the file's. A note with no Bin date, an unreadable one or one in the future gets a full 30 days from now; a server clock jump of more than 2 days deletes nothing that pass, and a notebook written in the last minute is left until the next pass.
- Notes: deleting, restoring and deleting a note forever now go through the server's Bin (card 148 step 2d). A restored note goes back to where it was deleted from (the wall or the Archive); a delete made while offline waits and is sent again after "Try again"; a note deleted for good elsewhere says "That note was deleted for good." Only the notebook's owner can delete a note forever, and saving a notebook can no longer take a note out of the Bin.
- Kanban: deleting a card now sends it to the board's Bin (kept 30 days) instead of removing it for good. The board has a Bin view next to Archive with Restore and Delete forever (asks first); Archive's Delete goes to the Bin too.
- Bin: things in the Bin for more than 30 days are now deleted by the server once an hour, without anyone opening the Bin, and never early: an item with no record counts 30 days from when it was first seen (never its file date), a server clock jump of more than 2 days pauses the clean-up until the owner resumes it, and an unconnected server folder deletes nothing.
- Photos albums: Share is now enabled for Editors (Can add photos), matching what the server already allowed; Share window tidy-ups.
- Shared drives (card 303 step 8c): in Sheets and Docs, a drive Viewer sees "View only: you are a Viewer in <drive>" instead of a bare View only; Editors and Managers edit and save as before.
- Server: permission checks on file and folder requests reuse the kept list of what each person may see, rebuilt only when sharing, drive members, accounts, moves or mounted folders change (card 312).
- Server: the Drive's full file list now reads the shared folder without holding the server's lock (card 312, slice 1), so a slow network share no longer makes other people's requests (photos, saves, folders) wait. A list whose reading was overtaken by an upload, move or rename is read again, never applied.
- Photos: in All photos, a typed search, Favourites and Select all ask the server by months (or for ids) instead of fetching the whole library (card 312 P3.4).
- Photos: while a picture's preview is still loading, its tile shows a soft blur of the picture's own colours instead of plain grey (each picture's ThumbHash, about 25 bytes, worked out when its thumbnails are made). Pictures read before this change keep the grey tile until their thumbnails are next made. (card 312 P3.2)
- Server: picture thumbnails and Drive file previews no longer wait behind other work on the server: who may see them is checked against the kept permission list, and twenty requests for one new preview draw it once (card 312).
- Photos Look-alikes and Exact copies: when Keep moves details to the kept copy, the location now always moves too, also into folders shared with other people (12 Dec). The "Place not added: this folder is shared" note is gone.
- Photos > Duplicates > Exact copies now follows the Look-alikes rules (card 319, slice 10): a tick box on every column, Keep/Bin words, a live tally under the title, columns that wrap, and the toast "Kept N files. Moved M files to the Bin." with Undo.
- Photos: each Look-alikes group now shows how many versions and files it holds, what Keep and Bin will do, and why the other copies lost; Keep best always sends the check the server made.
- Photos Look-alikes: a copy whose colours differ only a little (a 6/255 shift, was 12) now counts as "Colours changed", so it is no longer binned as a re-save (card 319 v3, S1). Every earlier "saved again" verdict is checked again; until then the copy is kept.
- Photos: the AI tags step and "Not duplicates" marks stay fast on a big library (no longer slower with every batch or every picture).
- Sharing: turning on a public link for a folder is now refused with a clear message instead of being silently ignored (folders have no public link).
- Release notes: every change note now has its Added / Changed / Fixed / Security heading, and a check fails a new note without one, so the 0.4.0 release notes can be built (card 358).
- Drive Sharing panel: the "Shared" date is now the viewer's own local day (a share made at 00:30 UK summer time shows that day, not the day before). Taking someone's access away drops their "Shared" date on the next save, so adding them again gives a new date.
- Photos > Duplicates > Exact copies (card 302 part B, server): the copy to keep is chosen by most details (date, place, camera), then the oldest file, then not an upload inbox, with a reason line; "Keep all" hides a group kept on purpose (comes back when a new copy appears); "Clear many" keeps the best copy in up to 100 groups at once (binning only, refuses changed groups, one Undo).
- Clear many now proves each copy itself before binning it (same content hash from an up-to-date index row, not a second name of the kept file) and never trusts sizes or times sent by the app; Keep and Clear many leave starred copies and copies in an album (the answer says "N copies left: …"); Undo puts every binned copy back even when the kept copy changed or moved since (its added details are then left, and the answer says so); the "kept on purpose" list pages past 100, and its stored rows are capped and swept.
- Keep and Clear many bin only your own copies (your space or a server folder given to you), never another person's, even in a folder shared with you as Can edit or, for the server owner, another account's files: those copies stay and the answer says "belongs to <name>"; the Duplicates list no longer marks them as binnable.
- Drive and Photos: the Share button always says who can see the folder ("Only you", "Shared with 3"); an empty folder shows a grey "Empty folder" where the count normally sits (card 241).
- The side menu's Recent, Starred, Shared with me, Sharing, Bin and Storage now follow the folder list directly; with a long folder list they stay at the bottom edge (card 242).
- Photos › Duplicates: clearer wording under each copy. A copy you can bin always reads "Bin this copy" (ticked by default; untick to keep it); a copy left on purpose says why on a dim line ("Left: in an album"); a copy in a folder shared with you has no tick box and says "Stays: shared with you". Every line stays inside its column.
- Docs: a click anywhere on a comment card (its text too, not only the avatar) opens it to its full text; long cards show a "Show more" link, an open one "Show less".
- Duplicates: Exact copies now show what Keep keeps (Compare details, Keep toast with Undo) the same way as Look-alikes, and a detail row no picture has is left out.
- Photos > Duplicates: Exact copies and Look-alikes draw the same group card and picture tile. Exact copies lose the one-click "Keep this one": pick with "Make best copy", then "Keep best, bin N" (Undo as before). Tiles show the file name, the end of the folder path (full path on hover), pixels and size (no second date), on a dark picture box.
- Both tabs share one page line with thousands separators; the Look-alikes total is the server's total over every group, not just the loaded ones.
- The keep-details box shows only when Keep adds something or the copies differ; Look-alikes otherwise say "Same date, place and camera on every copy." The Compare details link sits on the text's baseline.
- Screen readers hear which copy each control is for ("Bin this copy: IMG_2.jpg in Lake trip"); groups off screen are not drawn and ask for no thumbnails.
- An animated GIF or WebP now moves and loops forever when you open it, from Drive or from Photos. Grids and thumbnails stay still. Edit is hidden on a moving picture (Save copy would flatten it to one frame); a still GIF keeps Edit (card 150).
- Drive: the top of every Drive page is redone (card 250, slice 1): back, forward and up then the path in one row (the folder name in 22 px, long paths fold to My files › … › Parent › Current), and one toolbar under it with [Share │ Only you], an Include subfolders switch, the count ("41 items, 7 from subfolders"), Sort: Name and the List │ Grid pill whose ▾ opens that view's settings.
- The loading screen follows your Light, Dark or Match system choice (and the computer's setting), always dark for Photos, and shows the app's own logo and name (Drive, Photos, Kanban, Notes, Docs, Slides) on the sign-in page's colours (card 247). The choice is read by a tiny inline script before the first paint: no new file or request, no light flash.
- Drive: on very big libraries the server keeps one ready-made copy of the file list and builds it once when many people ask at the same time, so memory stays low and the server no longer falls over.
- Drive: on very big libraries, a failed file-list build no longer makes every waiting request try again in turn, and a file renamed and re-uploaded while the list is built can no longer show the old file's id with the new file's size.
- Drive: uploading into a big library no longer gets slower and hungrier with every file. Each upload now adds one short line to the file-id list and to the "last changed by" list instead of rewriting both whole lists (about 5 MB per upload with 46,000 files), and no longer throws away the kept sharing permissions. The server folds those lines back into the lists when it starts and when it stops cleanly, so the files on disk stay in the format older versions read (card 276).
- App homes: the New spreadsheet / document / presentation / board button is now one shared pill with the app logo, level with the text and with comfortable spacing.
- Slides editor and desktop app use the New popup; Docs/Sheets: single Create, Made-Open bar, Sheets errors kept out of the popup (card 293 step 9).
- Notes now keep their notebooks in their own storage: the app reads and writes only through api/notes, with a Notebook Bin (restore, delete forever), Undo after delete, Share with named people (Can view / Can edit) and a Shared with me group. Drive's New notebook is gone, and old .notes files stay ordinary files. If Notes can't be reached it says so instead of showing nothing.
- Photos People: a person's page now opens on their pictures, with "Photos N | Faces N" tabs. The Faces tab is a grid that loads faces 200 at a time as you scroll (so a person with thousands of faces opens at once), sorts least sure first, newest or oldest, shows how many faces are worth checking, offers "Jump to…" for big sets, and keeps the tabs and sort bar in place while the faces scroll. Clicking a face still opens its picture (card 240).
- Photos: pictures load more smoothly while you scroll (at most 4 previews are drawn per frame instead of up to 6, and the request queue stays full), so the grid no longer stutters on a big library (card 312).
- Photos › People: after naming, merging or removing faces, the background regrouping now writes
  only the faces whose group really changes, 500 at a time, instead of rewriting every face in one
  go (card 257, part 1 of 3). Other People requests no longer wait behind it (on a 100,000-face
  library it held the database for over a minute). Grouping results are unchanged. If the server
  stops mid-way, the regrouping is finished when it starts again.
- People is faster on big libraries (card 257, slice 2): who may see each picture is remembered per account until a share, move, bin, library or account change; one person's faces are read with one query; merging many groups checks them in one pass; removing faces reads the person once.
- Drive and Photos pages left open while the server restarts now load by themselves once it answers again (waits of 1, 2, 4, 8, then 15 seconds, one test load at a time), with one "Reconnecting…" bar meanwhile and a Reload offer when the server came back with a newer build (card 289). People's pictures that failed to load are asked for again the same way; only a real "no picture" answer is remembered.
- Text boxes now carry a name screen readers can read: the shared text field, password field, note box and search bar take their hint as the accessible name, so they can be found by label. Eleven test setups that switched the accessibility check off now run with it on.
- Photos: while pictures are still being prepared, the page no longer re-downloads the whole library every 3 seconds; it checks a small count and lists again only when something changed (card 312).
- Photos: a Look-alikes stack now says "N files in N folders" right under its name, the group card never grows wider than the window (title and action rows wrap), columns run in version order with "(continued)" when a version wraps, and the "Show all N versions" button is coloured.
- Photos Look-alikes now say each choice in plain words: a Version 1, Version 2 label over each version, the rule in one line, reasons like "Biggest picture" or "No people tags", and "Keep" instead of "Stays" (card 319, slice S7a). The per-tile kind line is gone.
- No button says "OK" any more: the error line under Drive and Photos bars says "Dismiss", message and Copy-to dialogs say "Close", and the rename, merge, protected-range, colour and Docs numbering dialogs name their action.
- Dialogs that said Apply now say Save (Currency, the house footer, the link box in notes). A new test keeps OK and Apply button labels, and characters the fonts cannot draw, out of the interface.
- Photos, Drive: shared pictures are always sent exactly as stored, with their location. The "Remove location when sharing" switch and the "copy without location" download path are gone (a share record that still has the old setting is read and the setting ignored). The Photos editor's own "Leave out the location" choice when saving a copy is unchanged. (card 331)
- Clicks are quicker for everyone (card 334, slice 1): opening a file, starring it, folder colours and similar personal settings no longer make the server work out everyone's permissions again, and the account list is kept in memory instead of being read from disk several times per click. Any change to accounts, shares or permission settings still counts on the very next request.
- Server: the device, single sign-on and live-update connections work out who is asking once per request; any write is checked again after its body arrives, so a person removed or signed out during an avatar upload or a small save is refused and nothing is written (card 334).
- Drive: the page keeps the order of what is shown instead of rebuilding it every redraw (card 337).
- Photos: the folder tree on the left is built once when the library changes, not on every redraw, so it stays smooth with thousands of folders (card 337, step 3).
- Photos: picking the best copy in a large Look-alikes group and matching faces to people no longer slow down as groups and people grow (same answers as before).
- Photos looks pictures up by their thumbnail key through a new index (no schema change), so face data and look-alike lookups no longer scan the whole library (card 341).
- Photos: the Duplicates (Exact copies) list reads only what its page shows, so a page no longer slows down as the library grows, and looking at the list no longer writes to the Photos index (old keep-on-purpose marks are cleared after a scan instead).
- Photos: Look-alikes and the picture-reading queue no longer slow down as the library grows (the "Not duplicates" check, the group search and "read this one next" no longer rescan everything). Nothing looks different.
- Photos: People no longer copies its whole remembered list of visible pictures each time a few new ones are added, so the cost stays flat as the library grows (card 341).
- Tests only: more guards of the Photos visibility memory, best-copy pick, shared access and Look-alikes are pinned by tests (card 341). No visible change.
- Behind the scenes only: two test helpers that did nothing were replaced by the shared one (card 342).
- Docs: the "n of N" row and the up / down arrows in the Find pane are now the same shared part as Sheets' find bar, and both are greyed (and do nothing) when nothing matches. In dark mode the chosen match in the list on the left is easier to read (card 353, slice 3 of 3).
- Share window: the Link access card folds under 560 px, wraps when narrow, and a read-only window has no Save (card 355 S4c).
- Share window (card 294): text in the design face (Roboto) at standard sizes and spacing, and one shared tick box, in every app, whatever fonts and style the app installs. Docs and Slides no longer show it in Inter with their own checkboxes.
- Drive and Photos: "Shared with me" is now a heading in the side menu with the folders shared with you under it (card 316, step 1). Everyone's files (owner only) no longer repeats your own files.
- Sheets: a sheet with very many formatting-only cells (cells with a format but nothing in them) opens faster: the reader takes a shortcut for them, and every cell, every save and every feature stays exactly as before.
- Test tooling: in test mode the test hook now lists every clickable control by its visible label (from the accessibility tree), so browser checks can click any button or link without it registering a test name. Registered names still win; a label several controls share is refused and listed with every spot.
- Version history: one shared client in the design crate (card 163, slice 1); Sheets uses it. Where the server reply lacks the can_restore flag nobody may restore (was: editors).
- Docs version history now runs on the shared version-history client (card 163, slice 2): the same reading of the server's list, rows, dates, requests, restore, name and Undo rules as Sheets. Small differences Docs people may notice: a reply without the permission flag now counts as view-only; a version with no author reads "Someone"; "Load more" asks for the next older page instead of reloading up to 500 versions.
- Slides version history runs on the shared version client (card 163 slice 3): the same list, names, restore and Undo as Docs and Sheets.
- Drive's Details > Versions now runs on the shared version-history client (card 163, slice 4), like Sheets and Docs. Named versions now show as named. Replies without the restore flag count as viewer, the missing author reads "Someone", and Load more asks for the server's own page size.

### Removed
- Deleted the unused "same file moved outside Starbase" matcher (`store/identity.rs`, nothing called it) and its tests.

### Fixed
- Long new, uploaded and renamed file names keep their ending (.docx, .xlsx and so on) instead of losing it when the name is cut.
- Photos Look-alikes: photos taken a moment apart (burst frames) are no longer called "Saved again"; they show as "Taken a moment apart" and are never ticked for the Bin (card 320).
- Sheets: a row no longer grows to two lines when its text fits on one. The row height was worked out from a width table that counted capital letters about 12% too wide, so a column up to 20 px wider than the text still doubled the row. It now uses the real widths of the font the grid draws.
- Back and Forward between apps now show the app the address names (card 295): each app switch adds one browser history entry (it used to add two from Drive, so Back showed the old address over the new app's page and a second Back did nothing).
- Settings (card 142): the one-time "Which settings do you want to use?" question now waits until you are on the Drive home with no other window open, so it never covers or blocks another feature's buttons (such as Allow on the "web pictures are blocked" bar in a spreadsheet).
- Sheets: the "1'234.56" number style no longer crashes Sheets when you type a number with a decimal point.
- Tests: the Photos "Scan now" test no longer waits on the file watcher, which the CI runner can run out of when the whole test suite runs; it asks for a rescan and waits for it (card 185).
- Refreshing or closing the tab of a new Doc, Sheet or Presentation before typing in it no longer deletes the file; a new file stays in Drive until you bin it.
- Photos: clearing the selection (Escape, a click on the background, any other clear) cancels a Select all that is still waiting in the typing pause and drops its late reply (card 312 P3.4 follow-up).
- Drive: while a folder is being moved, someone shared only a folder inside it now reads "Something is being moved. Try again when it has finished." instead of the moving folder's name (card 318).
- Photos Look-alikes: the page's tick boxes and the server's Keep check now share one rule for which copies may be binned, so a photo taken a moment apart that must stay can no longer be ticked.
- Look-alikes: the old Keep request is gone, so the header's counts and what Keep bins come from one place (card 319, last clean-up). A page left open from before the update says to reload instead of binning anything.
- Drive: a right-click menu opened low in the window now shows all its rows (Cut, Paste into folder), so Cut then Paste into folder moves the file.
- Photos and Drive: after a folder was clicked in the side menu, Left and Right in the photo viewer did nothing (the menu kept the keys). A click anywhere else now gives them back, so the arrows move between photos again (card 327).
- Photos: in a narrow window the Menu drawer now closes when you pick People, Albums, All photos, a folder or Storage.
- After a big move (or any many-file job) ends, everyone's file list shows the new place at once, instead of the old one for a few seconds (card 177).
- People: the "Finding faces" numbers now count only the pictures the signed-in account can see, so another account's library size no longer shows (card 245).
- Photos > People: the warning button "N to check" now always shows something: it opens Faces, least sure first, scrolls to the top and rings the faces to check for 1.5 seconds.
- Photos, People: an open People page now keeps up with the server without a reload. The page asks for the list again a few more times after a face scan says it is done (the server can still add a group seconds later), and the "off" page now asks again every few seconds, so people show up when face recognition is turned on elsewhere.
- Drive previews in dark mode: pictures inside documents and slides are never recoloured (colour, black-and-white or grey). StarDocs now sends a dark copy of its page preview (dark paper, light text, pictures untouched) and Drive shows that one in dark mode; slides show their own look; only spreadsheet and board previews (cells and text) are recoloured (card 258).
- Drive preview after a quick edit (card 266): StarDocs and Slides now send a preview picture still waiting for its 30 s when the page is left (tab closed or hidden, back to Drive), and the server keeps showing a document's old picture until the new one arrives instead of the generic icon.
- Pictures keep their People names, faces and confirmations when they are moved, including a move that the server finishes after a restart: a move redone after a crash no longer drops the Drive ids that had already followed the files (links, shares and People kept).
- Photos > People: the yellow "!" mark on a face now sits on top of the round picture instead of half behind it (card 279).
- Card 280: People: after confirming the faces to check (selected ones or "Confirm all"), the "N to check" count drops at once and the to-check view ends when none are left. Opening a "to check" view whose faces were already confirmed elsewhere now ends the view with 0 instead of hanging, and the faces grid stops asking after a few restarts when the faces keep changing (Try again is offered).
- Clicking away from the document title box (into the page) now saves the new name, in Docs, Sheets and Slides.
- Drive list view: a selected row now has the dark selection colour in the dark look, so its text stays readable (card 285).
- In Drive, pressing Esc while typing a folder's name now cancels the rename (it used to leave the name box open and stuck).
- In Photos, pressing Space while a video is open now plays or pauses the video instead of showing the slideshow bar. Photos still start the slideshow.
- Photos: a folder another account shared with you (view only) now shows its pictures even when its owner never turned Photos on for that folder.
- Shared drives: when you are demoted from Editor to Viewer while a sheet is open, it now says why it is view only ("View only: you are a Viewer in <drive>"), and the reason goes again when you are promoted.
- Look-alikes: the details line under a group no longer says "Same date, place and camera on every copy" when some copy has no date, place or camera. It now reads every copy of the group, ticked or not, and says what is missing (for example "Date and camera: on 2 of 3 copies only.").
- Sheets: the "Allow" button in the "External content is blocked" bar is now a clear button at the right edge of the bar and stays visible and clickable in a narrow window.
- Sheets: the "Allow" button in the bar about linked files (IMPORTRANGE) is now a clear button at the right edge of the bar; a long file list is shortened instead of pushing it out of view, so it can be clicked.
- Docs and Slides: your profile picture shows at the top right instead of a green letter (fix).
- Slides: when a save failed and a newer save then went through, the older failed save could be sent again 15 seconds later and overwrite the newer content. The older one is now dropped as soon as a newer save is sent (card 329).
- Sheets: opening a file no longer says "Saving…" while it is being read (it says "Opening…"), and a file with IMPORTRANGE cells recalculates only those cells and what reads them after opening, instead of a second full recalculation.
- Video copies: asking for a copy's progress right as it finished could briefly answer "none"; the job list is now checked first (card 233).
- Server tests: copy places (two copies at once) are now counted per library, so tests running side by side no longer hang each other; the server itself has one library, so its limit is unchanged (card 233).
- Server tests: the put-back-across-disks test no longer fails when the machine is busy. Its copy never waited for the store lock; each file is synced to disk, so under load it simply copied slowly. The test now fails only if the copy stops making progress, and holds the lock just for the first 30 files so other tests are not kept waiting (card 233).
- A change made in Notes while a save is on its way is no longer marked saved by that save: it is sent next, so nothing typed is lost.
- Photos: the folder tree's numbers no longer count a RAW file twice when it sits stacked under its JPEG (card 312).
- Refreshing the page now keeps you in the app you were in (card 295): every app (Drive, Photos, Sheets, Docs, Slides, Kanban, Notes) writes its own address when you switch to it, Back returns to the app before, and a refresh or bookmark opens that app straight away without a Drive frame first (Photos starts on its dark background). Old links (?app=, ?board=, ?notes=, ?dir=, album links) still work.
- Photos, Look-alikes: "Keep all" and "Not duplicates" choices are no longer deleted while pictures are being read again (after a restore or remount) or while the look-alike sketches are being remade (after an index rebuild). Opening the Look-alikes page never deletes a choice; choices for pictures that were really deleted are still cleared by the scan once every picture has been read.
- Photos: when Look-alikes or Duplicates can't read their database they now say "Couldn't load ... Try again." (HTTP 503) instead of showing an empty list; the Info panel no longer lists faces from pictures People hides.
- Kanban: every server answer is handled (a later answer no longer overwrites an unread one), and failures say what happened: offline, signed out, server error, or someone else's change. "Offline" ends as soon as the server answers.
- Photos no longer crash the server on a picture with deeply nested XMP (it is read as no XMP, nothing else about the photo changes), and the activity log is saved through the safe temp-file-and-rename path, so a crash can't leave a cut log.
- Docs and Sheets: after you click the up or down arrow in Find, the keyboard stays in the search box, so Enter and Shift+Enter keep stepping through the matches instead of replacing the selected text in the document (card 353).
- Server: a damaged person's settings file that is set aside now always moves the permission count, so kept views drop any mount/library keys it held.
- Sheets in the dark look: the side panels (conditional formatting, data validation, charts, pivot tables, alternating colours), comments, find and replace, keyboard shortcuts, the link card, the file browser, and the import and external-content bars now use dark-look colours, so their text is readable instead of dark grey on a dark panel.
- Sheets: the "Add more rows" line below the last row and the filter menu are readable in dark mode.
- Typing a formula in the formula bar now shows it in the cell too, and the argument hint and result preview no longer cover the cell or the bar.
- Sheets: when a file with a very long name is changed outside Starbase, the last seconds of edits are now kept in a copy (the name is shortened to fit) instead of being lost.
- Sheets: if the safety copy of your unsaved edits can't be written (read-only folder, full disk), the edits stay open and a message says so; no empty copy is left behind (card 315).
- Drive: an upload another open tab is still sending no longer shows as "waiting to resume" in this tab (so Cancel cannot restart it); it shows once that tab has been quiet for two minutes.

### Security
- Sharing: a file's public-link address, expiry, password state and View-only setting are sent only to its owner; people it is shared with (including Can change) only learn whether the link is on.
- Someone without access to a folder can no longer tell that it exists: sharing, starring or colouring another person's private folder, or opening it in Photos by its id, now gives the same "This doesn't exist or isn't shared with you." answer as a folder that was never made (card 356).
- Adding sheets to a spreadsheet, and saving a document's preview picture, now check who you are before what kind of file it is: someone without access gets the same "no such file" as for a file that does not exist, and a viewer is told they can only view it (card 356).
- Public links: the file is opened under the store lock (nothing is looked up by path afterwards), downloads stream in small pieces instead of being read whole into memory, and the signed-out slide viewer says "too big" (413) for files over 50 MB instead of "no preview".
- Drive: a folder or file someone shares with you no longer tells your browser the names of their folders above it; it arrives under its own name only.
- Review fixes (server): answers are rewritten only in path fields (folder, folders, path, dir, parent, from, to, into, target, roots, ... ) and folder-keyed maps, plus the server's own error text; people's own text (names, comments, search snippets) is never changed, and text answers (file previews) are sent as they are. The stand-in check fails closed: an unreadable request or a failed lookup gets an error, never an unhidden answer. A file's activity names a folder it was moved to that the viewer can't see as "a folder you can't see".

## [0.3.0] - 2026-12-04

### Added
- Photos: a new `GET api/photos/background` says, per person, what face finding / AI tags still have left and about how long it will take (card 194, server half; the Photos home line and the time on People follow).
- Photos server (card 199, part 1 of 3): Photos now quietly finds look-alike pictures in the background: smaller copies, copies saved again at another quality or format, turned or mirrored copies and copies with mild colour changes. Each suspect pair is checked closely once; shots from a burst, a moved subject, another photo of the same place and plain pictures (sky, a blank page) are not counted as copies. Nothing shows on screen yet: the Duplicates tab for look-alikes comes in the next part.
- Photos > Duplicates now has two tabs: Exact copies (as before) and Look-alikes, which finds smaller, re-saved and turned copies of a picture and groups them around a best copy. Copies are ticked for the Bin (edited copies too, labelled); pictures in an album, starred, labelled, edited in Starbase or in a folder shared with you are never ticked. "Keep best, bin N", "Make best copy", "Not duplicates" with Undo and "Show again".
- Look-alikes cards: tapping a picture opens the viewer; size and reason sit under every picture (two tight lines), the tick and "Make best copy" on the same rows across a card; large groups wrap onto a new row; a clicked tab no longer keeps a focus box.
- Photos: the Look-alikes search now also finds cropped copies and copies with strong colour changes (black and white, heavy filters) while AI tags are on. Pairs it finds are labelled "Cropped (about N% cut)" or "Colours changed". With AI tags off nothing changes. (card #199 part 3)
- Photos > People, "Who else is this person?": tick several people and not-named groups and merge them in one go (up to 50); one Undo puts them all back. Ticking named people asks first which names will go (card 210).
- Photos People picker: keyboard. Tab / Shift+Tab move between tiles (a light focus ring), Space ticks, Enter merges, Escape steps back from the confirm and then closes.
- Settings > Backups > Extra folders: choose per extra folder (a bind mount from mounts.json) whether Starbase's own backup includes it. Network shares (cifs/smb3/nfs) are left out by default, other folders included; each backup records which folders it covered. (card 119)
- Settings > Folders: a person who is not the owner now sees "Need a folder that isn't listed? Ask the owner of this server."
- Settings > Appearance: Colour scheme with three choices, Match system (the default), Light or Dark. Match system follows the computer's light or dark setting and changes with it while the page is open; Light and Dark win over the computer. Photos stays dark. The choice is saved in this browser. A small "Right now" card says what you get.
- Sharing: co-editors can share (server rules, card 159 step A0): Anyone who can change a file, folder or album may now share it, up to their own access. Only the owner changes the owner, the public link (on/off, password, expiry, downloads) and "remove location when sharing"; viewers and commenters can't share. One rule set (`starbase_design::share_rule`) used by the apps and the server.
- Sharing saves are per person: only the people sent change; everyone else keeps their place. The old whole-list save still works, and owner-only settings sent back unchanged are accepted.
- A deleted account still on a share list no longer blocks the save: it is left out and named in the reply (`skipped`, `note`).
- Albums: "Can add photos" members may share up to "Can add photos"; album sharing also takes a per-person diff (`{"people": {...}}`).
- Photos People (server): merge several people and groups at once, undo your latest merge, and a "most alike" list for the merge picker. Every merge (including a "Same person?" yes) is recorded and runs all-or-nothing (card 182, step 1 of 7).
- Photos > People: a person's page has a filled "This is also…" button (also on a card's right-click menu). It opens a picker with every other person and not-named group as faces, most alike first, with a name search; Merge asks first ("Join 14 pictures of this not-named group into Sam? You can undo this.") and then shows "Merged 14 pictures into Sam · Undo". The page's ⋮ now reads Rename · Not Sam: remove faces · Hide Sam (Slideshow moves into ⋮ in a narrow window). (card 182 step 2)
- The "Merged … · Undo" bar now stays when you go back from the person's page to the People list, so the merge can still be undone there.
- The person's page shows the right number of pictures straight after a merge.
- Photos > People: typing a name lists people who already have it (Merge) and New person last; picking one asks "… already exists" (Merge / Keep separate); rename selects the old name. Shared typed-suggestion list in the design crate, also used by comment @mentions. (card 182 step 3)
- Photos People: new empty, off and loading pages; the off page opens Settings at Face recognition, and People updates when Settings closes (card 182).
- Photos: shared albums show a people badge on the cover with how many other people are in the album, and "shared with N people" under your own shared albums (card 111).
- A shared folder tree for Drive and Photos (sections, access words, Find a folder, keyboard keys, This folder / Include subfolders switch, folded path). Not shown yet: Drive and Photos switch to it next.
- Photos: Share on the selection bar. One photo opens the Share dialog for its file (a link, or named people); several photos become a new album and open its Share dialog.
- One shared Version history panel for Sheets, Docs, Slides and Drive (not switched on in the apps yet): a timeline with marks for the current, named and "Before restore" versions, grouped earlier saves, a "Named versions" filter, a menu on every row, a read-only strip with "Show changes", and a "Restored … Undo" message. People who can only view see the list but cannot restore.
- Version history loads in pages for files with very many versions, and tells the app whether the person may restore.
- Version history: each new version of a spreadsheet, document or presentation carries a short note of what changed, such as "Edited 14 cells, added tab Summary", "Changed 3 paragraphs" or "Changed 1 slide". Older versions show no note.
- Sheets: after restoring a version, a "Restored … Undo" message lets you put the file back as it was.
- Groundwork for nicer card notes (card 171): Kanban card notes can now be read as a formatted document (headings, bold, italic, lists, tick lists, links) and written back exactly as they were, so opening a card never changes its note. Nothing visible changes yet; the new note editor builds on this.
- Photos: once a night (just before Starbase's backup, or when idle and the last copy is over 26 h old) the server makes a checked copy of the photo index; a damaged index is now repaired from it in seconds, keeping People's names, enabled folders and removed tags, and Photos shows "Repaired from the copy made 5 hours ago" (how old the copy is) (card 196).
- Drive preview and Photos viewer: a video the browser can't play is now prepared on the server ("Preparing a playable copy… N%") and then played; a copy that is ready plays straight away next time. A video over 3 hours or 4 GB says so and offers Download.
- Docs and Sheets: View > Full screen now fills the screen (Esc leaves). Slides' slideshow uses the same shared helper.
- A shared overflow toolbar widget in the design crate (not used by any app yet): items or groups left to right, the rest in a "..." menu.
- A real-input test for the working space of Sheets, Docs and Slides: control rows, "..." menu, compact mode that survives a reload, full screen with the menu and F11 (card 52).
- Drive: "Copy to…" next to "Move to…" in the right-click menu, using the shared folder picker.
- Drive: a queue for the music bar. The bar's queue button opens a side panel that shows what plays next; click a song to jump to it, right-click one to remove it, or clear the queue. Right-click a sound file (or a folder with sound files in it) for Play, Play next, Add to queue and Play folder. These menu rows only appear for sound files.
- Photos: search by description (card 144). An owner-only switch in Settings > Photos > AI tags, off by default: when on, the server downloads SigLIP 2's text model (1.1 GB) and search offers "Photos of “…”" for any phrase, matched against the fingerprints AI tags already stored. Runs on the server only; the model is unloaded after 5 minutes idle.
- Drive lists the extra folders granted to you on the left, under "EXTRA FOLDERS".
- Settings > Folders (owner): Server folders now show one row per folder with the faces of who has it and a Share… button that opens a people picker (tick, Can change / Can view, search for more than 8 people). A missing folder can be removed from everyone at once, with Undo. The section jump bar is always shown under the tabs. (card 118)
- Kanban: typing a card number (120 or #120) in the search box finds that card.
- Drive: double-clicking a sound file plays it in a slim black music bar at the bottom (play/pause, next, previous, seek, volume, close). The music keeps playing while you browse; the bar appears only when you play a sound and goes when you close it.
- Drive: the server can now read the title, artist, album, track number, length and cover picture of sound files (the music player will use them).
- Photos: the editor's Crop tab now has a straighten ruler with Rotate left and Flip under the picture, the ratios as a list with a tick, a Wide / Tall switch, and Reset crop (it puts back the whole picture and nothing else). R rotates, H flips, and the arrow keys nudge the crop box (Shift for a bigger step). With the ruler focused, Left / Right step the angle by one degree.
- Photos editor: press and hold on the picture to see the original (Adjust and Filters tabs), and a "Keyboard shortcuts" list that opens with ? or from the panel's ⋯ menu.
- Photos editor: Whites, Blacks, Clarity and Dehaze sliders in the Light group, a live histogram at the top of it, and an Auto fix that now sets brightness, contrast, whites and blacks. Saved in the sidecar like the other sliders; older edits open unchanged.
- Photos: the library shows month and day headings ("Today", "Yesterday", "Sat 28 Nov", "No date" last), a tick circle on each day heading that selects the whole day, and a year/month slider on the right that jumps on click or drag (card 127 step 2).
- Photos: a folder filter in the library's title row ("All folders" or the folder shown) narrows the library to one folder; the date headings work inside it too.
- Photos: a "Favourites" entry in the left list (under Photos) shows every picture you starred, in the normal grid. Favourites is also the first, fixed card on the Albums page (count and newest favourite as the cover), and every picture in the grid gets a star on hover to favourite it.
- Photos search understands dates ("2023", "October", "Oct 2025"): typing shows suggestions grouped as People, Places, Dates, Albums and Things (AI tags), and a picked suggestion becomes a filter chip.
- Search results come from the whole library, with a chip row to narrow them: Photos or Videos, a year, a place, a person or an album.
- Settings > Photos: "Delete all face data…" and "Delete all AI tags…", each behind an "Are you sure?" dialog. Deletes your own library's data (the server's owner can delete it for everyone, which also turns the feature off). Your photos and the tags you typed yourself are never touched.
- One shared right-hand side panel for all apps (card #54, step 1): title and close button, 360 px wide, drag its edge to resize (280 px to half the window), remembers its width and whether it was open. On a wide window it pushes the content aside; on a narrow one it lies over it with a soft shadow. Photos Info is the first panel to use it.
- Card 159 step A: one shared Share window (design crate `ui::share_dialog`): search with ticks kept across searches, "Selected (N)", role menu per person (up to your own role), General access, Copy link, "Adding · Changing · Removing" summary, "Discard changes?" on Cancel/Escape with changes, message bar with Undo. Done sends only what changed. Docs now uses it (its own copy deleted); Docs/Sheets/Slides Share greying goes through `share_rule`.
- House style step 1 (card 139): new colour, shadow and motion tokens in the design crate with a
  contrast test; new house pieces (settings section, divider, list card and rows, row icon buttons,
  confirm in the row, danger / text / add buttons, checkbox, radio row, field errors, snackbar) and
  a hidden component gallery (`?gallery&test`) in light and dark.
- The design blocks check also counts hand-made colours, corners, shadows, loading text and "OK" buttons.
- A check that every AI model download address in Photos still answers (runs on changes and weekly), so a missing release file is caught before it breaks search.
- Optional two-step sign-in with an authenticator app (6-digit codes) and ten one-time backup codes: turn it on or off under the account menu, "Two-step sign-in". The owner can turn it off for someone who lost their phone (People).
- A word check in CI (`testing/design_words.py`) fails on words the design guide forbids in screen text: Trash, Recycle bin, Permanently delete, Preferences, Revisions, and "Delete" as a file action.

### Changed
- Photos: the count under the title always matches the pictures shown (search, after a move to the Bin); Photos' Bin note says "Moved to the Bin" / "N pictures moved to the Bin" with Undo; the My files / Everyone's files switch hides while a search is on; the search box lines up with the content panel's left edge (card 181 A1).
- Photos search (card 181 F5): a clear (x) button in the search box (shared house part, Drive too), search results under day headings like the library, and the count line level with Slideshow.
- Photos > Places: the List / Map switch is now the same switch used elsewhere in Starbase, at the right end of the "Places" title row in both List and Map, instead of a separate box inside the map.
- Photos (card 181 E, mockup F7): bigger pictures in the library, rows about 180 px tall at 1280 (about 3 to 4 across) and at 960 (about 2 to 3 across), like Google Photos; the phone size is unchanged.
- One colour per person in every app: avatars, live cursors, comment avatars and version-history dots all use one shared palette, so the same person has the same colour in Drive, Sheets, Docs, Slides and Photos. Orange and pink were darkened so the white initial is always readable (4.5:1) in light and dark.
- Drive: every picture opens in the Photos viewer, from any path (another folder, search, a link); the older Drive picture preview (zoom bar, picture decoding) is deleted (card 126 step B).
- Drive: AVIF pictures now open in the Photos viewer like every other picture, instead of the older Drive picture preview (card 126).
- Card 130: ONE shared Settings window (same size and place in Drive and Sheets; Sheets adds a "This spreadsheet" tab after the account tabs; Cancel/Save at the bottom; nothing changes until Save, Cancel puts an Appearance pick back). Music bar follows the app's look (light or dark in Drive, dark in Photos) with a cover square, title centred.
- Card 143: new blank documents and presentations start in Roboto, the same font as new spreadsheets (one shared
  default, `starbase_design::DEFAULT_FONT`). Existing files and templates keep their fonts. Roboto's files now live
  once in the design crate (`starsheets/crates/design/roboto`, licence beside them); Docs and Slides carry Regular and
  Bold and fetch the italics after start.
- Server: the Drive and Photos no longer walk every folder of the library for each request; file ids are kept in memory, and files changed by hand on the network share are picked up within about 3 minutes (sooner when the Drive list is opened). Thumbnails reuse one permission check per person (card 187).
- Photos (server, card 188): the whole-library list is kept per person and built in one read of the picture database; `all=1&since=<gen>` now answers with only the pictures added, changed or removed since, and `counts=1` gives per-folder counts for the tree. Old clients get the same full list as before. One timing line per list request in the server log.
- Big libraries: Photos keeps its date order and picture layout until the list or window changes, and Drive draws only the rows and cards on screen (card 191).
- Photos remembers each video's length and shoot date in its photo index (read once from the file), so a server restart no longer re-reads every video on the NAS, and the whole library (All photos) now shows video lengths like a folder does (card 192).
- Drive: the search box now sits in the same place as in Photos, same size and style, starting at the file list's left edge: Drive and Photos draw one shared top bar (card 200).
- Photos: the All photos title is now the same page title as People, Places and Duplicates (same size and place), drawn by one shared title row (card 201).
- Server: big JSON and text replies (the full Photos list, the Drive list) are now sent gzip/brotli-compressed when the browser accepts it, so a big library loads quickly on a slow connection even without a compressing proxy. Pictures, videos, downloads, zips and byte ranges are never compressed. (card 202)
- Bench: the month-folder Drive measure (B5) counted 0 items: it asked the extra-folder listing for an ordinary folder. It now counts the month folder's files in the whole-tree list, and records the Drive list's raw and wire size.
- Photos look-alikes: a crop that is also black and white now joins its original (card 204). When one picture has no colour, the crop search fits the black-and-white mix (average, lightness, one channel, ...) and searches once more; the copy is labelled "Cropped (about N% cut), black and white".
- Photos: the look-alike search now works in small steps (at most 256 new pictures or 20 000 suspect pairs per step, each step saved in one go) and compares with the photo index let go, so the photo list keeps answering right after a big import (card 206). The AI look-alike batch is saved in one transaction too.
- Photos: identical copies of a picture are folded into one before the look-alike search (each copy gets one link to its set's representative), so thousands of copies make thousands of pairs instead of millions, and a whole set of identical copies shows as one Look-alikes group with the best copy on top (card 207).
- Photos > People: face pictures (the "Same person?" cards, people and unnamed groups) are cut off the server's store lock, so they load side by side instead of one at a time behind every other request (card 208).
- People: a 'Same person?' card keeps the face it showed when the list re-reads during face finding, until the new face has loaded (no more empty grey circles) (card 208).
- Kanban: the logo, search box and your picture sit exactly where Drive and Photos have them: all three draw one shared top bar (card 213). Drive no longer shows a "Photos" mode button beside your picture; open Photos from the app switcher behind the logo (card 214).
- One account menu behind your picture in every app (card 215): "Your profile" (picture, name, colour in one window), one "Sign-in and security…" line opening one window with Password, Two-step sign-in and Your devices, then Settings, People (owner) and Sign out, each with its own icon. Rows start 12 px in from the menu edge.
- Card 219: the Docs, Slides and Sheets editors' top bar now uses the same spacing as Drive (16 px either side, nothing above), so the logo and the account picture sit exactly where Drive puts them (before: logo 4 px left and 2 px lower, picture 2 px lower). The spacing is one shared value (`header::SIDE`), pinned by a unit test; real-input check: testing/card219-editor-topbar-input.py.
- People: "Same person?" questions come biggest group first (closest match on ties), See all reaches every one, cards show up to three faces of the group and a Skip button; the person menu says "Remove wrong faces".
- One shared slider for every app (card 97 prep): the photo editor's Adjust sliders, the music bar's volume and position, and the profile-picture zoom now use the same slider part. Same behaviour everywhere: click then arrow keys to nudge (Shift = ten steps); the editor's sliders still reset on double-click.
- Drive music bar: every queue row has a small x ("Remove from queue") to take it out; removing the song playing plays the next one. Right-click still works.
- The old Dark appearance switch is replaced by the Colour scheme choice; anyone who had it on now has Dark.
- The sign-in page follows the computer's light or dark setting.
- The colour scheme choice is saved to your account (every browser you sign in to looks the same); this browser keeps a copy. Docs and Slides read it from your account when they open too. Compact mode stays saved per browser.
- Dialogs dim the page behind them with the house scrim; section titles are really bold; the Right now card has a 1px edge.
- Docs: the small "1 2 Auto" box at the bottom right is gone (View > Pages side by side does the same job). "Editing" is now a proper dropdown button: outlined, normal text colour, with its icon and a small arrow; viewers still see it greyed with the reason on hover.
- Slides: the selected slide in the strip has a blue outline (the house accent, not orange); speaker notes text is 14 px.
- Design crate: new shared `dropdown_button` part (Docs Editing is its first user).
- Card 130: one app switcher everywhere. In every app the app's own logo (top left) opens the same panel: 3x3 grid, all 7 apps with their names (13 px bold), the current app tinted. Drive's own grid, its two quick logos (Drive, Photos) and the four-squares button are gone; Drive, Photos, Kanban and Notes use the shared switcher from the design crate.
- Drive: the left column is now the shared side menu (card 170 step 5): My files first, then added folders, folders shared with you ("From Sam · Can view"), and for the owner a small gap and Everyone's files ("All accounts"); a line, then Recent, Starred, Shared with me, Sharing, Bin, and Storage ("412 GB used of 2 TB") at the bottom. Opening a folder anywhere opens the tree down to it and highlights it; a page such as Recent or Bin is highlighted instead of any folder. The old "Your folders"/"Server folders" headings are gone.
- Fix after the first check: Storage always stays in sight under a long folder list; folders shared with you say "From Bob · Can view" or "· Can edit" and show no "0"; a folder shared with you as Can view says so under its name and turns Share off with the reason.
- Folder tree (Drive and Photos): My files is open at the My files root and whenever one of your own folders is open, so your folders are listed first with shared folders after them. A folder opened from elsewhere scrolls the tree only when its row is out of sight, just far enough to show the whole row; otherwise the tree stays at the top.
- Photos folder header: "Slideshow" button beside Share (left the ⋮ menu); count line says "N pictures · no subfolders" / "N items · no subfolders" in Photos and Drive; the People count shows from the start like Albums (card 170).
- Card 170 step 6: Photos draws its left column through the shared side menu (My files first, added folders, a line, All photos ... Locked, Storage). The "Starbase Drive" row and its separate My files page are gone; Duplicates is a view row again.
- Server folders: the Bin lives on the share (card 173): Deleting something inside a server folder (a NAS share) now moves it into a hidden `.starbase-bin` folder at the top of that share: an instant rename on the share's own disk. Before, it was copied to the server's own disk while every other request waited, which for a big folder froze Starbase for minutes and could fill the server's disk.
- The Bin page lists these items together with the rest, exactly as before; Restore renames them back, and Empty Bin and the 30-day clean-up delete them from the share.
- The Bin record is now written before the move, so a crash never leaves an item in a Bin with no record. An item found in a Bin without a record counts its 30 days from when it was first seen, never from the file's own (possibly years-old) date.
- Moving to the Bin is never a copy any more: if something can't be renamed into its Bin, it is refused and left where it was.
- Putting back an item that was binned to the server's disk before this change still works: the copy now runs on its own, without holding up other requests, and the item appears when it is done.
- The hidden Bin on a share is not included in Starbase's backups (the NAS's own snapshots cover the share).
- Moving or copying a big folder between NAS server folders no longer stops everyone else: the copy runs in the background as a job (at most two at a time, the others wait), and the reply comes back at once. Moves on one disk are still instant.
- Copying a folder (or a file over 64 MB) is now such a job too; so is putting something back from the Bin across disks.
- While something is being moved, renaming, deleting, sharing or moving it again (or moving things into it) is refused with "'Big' is being moved. Try again when it has finished."; saves to files inside it are refused too.
- Photos People (card 182, step 7b): two faces from the same picture are never put in one group, never both put with one person, and never asked about as "Same person?"; a face from a picture someone is already confirmed in is not matched to or suggested as that person. On the NASA test set this removes the one wrong join today's grouping made (Armstrong grouped with the man beside him).
- Drive: the left bar shows the shared folder tree (Your folders, Server folders, Find a folder), and a "This folder | Include subfolders" switch with a count line sits under the title; a view-only folder greys New and says why.
- Photos: the folder list on the left is the shared folder tree (Your folders, Server folders, Find a folder). It lists only folders that hold pictures (or have pictures deeper down), with picture counts including subfolders.
- Photos: "Photos" in the left list is the Library (everything); above the grid the crumbs start "Library ›", with an always-visible This folder / Include subfolders switch and ONE short count line ("7 pictures") that follows the switch. Photos starts on Include subfolders and remembers your choice.
- Photos: the "Show" items left the ⋮ menu, and the folder drop-down beside the picture count is gone (the tree replaces both).
- Narrow windows (under 760 px): a "Menu" button opens a drawer with the pages, then the folders (shared `foldertree::drawer_ui`, Drive can reuse it).
- Photos: turning on AI tags no longer downloads a model straight away. Settings now asks you to choose a model first, showing each one's download size, memory and speed; picking one starts the download.
- Notes now uses the same top bar as Drive, Photos and Kanban: logo, the round "Search notes" pill, your picture. The notebook drop-down and the save icon are gone from the bar (a save problem shows with a "Try again" button at the top of the page).
- New side menu in Notes: "+ New" (note, checklist or notebook), Notes / Archive / Bin with counts, a "Notebooks" list (the open one outlined, "+" makes a new one), then Labels and Edit labels.
- A title row: the notebook's name and how many notes, with Colour and a list / grid switch at the right.
- In a narrow window the side menu folds into the Menu drawer and "+ New" moves into the title row.
- Docs: Version history uses the shared history panel (day headings, named and "Before restore" marks, ⋮ menu, "Restored … Undo" message). The Back arrow is gone; the panel's × or Esc closes it. People with view access now see the versions and can preview them, but only people who can change the file can restore or name them.
- Drive: Details › Versions now uses the same version list as the editors (marks, day headings, grouped saves, named versions, ⋮ menu). People who can only view a file now see its versions too; only people who can change it can restore or name one. Older versions load in pages ("Load older versions").
- Version history: people who can only view a file can now see its version list and preview earlier versions; only people who can edit it can name or restore versions.
- Version history: restoring an earlier version first keeps the file as it was in a "Before restore" version, so a restore can be undone.
- Sheets: File › Version history now uses the shared Version history panel (timeline, named versions, Before restore marks, "Load more" for long histories). The spreadsheet stays on the page while you pick a version.
- Sheets: people who can only view a spreadsheet can now see its history and preview older versions; only people who can change it can restore or name versions.
- Slides: File › Version history opens the shared side panel instead of a dialog; an older version shows read only, Restore keeps a "Before restore" version with Undo, and viewers can see (not restore) the history.
- Kanban card panel (card 171, step A): the "Archive card" / "Apply card" row is pinned to the bottom of the panel and never leaves the screen, at any window size. The description box now takes the room left (at least six lines) instead of a fixed 124 px; long text scrolls inside the box, and on a short window the fields above scroll instead. Escape in a text box now only leaves the box and no longer closes the card in the same moment.
- Kanban: a card now opens in a large centred window (80% wide, at most 1000 px, 85% high, board dimmed): notes fill the left part down to the bottom row, Label, Due date, Column and Checklist sit in a right column, "Archive card" bottom left and "Save" (was "Apply card") bottom right. Below 700 px the window fills the screen with the fields under the notes. Closing with unsaved edits asks "Save changes?". Built on the new shared big dialog in the design crate.
- Photos: videos already in the index (or in folders nobody has opened) now get their length and date filled in the background, at low priority; videos already read are not read again (card 192 follow-up).
- Docs: the document name and the menus now share one row, with the toolbar as the second row. Tools that do not fit go into a "..." button at the right end of the toolbar, whole groups at a time.
- Docs: "Hide the menus" (Ctrl+Shift+F) is remembered in this browser under the shared compact key; the old setting is carried over.
- Docs: F11 and View > Full screen make the page full screen; Esc leaves.
- Sheets: the spreadsheet name and the menus now share one row, with the toolbar as the second row (the formula bar stays below). Tools that do not fit go into a "..." button at the right end of the toolbar, one button at a time; on a narrow window the menus fold into one "Menu" button.
- Sheets: "Hide the menus" (Ctrl+Shift+F, the toolbar arrow, or View > Show the menus) is remembered in this browser.
- Sheets: F11 and View > Full screen make the page full screen; Esc leaves.
- Slides: the presentation name and the menus now share one row, with the toolbar as the second row. Tools that do not fit go into a "..." button at the right end of the toolbar, whole groups at a time; on a narrow window the menus fold into one "Menu" button.
- Slides: "Hide the menus" (Ctrl+Shift+F, or the arrow at the toolbar's right end, or View > Show the menus) is remembered in this browser.
- Slides: F11 and View > Full screen make the editor full screen; Esc leaves. The slideshow works as before.
- Sheets: Google-style two-line header (card 52, design A5): the name and a save chip (version history) over the menus, menus that do not fit go into More, Search menus box, Share and account always visible, labelled Show menus in compact mode, F10 to the menus.
- Settings > Folders: "Add folder" and "Edit" open one new folder picker pop-up (card #71): places as tabs, a clickable path at the top, a tall list with folder icons, click to select, double-click or ▸ to go inside, a "Will use: …" line, and the main button names the folder ("Use 2026"). Keys: arrows, Enter, Backspace, Ctrl+Enter, Esc, type to jump.
- Drive "Move to…", Settings "Where files are kept" and first-time setup use the shared folder picker (card #71); "in use" / "has Starbase files" are dim row notes. Picker breadcrumb links use the accent colour.
- Docs: comments open in the shared right-hand side panel (same width, header, close button and resize edge as Photos Info and the other panels); it pushes the page aside on a wide window and remembers its width. Empty state: the shared "No comments yet".
- Docs: Keyboard shortcuts, Emoji, Name version, Share and the version-history buttons now use the shared search/text fields, the shared buttons and the standard dialog footer (Cancel left of the main button, bottom right). Same choices, same behaviour; the shortcuts and emoji dialogs close with a "Close" button at the bottom instead of a corner button.
- Drive's empty folder, Recent, Starred, Shared, search and Bin pages now use the same empty page as Photos and Kanban, with an outlined "Upload files" button and a "New folder" link.
- "Delete forever" and "Empty bin" ask in the shared "Delete forever?" dialog (Cancel / red Delete forever) instead of "Sure? Click again".
- Drive's left list now shows exactly the folders listed under Settings > Folders > Drive folders: My files first, then each added folder under its own name. The "Extra folders" section that listed every mounted folder is gone; mounted folders are only offered in the Add folder picker.
- Settings has one Folders tab: Your folders, Server folders (with Joining and links) and Storage used. The Server and Storage tabs are gone. The tab scrolls with a sticky section strip, jump links and Back to top; a sticky Cancel / Use this folder bar; Undo sits on the dialog edge.
- Docs: a grammar finding's right-click heading shows what is wrong ("Wrong article") instead of "Possible typo", and its blue wave is drawn heavier so it is as easy to see as the red spelling one.
- Card 155: one account menu everywhere. Drive's account menu (your picture, "Hi, name!", Your name and colour, password, two-step sign-in, devices, Settings, People for the owner, Sign out) now lives in the shared design crate and is the same in Drive, Photos, Sheets, Notes, Kanban, Docs and Slides. In Docs and Slides its rows take you to Drive with that dialog open (or sign you out).
- Card 155: the File / Edit / View… menu bar is drawn by one shared piece, so Slides now uses the same font, size and spacing as Sheets and Docs.
- Sheets, Docs and Slides now share one app header: the app icon and switcher, the name, the save state, Share and your account picture with its menu sit in exactly the same place in all three.
- The header text now uses its own fixed font, so the document name is the same width in Docs, Sheets and Slides.
- Sheets Settings and the Notes note editor use the house checkbox (tick boxes match Drive and Settings in light and dark).
- Sheets: the #REF! hover texts of IMPORTRANGE are checked by a test, and a browser check covers a source edit reaching the destination within 3 seconds and the loop text (card 73, step 6).
- Card 130: new app icons. Notes is a yellow sticky note, Slides a coral screen on a stand with a chart, Kanban three columns of cards, Docs a page with a folded corner (Drive, Photos, Sheets redrawn to match). Logos at 24 px and below use a simplified drawing; tab icons, .ico favicons and touch icons are the simplified/rendered versions. Every editor now takes its logos from the one shared set in the design crate.
- Sheets: the server now keeps an in-memory list of which files import from which source (groundwork so IMPORTRANGE can follow changes in the source file; no visible change yet).
- Sheets: IMPORTRANGE now follows changes in the source file. When someone edits a spreadsheet that another open spreadsheet imports from, the importing file reads the changed range again within a few seconds (once per burst of typing, and only the imports whose range the edit touched).
- Sheets: IMPORTRANGE also follows a source file that is uploaded again, restored to an earlier version or moved to the Bin (it then shows "not found"), and an import whose allower loses access to the source shows "needs access" at once, not at the next open.
- Sheets: IMPORTRANGE changes travel along chains of imports (A into B into C), also through a file in the middle that nobody has open, up to 10 files deep. Two files importing each other's cells show "circular" instead of passing changes back and forth. A loop of imports is found from the files' formulas, so it shows "circular" every time, not only when a value happens to change on the way round.
- Kanban cards show their label, due date and checklist as small chips: the label in one of 12 colours picked from its name (the same name is always the same colour, in light and dark), the due date as "Wed 3 Dec", a blue "Today" or a red "Overdue · 28 Nov", and the checklist as "1/3". A due date that is not a real date is shown as typed with a grey "?".
- Sheets' calendar (the date picker on date cells) is now one shared calendar, ready for Kanban's due dates.
- Added a real-keys typing check (testing/fast-typing-input.py) that measures dropped letters in Sheets, Docs and the Drive search box at several typing speeds.
- The Kanban archive list now uses the shared list rows, quiet and red buttons, empty state and delete confirm dialog.
- Kanban: "Number cards" moved from the board into the board "..." menu as a ticked row; board and card buttons and text boxes now use the shared pieces.
- Docs: saving uses the one house save loop (card 174 step 2a). When the server can't be reached the status says "Offline" and a bar says "Offline: kept here, sent when you're back"; it tries again by itself after 2, 4, 8, 16, then every 30 seconds. The change is also kept in this browser, so after closing the tab the next visit asks "Unsent changes from Tuesday found · Discard / Send".
- Notes: Delete forever and Empty bin now ask first (Cancel keeps the notes). Empty wall, archive, bin and "no labels" use the shared empty page. The right-click menu starts with Open and ends with a red "Move to bin".
- Photos: the editor's tool panel is now the shared side panel (same header, close button and resizable edge as Photos Info). Its Crop, Adjust and Filters tabs have icons, and C, A and F switch between them.
- Photos editor, Adjust tab: the sliders are in two groups, Light and Colour. Each group folds away and shows its own Reset when something in it has changed. A slider's fill grows from the middle mark, so a slider at 0 looks empty. The arrow keys move the focused slider (Shift for ten steps). Auto fix and Red eye now look the same, and "Reset all edits" moved into the panel's ⋯ menu.
- Photos: the top bar holds only search, Upload (was "+ New") and the account picture; View options and Slideshow are in a ⋮ menu at the right of the picture grid; "Scan now" is "Scan for new photos now" in Settings > Photos; the Drive logo top left replaces "Return to Drive" (card 127, step 1).
- Photos: one shared empty page (icon, heading, one line, main and secondary button) for "Show this folder as photos?" (Show as files is now a button), Albums empty, People off and search "No matches". The piece lives in the design crate (`ui::empty_page`).
- Photos: Albums, People, Places, Moments and Duplicates share one page title row: the 22 px title at the content edge and the page's buttons (New album; Places' List, Fit all, −, +) at the right end (card 127, step 1).
- Photos: the Timeline page is folded into the library and gone from the left list (its old test-hook name opens Photos).
- Photos, open photo (card 127 step 3): the top bar reads Edit, Info, Favourite, Download, More; Move to bin moved into More (last, after a line); zoom moved out of More to round − / % / + buttons at the bottom right; Share opens the photo's own Share dialog (web app).
- Photos → Places: the map fills the page under the title; a List / Map switch sits at its top right, and round +, − and fit-all buttons stack in its bottom-right corner (replacing the four text buttons). Markers are rounded pictures with a white border, a grey square while they load and a count badge for a stack, and far out the map names only the biggest cities.
- Photos Albums page: album cards have 4:3 covers with rounded corners and a "4 pictures · shared" line; "New album" sits at the right of the title row; Favourites stays the first card.
- An opened album: title (click to rename) and count at the left; Share, Slideshow, Add photos and a ⋮ menu (Rename, Download all, Delete album) at the right. Deleting an album asks first.
- Settings > Photos: small-capitals section headings ("PHOTOS IN DRIVE", "AI"), the AI model choice as radio rows with the size, memory and time as grey help text, no loose "Off." line; the Settings dialog is centred and the same size on every tab.
- Photos editor: one title row (close, "Edit photo", undo/redo, Compare, the three-dot menu, Save copy, Save). The side panel no longer has its own close button or "Edit" heading; it starts with the Crop / Adjust / Filters tabs.
- Photos editor: "Save a copy" shows "Saved a copy as X" with an Open link that opens the new picture; the location box now reads "Leave out the location (where it was taken)" with a "Recommended when you share the copy." line (card 95, last step).
- Photos: the top bar's buttons (Return to Drive, View, Scan now, Slideshow) are all the same height with the same round corners (card 75).
- Photos People page: the title row is only the page title. The face recognition menu and the second "Scan now" are gone; face recognition is switched on, and its models downloaded, in Settings → Photos. When it is off, the page says so and has an outlined button that opens that setting (card 81).
- Photos viewer: the bar's buttons are all 40 px and 8 px apart; Edit is an outlined pill, Info lights up blue when open, and a new Share button opens the photo's Share dialog (icons only on a narrow window).
- Photos Info panel: facts first (date, place, people, camera, file, then tags, title and description, rights); clearer headings with their own icon each; "Caption" is now "Description"; the title hint no longer shows the year; the folder is a link that opens it in Photos.
- Photos editor, Crop tab: while straightening, the preview shows the whole picture turned, with the auto-crop box drawn over it (the tilted corners are dimmed), instead of the already-cropped result.
- "My Files" is now called "Starbase Drive" everywhere. Paths no longer show the internal "starbase-mounts" folder: an assigned folder reads by its own name (Media › Images).
- The folder picker's "Look in" list shows your assigned folders first, then Starbase Drive. Settings > Storage shows which data folder holds your files.
- Photos > People: when face recognition is off, the owner sees "Turn on face recognition" (opens Settings > Photos); anyone else reads "Ask the server owner to turn on face recognition." with no button.
- A person's page: round face, name (click to rename) and count on the left; Slideshow and a ⋮ menu (Merge with…, Hide, Not this person) on the right. "Not this person" lets you click the faces to take out.
- Photos: the Places, Moments and People page titles use the shared page title, one title per tab, named like the side-menu word.
- Drive file previews: the "Wrap lines" switch of a text preview moved from the content to a ticked row in a new "..." menu in the preview bar; the Open-with menu and the file-versions buttons use the shared menu rows and buttons.
- The README and the public install text now describe Starbase in its own words, without comparing it to another company's products.
- README: all seven apps with their logos, standout features per app and for the whole suite, and new screenshots.
- Drive and Photos: one shared side menu (card 170 step 4 of 7): My files, added folders, folders shared with you ("From Sam · Can view"), Everyone's files ("All accounts") after a small gap, then a line, the views and Storage. Unreachable folders say "Can't reach this folder". "Find a folder" shows above 8 folders.
- Drive and Photos: the folder root is now called "My files" everywhere (tree, breadcrumbs, folder picker, Settings, messages); "Starbase Drive" stays the product name.
- Settings > Folders follows the house style: a section per list with a help line, folders in a list card (name, grey path, pencil to change, ✕ to take off after an in-row "Are you sure?"), "+ Add folder" under each list, and a bottom-left snackbar with Undo.
- The Backups switch and the main button of empty pages (Photos "Turn on") use the house navy.
- Main buttons, other buttons and text buttons are navy instead of green in every app that uses the house pieces.
- Sheets small dialogs (custom number format, custom date and time, colour picker, date picker, link card, version history, account fields) now use the shared dialog buttons, quiet buttons, pick rows and text boxes: Cancel sits left of the main button everywhere.
- Share follows one rule in Sheets, Docs, Slides, Drive and Photos albums: people who can only view or
  comment see it greyed, with the note "Only people who can change this folder can share it" on hover and
  after a click or tap; editors and owners can share.
- Clicking or tapping a greyed menu row now keeps the menu open and shows why it is greyed
  (shared menu code, every app; before, the click closed the menu and the note with it).
- Drive, Photos, Notes and Sheets now show "done" messages (with Undo) on one shared message bar: same place, same colours in light and dark, the text wraps on a narrow window so Undo always stays on screen.
- Version history (Docs and Sheets) and Kanban card details open in the shared right-hand side panel: same header and close button, drag the edge to resize, width remembered (card #54).
- Slides: the Share, Version history and Insert image from Drive dialogs use the shared text box, list rows, buttons and footer (Cancel left of the main button), like the other apps.
- Sheets: the conditional formatting and data validation panels now sit in the shared side panel (resizable, same close button) and use the shared buttons, text boxes and text sizes.
- Sheets: the chart editor, named ranges and protected ranges panels now sit in the same side-panel frame as conditional formatting and data validation, with the shared text boxes and list rows. Find in sheet and Find and replace use the shared text boxes and icon buttons; the sheet tab menu uses the shared menu rows.
- Docs: every right-click menu (text, spelling, table, link, equation, picture) now uses the same menu rows as Sheets: icons, text size, spacing, dividers and shortcut hints (WordCraft fork change StarDocs 0021, `set_menu_look`). The shared row, submenu row and divider now live in the design crate and Sheets uses them too.
- Docs File menu: Move to bin (to the Bin, then Drive) and Settings (opens Drive's Settings), in Sheets' order. Both apps use one shared Move to bin call and one shared `?ss_account=` link (design crate `drive`). Details left out: no shared details window yet.
- Docs right-click menus now read like Sheets' cell menu: sentence case ("Paste special…", "Merge formatting", "Insert rows above") and an icon on every row, the same icon as Sheets for the same action (cut, copy, paste, delete, comment, link, merge cells, insert).
- Slides: Paste in the menus and the slide's right-click menu follows the Paste standard (own copy while the tab has the focus, else the clipboard, else a "Press Ctrl+V now" card).
- Drive Sharing: "Stop sharing" now asks in the shared "Stop sharing?" dialog (naming who loses access, Cancel + red "Stop sharing") instead of "Sure? Click again" on the row (card #101).
- Settings (card #84): every tab uses section titles and one row per setting, with the label and a grey hint on the left and an on/off switch or a button on the right (Appearance, Photos, Folders, Backups, Server). Check boxes in these tabs are now switches.
- Card 170 steps 1+2: "My files" first tree row in Drive and Photos; one shared count line (both numbers, chosen side first; one number with no subfolders; "counting subfolders…" while loading); view-only folders name the owner, say why Share is off and show a note; empty folders say "Empty"; Photos rows about 121 px at laptop width (140 px narrower), whole pictures. New house parts: status_chip, notice_strip.
- Photos and Drive: the folder tree now sits in the left list, under the pages and a divider line ("Find a folder", "Counts include subfolders", Your folders, Server folders, "More folders below" while some are hidden), instead of a second column inside the content.
- Photos and Drive: the content card's title block is shared: crumbs in link colour, a 20 px folder title, the access chip ("Only you", "Shared with 3", "Can view") and the count line, with the This folder | Include subfolders switch and Share on the right (on their own row under the chip in narrower windows; Share is an icon under 760 px).
- Narrow windows: Drive's "Menu" drawer is the shared one Photos uses (pages on top, folders below).
- Photos: Duplicates left the left list; it is in the ⋮ menu above the pictures.
- Prepared playable copies of videos are now kept in the server's local cache folder beside the Photos index (normally the volume at /cache), not inside the storage folder with people's files. Copies left in the old place are removed the next time a copy is made.
- Kanban: the archived-card buttons say "Delete forever" (was "Delete permanently"), like the Bin.
- Notes: the wall's screen tests now build and run natively, so ci-local and CI run them (they only compiled for the browser before).

### Fixed
- Photos: the library no longer draws a plain grey scroll bar next to the year strip; the year strip is the one scroll indicator and the pictures run up to it. The mouse wheel and the strip still scroll. Drive keeps its scroll bars. (card 181, mockup F7)
- Drive: when you can only view something, its menu greys out Rename, Move and Move to bin (also for a mixed selection) and says why; the server test confirms it refuses those for a viewer.
- Drive: the Share dialog no longer looks like it has a public link while public sharing is off: it says "Turn this on to get a public link" and labels the other link as one for people with access.
- A person no longer shows two colours: comments and version history use the account's colour (saved, else from the username), and renaming an account keeps its colour.
- Docs and Slides comments opened outside a shared link are signed with the signed-in account ("Name (username)") in its colour, not "WordCraft User".
- Photos: pasting a picture from the clipboard (Ctrl+V) into an open folder now works in Firefox too (the browser is made to hand the picture over), and the folder menu's Paste is never greyed: without a Starbase copy it reads the clipboard on https, else shows the usual "Press Ctrl+V now" card, whose Ctrl+V then pastes (card 108).
- Every app: Escape in a text box now only leaves the box (cancels the edit); it no longer also closes the panel, dialog or window around it. A second Escape closes it as before (card 167).
- Photos: switching AI tags on (with a model picked) now starts the model download straight away, with its progress shown, instead of waiting for the server's background work to get round to it.
- Photos > Duplicates > Look-alikes: the best copy's line under the picture says why it was chosen (for example "Biggest · has place and date") instead of repeating "Best copy" under the badge.
- Settings: one clear scroll bar (card 205). Each Settings tab scrolls in one scroll area (there was a scroll area inside another, drawn as two broken bar pieces), and the handle is a grey that stands out from the dialog in both the light and dark looks (3:1 or more).
- Photos: a ticked box now shows its tick in the dark look (Duplicates > Look-alikes "Bin this copy"); the resting widget fill and scroll handle are dark grey in the dark look instead of light grey.
- Photos: the date bar on the right copes with any span of years (card 209). Year numbers never sit closer than 20 px, the newest and oldest are always shown and round years win; every year with pictures gets its own slice; runs of empty years fold into one small break mark ("No pictures 2010-2012" on hover); months show as faint dots; the "you are here" marker is light and lines up with the pictures on screen; the month bubble also shows for a second after wheel scrolling; a slow (or Shift) drag moves 1/5 as fast to pick a single month. Places' strip uses the same bar. The bar is a shared design part (`date_rail`).
- Settings > Backups no longer shows a long technical error when the backup folder is empty (its old backups deleted). With backups off it says "Backups are off.", or, when backups are still there, lists them with "Existing backups can still be restored."; with backups on and an empty folder it says "There are no backups in <folder> yet." Errors from the backup tool stay in the server log, in plain words on screen.
- Backups cope when someone deletes backup files outside Starbase (card 212): plain messages for a missing, emptied or damaged backup folder; an emptied folder on the same disk starts a new set by itself; each nightly run notices deleted pieces, puts back what it can and marks damaged backups "can't be fully restored"; restore brings back the good files and names the rest (never crashes); every backup in Settings > Backups has a Delete button (asks first, says how much it frees, frees it at once); a README in the backup folder says not to delete by hand.
- Photos: pictures found just before their folder was taken out of the Photos folders no longer count as "waiting to be read" for ever; the status shows them as hidden, and they are read as soon as the folder is added back. A picture whose file can't be read now gets an error (tried again at the next start) instead of staying "not read yet" (card 221).
- Drive: My files is always your own space again. Since the folder-list upgrade, an account whose Drive list also had an added folder (such as a mounted "Other Files") showed that folder in place of My files, and the Kanban home lost the files in My files. Added folders stay as their own rows.
- Drive: a server folder that does not answer now shows "Can't reach this folder" with Try again (was "doesn't exist or was moved"); its header is just its name.
- Photos: grey placeholder tiles while pictures load, instead of a small Loading line.
- Drive and Photos: at 960 px wide the folder header keeps Share on its row (the count line is cut with "…" instead, full text on hover), as in the mockup.
- A move stopped half way (server restart, full disk, Cancel) never leaves half a folder or two copies: each finishing step is recorded first and a restart finishes or rolls back by that record. Not enough free space (other running jobs counted) is said before anything is copied.
- Files changed on the share during a move are copied again (up to three rounds); a folder that keeps changing is not moved.
- Drive: in a narrow window the folder path no longer slides under the Sort and view buttons; long folder names in the folder tree stay on one line with "…" and show in full on hover.
- Drive: a long folder name in the "…" path menu is one line cut with "...", full name on hover (all menus share this).
- Long folder names in the folder tree stay on one line, cut with "…"; the full name shows on hover and in the path above the pictures.
- Photos editor opened from Drive: it now always wears the same dark look as in Photos, whatever Drive's Light/Dark setting, so the slider names, Quick fixes buttons, histogram and scrollbar are readable; closing it puts Drive's own look back (card 178).
- Dark mode: the Drive text preview, Drive file pictures (Notes, Kanban, Docs, Slides) and the open menu name in the Sheets menu bar now use the dark colours; a file-name tooltip no longer stays after the pointer leaves.
- Drive's Details dialog (and other Drive dialogs) in dark mode: values were almost invisible; they now use the shared text colours that pass 4.5:1 in dark and light.
- Photos at narrow widths (640 px): an album's Share / Slideshow / Add photos buttons move to their own row instead of being pushed off the window.
- Drive: search stays quick on big accounts (card 184). Typing in the search box with tens of thousands of files no longer freezes the page: matches are sorted in one pass, at most 300 folders and 300 files are shown (a line says how many matched and to type more), and the search inside files waits until typing pauses. Results and folder sizes are now worked out once per change of the search, sort, filters or file list, instead of again for every item on every frame.
- Docs: clicking into the page, typing and scrolling with the mouse wheel work again. The comments side panel's layer had covered the whole page, even with the panel shut. Shared side panels now cover only their own strip, so the mouse wheel and hover work inside them too.
- Extra folders (a NAS share mounted for an account) no longer slow Starbase down: they are never walked with the rest of the Drive. Each one is read one folder at a time when opened, and search inside one looks only there (stops after 200 matches).
- A zip download of an extra folder, or a folder inside one, now holds its files; past 20,000 files and folders it says so plainly.
- Settings > Folders no longer stays on "Loading folders…" when it is opened the first time: it asks again if nothing was sent.
- Photos: opening Photos shows the whole Library straight away at every width (it showed an empty top folder until "Show all photos").
- Photos: in the Info panel, the map's pin scrolls away with the map instead of floating over the "Info" heading.
- Photos > Info > Tags: the "Suggested by AI" chips and the tag chips never wrap inside themselves near the panel edge; a chip that does not fit moves whole to the next line (card 225).
- The browser tab in Photos (and Drive, Kanban, Notes and an open sheet) now always shows the app's current icon: the icon address changes whenever the icon file changes, so a browser can no longer keep showing an old cached one.
- Places map: colours and the thumbnail corner now come from the design tokens, and the main CI formatting is fixed.
- Photos, People: naming a person and pressing Enter in the same moment as the last letter now saves the whole name (it used to drop the last letters).
- Photos: Add to album: typing an album name and pressing Enter quickly now picks that album (Enter used to read the list from before the last letters).
- The server test that checks IMPORTRANGE values are back after reopening a file no longer fails now and then (it counted a fixed number of messages and compared a tab copy that could be stale).
- A person a server folder was given to as Can view now sees the folders inside it, not only its files.
- The folder picker (Settings > Folders > Add a folder) no longer outgrows the window when there are many extra folders: the title, close button, Cancel and Add stay on screen and only the folder list shrinks.
- Extra folders in the picker are shown by their last name (Work, Study) in one "Place" drop-down instead of a wall of full-path buttons.
- Sheets: typing fast into a cell no longer drops letters, and an Enter or Tab typed with them commits and moves as expected.
- Kanban: two people editing the same card no longer lose each other's changes. An open card now takes in the other person's newer changes field by field (title, label, due date, checklist ticks, and the description line by line), so their tick, label or due date survives your Apply.
- Kanban: when both people changed the same card, the card is combined instead of getting a "(your copy)" twin. Only when both changed the very same line (or the same title, label or due date) differently are both versions kept, in a "[Clash]" note inside the card's description.
- Kanban: if someone else deletes a card you have open, a note says so; Apply card adds it back as a new card.
- Kanban: when two people save the same board at once, nobody's changes are lost any more. Edits to different cards are combined; if both changed the same card, both versions are kept (yours marked "(your copy)") and a short note says so.
- Kanban: typing in an open card no longer stops mid-word when someone else changes the board at that moment.
- Kanban: a card with a checklist item no longer pushes its Apply button off the right edge of the card panel, so the card can be added (the item field leaves room for Remove).
- Photos People "Same person?" (cards 197, 186): Yes or No removes the box at once and it stays gone (no more red "That question was already answered." on a second click; that answer now counts as done); a refused answer puts the box back with the reason; the boxes sit in one top-aligned row, all the same height; a face circle no longer stays blank while its sharp face picture is still being made.
- The "Same person?" boxes are now all the same width and never squeezed: as many as fit sit in one row and the rest wrap to the next row (a third box used to be cut off at the right edge with its words one letter per line). A suggestion without a name now reads "Same person?" instead of "Is this this person?".
- Photos > People: typing a name on a card no longer makes the card wider; the name box fills the card and the grid stays put while typing (card 198). Shared: design `text_field_at` (a house field placed exactly in a rect without moving the layout).
- Settings > Photos "Scan for new photos now" works whether or not Photos is open in that tab: Settings calls the server's scan route itself.
- Photos: the grid's hover label (name and date) no longer shows on top of the open photo.
- Photos viewer: the ⋮ menu has "Show in folder", which opens the photo's folder with the photo selected.
- Photos: Ctrl+Z (undo) of Move to bin or Restore now reloads the grid, so the count matches the server straight away.
- Photos photo view, Info panel: Title, Description and the other typed fields are now dark outlined boxes with readable text (they were white boxes with invisible text in the dark panel).
- Photos photo view, Info panel: clicking elsewhere in the panel after typing a field no longer opens the folder and closes the photo; text boxes no longer change size when focused.
- Photos now shows the pictures in every folder listed in Settings > Folders > Photos. A folder added to the list (for example one inside an assigned folder) used to stay empty, because Photos only looked in folders switched on separately.
- Photos and Drive now use a folder picked inside one of your assigned folders (for example Media › Images › Avatars); before, it was saved but silently ignored. A folder that can't be used now says "Can't use this folder" in Settings.
- Pictures in a Photos folder inside an assigned folder now show in Photos straight after a scan; before, they appeared only once someone had opened that folder in Drive.
- Two laptops: Settings that live on the server (Backups on/off and setup, your name and colour) now carry a version. Saving from a window that was left open before another device changed them is refused with "Changed on another device" and shows what is there now, instead of overwriting it; an open Backups tab or "Your name and colour" window re-reads when the page regains focus. (card 134)
- Settings dialog: long tabs (Backups, Server, Storage) scroll inside the dialog, so it fits an 800 px window; Settings also re-reads when the browser tab becomes visible again.
- Search by description: the missing text model file is back on the models release.
- Opening an .xlsx file that has no styles part (common from scripts and some exporters) no longer shows a "Heads up" message; it opens with the default look.

## [0.2.0] - 2026-11-30

Highlights of 0.2.0, a **server-only** release (the Docker image; the Linux desktop app is still
in progress and not part of it): **Starbase Photos**, a timeline of your pictures and videos with
albums, places on a map, events, a picture editor, camera RAW files, a Locked folder and private
face grouping (off unless you turn it on); **Starbase Slides** for `.pptx` presentations in the
browser; **Starbase Kanban** boards and **Starbase Notes**; **any file in Drive**, with previews,
thumbnails, search inside documents, public links and version history for every file; a
**Commenter** sharing role; `=IMPORTRANGE` in Sheets; spelling and grammar checks in Docs; and a
new app selector and logos across the suite.

### Added
- New app selector in the top bar of Drive, Photos, Kanban and Notes: Drive and Photos are always one click away, and a four-squares button opens the other apps (Sheets, Docs, Slides, Kanban, Notes) as icons. Sheets, Docs and Slides open a page listing every file of that type, newest first, with a button to make a new one.
- Your own picture (avatar): click your icon, then the pencil on the big icon, to choose a picture (PNG, JPEG, WebP, GIF or BMP, up to 10 MB), turn it, and move and zoom it under a round mask. Only a small square copy (256 px JPEG) is kept on the server; the file you chose is not kept, a new picture replaces the old one, and "Remove picture" goes back to your coloured letter. Shown in Drive and Sheets (top bar, account menu, people in the file, sharing and People lists) to signed-in people only.
- Design pieces: menu rows (shortcut column, greyed rows, red "Move to bin" row), dialog footer (Cancel left of the main button, main button can be greyed out), confirm dialog with a red action, quiet button.
- Each account can keep several Drive and Photos folders, with its own list (API only for now: `/api/library-paths`; the Settings screen comes next). A folder can be one you can already reach: your own files or a mount the admin assigned to you. Taking a folder out only hides it: files, the photo index, faces and names stay, so adding it back brings them back.
- Settings has a Folders tab with two separate lists, Drive folders and Photos folders. Each person adds folders (from their own files or folders the owner gave them), changes a folder, or removes one. Removing only takes the folder off the list: files stay, and Photos keeps the names given to faces.
- Photos settings: a new "AI" part holding face recognition and AI tags. AI tags can be turned on (off by default), the model chosen from a table that shows what each costs (Standard, the default: 372 MB, about 0.8 GB memory, about 22 minutes per 10,000 photos on a modern 4-core processor; Light: 95 MB, about 0.3 GB, about 17 minutes), the model downloaded with a progress bar, and tagging progress followed (card 31).
- Search every command: press Alt+/ in Sheets or Drive (Docs next) to open one box that lists every menu command with its keys, recent ones first. Type to narrow the list, Enter runs the highlighted one, Esc closes. Ctrl+/ shows the keyboard shortcut list in Drive.
- Starbase Drive and Starbase Photos: videos (MP4, M4V, MOV, WebM, OGV) show a poster picture
  when FFmpeg is installed on the server. Posters follow the file's sharing and update when the
  video changes; the original video is never touched.
- Right-click your avatar to open Starbase Settings. Choose the Drive appearance, whether this browser shows Photo Mode, and for server owners, face recognition and backup settings.
- Turn new scheduled and manual backups off without losing the backup repository or restore access.
- Sharing: a **Commenter** role, for people and for "anyone with the link", as in Google Docs:
  they can read a document, add comments and replies, and change, resolve or delete their own
  comments, but not change the document. The server never keeps what a commenter's program sends:
  it writes only their comment changes into its own copy of the document. In Starbase Sheets a
  commenter is a viewer for now.
- Drive: "+ New" now has "Upload folder", which makes the folder and its sub-folders in Drive and uploads the files into them.
- Docs: a Checklist button in the toolbar (next to the bulleted list), alongside the existing Format menu entry and Ctrl+Shift+9.
- Docs: View › Comments options with four choices, one at a time: Hide comments, Minimise comments (a small icon at the page's right edge per comment; its card opens while the pointer is on it), Expand comments (cards beside the page, as before) and Show comment side-bar (comments only in the side-bar). Each browser remembers the choice.
- Docs: the Comments panel can show All, Open or Resolved comments, highlights the thread whose text holds the caret, and clicking a comment there jumps to and highlights its text.
- Starbase Docs: **my default styles**, as in Google Docs (Format › Paragraph styles › Options,
  and Options in the style box): save this document's paragraph styles as your defaults, use
  them in another document, or reset to Docs' own. New documents start with them. They are
  kept in your browser (in the desktop program, until it closes).
- Docs now checks grammar as well as spelling. Mistakes such as "could of", "their going" or a space before a comma get a blue double underline (spelling stays a red wavy one); right-click the words for a short explanation and a fix. It checks British English unless your account is set to US, and only real mistakes: no style advice. The checker (Harper) is one separate file shared by all the apps, fetched the first time it is needed and then kept by the browser; it works in the background, so typing never waits for it, and your text never leaves your computer.
- Starbase Docs Insert menu: Drawing (canvas and shapes), Chart (column, bar, line, area, pie, scatter) and an Emoji picker with search. Ctrl+Enter inserts a page break (already worked; now tested).
- Starbase Docs: **File › Make a copy**: "Copy of <name>" beside the document (or in your own
  folder when you can't add files to its folder), opened in a new tab; in the desktop program,
  beside the file on this computer, or the server's copy.
- Starbase Docs: File › Download in every format (Word, OpenDocument, Rich Text, PDF, plain
  text, web page, Markdown), with a Save dialog in the desktop program.
- Docs: View › Pages side by side (1 page / 2 pages / Auto) and a small switch at the bottom right; comment cards stay right of the pages.
- Starbase Docs: selecting a picture swaps the toolbar's text tools for the picture's, as in
  Google Docs: crop, image options, replace, reset, and the five ways of wrapping text.
- Docs toolbar: style arrows beside the bulleted and numbered list buttons, and a checklist button next to them.
- Drive: Details has an Activity tab, as in Google Drive: who created, edited, renamed, moved, shared, commented on or restored a file, newest first. Only people who can see the file can read it.
- Drive: thumbnails for BMP, ICO and TIFF pictures, and the viewer shows TIFF (as the server draws it).
- Presentations in the Drive show a picture of their first slide, sent by Starbase Slides after saving (documents already did this).
- Drive: Google Drive-style file preview over the file list (double click, Enter or right-click › Preview): pictures with zoom and pan, PDFs, films and sound in the browser, text, arrows through the folder, Details panel, Download and Open with; "No preview available" for other files.
- Drive: text previews: plain text and logs (line numbers, wrap), Markdown, CSV/TSV tables, JSON (text or tree), and source code with syntax colours; files over 1 MB show their first part.
- Drive tiles show a picture of photos (JPEG, PNG, WebP, GIF; turned the right way up) and of the top of a PDF's first page, as Google Drive does. The server makes it the first time a tile is shown and keeps it until the file changes; photos in a Photos folder reuse their Photos thumbnail.
- Drive search has filter chips under the search box: Type, People (owner) and Modified. While searching, the heading reads "Search results" with a × to clear it.
- Drive: a "Sharing" view in the left list shows every file and folder you are sharing right now (with people, by link, or by public link), who has it and what they can do, with "Manage" (opens the Share dialog) and "Stop sharing" on each row.
- Starbase Drive: **Ctrl+Z undoes** the last move (drag, cut and paste, Move to…), rename, New
  folder or Move to bin, and a note "Moved to … · Undo" shows after a move or a delete, as in
  Google Drive. An undo is checked before anything changes: when the item has been moved,
  renamed or deleted since, its old name is taken, or a new folder has had things put in it,
  nothing is touched and the Drive says why. Ctrl+Z in the rename box or search box stays theirs.
- Server: `from=`, `as=`, `exact=1`, `if_empty=1` and `expect=` checks on move, rename, folder
  delete and bin restore (what the Drive's Undo uses); a delete answers with the item's name in
  the bin. A move's `as=` keeps the file's own extension (named as a rename would be), and
  folder moves and renames answer with the folder's id, which an Undo sends back (`id=`) so it never
  moves a different folder that has taken the old one's name.
- Drive: the List and Grid view buttons get a ▾ with view options. List: show or hide the Owner, Last modified, Type and Size columns, and drag a column header edge to resize it. Grid: previews on/off, date shown/hidden, Compact/Medium/Large cards and Sort by. All remembered across reloads.
- Starbase Drive: select several files and folders and choose Download for ONE .zip (folders included with everything inside). A single file still downloads as itself.
- Settings › Spelling: "Grammar check (Docs)" switch (on by default).
- Sheets: `=IMPORTRANGE("link or code","cityPop")` also reads a named range of the other file (card #72).
- Sheets: `=IMPORTRANGE("link or id of another spreadsheet", "Sheet1!A1:C10")` now shows the other file's values. The server reads the range for the person who typed the formula, and only if that person may open the other file; everyone with the spreadsheet open sees the same values, and they are kept in the file. A missing file, a file you may not open, a wrong sheet or range, more than 50,000 cells, or a formula naming its own file show `#REF!`. Not yet: values following later changes of the source (delete the formula and type it again to read it again), the "Allow access" bar, and explanations on hover.
- Kanban: an open board follows changes made by someone else (another person, or a script) within about 5 seconds, keeping scroll position and an untouched card dialog. If you have unsaved edits of your own, they are kept and a "Board changed by someone else" notice with a Reload button appears instead.
- The Reload button also shows inside an open card or column dialog (the dialog covered it), and the address keeps other query parameters.
- Kanban: the card title, description and checklist items are spell checked while you edit, with the same red wavy underline, language and On/Off setting as Sheets. Right-click an underlined word for suggestions, Ignore All or Add to Dictionary (your account's word list, shared with Sheets, Docs and Slides).
- Starbase Kanban has its own logo (teal, in the same space-card style as the other apps: three board columns with cards). It sits in the app switcher while a board is open, is the browser tab icon ("Starbase Kanban") and is the icon of `.kanban` files in the Drive file list.
- Drive: a "Locked" entry in the left list opens Photos' Locked folder (asks for your password), so it can be found without knowing about Photo Mode.
- Photos: a one-time note above the pictures explains how to hide pictures in the Locked folder; "Got it" hides it for good.
- Grammar: optional LanguageTool service in docker/compose.yml (`--profile grammar`) and a server route, `/api/grammar`, that asks it for a second grammar check (signed-in people only, 20,000 characters, rate-limited, nothing stored). Off unless `STARBASE_LANGUAGETOOL_URL` is set. The apps start using it in a later change.
- Drive and Photos: MKV videos are now offered to the browser's player instead of "No preview available" (they play where the browser can read them; nothing is converted).
- Starbase Notes: labels, archive, bin, search and filters. A left panel lists Notes, every label, Archive and Bin; "Edit labels" creates, renames and deletes labels. Give a note labels in the open note (also by typing a new one) or from its right-click menu; labels show as small chips on the card. Archive hides a note without deleting it (right-click, or the Archive button in the note); the Archive view has Unarchive. Delete now moves a note to the Bin, where Restore brings it back, Delete forever removes it and Empty bin clears it. A search box and Label and Colour filters narrow whatever is shown, and a switch beside them shows the notes as a wall or as a single list.
- Starbase Notes: checklists, pin and colour. "Checklist" in the box at the top (or in an open note) turns the note into a list with a tick box per line; tick a row on the card or in the note, add rows with Enter, drag a row by its grip, remove it with the cross. Ticked rows sink to a "Done" group. A note is text or a checklist, and switching keeps every line. "Pin" (on a card under the pointer, in the right-click menu and in the note) keeps a note in a "Pinned" group at the top of the wall. Eight soft colours, each with its own dark-mode shade, are in the right-click menu and in the note.
- Starbase Notes (first part): a quick-notes app in the app switcher. Notes live in notebooks; a notebook is one `.notes` file in Drive, so it is shared, moved and binned like any other file. "Notes" opens straight into the notebook used last (a notebook called "Notes" is made the first time), and the notebook's name in the header switches between notebooks or makes a new one. Write a note in the box at the top (click away, "Add note" or Ctrl+Enter keeps it), click a card to edit it, and "Delete" moves it to the notebook's own bin, with an Undo line. Drive shows `.notes` files with their own icon, opens them on double-click and has "New notebook" in the New menu. The address carries `?notes=<id>`, so a reload stays in the notebook and Back returns to Drive. Saves send the version they started from, so a newer save by someone else is never overwritten.
- Photos: right-click empty space in a folder for New folder and Paste. Copy is in the picture menu and on Ctrl+C; Paste puts Starbase's copied pictures in the folder, or pictures from the computer's clipboard when the browser allows.
- Photos: Ctrl+S saves the photo edits and closes the editor; Ctrl+Shift+S opens "Save a copy".
- Drive quietly prefetches the Docs and Slides program files a few seconds after it has loaded (low priority, once per app version), so opening a document is faster. Skipped with Save-Data, a slow or a cellular connection.
- Photos: an Upload button opens the device picker (pictures and videos; on a phone the camera roll and camera). Files go up two at a time with a progress bar and a status per file, failed ones retry, and a file already in the folder with the same bytes is skipped as a duplicate.
- Photos editor groundwork: a new library (`starbase-photo-edit`) that holds a photo's edits
  (turn, flip, straighten, crop, exposure, contrast, highlights, shadows, saturation, vibrance,
  warmth, tint and six filters) and draws the edited picture. It works in the browser and on
  the server; the original photo is never changed.
- Server: "Save a copy" of a picture with its edits (`POST /api/photos/export/ID`): a new file
  next to it, JPEG or PNG, optionally smaller. Location data is left out unless asked for; other
  metadata is rebuilt from a short list (camera, exposure, dates), never copied.
- Server: thumbnails show a picture's edits.
- Server: picture edits are saved next to each picture in an XMP sidecar (`photo.jpg.xmp`), which
  darktable and Lightroom can read too; other apps' data in the sidecar is kept. New endpoints
  `GET/PUT/DELETE /api/photos/edits/ID` with etags, so two people saving at once can't overwrite
  each other (docs/photos-api.md, "Edits"). Thumbnails follow the edits.
- Server: a picture's sidecar now goes with it when it is renamed, moved, copied, deleted to the
  bin and restored, so edits are never lost and never passed to a later file of the same name.
- Photos: an editor for pictures. In the viewer press Edit (or E): crop (aspect presets, turn,
  flip, straighten, drag the corners), adjust (exposure, contrast, highlights, shadows,
  saturation, vibrance, warmth, tint; double-click a slider to reset it) and six filters with an
  amount. Undo/redo (Ctrl+Z / Ctrl+Shift+Z), hold \ or Compare to see the original, Reset,
  Cancel (asks first if there are changes), Save (the photo file itself never changes) and
  "Save a copy…" (a new, edited file, location removed by default). Pictures in a folder that
  can't be changed say why Save is off; a save that crosses another one offers to reload.
- Photos: Rotate left / Rotate right (viewer buttons, keys Shift+R and R, right-click menu), saved as a non-destructive edit; Undo turns it back.
- Photos → Places opens on a world map: pictures are stacked where they were taken (stacks split as you zoom in), the map pans and zooms (drag, wheel, pinch, +/−, double-click, arrows, Fit all), and clicking a stack shows its pictures in a strip along the bottom. The base map is built in and works offline (Natural Earth, public domain); the server owner can add detailed tiles with `STARBASE_MAP_TILES` and `STARBASE_MAP_ATTRIBUTION`, fetched and cached by the server. "List" still shows the place cards.
- Photo Mode is its own room: dark by default (a sun/moon switches it), its own camera-aperture icon, no Drive list or New menu, a photo-only top bar with "Search photos", a SET switch (This folder / This folder and subfolders / Everything) and a Type filter (JPEG, PNG, HEIC, RAW, GIF, WebP, Video). On a phone the switches fold into one menu.
- The photo list can ask for every picture the person may see (`GET /api/photos?all=1`).
- Photo Mode: a Timeline view (month and day headers, date scrubber on the right edge, pictures keep their shape).
- Photos AI tags, server API: status, on/off, model size, model download and progress (owner only), the tags in a picture's Info answer and in the picture lists, and remove / keep for each tag. AI tags stay apart from people's labels: "keep" copies one into the labels. No screen uses it yet.
- Photos: the Info panel shows a picture's AI tags in their own "AI tags" row, apart from the tags people typed. Someone who may edit the picture can press Keep (it becomes one of the picture's tags) or remove a wrong one (gone for everyone); others see them read-only. The row is hidden while AI tags are off or the picture hasn't been looked at yet.
- Photos: the search box finds pictures by the labels you typed and by their AI tags ("boat" finds a picture tagged boat, "boa" too). Pictures found through your own words come first. Removed AI tags, and AI tags while they are turned off, are not searched.
- Photos (server): groundwork for AI tags. The model list knows what each file is for (faces or tags) and gains the two SigLIP 2 Base picture models (standard and light, converted by us from Google's Apache-2.0 release with `scripts/photos-models/convert_siglip2.py` and downloaded from a release of this project); the photo index gains tables for AI tags, removed tags and picture fingerprints, and settings for on/off (off by default) and model size. Nothing is scanned yet.
- Photos (server): the AI tags worker. When the owner has turned AI tags on, the background thread that finds faces also suggests tags once faces are done: it makes each picture's fingerprint with the SigLIP 2 picture model, compares it with a word file and stores the best few words. It never runs alongside faces, keeps the same low priority and thread cap, carries on where it stopped, and never brings back a tag someone removed. The word file (`tag_words.bin`, 562 everyday words) is fetched once into the models folder from this project's release and checked against a pinned SHA-256; `STARBASE_TAGS_WORDS` names another file instead (a path, or an `https://` address that needs `STARBASE_TAGS_WORDS_SHA256`). While there is no usable word file the worker says so once and does nothing. The picture model is fetched the same way: when AI tags are on and the chosen model file isn't in the models folder, the server downloads it from this project's release (372 MB for the standard model, size and SHA-256 checked); a failed download is tried again after an hour.
- Photos: albums (made from selected pictures, renamed, emptied or deleted without touching the files), a Places view that groups pictures by the nearest town (looked up offline), and a left menu with Photos, Albums and Places.
- Photos editor: an **Auto** button (levels, a little contrast and grey-world colour balance, set as ordinary sliders you can tweak or undo) and a **Red eye** tool (click an eye or drag a circle; saved with the edits, undoable).
- Photos: a Duplicates view lists pictures with exactly the same content, side by side, and "Keep this one" moves the others to the bin (Undo works).
- Photos: Events in the left menu. Pictures taken close together in time (and place) are grouped automatically, named like "Whitby · 3–5 Aug 2026", with a cover tile; "Save as album" turns one into a real album.
- Photos › People: rename from the list. Click a card's name (or "Add a name"), type, Enter or click elsewhere saves, Esc cancels.
- Starbase Drive: "View as photos" shows a folder as a grid of pictures, with a full-screen
  viewer (arrow keys, swipe, zoom) and a slideshow (every 3, 5 or 10 seconds, in order or
  shuffled). It works in the browser, and on the desktop when connected to a server. Photos is
  off until someone who can edit the folder turns it on for that folder.
- Server: an index of the pictures in the folders where Photos is on, with small and large
  previews made in the background at low priority (docs/photos-api.md). The folder's owner can
  turn it off again, which deletes those previews.
- Photos: camera RAW files (DNG, CR2, NEF, ARW, ORF, RW2, RAF, PEF, SRW) get thumbnails and open in the viewer, from the JPEG preview inside the file.
- Photos People: right-click a group or a face (or a group's More menu) for "Ignore" (strangers) or "Not a face" (dolls, posters). They move to "Ignored" and "Not faces" sections at the bottom of People, never show in groups, suggestions or "Same person?" questions, and a re-scan of the same picture keeps them out. Every one can be undone ("Stop ignoring", "It is a face"), grouped again, or assigned to a person. Nothing is deleted.
- Photos: the viewer Info panel shows full details (title, caption, file, date with weekday and time zone, camera, ISO and shutter, lens and optics, place with altitude, a small map that opens Places, people, albums, labels, subject, copyright, artist, licence, keywords, camera photo ID). Typed fields are saved in the picture's XMP sidecar, never in the picture (GET/PUT /api/photos/info/ID).
- Photos: the viewer's Info panel now shows the file name, the place as text (town, from the picture's position, when you may see it) and the albums the picture is in; click an album to open it.
- Photos: a Locked folder in the side list. "Move to Locked folder" (right-click menu and Info panel) hides pictures from the library, albums, search and shares; Locked asks for your password and closes after 5 minutes unused or when you leave it.
- Starbase Photos has its own logo (rose pink, like the other apps' logos): it heads Photo Mode, and the browser tab shows it with the name "Starbase Photos" while Photo Mode is open.
- Photos: a "Scan now" button (toolbar and People page) looks for new and changed photos straight away, then for new faces, and says what it found.
- Photos: the viewer shows big pictures from a 2560 px screen copy instead of the original (a 50 MP photo no longer flickers or downloads tens of MB just to look at it). The server makes it in JPEG XL in the background when `cjxl` (package `libjxl-tools`) is installed, and a JPEG one on request for browsers that can't show JPEG XL.
- Photos: select pictures the Google Photos way: a round tick on hover, Ctrl-click, Shift-click for a range, Ctrl-A, Esc to clear; a bar on top while pictures are selected (Add to album, Favourite, Download, Move to bin, Remove from album inside an album, Select all).
- Photos: right-click a picture for Open, Add to album…, Favourite, Download, Info, Move to bin (and Remove from album inside an album); it acts on the whole selection when the picture is in it.
- Photos: "Add to album…" picker with search, Recent albums and New album (type a name, Enter); a note says how many were added and offers Open album. Pictures already in the album are not added twice.
- Photos: "Add photos" inside an album: choose from the Photos folder; pictures already there show ticked.
- Photos shared by link, or downloaded by someone other than the owner, are sent without where they were taken (the owner can untick "Remove location when sharing" per share). The owner's own download is the original.
- Photo viewer: an Info panel (the i button, or I) with date taken, camera, size and, for people allowed to see it, location; an "Open with…" button.
- Photos: shared albums on the server (no screens yet). An album's owner can add people as Manager, Editor or Viewer; members open the album, its thumbnails, details and face names only through that album, never through Drive, search, zip downloads or their own Timeline. Locked and binned pictures drop out of shared albums at once.
- Photos: share an album with people on this server (Manager, Editor, Viewer), and a "Shared with me" part in Albums. Guests see no folder names and only the buttons their role allows.
- Photos: a camera RAW file and the JPEG with the same name in the same folder (IMG_0001.CR2 + IMG_0001.JPG) now show as one stack: one tile with a "2" badge, a RAW/JPEG switch (and the R key) in the viewer, both files in Info, Download gets both, Delete moves both to the bin.
- Photos shows videos (MP4, M4V, MOV, WebM) from your Drive in the timeline with a play badge and, for MP4/MOV, the length. Opening one plays it in the viewer with the browser controls, and the arrow keys still move between items.
- Photos viewer: the Info panel has a People section: each named person in the picture (face and name, opens their page), how many faces are unnamed (opens People), or a quiet line when face recognition is off or no faces were found. New server endpoint `GET /api/photos/faces/ID` (only for pictures the caller may see).
- Photos viewer: Favourite (F), Add to album (L), Remove from this album (Shift-L) and Move to bin (Delete), each also as a button; Delete and Shift-Delete work in the grid too.
- Photos: Undo (button in the note, Ctrl+Z) for Favourite, Add to album, Remove from album and Move to bin, including pictures in subfolders.
- Photos: an empty folder now offers, below "No photos yet" and a drawn OR divider, "Show photos in subfolders" (only when a subfolder holds pictures) and "Show all photos".
- Photos: the timeline slider shows its date bubble when the pointer rests on it, not only while dragging.
- Photos: select several pictures and choose Download (selection bar or right-click) for ONE .zip. A single picture still downloads as itself.
- Photos, Places: a stack with more than three rows of pictures gets the same date slider as Timeline on the right edge of its panel. Click or drag it to jump to a month; a bubble names the month.
- One Paste standard for the apps: where the browser won't let a page read the clipboard, a small "Press Ctrl+V now" card waits and the key pastes where the menu was opened (with a "Don't explain again" tick).
- Sheets: external content guard. In a spreadsheet that isn't yours (shared, uploaded, opened from a file, or a copy of one), web pictures from `=IMAGE(…)` are blocked until you press **Allow** in a slim bar under the toolbar; the choice is remembered per file. Your own spreadsheets work as before (docs/privacy.md).
- Starbase Sheets: **Format › Alternating colours** (banded rows with header and footer colours,
  preset or your own, saved so Excel shows them too), **Smart Fill** suggestions (Ctrl+Shift+Y)
  and **Edit › Move › Row up / down**.
- Starbase Sheets: a Google-style **pivot table editor** (calculated fields, group by date,
  show as %, filter by values or condition), **SPARKLINE** and **IMAGE** in cells, filter and sort
  by conditional-formatting colours, and grey Smart Fill previews.
- Sheets: a bar under the toolbar names the files an IMPORTRANGE formula wants to read, with an Allow button; it shows "Loading" while the other file is read and the server's words if Allow is refused. Hovering an IMPORTRANGE #REF! cell says why (needs Allow, file not found, no such range, too large, circular).
- Sheets: resting the pointer on a cell with a link (Insert › Link, a `=HYPERLINK(…)` formula, or a web or e-mail address typed as text) shows a link card after half a second, as in Google Sheets: the site's name, the address (shortened in the middle when long), Open, Copy link, and Edit/Remove link for people who may edit. Esc, scrolling or moving away closes it. The card fetches nothing: no page preview and no site icon. `javascript:`, `data:` and other kinds of address show without Open.
- Sheets: resting the pointer on a web link shows a small page preview (title, site icon, picture) fetched by the server. The owner turns it on in People > Link previews; it is off by default and addresses on your own network are never fetched.
- Starbase Sheets: typing "@" in a comment lists the people the file is shared with; picking one writes "@Name", and the person named sees "@ Name mentioned you" next to the file in their Drive list until they open it.
- Starbase Sheets: View menu gains Full screen, Protected ranges and Hidden sheets (Show all hidden sheets); Insert gains Sparkline (one SPARKLINE per selected row, beside it); Data gains Refresh pivot tables.
- Sheets: copying in one Starbase Sheets tab and pasting in another (or in another file) now brings the formulas, formatting, notes, links, merged cells and drop-down/validation rules, as Google Sheets does; before, only the values came across.
- Starbase Sheets: sheets have a size, as in Google Sheets. New sheets have 1000 rows and 26
  columns; deleting the last rows or columns makes the sheet smaller, and **Add [1000] more rows at
  the bottom** under the last row makes it bigger again. The size is kept in the .xlsx file (Excel
  ignores it and shows its full grid).
- Slides: Share button and a Drive button in the header; File gains Share, Version history and Print; menu entries have icons; Layout, Theme and Transition show dropdown arrows.
- Slides: Insert > Image now has "Upload from computer" and "From Drive"; From Drive lists your Drive pictures (searchable) and puts the chosen one on the current slide. The toolbar image button offers both.
- A public link to a presentation opens a signed-out slide viewer: arrow keys or a click to move, slide n / N, full screen. View-only links never hand out the file.
- Slides: the save-state icon on the title row (ochre floppy while unsaved or saving, green clock once saved, a hover card, click for version history), shared with Sheets and Docs.
- Slides toolbar: font family and size (with - and +), text and highlight colour, and fill colour, border colour and weight for the selected shape or text box.
- Slides: the slide panel's right-click menu has Move slide (up, down, to start, to end), one undo step, also for several selected slides.
- Spell checker: the English (UK and US) dictionaries are now served to all three apps from one shared `/spell/` folder, plus a small browser helper for the personal-words API (no visible change yet).
- Docs spell check now uses the full English dictionary (UK and US) and your own spelling words from your account: "Add to Dictionary" is kept on the server, shared with Sheets, and still there after a reload. New documents are checked as UK English unless your account is set to US.
- Sheets: a Spelling tab in Settings (on or off, British or American English, your own words with add, remove and import). Spelling now uses the shared checker and your words are kept on your account; words saved in this browser before are moved over once.
- Slides now checks spelling in the browser: red underlines, suggestions, Ignore All and Add to Dictionary work with the same English dictionaries as Sheets (UK or US as set in Sheets' Settings; Off = no underlines). Words you add are kept in your account.
- Your own spelling words are now kept on the server, one list per account, shared by every app and browser (API only for now: `GET/POST /api/words`, `DELETE /api/words/<word>`, `POST /api/words/import`).
- Starbase Drive: a Storage view (sidebar) showing how much space your files use, your files biggest first with where they are, and what the bin holds, with a link to empty it.
- Drive: New › From a template… opens a gallery of starter files (CV, letter, meeting notes,
  monthly budget, to-do tracker, plain deck); choosing one makes "<name> (copy)" in the current
  folder and opens it. Works on a server and on this computer's own files.
- Server: a playable copy of videos the browser can't play (`/api/files/ID/playable`): repackaged into MP4 when the picture is H.264, VP9 or AV1, converted to H.264 otherwise; one job at a time, at low priority, with time, memory and size limits. The viewers start using it in a later step.
- Photos: a Locked folder. Move pictures you own into Locked; the server hides them from the library, albums, places, memories, search, Drive lists, shares and public links. You open Locked by typing your password again (it relocks after 5 minutes idle). Pictures are hidden, not encrypted on disk.
- Starbase Drive search also finds words inside documents (.docx, .xlsx, .pptx, .odt, .ods, .odp, .txt, .md, .csv, .tsv, .json) and shows a snippet of the match. Only files you can open are searched. PDF text is not searched yet.
- Drive: a file can have a public link that opens without an account, with an optional expiry date, a view-only setting (no download) and a password. An expired link shows "This link has expired".
- Drive: a public link's password is typed on a small password page and sent as a form (never in the address); the browser then keeps a short-lived cookie for that link only.
- Drive: Version history for every file (spreadsheets, presentations, photos, anything): Details > Versions lists earlier versions with who and size, Download, Restore this version, and Upload new version.

### Changed
- All five app logos (Drive, Sheets, Docs, Photos, Slides) are the new space-card design: a dark rounded square with a glowing planet horizon, a star and a white app symbol. Tab icons, home screen, window icons, README and the Linux/Flatpak menu icons all use it.
- All apps: the house buttons, menus, dialog buttons and empty pages are now drawn by the shared design pieces, so they can no longer drift apart (card #80).
- Smaller downloads: the web apps and fonts are now also shipped brotli-compressed (and gzip at level 9), and the server sends the smallest one the browser accepts. Fonts are served with the right type and revalidate cheaply, and files are streamed from disk.
- People and face names no longer depend on which folders an account lists, so changing folders never loses them.
- The My Files / Photos location boxes moved out of the Photos settings tab into Folders.
- Sheets: drop-down panel items, "Allow multiple selections", Done and the cell list rows are labelled test targets, so real-mouse tests can drive multi-select chips.
- Starbase's browser appearance setting also applies to the Sheets, Docs and Slides editors. Photo Mode remains dark.
- Removed the Locked controls from Starbase's browser interface. Existing locked files and server handling are preserved.
- The Sheets row-height and column-width dialogs show and accept pixels.
- Server owners manage file storage, sign-up and link previews in Starbase Settings.
- Kanban boards page: a proper page title, the New board button and full-width board rows from the shared pieces.
- Photos: the Photos page now has a title the same size as the Albums title.
- Docs: the save-state icon (ochre floppy while saving or unsaved, green when saved) now sits in the top-right group, left of the comments button, where Sheets draws it (left of Files).
- Drive grid view: with "Show date modified" off, the cards get shorter instead of leaving an empty gap.
- Drive grid view: the [Grid | ▾] menu no longer has its own Sort by options; the grid follows Drive's Sort menu.
- Drive: Kanban boards and notebooks now open in a new browser tab, like spreadsheets and documents (previews of pictures, PDFs, sound and films stay in Drive).
- Drive: the "+ New" menu reads Upload file, Upload folder, New folder, then the apps, each with its own app icon.
- Docs: a click anywhere on a comment in the side-bar (its text and reply box too) highlights the commented text on the page and scrolls it into view.
- Docs: View › Show comments is replaced by View › Comments options.
- Docs: the English spelling dictionaries are no longer built into the app. Docs downloads the
  shared dictionary files (the ones Sheets and Slides already use) the first time spelling is on,
  and the browser keeps them for later visits, so the Docs download is smaller. While a dictionary
  is still loading no word is underlined. Docs now checks English with the same word lists and
  rules as Sheets and Slides.
- The dictionary files are fetched from a versioned address (`/spell/<hash>/<lang>/...`) the server lets the browser keep for good, so a new dictionary is downloaded once and then comes from the cache. The plain address still works.
- Starbase Docs: your avatar button at the right of the header (as in Sheets), a new document is called "Untitled document" and can be renamed before its first save.
- Starbase Docs: keyboard shortcuts follow Google Docs: Ctrl+\ clears formatting, Ctrl+Shift+7/8 make numbered/bulleted lists, Ctrl+Alt+0 sets normal text, Ctrl+]/[ indent and outdent. The menus show the keys that really work (Ctrl+Shift+X strikethrough, Ctrl+L/E/R/J alignment, Ctrl+8 non-printing characters), and in the browser Ctrl+B/I/U/L/R and similar keys reach the document instead of the browser.
- Starbase Docs: menu and right-click Paste follow the Paste standard (as Sheets): Docs' own copy pastes at once, else the clipboard is read where the browser allows, else a "Press Ctrl+V now" prompt; the desktop app reads the clipboard directly.
- Server: a PDF's raw bytes may be framed by Starbase's own pages (X-Frame-Options SAMEORIGIN, frame-ancestors 'self').
- Starbase Drive: the New button is a little less tall and light blue, so it is easy to spot.
- Drive: the "+ New" button moved from the left side into the top bar, where the search bar used to start; the search bar now sits to its right.
- Photos: the same "+ New" button in the same place, with "New folder" and "Upload photos". The "Upload" button at the top right (and the "Upload" row of the narrow window's menu) is gone.
- The Drive remembers your file list and storage total for a few seconds, so opening or refreshing the Drive is fast even when files live on a network share. Any change you make (upload, rename, move, share, delete, edit) shows at once, and you only ever get your own list.
- Docs checks grammar through the Starbase server (LanguageTool) instead of the in-browser checker: paragraphs are sent about a second after typing pauses, underlines follow your edits while the new answer is on its way, and nothing is asked while offline, signed out or on a view-only document. A server without a grammar checker simply shows no grammar marks.
- Sheets: the hover text on an IMPORTRANGE `#REF!` now says the plain reason: use the file link or code, or that the other file has no such range or named range.
- Saving over an existing file now has to say which version it was made from. A save with no `If-Match`, or an empty one, is refused (428) instead of silently replacing the file; `If-Match: *` replaces it on purpose, and a stale version still keeps your copy as before. Docs, Slides and Sheets show "Not saved" instead of sending a save without a version.
- Kanban board tidy: card titles are left-aligned; each column has a settings (gear) icon top left, a + icon to add a card left of its title, and a round card counter top right; the Return to Drive button is gone (use the app switcher).
- Starbase's home-screen / Unraid app icon (apple-touch-icon) is now the purple Drive logo instead of the Sheets one.
- Photos: the empty Locked folder now says how to put pictures in.
- Sheets: a number stored as text no longer gets a green corner or a warning button. The cell's
  contents are not changed (text stays text).
- Photos: the photo editor is dark, using the design tokens, so it no longer flashes white when it opens from the viewer (card #95, part 1).
- Photos: the "Save a copy" dialog no longer says your edits are saved first (the copy never changes the original).
- Photos: every photo editor action is now in the top bar: Close (Esc) on the left, Undo, Redo and Compare in the middle, Save copy and Save on the right. The bottom bar and its second Cancel are gone, so the picture gets more room (card #95, part 2).
- Photos: the editor shows an "Unsaved" dot next to the title while there are unsaved edits, and results or errors ("Saved a copy as …") in a one-line strip under the top bar.
- Photos: "Reset" is now "Reset all edits" at the end of the editor's side panel, away from Compare.
- Photos grid shows every picture in its own shape (rows fill the width, nothing cropped); rows are shorter on a phone.
- Photos viewer: RAW/JPEG toggle key moved from R to Alt+R.
- Removed the "Include subfolders" button from Photos: the SET switch replaces it.
- Photos: the Info panel's "Labels" row is now called "Tags".
- Photo Mode is always dark, whatever the Drive looks like: the View menu no longer has a Theme row.
- Photos: one toolbar. Upload, a single View menu (Show, Type, Sort, Theme), Scan now and Slideshow sit in the top bar; the bar above the grid only counts the pictures.
- Photos: the left list shows Photos, Albums, People and Places, then "More" (Timeline, Events, Duplicates) and Locked at the bottom, all in one row style.
- Photos: the selection bar shows Add to album, Favourite, Download and Move to bin; Remove from album and Info are under More.
- Photos: right-click Info opens the viewer's own Info panel instead of Drive's Details.
- Photos: empty pages, loading and errors look the same everywhere (an icon, a title and one hint line; errors have a Dismiss button).
- Photos, People: the strip on Photos has a "People … See all" heading row; unnamed people read "Add a name" everywhere; names are cut to one line.
- Photos, People page: bigger cards (120 px faces) with even padding and an "Unnamed groups" heading.
- Photos, People page: face recognition settings are one "Face recognition" menu button (turn on/off, download models, privacy note); when it is off the page shows one empty state with a "Turn on face recognition" button.
- Photos, person page: click the name to rename it in place; Rename and Merge are in a More menu.
- Photos: Events in the left list has its icon; the Albums title has room before New album.
- Photos viewer: the Info panel now groups its facts (What, When and where, Camera, In) as label and value side by side, has its own close button, and "Move to Locked folder" is a button instead of a link.
- Photos viewer and file preview: the dark bar uses the shared colours, sizes and round icon buttons.
- Photos People: removing a wrong face from a person now asks first, and the face comes back as its own unnamed group (never put back with that person). Faces can be selected (circle) and removed together, or removed with right-click "Not <name>"; clicking a face opens its picture.
- Photos People: borderline matches are no longer joined on their own: a "Same person?" section asks (Yes / No / Skip), and a "No" is remembered.
- Starbase Drive's logo is now purple (it was amber, too close to Slides' gold).
- Photos: the left list now has views above the divider (Photos, Albums, People, Places, Timeline, Events) and tools below (Duplicates, Locked); the More menu is gone.
- Photos: the People strip on the main page is removed; People stays in the left list.
- Photos › People: one clear way to turn face recognition on ("Download face models and turn on" for the owner, a plain explanation for everyone else), a "Finding faces: 4 of 10" progress bar that refreshes by itself, and a strip of round faces at the top of Photos (tap a face to open that person, "See all" for the full list).
- Photos: the old "Select" / "Done selecting" pills and the row of album pills are gone (replaced by the above).
- Photo viewer: Escape now closes the Info panel first (like Google Photos); a second Escape closes the viewer.
- The server now says which pictures an album add/remove really changed (`ids`) and the original path of a binned file (`original`).
- Photos: the thin grey line left of the pictures is gone.
- The date slider is now one shared part used by Timeline and Places.
- Photos, Places: the panel that opens when you click a stack on the map now shows three rows of smaller pictures instead of one row of tall ones. It scrolls up and down, shows the newest pictures first, and the viewer pages through them in the same order.
- Sheets and Docs: one save-state icon on the title row. An ochre floppy while a change is not saved yet or is saving, a green clock once saved, grey with a red dot when offline, red when it could not save. Hovering shows a short card (saved when, last version or editor, "Click for version history"); a click opens version history. Docs loses the "Saved to Starbase" text beside the name.
- Sheets: IMPORTRANGE reads another spreadsheet only after someone who can open that spreadsheet allows it for this file (once per pair of files, as in Google Sheets). Until then, and when the person who allowed it can no longer open the source, the cells show #REF!. Imports refresh when the file is opened.
- Starbase Sheets: a new chart is titled from the header cells of its range ("Sales and Cost by Month"), as in Google Sheets; no headers means no title instead of "Chart Title".
- Starbase Sheets: a new sheet (the + button, Insert › Sheet, Shift+F11) goes right after the
  sheet you are on, as in Google Sheets, for everyone editing the file; someone on a later sheet
  stays on their sheet.
- Starbase Drive: signing in is a page of its own; nothing of Drive shows until you are signed in.
- Starbase Drive: clicking your avatar opens an account menu as in Google: your username, a big
  avatar and "Hi, name!", "Your name and colour", then the rest and Sign out.
- Slides is light only, like Drive, Sheets and Docs, even when the computer is in dark mode (the View › Theme menu is gone).
- Starbase Docs: ticked checklist items now look like Google Docs: struck through and greyed out. Unticking restores the text's own colour.
- Sheets, Docs and Slides share one top bar (card #51): the logo opens the app switcher, and the right-hand side is save state (floppy coloured by status, with a short word), version history, comments (Docs, Slides), Share and account, in one fixed order. The pieces live in the shared design crate (`starbase_design::topbar`). Slides' separate "back to Drive" button is gone (the switcher has Drive).
- Drive opens an app page from the address (`?app=docs` etc.), so the editors can switch apps.
- A file made from a template and closed without any change is no longer kept: it is removed for good (not put in the bin). Any edit, a rename, or someone else opening it keeps it.
- Photos viewer: the top bar now shows only Edit, Info, Download, Favourite and Bin, plus a ⋮ menu with Slideshow, Zoom in/out, Fit to screen, Rotate left/right, Add to album, Remove from album and Open with. A small zoom % shows only while zoomed in (click it to fit). The slideshow's speed and shuffle sit on its own strip at the bottom while it runs. All keys work as before.

### Removed
- The face recognition on/off item in the People menu (it lives only in Settings > Photos) and the "Turn off Photos here" link above the Photos grid.

### Fixed
- Sheets' date picker has larger month arrows and separate month and year menus. Double-click a date-formatted cell to open it even when the cell has no date validation rule.
- Sheets can insert rows below the last visible row or columns to the right of the last visible column.
- Pressing Enter in the Locked folder password field submits the form without also opening a file selected in Drive.
- The map in a photo's Info panel shows a wider view on servers without detailed map tiles, making the built-in map's coastline and place names visible around the pin.
- Sheets no longer asks for confirmation when closing a tab after a live workbook has saved. Uncommitted cell edits and changes waiting to sync still trigger the warning.
- Docs: the back arrow in version history now returns to the document after an earlier version was shown (the app had panicked on a double borrow when leaving the preview).
- Docs: after "Restore this version" the version history now closes and the restored document is editable again (it used to stay stuck in history, read-only). If the restore fails the document comes back as it was.
- Docs: a comment made on selected text no longer loses the last three characters of the selection, and typing in a comment no longer jumps to the page (deleting the selected text) when the document autosaves.
- Docs: comment cards get a column of their own beside every page, so on pages shown side by side a comment on page 1 no longer covers page 2.
- Starbase Docs: Ctrl+Enter (or Insert › Break › Page break) with a picture, shape, chart or drawing selected no longer deletes it; the page break goes after it, as in Google Docs.
- Docs: one Ctrl+V pasted the text twice in the browser (and needed two Undo steps); Ctrl+C and Ctrl+X ran twice too.
- Docs: Ctrl+K (Insert Link) and other Word shortcuts the browser also uses (Ctrl+U, H, D, E, J, G, F) no longer trigger the browser; Ctrl+K used to move the keyboard to the browser's search box.
- Docs: the list-style grids now apply the style you pick (never switch the list off), "a. b. c." gives "a." not "a)", and the last numbering item is the 1. / 1.1. multilevel list.
- Starbase Docs: copying text (Ctrl+C, Ctrl+X, right-click Copy/Cut) now reaches the clipboard on plain http addresses too, so text copied in one document pastes into another; formatting goes along as HTML. Sheets uses the same shared copy bridge (crate starbase-clipboard) instead of its own page script.
- Drive previews show a picture at 100% (one image pixel per screen pixel); only pictures too big for the window are scaled down, and small ones are no longer blown up. The zoom label shows the real size.
- Picture thumbnails on Drive cards no longer spill over the card's rounded corners.
- Drive: Esc closes the file preview also after a film took the keyboard focus, or once the pointer is off a PDF (a click into a PDF keeps the keyboard there, so its text can be selected and copied); the × in the top bar always closes.
- Choosing files to upload (Drive Upload, Details > Versions > Upload new version) now delivers the files in Firefox; the file picker used before opened but never passed the files on.
- Firefox no longer offers its media controls for Drive or Photos after a film or sound was closed: a closed preview now lets go of the film or sound instead of keeping it loaded.
- Starbase Sheets server: when a file has more versions than it keeps, a burst of saves that crossed a
  second boundary could keep an older version instead of the newest two (also made the parity
  test's "version order" check fail now and then). Gaps between versions are now compared in
  whole minutes.
- Starbase Sheets: Edit > Paste and a cell's right-click Paste now paste the real clipboard (text and HTML), like Ctrl+V, where the browser allows reading it (https/localhost); plain http keeps using the last copy made here, else the Ctrl+V hint.
- A commenter's saves no longer share a version with an editor's save made in the same instant, which could drop the editor's version.
- Sheets: IMPORTRANGE values (and the cells that use them) are kept with the file, so they still show after everyone closed it and it is opened again, instead of #REF!. Opening the file fetches nothing.
- Kanban: a board opened by clicking it in Drive now stays open when you reload the page, and Back returns to Drive.
- Kanban: reloading the page, pasting a board link into a new tab, and Back/Forward reopen the same board (the address carries `?board=<id>`) instead of going to Drive.
- Kanban: hovering a long card title no longer shows two tooltips; it shows one, with the full title, only when the title is cut off.
- Sheets, Docs and Slides: Ctrl+H, Ctrl+K, Ctrl+U and Ctrl+W no longer edit text in a text box the old Emacs way (Backspace, delete to end of line, delete to start of line, delete the word before). They are taken out of the input before the text box sees them. In Sheets, Ctrl+H opens Find and replace while editing a cell too.
- Closing the tab (Ctrl+W) or reloading while a cell is being typed in, or changes in Starbase Sheets are not saved yet, now shows the browser's "Leave site?" prompt. Starbase Docs and Slides already asked; nothing asks when everything is saved.
- Drive and Photos: MOV videos are sent labelled as MP4, so Firefox no longer refuses the ones it can play.
- Version numbers of a file are now a saved counter that only goes up: never reused after old versions are thinned out, restored, or the file is moved or binned and restored. Older files are numbered the first time they get a new version.
- Drive and Photos: Ctrl+V pastes a file copied inside Starbase in Firefox too (it pasted nothing there).
- Photos editor: after "Save a copy" the original counts as unchanged, so leaving it no longer warns "exiting without saving" (changes made after the copy still do).
- Photos: a picture that was moved or deleted no longer shows the raw text "no such file" at the top; it says "That picture isn't there any more."
- Failed picture and file requests now leave one line in the browser console (method and path) and in the server log, so an unexplained error can be traced.
- Saving a copy of a picture: a second export while one is running now gets a plain "try again" (429) after 2 seconds instead of waiting.
- Server: hostile sidecars (very deep nesting, thousands of namespace declarations) are refused
  before parsing, instead of crashing or stalling the server.
- Server: moving, copying or restoring a picture never overwrites another file already named like
  its sidecar; a half-done move is undone instead of leaving the picture and its edits apart.
- Photos: pictures looked at before the face finder update are checked once more for faces it missed (like a friend right next to you). Only new faces are added: names, "not a face", ignored faces and groups stay as they are. People shows "Checking older photos again: x of y" while it runs.
- Photos: a named person is no longer lost when an edited picture is moved on disk without its `.xmp` sidecar (its edits, and so its thumbnail key, changed): the faces found again keep the old faces' person and "ignored / not a face" marks.
- Photos › People: faces are sharp. Each face picture is now cut from the big (1024 px) thumbnail on the server and sent at 256 px, instead of being cut from the small 256 px thumbnail in the browser (a face 10% of a picture's width was ~38 px of image, now ~154 px).
- Photos › People: new people in later scans now show up as new, unnamed groups. Faces matched to a person automatically were used to match further faces, so one borderline match pulled every later face of a new person into an existing one. Only faces someone confirmed are compared with now, automatic matches are looked at again, and a group of new faces that as a whole isn't like a person stays its own group (the person is offered instead).
- Photos People: round face pictures no longer show a light ring at the edge (dark and light look).
- Photos now works when the storage folder is on a network share (NAS): the index and thumbnails go to a local folder by themselves, and the Docker compose file has a `./photos-cache:/cache` volume. If the index still cannot open, the message says why.
- Photos > My Files shows each picture whole, as the Photos timeline does, instead of the Drive's cropped card preview. Drive's own grid is unchanged.
- Photos: faces close together in one picture are no longer dropped as duplicates (face-box overlap limit raised from 0.3 to 0.5).
- Photos: Ctrl+V in a folder now uploads a picture copied in another app (a screenshot, "Copy image" in a browser tab) as "Pasted image <date> <time>.png"; the folder menu's Paste does the same on https pages. When there is nothing to paste, or the browser refuses, Photos says so; the menu's Paste is greyed when it has nothing to take. Starbase's own Copy now also marks the computer's clipboard, so an older picture there is not pasted instead (card 36).
- Photos, People: a face the picture's Info panel shows as unnamed, but that automatic grouping left on its own (no person, no group), now gets its own entry under "Unnamed groups". It opens, can be named, or given to an existing person, like any group. No rescan is needed for faces already found.
- Photos, People: the list of unnamed faces no longer stops at 300 silently. "Show more unnamed" loads the rest.
- Photos: "Save a copy" no longer changes the original. The copy is made from the edits sent with the request; the original keeps its previous saved edits.
- Photos: Favourite now knows when a picture in a folder inside (or in an album) is already a favourite, so it takes the star off instead of adding it again. Photos listings now say which pictures you starred.
- Photos viewer: big pictures (bigger than the picture memory budget, e.g. 50 MP phone photos) no longer flicker by being freed and downloaded again every frame.
- Drive and Photos: the "+" in the "+ New" button now has the same colour as the word "New" in both themes (it was grey on the blue pill).
- Photo Mode People: the "People" heading and the names under the face circles were dark on the dark Photo Mode background (unreadable in Firefox); they now follow the dark look.
- Menu Paste in Sheets no longer pastes Starbase Sheets' own earlier copy after something else was copied in another app.
- Sheets: the text of a drop-down cell stops before its arrow (clipped or wrapped, and no longer spilling into the next cell over it).
- Starbase Sheets in the browser: right-clicking text you are editing in a cell or the formula
  bar shows the browser's own menu, with the selected text still selected, so Cut, Copy, Paste
  and Delete work on it (Paste too on plain http, which a page's own menu can't do).
- Starbase Sheets: a right-click shows exactly one menu. A cell with a link no longer shows its
  link card beside the cell's menu, and no link tip, note or error tip shows over a menu; the
  spelling suggestions close when the text menu opens.
- Sheets: the first edit in a new spreadsheet can be undone with Ctrl+Z. The new file is now created on the server as it was before the edit, and the edit follows as an ordinary live change.
- Sheets: Ctrl+Z or Ctrl+Y with nothing to undo or redo no longer opens a "Nothing to undo." dialog that had to be closed before the keyboard worked again. Nothing happens, as in Google Sheets.
- Sheets: Ctrl+Shift+V (paste values only) did nothing in the browser. It now pastes the copied cells' results, without their formulas, formatting or validation, and keeps the formatting and rules already on the cells pasted into.
- Opening a link while signed out (a document, a spreadsheet, a folder) now goes back to it after
  signing in, with a password, a new account or single sign-on, instead of to Drive. Only links
  to pages on the same server are followed.
- Opening the sign-in page with `?next=` while already signed in now goes straight to that page (signing in already did).
- Opening a Slides link while signed out now returns to that presentation after signing in, instead of the file list.
- Slides: on a new Title slide the subtitle box now sits 24 px below the title instead of 8 px, so the two no longer look cramped.
- Starbase Docs: in Suggesting mode, repeated Delete, Backspace, Ctrl+Delete and Ctrl+Backspace now mark the next character or word instead of re-marking the same one; the caret skips text already marked deleted.
- Drive and Photos: when the browser can't play a video or sound (for example an HEVC film in some browsers, or an MKV in Firefox), the preview now says so and offers Download, instead of showing a black box.

## [0.1.0] - 2026-11-25

The first public release: an **early preview**. It works and we use it every day, but expect rough
edges; keep your own backups (Starbase's built-in backups help) and please report what breaks.

Highlights: Google-Sheets-style spreadsheets, Google-Docs-style documents and a Drive-style home
screen in one Docker image; live editing for spreadsheets; sharing; version history; scheduled
encrypted backups (restic format) with restore; sign-in with your own login service (OIDC:
Authelia, Authentik, Keycloak); install guides for Docker, Proxmox, TrueNAS and Unraid.

### Changed
- Renamed: the suite is **Starbase**, and its apps are **Starbase Drive** (the home screen),
  **Starbase Sheets** and **Starbase Docs** (were StarDrive, StarSheets and StarDocs). Settings
  are now `STARBASE_*`; the old `STARSHEETS_*` names still work (the new one wins if both are set).

### Added
- Starbase Docs: **version history** like Google Docs (File › Version history, Ctrl+Alt+Shift+H):
  earlier versions with who saved them, named versions, show one read-only, restore it (a new
  version, nothing deleted) or make a copy. Editors only. The server now keeps every version from
  the last day, one an hour for a week, one a day after that, up to `KEEP` (now 100 by default);
  named versions are always kept. Starbase Sheets uses the same history.
- One Docker image for the whole suite, `ghcr.io/domeshifter/starbase`: StarSheets and the home
  screen at `/`, StarDocs at `/docs/`, your files as ordinary `.xlsx` and `.docx` in `/data`.
- Install guides for Docker, Proxmox, TrueNAS SCALE and Unraid ([docs/install](docs/install/)).
