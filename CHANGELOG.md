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
