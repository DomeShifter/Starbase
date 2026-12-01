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
