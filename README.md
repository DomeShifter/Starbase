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
> **Early preview (server only).** Starbase works and we use it every day, but it is
> young: expect rough edges, keep your own backups (the built-in backups help), and please
> [tell us what breaks](https://github.com/DomeShifter/Starbase/issues). Starbase Sheets is the
> most mature part; the other apps are newer. This release is the server (one Docker image, used in the browser); the Linux desktop
> app is not released yet.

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
| **Work together** | Several accounts on one server, sharing with Editor, Commenter and Viewer roles, and live co-editing in Starbase Sheets. |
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

### New in 0.4.0

- **Big jobs run on the server:** moving a big folder between server folders, or many files to the
  Bin, shows a progress card with Cancel and then Undo, and comes back after a page reload.
- **Uploads that resume:** a large upload carries on after a dropped connection or a page reload,
  and pictures you already have are found before anything is sent, so you can skip them.
- **One New window** in every app (name, where to save, a starting template) and **one Share
  window** for Drive, Sheets, Docs, Slides and Photos albums.
- **Shared with me** pages in Drive and Photos, and a notice when someone shares something with you.
- **Public links open read-only** in Sheets, Docs and Slides, with a View only badge or a Download button.
- **Settings follow your account:** view choices, compact mode, spelling and number formats are
  the same on every computer you sign in on.
- **Docs:** word count and spelling language in a bar at the bottom, synonyms on double-click, and
  Word's and Google Docs' common font names.
- **Kanban:** a home page with a small picture of each board, formatted card notes, cards that save
  themselves and a Bin for deleted cards. Notes gets a Bin too.
- **Photos:** a Colour mix and tone curve in the editor, Duplicates across the whole library with
  plainer Keep and Bin choices, and animated GIFs that play.

The full list is in the [0.4.0 release notes](https://github.com/DomeShifter/Starbase/releases/tag/v0.4.0).

### Standout features

**Whole suite**

- **Several people, one server:** each person has their own account and files; the owner adds
  people and can reset passwords. Sign in with Starbase's own accounts or single sign-on (OIDC).
- **Sharing:** Editor, Commenter and Viewer roles, for people or for anyone with
  the link, in one Share window. A Sharing view lists everything you share right now, and a
  Shared with me page lists what others share with you.
- **New from a template:** the same New window everywhere, with picture cards for templates such
  as a CV, a letter, meeting notes, a budget or a slide deck.
- **Your own folders:** each person can add extra Drive and Photos folders in Settings.
- **Version history** for every file, with named versions and restore.
- **Backups built in:** scheduled, encrypted backups (restic format), restored from the app.
- **Optional two-step sign-in** (authenticator app and backup codes) and one account menu in every app.
- **One look everywhere:** the same top bar, side menu, app switcher and Settings window in every app, and a choice of Match system, Light or Dark.
  Your settings follow your account to every computer you sign in on.
- **Search every command** with Alt+/, a picture of your own as your avatar, and a dark
  appearance for Drive.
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
  eye) that never changes the original, and a password-protected Locked folder.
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
- Spell check while you type, and a read-only page for public links.

<p align="center">
  <img src="docs/images/sheets.png" alt="Starbase Sheets: a homelab server list with power costs worked out by formulas, disk health in colour and a chart" width="800">
</p>

<img src="stardocs/app/favicon.svg" alt="" width="40" height="40" align="right">

**Docs**

- **Spell check and grammar check** as you type (red and blue underlines), with an optional
  LanguageTool server for a second grammar opinion.
- Paragraph styles and your own default styles, lists and checklists, tables, pictures with
  crop and text wrapping, drawings, charts and emoji.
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

Every push builds both apps on GitHub Actions (workflows `StarSheets` and `StarDocs`); a version
tag (`vX.Y.Z`) runs `Release`, which builds the Docker image and drafts the release notes from the
[changelog](CHANGELOG.md). To build Starbase Docs yourself:

```sh
cd stardocs
scripts/fetch-upstream.sh          # WordCraft at the pinned commit + generated Cargo.toml
cd app && trunk build --release    # site in stardocs/dist (needs about 9 GB of memory)
```

## Security and privacy

- Found a security problem? Please report it privately, as described in
  [SECURITY.md](starsheets/SECURITY.md), rather than in a public issue.
- Privacy: by default Starbase makes no outbound connections at all. Everything it can connect
  to, and when: [docs/privacy.md](docs/privacy.md).
- How release downloads are signed: [docs/code-signing-policy.md](docs/code-signing-policy.md).

## Licence

Starbase is free and open source, under your choice of the [MIT](LICENSE-MIT) or
[Apache-2.0](LICENSE-APACHE) licence. See [NOTICE](NOTICE) for the engines' licences and credits.
