<p align="center">
  <img src="starsheets/app/stardrive.svg" alt="Starbase Drive" width="64" height="64">&nbsp;
  <img src="starsheets/app/starphotos.svg" alt="Starbase Photos" width="64" height="64">&nbsp;
  <img src="starsheets/app/favicon.svg" alt="Starbase Sheets" width="64" height="64">&nbsp;
  <img src="stardocs/app/favicon.svg" alt="Starbase Docs" width="64" height="64">&nbsp;
  <img src="starsheets/app/icons/starslides.svg" alt="Starbase Slides" width="64" height="64">&nbsp;
  <img src="starsheets/app/starkanban.svg" alt="Starbase Kanban" width="64" height="64">&nbsp;
  <img src="starsheets/app/starnotes.svg" alt="Starbase Notes" width="64" height="64">
</p>

<h1 align="center">Starbase</h1>

<p align="center">
  <b>Your own office and photo suite, on your own server.</b><br>
  Drive, Photos, Sheets, Docs, Slides, Kanban and Notes in one Docker image, with your files kept
  as ordinary <code>.xlsx</code>, <code>.docx</code> and <code>.pptx</code> on your own disk.
</p>

<p align="center">
  <a href="https://github.com/DomeShifter/Starbase/releases/latest"><img alt="Latest release" src="https://img.shields.io/github/v/release/DomeShifter/Starbase"></a>
  <a href="https://github.com/DomeShifter/Starbase/actions/workflows/starsheets.yml"><img alt="CI" src="https://github.com/DomeShifter/Starbase/actions/workflows/starsheets.yml/badge.svg"></a>
  <a href="#licence"><img alt="Licence: MIT or Apache-2.0" src="https://img.shields.io/badge/licence-MIT%20%2F%20Apache--2.0-blue"></a>
</p>

> [!NOTE]
> **Preview release, server only.** We use Starbase every day for our own files, and this version is far more
> reliable and complete than the first ones. It is still growing quickly, so keep backups as you would
> for anything that matters (they are built in), and [tell us](https://github.com/DomeShifter/Starbase/issues)
> when something isn't right. Sheets is the most mature app. You use Starbase in the browser, from one
> Docker image; the Linux desktop app comes later.

<p align="center">
  <img src="docs/images/hero.png" alt="Starbase Drive, the home screen, with a homelab spreadsheet, runbook, board and slide deck" width="800">
</p>

## Why Starbase

Online office suites are convenient, until you want your files back, want to work offline, or
would rather not hand everything to someone else's servers. Starbase is one suite for files,
photos, spreadsheets, documents, presentations, boards and notes that runs on a machine you
control. It has its own look and its own way of working, designed to be easy to pick up.

| | |
|---|---|
| **Your files stay yours** | Every spreadsheet is a real `.xlsx`, every document a real `.docx` and every presentation a real `.pptx`, in a normal folder. Open them in Excel, Word, PowerPoint or LibreOffice any time. No database to export from, no lock-in. |
| **Any disk, any server** | One Docker image runs the whole suite on a home server, a NAS (TrueNAS, Unraid), a Proxmox box or a small cloud machine. |
| **Work together** | Several accounts on one server, sharing with Editor and Viewer roles (Commenter too in Docs and Slides), and live co-editing in Starbase Sheets. |
| **Photos that stay private** | Face grouping and object recognition run on your own server, off until you turn them on. |
| **Version history** | Go back to any earlier version, name the important ones, restore without losing anything. |
| **Backups built in** | Scheduled, encrypted backups (restic format) with restore from the app. |
| **Sign in your way** | Starbase's own accounts, or single sign-on through your own login service (OIDC: Authelia, Authentik, Keycloak and others). |
| **Desktop too (in progress)** | Native Linux programs that work offline on local files, or connect to your Starbase server. |

## What works today

Starbase is released as a server only. One image gives
you seven apps that share one sign-in, one set of files and one app switcher.

| App | What it is for |
|---|---|
| <img src="starsheets/app/stardrive.svg" alt="" width="24" height="24"> **Drive** | The home screen: every file and folder, with previews, search and sharing |
| <img src="starsheets/app/starphotos.svg" alt="" width="24" height="24"> **Photos** | A timeline, albums, places and people for the pictures and videos in your folders |
| <img src="starsheets/app/favicon.svg" alt="" width="24" height="24"> **Sheets** | Spreadsheets (`.xlsx`) with live co-editing |
| <img src="stardocs/app/favicon.svg" alt="" width="24" height="24"> **Docs** | Documents (`.docx`) with spelling and grammar checks |
| <img src="starsheets/app/icons/starslides.svg" alt="" width="24" height="24"> **Slides** | Presentations (`.pptx`), at an early stage |
| <img src="starsheets/app/starkanban.svg" alt="" width="24" height="24"> **Kanban** | Boards with columns, cards and checklists |
| <img src="starsheets/app/starnotes.svg" alt="" width="24" height="24"> **Notes** | Quick notes and checklists, with labels, colours and pins |

### New in 0.6.0

- **Running a server:** fuller install guides, a log that says what is wrong when Starbase can't start, and a way
  back in for an owner who forgot the password. With a full disk you can still sign in and delete files.
- **Safer work:** a file you upload keeps its original in Version history, a value typed on a slow line no longer
  lands in another row, a `.csv` keeps its numbers and dates as they were written, and Notes are saved while you write.
- **Backups:** a server connected to a folder with older backups no longer removes them, and Drive tells the owner
  when backups have stopped.
- **Docs:** templates of your own, borders and shading, columns with a preview, a spelling and grammar panel,
  colour emoji, dark pages, and downloads without the names a file carries.
- **Sheets and Slides:** a print screen that shows the pages first, and one Find bar.
- **Docs and Slides** show who else has the file open.
- **Drive:** group files by date, type or owner.
- **Photos:** a detailed world map that needs no internet, and copies of shared pictures in your own files.
- **Kanban:** fields of your own, with coloured tags on the cards.

The full list is in the [0.6.0 release notes](https://github.com/DomeShifter/Starbase/releases/tag/v0.6.0).
To update, finish the cell you are typing in, close every open Starbase tab, and follow
[Updating](docs/install/docker.md#updating). Reload any tab that was still open afterwards. Coming from 0.4.0 or older?
First wait until every open spreadsheet says Saved, then close it (from 0.5.0 on, Starbase saves them itself when it
stops).

### Standout features

**Whole suite**

- **Several people, one server:** each person has their own account and files; the owner adds
  people and can reset passwords. An owner who forgot their own makes a
  [one-time code on the server](docs/install/docker.md#the-owner-cant-sign-in). Sign in with Starbase's own accounts or single sign-on (OIDC).
- **Sharing:** Editor and Viewer roles, and Commenter in Docs and Slides, for people or for anyone with
  the link, in one Share window. A Sharing view lists everything you share right now, and a
  Shared with me page lists what others share with you.
- **New from a template:** the same New window everywhere, with picture cards for templates such
  as a CV, a letter, a report, meeting notes, a budget or a slide deck.
- **Your own folders:** each person can add extra Drive and Photos folders in Settings.
- **Version history** for spreadsheets, documents, presentations and other files, with named versions and restore (not for Kanban boards and notebooks).
- **Backups built in:** scheduled, encrypted backups (restic format), restored from the app.
- **Optional two-step sign-in** (authenticator app and backup codes) and one account menu in every app.
- **One look everywhere:** the same top bar, side menu and app switcher in every app, and a choice of Match system, Light or Dark.
  Settings holds your account, appearance, folders and backups; Sheets already has the new, searchable version.
  Your settings follow your account to every computer you sign in on.
- **Search every command** with Alt+/, and a picture of your own as your avatar.
- **Self-hosted:** one Docker image, no outside service needed. Optional extras (such as a
  LanguageTool grammar server) are yours to turn on.

<img src="starsheets/app/stardrive.svg" alt="" width="40" height="40" align="right">

**Drive**

- Any file: previews for pictures (also TIFF and camera RAW), PDFs, videos, sound, text,
  Markdown, CSV, JSON and source code, with thumbnails on the tiles.
- A music bar with a queue: Play, Play next, Add to queue and Play folder.
- Search inside documents, with Type, People and Modified filters; recent, starred, shared
  with me, folder colours, templates and a bin.
- A side panel per file with Sharing, Details, Activity (who created, edited, moved, shared or
  restored it) and Versions; Ctrl+Z for moves and renames, and many files downloaded as one `.zip`.
- Uploads (also "Upload folder") that resume after a break and offer to skip pictures you already have.
- Big moves and big Bin jobs run on the server with progress, Cancel and Undo. Folders update by
  themselves when files change, and you can drag files onto the folder tree.
- The Bin says who deleted each item and how many days are left; after 30 days it empties itself.

<img src="starsheets/app/starphotos.svg" alt="" width="40" height="40" align="right">

**Photos**

- **Face detection and grouping** that runs entirely on your own server and is off until you
  turn it on; name people, ignore strangers, mark "Not a face".
- **Object recognition (AI tags):** an optional on-server model suggests tags such as "boat" or
  "beach", and search finds pictures by them. Off by default.
- **People tools:** merge several groups at once, a "Same person?" helper, and a Faces tab per
  person.
- **Albums and shared albums**, favourites, events grouped by time and place, and a world map
  of where pictures were taken.
- A picture editor (crop, rotate, light and colour with a tone curve and Colour mix, Auto, red
  eye) that never changes the original.
- **Duplicates** across the whole library: exact copies and look-alikes, with a best copy chosen
  for you and plain Keep and Bin choices (pictures in albums or starred are never ticked).
- A Shared with me page for folders, albums and single pictures others share with you.
- Shared pictures are sent exactly as stored, including where they were taken.

<p align="center">
  <img src="docs/images/photos.jpg" alt="Starbase Photos: a grid of pictures, dark theme" width="800">
</p>

<img src="starsheets/app/favicon.svg" alt="" width="40" height="40" align="right">

**Sheets**

- Menus, toolbar and keyboard shortcuts, and live co-editing with other people.
- A large formula library, including `IMPORTRANGE` (values from another
  spreadsheet, also by named range), `QUERY`, `FILTER`, `XLOOKUP`, `ARRAYFORMULA`, `LAMBDA`,
  `REGEXMATCH` and `SPARKLINE`.
- Conditional formatting, data validation with drop-downs (multiple selections and chips),
  filters and filter views, charts and comments.
- Spell check while you type, menu rows that explain themselves, and a read-only page for public links.

<p align="center">
  <img src="docs/images/sheets.png" alt="Starbase Sheets: a homelab server list with power costs worked out by formulas, disk health in colour and a chart" width="800">
</p>

<img src="stardocs/app/favicon.svg" alt="" width="40" height="40" align="right">

**Docs**

- **Spell check and grammar check** as you type (red and blue underlines), with an optional
  LanguageTool server for a second grammar opinion.
- Paragraph styles and your own default styles, lists and checklists, tables, pictures with
  crop and text wrapping, drawings, charts and emoji.
- Opens `.docx`, and older `.doc` and `.rtf` files, which it saves as a new `.docx` beside the original.
- Suggestions you can accept or reject one by one or all at once.
- Comments with a Comments panel, pages side by side, version history, and download as Word,
  OpenDocument, Rich Text, PDF or plain text.
- A word count and the document's spelling language in a bar at the bottom, synonyms on
  double-click, and Word's and Google Docs' common fonts by name.

<p align="center">
  <img src="docs/images/docs.png" alt="Starbase Docs: a server restore runbook with headings, command lines and a table" width="800">
</p>

<img src="starsheets/app/icons/starslides.svg" alt="" width="40" height="40" align="right">

**Slides**

- Open, edit and save `.pptx` presentations in the browser, straight from Drive. One person
  edits at a time; live co-editing comes later. A public link opens the slides read-only.

<p align="center">
  <img src="docs/images/slides.png" alt="Starbase Slides: a short presentation called Why self-host? open for editing" width="800">
</p>

<img src="starsheets/app/starkanban.svg" alt="" width="40" height="40" align="right">

**Kanban**

- Boards with coloured columns, card limits, labels, due dates, checklists, card numbers and
  an archive. Boards are files in Drive, so they are shared like any other file, and an open
  board follows other people's changes. Card text is spell checked.
- Card notes with headings, bold, lists and links (pasting from a web page keeps them), cards
  that save themselves, a Bin for deleted cards, and a home page with a small picture of each board.

<p align="center">
  <img src="docs/images/kanban.png" alt="Starbase Kanban: a homelab project board with labels, due dates and checklists" width="800">
</p>

<img src="starsheets/app/starnotes.svg" alt="" width="40" height="40" align="right">

**Notes**

- Quick notes and checklists in notebooks, with labels, colours, pins, an archive, a Bin (30
  days) and search. A notebook is one `.notes` file in Drive, shared like any other file.
- An open note is saved while you write. In a checklist, press Enter to keep a row; a hidden tab does it for you.

<p align="center">
  <img src="docs/images/notes.png" alt="Starbase Notes: coloured notes with Docker Compose snippets and a monthly checklist" width="800">
</p>

The full list is in the [changelog](CHANGELOG.md), with more detail for Sheets in
[its own changelog](starsheets/CHANGELOG.md).

## Install

One Docker image runs everything: `ghcr.io/domeshifter/starbase` (Drive, Photos, Sheets, Kanban and Notes at `/`,
Docs at `/docs/`, Slides at `/slides/`, your files in `/data`, backups in `/backups`). On a Linux machine with Docker (as
root, leave out `sudo`):

```sh
mkdir -p ~/starbase/data ~/starbase/backups
sudo chown 1000:1000 ~/starbase/data ~/starbase/backups
docker run -d --name starbase --restart unless-stopped -p 8080:8080 \
  --memory 1536m --memory-swap 1536m \
  -v ~/starbase/data:/data -v ~/starbase/backups:/backups \
  ghcr.io/domeshifter/starbase:latest
docker logs starbase   # shows the setup code for the first (owner's) account
```

Then open `http://<your server>:8080` and create the owner's account with that code.

Plain `http` is fine on a home network. Some browser features, such as Paste from a menu, need `https`
(Ctrl+V works on both). To reach Starbase from outside, put it behind a reverse proxy with
HTTPS: [From outside your home](docs/install/docker.md#from-outside-your-home).

Step-by-step guides: [Docker and Compose](docs/install/docker.md) ·
[Proxmox](docs/install/proxmox.md) · [TrueNAS SCALE](docs/install/truenas.md) ·
[Unraid](docs/install/unraid.md). Backups, restoring, time zones and rebuilding a lost server are
in the [Docker guide](docs/install/docker.md); single sign-on is in
[docs/oidc.md](starsheets/docs/oidc.md).

**Desktop programs:** not released yet. The current release is the server only; the Linux desktop app (a
signed AppImage and our own Flatpak repository) is still in progress and comes in a later
release. Windows and Mac come after that.

## Roadmap highlights

Here is where Starbase is heading. Nothing below has a date: it lands when it's good enough.

| What | Status |
|---|---|
| **Linux desktop app** (signed AppImage and our own Flatpak repository): work offline on local files, or connect to your server | In progress (not in the server release) |
| **Live co-editing in Starbase Docs**, as Sheets already has | Planned |
| **Starbase Slides**: first version is out (open, edit and save `.pptx`); next comes polish and **live co-editing** | In progress |
| **Windows**, then **Mac** desktop apps | Planned |
| **Any file in Drive**: PDFs, pictures, videos and everything else, not just spreadsheets and documents | Done |
| **Photos**, with private face grouping that runs entirely on your own machine and is off unless you turn it on | Done; more to come |
| **"Open in Starbase"** from your computer's file manager: a file on your server's share opens on the server, any other opens in the desktop app | Built, ships with the Linux desktop app |

### Coming next

The next big step is the **Linux desktop release** (it is not part of the server release): one package with Starbase Drive, Sheets and
Docs (and Slides) in your app menu, opening `.xlsx`, `.docx` and `.pptx` files with a double-click,
working without a server, and able to connect to yours when you want to share. It will come as a
signed AppImage and from our own Flatpak repository.

## Built on

Starbase stands on the shoulders of the excellent open-source engines by
[storytold](https://github.com/storytold):

| Starbase app | Engine | Folder here |
|---|---|---|
| Starbase Sheets and Starbase Drive | [GridCraft](https://github.com/storytold/gridcraft) | `starsheets/` |
| Starbase Docs | [WordCraft](https://github.com/storytold/wordcraft) | `stardocs/` |
| Starbase Slides | [DeckCraft](https://github.com/storytold/deckcraft) | `slides/` |

We keep our engine changes on forks (DomeShifter/gridcraft branch `starsheets`, DomeShifter/wordcraft
branch `stardocs`, DomeShifter/deckcraft branch `starslides`) and offer useful fixes back upstream. The apps were called StarSheets, StarDocs
and StarDrive until November 2026, which is why some folders and programs still use those names.

### How Starbase is made

Starbase is written mostly by an AI (Claude, by Anthropic), working as the lead developer under the
direction of its human maintainer, who sets the goals, makes the decisions and reviews the results.
Every change goes through automated tests and a pull request, and security-sensitive changes get an
independent adversarial review before they are merged. We say this up front because you deserve to
know how the software you run is built.

## Contributing

Bug reports, ideas and pull requests are all welcome. Please read
[CONTRIBUTING.md](starsheets/CONTRIBUTING.md) and the
[code of conduct](starsheets/CODE_OF_CONDUCT.md) first.

Pull requests and `main` are built and tested on GitHub Actions (workflows `StarSheets`, `StarDocs` and `Starbase Slides`); a version
tag (`vX.Y.Z`) runs `Release`, which builds the Docker image and drafts the release page from
`docs/releases/X.Y.Z.md`, with a link to the [changelog](CHANGELOG.md). To build Starbase Docs yourself:

```sh
cd stardocs
scripts/fetch-upstream.sh          # WordCraft at the pinned commit + generated Cargo.toml
cd app && trunk build --release    # site in stardocs/dist (needs about 9 GB of memory)
```

## Security and privacy

- Found a security problem? Please report it privately, as described in
  [SECURITY.md](starsheets/SECURITY.md), rather than in a public issue.
- Privacy: Starbase sends no usage data and contacts nobody unless you set something up or ask for
  it (a web picture in a spreadsheet, for example). Everything it can connect to, and when: [docs/privacy.md](docs/privacy.md).
- How release downloads are signed: [docs/code-signing-policy.md](docs/code-signing-policy.md).

## Licence

Starbase is free and open source, under your choice of the [MIT](LICENSE-MIT) or
[Apache-2.0](LICENSE-APACHE) licence. See [NOTICE](NOTICE) for the engines' licences and credits.

## Known limits

- **Sheets, several people in one file:** when somebody else inserts, deletes or sorts rows or columns while you are
  typing in a cell, Sheets may not be able to tell where your text belongs. It then shows it to you instead of
  entering it. A cell that was still open when the page was reloaded can still land in the wrong row or column, so
  check it afterwards. Check a formula you were
  in the middle of typing too if somebody moved cells (cut and paste, or dragging), inserted copied rows or undid
  something meanwhile, or if your connection dropped: it may still point at the old cells.
- **Docs, suggestions:** a PDF or print has the text as it was before the open suggestions; every other format, and
  the small picture in Drive, has it as if they were accepted. Some things done while suggesting are not marked as
  suggestions and are in the PDF as well. In the layout: page setup, a section break, merged cells, a new column,
  and a table or footnote put in and left empty. In the text: a contents list, a checklist box or its tick, a
  link on words that were there, the paragraph break where a table was put into a paragraph, and the style old text
  takes when several paragraphs are pasted into it. A total (`=SUM`) updated after a suggestion keeps
  that sum. The other way round, a table, row or footnote that was empty before, without an automatic number either,
  and only holds suggested words is left out. A new paragraph before a table can leave an empty line.
  Rejecting a pasted table takes out its words, but leaves the empty table in the document: delete it yourself.
  Changes Word makes to table cells and formulas aren't shown yet, and the Comments panel doesn't count them. When
  two people change the formatting of the same words, that is one change under the last one's name: rejecting it
  brings back the formatting from before both. Formatting changed with Suggesting off stays. If it is the same setting
  as a suggested one (a list's level counts as the whole list), that suggestion is gone.
- **Docs, suggested table rows:** a row you add or delete while suggesting, and one that was suggested in Word, is
  marked in the file (.docx), and its card says "Add row" or "Delete row". Deleting a whole table suggests deleting
  all its rows. Docs does not colour the row itself. A row from Word with no suggestion inside its cells has no
  card: it is among the "other changes" at the end of the Comments panel, where "Go to" leads to it. If a row that
  should go still holds somebody else's open suggestion, it stays as an ordinary row; when that is refused later too,
  an empty row can be left, which you delete yourself. Reject all brings the old rows back. Not marked yet: a table
  you put in, columns, single cells, merging and splitting, and the rows of a table that you cut, or delete together
  with text around it. Marks on single cells from Word are lost when Docs saves the file, and a row moved in Word
  stays behind empty when you accept the move. Saved as .odt, .rtf or Word 2003 XML the marks on rows are lost: an
  added row stays, and a deleted one stays with its words struck out.
- **Docs, contents lists and suggestions:** a PDF or print leaves the contents list, lists of figures and tables,
  the index and page references as they stand in the document. A list that was updated while suggestions were open
  can still name a suggested heading, and its page numbers count the suggested text. Update it once the suggestions
  are settled, or tick "Update fields before printing" on the Print page: it is then made again for that print only,
  without what you changed in it by hand (of several contents lists, only the first).
- **Photos, the first pictures:** after the very first upload in Photos, "All photos" can stay empty. Your pictures
  are safe: they are in "My files". Make a new folder in Drive, or restart Starbase, and they appear.
- **Slides, the Slideshow button** starts at the slide after the one you are on. Press F5 to start at the first slide.
- **Docs and Slides have no live co-editing yet.** When two people change the same file, the second save becomes a
  "(conflicted copy)" beside it. In Slides this also happens when the other person only added a comment; in Docs
  only if your connection broke while you were writing.
