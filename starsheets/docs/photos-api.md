# Photos API (server)

The server keeps an index of the pictures in the folders where Photos is turned on, and makes
two thumbnails of each, in the background. This page is for whoever builds the Photos grid on top
of it. Code: `crates/server/src/photos/`. All routes need a signed-in person (as every `/api/files`
route).

## Turn Photos on for a folder (opt-in)

Nothing is indexed until someone turns Photos on for a folder. That covers the folder and every
folder inside it. The grid's "View as photos" switch calls this the first time.

| Call | Who may | Answer |
|---|---|---|
| `POST /api/photos/enable?folder=PATH` (or `folder_id=ID`) | anyone who may edit the folder | `{"folder", "enabled": true}`; indexing starts |
| `POST /api/photos/disable?folder=PATH` | the folder's owner (or the server's) | `{"folder", "enabled": false}`. The folder's pictures leave the index and their thumbnails are deleted. `enabled` stays `true` when a folder above it still has Photos on. |

## List the pictures in a folder

`GET /api/photos?folder=PATH` or `GET /api/photos?folder_id=ID`

| Parameter | Meaning |
|---|---|
| `folder` | The folder's path inside the storage folder, as `/api/files` lists it (`ann/Holiday 2024`). `""` = the top (only when sign-in is off, or for the owner). |
| `folder_id` | The folder's id from `/api/files` (`folder_ids`), instead of `folder`. |
| `sub=1` | Include every folder inside it too. |
| `sort` | `taken` (default: the EXIF date, or the file's modified time when there is none), `name` or `modified`. |
| `desc=1` | Newest (or Z) first. |

Who may: anyone who may view the folder (their own, or shared with them). Otherwise 403. A folder
that isn't there, or is reached through a symbolic link: 404. With Photos off for the folder, the
answer is `"enabled": false` and no photos. `can_enable` says whether this person may turn it on, and
`can_disable` whether they may turn it off.

Answer:

```json
{
  "folder": "ann/Holiday 2024", "sub": false, "role": "owner", "waiting": 12,
  "enabled": true, "can_enable": true, "can_disable": true,
  "photos": [
    { "id": "3f9a1c2b", "pid": 41, "name": "IMG_0001.jpg", "folder": "ann/Holiday 2024",
      "media": "image/jpeg", "size": 3811234, "modified": 1721000000,
      "state": "ready", "error": null, "v": "9b1e0c4d2a7f3e10",
      "taken": "2024-07-14T18:30:05+01:00", "width": 3000, "height": 4000, "orientation": 6,
      "camera": "Canon EOS R6", "labels": ["Holiday"], "gps": { "lat": 51.51, "lon": -0.12, "alt": null } }
  ]
}
```

| Field | Meaning |
|---|---|
| `id` | The file id used everywhere else (`/api/files/ID`, `/preview`, `/raw`). |
| `pid` | The index's own number for this picture. Stays the same when the file is renamed or moved. Later jobs (faces, tags, albums) will use it. |
| `state` | `pending` (not read yet), `ready`, `failed` (`error` says why), `unsupported` (HEIC, RAW, AVIF, TIFF: listed, no thumbnails yet). |
| `v` | The picture's content tag (only when `ready`). Put it in the thumbnail address. It changes when the picture changes. |
| `taken` | When it was taken (EXIF). Local time as the camera wrote it, `+HH:MM` when the camera saved its time zone. `null` when unknown. |
| `width`, `height` | As shown, with orientation applied (a portrait photo stored sideways is taller than wide). Only when `ready`. |
| `gps` | From EXIF. Given only to people who may edit the folder through their own account or a share that names them, never through a link. Everyone else gets `null`. (Whoever can download the original still gets the location inside it; taking it out for share links is a later job.) |
| `waiting` | How many pictures on the server are still waiting to be read. Ask again later to see more `ready`. |

Opening a folder also rescans it (at most every 5 s; with `sub=1` in the background, at most once a
minute), so new pictures show up without waiting for the regular rescan.

## List everything shared with me, or everything in my shared drives

`GET /api/photos?shared=with_me` or `GET /api/photos?shared=drives` (with `sort` and `desc` as above)

Every picture in one list, each once: what other people shared with me by name (folders, single
files, albums), or what is in the shared drives I am a member of. The answer is the folder listing's,
with `shared` in place of `folder`, `sub` and `role`. While something is being looked through for the
first time `reading` is true and `waiting` at least 1. `single=1` (`with_me`) gives only the files shared
on their own.

`incomplete` is true when a drive's record or one person's albums couldn't be read just now and are left
out. It says so to everyone: nobody can tell whether something of theirs is among them. When anything else
can't be read the answer is 503, never a short list. Each picture also carries:

| Field | Meaning |
|---|---|
| `role` | What I may do with this picture: `view`, `comment`, `edit` or `owner`. |
| `owner`, `owner_name` | Who shared it (`with_me`). |
| `drive`, `drive_name` | The shared drive it is in (`drives`). |
| `album` | `OWNER/ID` when I reach it only through a shared album: to look at only, with `?album=OWNER/ID`. Its `folder` is empty. |
| `ask` | `ME/ID` in my own album, for a picture I may open that is outside the folders my Photos show: ask for its thumbnail and details with `?album=ME/ID`; everything else is as for my other pictures. |

A single shared file in a folder Photos doesn't read is listed as `unsupported`, with `pid` `null`.

`GET /api/photos/shared` (the folders and albums shared with me) and `GET /api/drives` (the drives I am in)
have `incomplete` with the same meaning.

## Get a thumbnail

`GET /api/photos/thumb/ID/SIZE?v=V[&fmt=best|jpeg]`

SIZE 2560 is the viewer's screen copy (never enlarged, upright, edits applied). `fmt=best` asks for
the best format the browser said it shows (JPEG XL), anything else gets JPEG. JPEG XL copies are made
in the background after the thumbnails by the external `cjxl` program (install `libjxl-tools` on
Debian/Ubuntu, `libjxl` elsewhere; without it the server serves JPEG only and says so once in its
log). JPEG copies are made only when asked for and kept under 2 GB (least recently shown go first).
While a copy is being made the answer is 202 with `Retry-After` (the viewer shows the 1024 one).


- `SIZE` is `256` (the grid) or `1024` (the viewer). The longest side is at most that; small pictures are never enlarged.
- JPEG (`image/jpeg`), or PNG when the picture has transparency.
- EXIF orientation is already applied.
- Who may: anyone who may view the file (403 otherwise).

| Answer | Meaning |
|---|---|
| 200 | The thumbnail. |
| 202 | Not ready yet (`{"state":"pending","retry":2}`, header `Retry-After: 2`). The server moved this picture to the front of the queue and waited up to 3 s. Ask again. |
| 304 | Unchanged (`If-None-Match` with the `ETag`). |
| 400 | A size other than 256 or 1024. |
| 404 | Not a picture, `{"state":"failed","error":…}`, `{"state":"unsupported"}`, or `{"state":"off"}` (Photos isn't on for its folder). Show the file type's icon. |

Caching: with `?v=` equal to the listing's `v`, the answer is `Cache-Control: private,
max-age=31536000, immutable`, because that address names exactly these bytes. Without it, the answer is `private, no-cache`
with an `ETag`. So always use `v` in the grid. Headers as for previews: `X-Content-Type-Options: nosniff`,
the sandbox `Content-Security-Policy`, `Content-Disposition: inline`.

## Status

`GET /api/photos/status` is for the server's owner only (403 for anyone else; anyone with sign-in off):

```json
{ "queued": 120, "working": 2, "scanning": false, "folders": ["ann/Photos"],
  "pictures": { "pending": 120, "ready": 4810, "failed": 3, "unsupported": 41 },
  "made_since_start": 900, "workers": 2, "child_memory_mb": 1536, "isolation": "process",
  "watching": "rescans only (network storage)", "network_storage": true, "rescan_seconds": 600,
  "cache": { "folder": "/cache/photos", "bytes": 52428800, "cap": 21474836480 },
  "last_rescan": { "started": 1764061200, "seconds": 4.2, "files": 4974 } }
```

## Edits

A picture's edits are kept next to it in an XMP sidecar, `photo.jpg.xmp` (the name darktable,
digiKam and Lightroom use). The picture itself is never changed. The sidecar holds Adobe's
`crs:` fields (so Lightroom and darktable see roughly the same edits), the picture's stored size
and final orientation in `tiff:` fields, and Starbase's own exact copy as JSON in `starbase:Edits`.
The exact mapping (crop corners, orientation) is in docs/photos-edit.md. Anything else in the sidecar (other apps' namespaces, darktable's
history, keywords) is kept as it is. The edits' JSON is the `starbase-photo-edit` crate's `Edits`
(every field optional; unknown fields are ignored; out-of-range values are refused).

`GET /api/photos/edits/ID` (anyone who may view the picture):

```json
{"edits": {"v": 1, "exposure": 0.5, "crop": {"l": 0.1, "t": 0, "r": 0.9, "b": 1}, ...},
 "etag": "3f2a…", "writable": true, "reason": null,
 "foreign": ["darktable"], "source": "starbase", "thumb_v": "9c41…"}
```

- `etag`: `none` when there is no sidecar; send it back in `If-Match` to save.
- Edits saved by a newer Starbase (`starbase:EditsVersion` other than 1) are shown as Adobe's
  fields only and never changed (`writable: false`).
- `writable: false` with a plain-language `reason` when this person can't save here: they may only
  view, the picture's kind can't be edited yet (RAW, HEIC), the folder can't be written on the
  server, or the sidecar is a link or isn't XMP Starbase can read.
- `foreign`: other editors whose edits are in the sidecar: `darktable` (a darktable history with
  steps beyond the automatic ones it adds on import) or `crs` (Adobe Camera Raw fields Starbase
  doesn't write, or Lightroom's edits without ours).
  Starbase keeps their data but doesn't show their edits.
- `source`: `starbase` (our JSON), `crs` (imported from Adobe's fields, approximately) or `none`.
- `thumb_v`: the picture's `v` for thumbnails; it changes whenever the edits change.

Who may save: whoever may edit the picture file, including someone it was shared with on its own
(not its folder): the sidecar is part of the picture, so editing the picture includes it.

`PUT /api/photos/edits/ID` with `If-Match: <etag>` and the edits as the body (JSON, at most 16 KB):
saves them. `If-Match: *` saves over whatever is there, but only when a sidecar exists. Answers `{"etag", "thumb_v"}`. Errors: 428 without `If-Match`; 400 for invalid edits;
413 for a body over 16 KB; 403 for someone who may only view, or a folder that can't be written;
409 with the current `etag` when the sidecar changed since the etag that was sent (someone else saved
first: read again, then save). Edits that change nothing take Starbase's part out of the sidecar.

`DELETE /api/photos/edits/ID` with `If-Match`: resets the picture. Starbase's fields are taken out;
the sidecar is deleted only when nothing else is left in it. The reply's `removed` says whose edits
went: `starbase`, `crs` (edits Lightroom wrote: the app should warn before, since GET said
`source: "crs"`) or `none`.

The sidecar goes with its picture: renaming, moving, copying, deleting (to the bin) and restoring
the picture do the same to `photo.jpg.xmp`. In the bin it isn't an item of its own.

Safety: the sidecar is read only if it is a plain file of at most 256 KB (never through a link), with
at most 256 attributes on an element and 20 000 in all, and parsed without DTDs or entities, outside
the server's lock (a slow file can't hold up anyone else). It is written to a temporary file in the
same folder (keeping the old file's permissions) and renamed over the old one, only if it is still
the sidecar that was read: two saves can't both win, and another app's save in the meantime is a
409, never lost.

## Export ("Save a copy")

`POST /api/photos/export/ID`, body (every field optional, at most 16 KB):

```json
{"format": "jpeg", "quality": 90, "max_side": null, "strip_location": true, "edits": {}}
```

Makes a new file next to the picture with its saved edits (or, when `edits` is sent, with those:
same shape and checks as `PUT` edits, 400 if invalid; the picture's sidecar is never changed, so
"Save a copy" leaves the original as it was): `photo (edited).jpg` (or `.png`),
numbered when that name is taken (`photo (edited) (2).jpg`). It never replaces a file: it is
saved like an upload. Answers 201 with `{"id", "name", "folder", "path"}`. Who may: anyone who may
add files to the picture's folder (403 otherwise; 403 also for a picture they can't see). 400 for
bad settings, 409 for a kind of picture Starbase can't edit yet (RAW, HEIC), 422 with the reason
when the picture can't be exported (unreadable, too big).

- `format`: `jpeg` (transparent parts become white) or `png`.
- `max_side`: the longest side at most this (16 to 30000; never enlarged); `null` = full size.
- `strip_location` (on unless set to `false`): no GPS position in the new file.

The picture is turned upright (its EXIF orientation), rendered with the edits and encoded in the
same locked-down child process as thumbnails, one export at a time. Metadata is rebuilt, not
copied: only camera, lens, exposure settings, dates, artist and copyright from the EXIF, orientation
set to 1, and the GPS position only when `strip_location` is `false`. Nothing else comes along:
no XMP (where phones keep a second copy of the location), no MakerNotes, no embedded thumbnail. A
JPEG keeps the original's colour profile; a PNG has no metadata.

Thumbnails show the edits too: the picture is turned upright first, then rendered with them, in
the same child process and limits. A cropped picture is decoded bigger (up to 4096 pixels), so
its thumbnails stay sharp.

## Settings (environment)

| Setting | Default | Meaning |
|---|---|---|
| `STARBASE_PHOTOS_WORKERS` | 2 | Pictures read at once. Each one runs at low CPU priority and idle disk priority. |
| `STARBASE_PHOTOS_CHILD_MB` | 1536 (at least 512) | The memory limit of each child process that decodes a picture. The small picture of a PDF in Drive gets at least 1024, whatever is set. |
| `STARBASE_PHOTOS_RESCAN` | 600 on a network share, 3600 on a local disk | Seconds between full rescans (at least 30). |
| `STARBASE_PHOTOS_CACHE` | `/cache/photos` when a volume is mounted at `/cache`; else, if the storage folder is on a network share, a local per-user folder (`$XDG_CACHE_HOME` or `~/.cache`, else `/var/cache`, then `starbase/photos/<id>`); else `<storage>/.starsheets/photos-cache` (the log says which and why) | Where the index (`index.sqlite`) and thumbnails go. Always a local disk: SQLite's locking does not work on NAS shares. |
| `STARBASE_PHOTOS_NO_JXL` | unset | Set: never make JPEG XL screen copies (JPEG only). |
| `STARBASE_PHOTOS_CACHE_MB` | 20480 | The most the thumbnails may take. Past it, the least recently shown ones go first. |

Workers × child memory is kept within half of the server's memory limit (the container's
`memory.max`). The child's memory is lowered first (to 512 MB), then the number of workers (to 1).
The log says what was chosen.

The cache is never inside anyone's folder and is left out of backups. The index in it holds choices that
exist nowhere else (the folders Photos is on for, AI tags taken off, its settings), so a checked copy goes
to the settings folder about once a day (`photos-index-copy.sqlite`), and backups carry that one. When the
index is missing, or isn't the one used last (the cache folder was changed), Photos takes the newest good
copy at its start, from the settings folder, the old cache folder inside the storage folder, or the two
copies beside the index; one that was replaced is kept as `index.sqlite.moved`. Pictures changed since are
read again, and most choices made since the copy are lost. Not these: every "Delete all face data…" and the
switches of People and AI tags are written to `photos-choices.json` in the settings folder first (when that
fails, the request answers 500 and changes nothing), and each start does what the list hasn't had. Without a
readable `photos-choices.json` no copy is taken; a healthy list goes on. With copies there and none usable, or one that can't be read and may be the newest, Photos doesn't
start and tells the owner why. (`index.good-2.sqlite` is always older than `index.good-1.sqlite` beside it, so
it is passed over when the first one is good.) A damaged index is moved aside (`index.sqlite.broken-<time>`) and repaired
from the newest good copy; when every copy is damaged too, a new one is made. A copy that can't be read is
passed over when `index.good-1.sqlite` is good; else it may be the newest, and Photos doesn't start and leaves
every file as it is. It does the same when there is no room for the copy. Thumbnails of deleted pictures, or of folders where
Photos was turned off, are deleted straight away.

## Photos and NAS storage

SQLite cannot lock files on network shares (CIFS/SMB, NFS, FUSE, 9p), so the index and thumbnails
never go on one. The server checks the storage folder's file system and picks a local folder by
itself (see `STARBASE_PHOTOS_CACHE` above); the log line `Photos: index and thumbnails in ...`
says where and why. In Docker, keep the index across container rebuilds with the `./photos-cache:/cache`
volume that `docker/compose.yml` already has. If the index still can't open, the owner sees
"Photos needs a local disk for its index..." and everyone else sees "Photos isn't set up on this
server yet".

## Finding changes

One scanner thread does all scanning, and it never holds the index's lock for more than 500 files
at a time. On a local disk, inotify watches the folders where Photos is on, without following
symbolic links. On a network share (CIFS, NFS, FUSE) there is no inotify: it can't see other
computers' changes, and it would have to walk the whole tree over the network. Instead there is a
stat-only rescan every `STARBASE_PHOTOS_RESCAN` seconds, plus a rescan of a folder when it is opened.

## How pictures are read safely

The server reads each picture once, in pieces, only to hash it. Then it gives the opened file
itself (as stdin) to a child process (`starsheets-server photo-worker`), which decodes it. Before
reading anything, the child gives up what it doesn't need:

- a memory limit (`STARBASE_PHOTOS_CHILD_MB`; at least 1024 for the small picture of a PDF in Drive), 30 s of CPU, no core files, no files written, at most 8 open files, and no new privileges;
- with Landlock (Linux 5.13 and later), no file system access at all. On older kernels, or where a container's seccomp blocks it, the other limits still apply.

The child is stopped after 60 s. The format is taken from
the file's first bytes, not its name. Only JPEG, PNG, WebP and GIF (first frame) are decoded. Width
and height are checked from the header before decoding: at most 30000 pixels a side, 50 million
pixels (150 million for JPEG, which is decoded scaled down). A crash is one `failed` picture, never
the server.

## Albums and Places

Albums are virtual (one small JSON file per person next to the server's other settings, holding file ids). An album only shows a picture to someone who may see it. Code: `crates/server/src/photos/albums.rs`. All routes need a signed-in person.

| Call | Answer |
|---|---|
| `GET /api/photos/albums` | `{"albums": [{"id", "name", "count", "cover": {"id", "v"}, "files", "at", "cover_album"}]}` (`count` = pictures I can see; `at` = `ME/ID`, the address that shows me all of them, only when signed in; `cover_album` = the album to ask for the cover's thumbnail by, when the thumbnail is only given with `?album=`) |
| `POST /api/photos/albums` `{"name", "files"?}` | `{"id", "name", "count", "there", "left"}` (the last two as for `/add`) |
| `GET /api/photos/albums/ID` | `{"id", "name", "photos": [as the folder listing], "waiting"}`, newest first |
| `POST /api/photos/albums/ID/rename` `{"name"}`, `/add` `{"files"}`, `/remove` `{"files"}`, `/delete` | `{"id", "name", "count"}` or `{"deleted": true}`; the pictures stay where they are |
| `GET /api/photos/places` | `{"places": [{"name", "count", "cover"}]}`: pictures with a GPS position I may know (same rule as `gps` above), grouped by the nearest town of 25,000+ people within 80 km (bundled GeoNames list, CC BY 4.0, no network), else by position rounded to 0.1 degree (`52.1°N, 0.2°E`) |
| `GET /api/photos/places?place=NAME` | `{"place", "photos", "waiting"}` |
| `GET /api/photos/map` | `{"map": {"version", "level", "name", "credit", "link", "sizes"}}`: the detailed world map this server draws itself, or `{"map": null}` (no map file, or `STARBASE_MAP_TILES` is set) |
| `GET /api/photos/map/VERSION/Z/X/Y.png?px=640` | a picture of it, 512 (default) or 640 pixels wide, meant for 512 points; Z 0 to 17. Kept by the browser for good: another map or another way of drawing has another VERSION |
| `GET /api/photos/map/VERSION/Z/X/Y.names` | `{"names": [{"name", "x", "y", "kind", "rank", "from"}]}` on one piece (Z up to `level`; x and y 0 to 4095; kind 0 country, 1 region, 2 town). 202 = busy, ask again; 409 = another map is in use now, ask `/map` again |
| `GET /api/photos/events` | `{"events": [{"id", "name", "count", "cover"}], "waiting"}`: pictures I may see, with a capture time, grouped into runs: a new event after a gap of 6 h or more, or a jump of more than 50 km between pictures whose position I may know; fewer than 5 pictures is no event. Named `Whitby · 3–5 Aug 2026` (nearest town) or `Sunday 3 Aug 2026`. Computed on every request, nothing stored; newest first |
| `GET /api/photos/events?event=ID` | `{"event", "id", "name", "photos", "waiting"}` (ID = the first picture's capture time). "Save as album" = `POST /api/photos/albums` with these picture ids |

`/add` also answers `added` and `ids` (what went in), `there` (how many of the others were in the album already,
as I see it) and `left`: a sentence for each reason why the rest weren't added, or null. `left_by` has the same as numbers: `{cause: how many}`, the causes `away`, `drive`, `view_only`,
`not_in_photos` and `full`. Each picture counts once. An album holds at most 20,000 pictures: when it is full the
rest stays out, as `full`. One request may name at most 20,000 pictures (`files`); one with more is refused whole
(400) and changes nothing, so send a bigger choice in pieces.

## Shared albums

An album's owner can let named people on this server in, as **Manager**, **Editor** or **Viewer**
(`server/src/photos/shared_albums.rs`). The member list is kept inside the album. The owner is
always a Manager and can't be removed or changed.

- `GET /api/photos/albums` also returns `"shared"`: albums other people shared with me
  (`id`, `name`, `owner`, `owner_name`, `role`, `count`, `cover`).
- `GET /api/photos/albums/OWNER/ID`: the album with `role`, `members`, `show_places`,
  `show_names` and its `photos` (the `folder` of each is blank for guests). For the album's owner a picture they have by the album only
  has `"album": "OWNER/ID"` and a blank `folder`; ask for its thumbnail and details with `?album=OWNER/ID`. One they may open
  but not change has their own `role` in it, and one outside the folders their Photos show has `"ask": "OWNER/ID"`.
- `POST /api/photos/albums/OWNER/ID/ACT`: `star` (anyone in it, my own star), `add` and
  `remove` (Editor; only my own pictures or ones I can edit, never view-only ones from a third person or locked ones;
  removing keeps the file; `add` with `"undo": true` puts back what you took out yourself within the last day, as put in by whoever had put it in, all of it or nothing: 409 when the album has changed since), `rename` and `members` `{"people": {username: role or "remove"}, "link": bool}` (Manager; both saved together or neither, `link` only by the owner; the older whole list `{"members": [[username, role]]}` still works), `delete` and
  `settings` `{"show_places", "show_names"}` (the owner only).
- The **album pass**: `thumb/ID/SIZE?album=OWNER/ID`, `info/ID?album=OWNER/ID` and
  `faces/ID?album=OWNER/ID` open a picture to a member only while it is in that album. The pass is
  used nowhere else: Drive lists, search, zip downloads and a guest's own Timeline, Places,
  People and Events never show these pictures.
- A picture stays in a shared album while its owner or the person who added it may still open
  it (whichever folders they chose for their own Photos), so a picture moved to the Locked folder or the Bin drops out for everyone. Everyone in the
  album sees it when one of those two can edit it. For a picture in another account's files that means: shared
  with them as "Can edit", by name or link, for the server's owner too. One they can only view shows to the people who
  can open it with their own account, with its place only if they may know that anyway. The album
  itself, `members` with somebody new, `members` and `settings` that switch the link on, and `add`
  to a shared album answer with `"note"`: a sentence saying how many of the pictures you put
  in yourself that is about, or null. Someone who can edit such a picture and adds it again passes
  it on to everyone; `note` says so. `count` in the answers is the pictures you see in it yourself. Unknown
  album, not a member, picture not in the album: always the same 404.
- Places and face names are shown to guests unless the owner turns them off for the album;
  folders are never shown. Removing an account takes it off every member list.

## AI tags (worker)

Off by default (index setting `ai_tags`, switched by the API below). When on, the face worker's thread also suggests tags once faces have nothing to do (never both at once; same low priority and `STARBASE_ML_THREADS`). Needs a build with `--features ml`, the chosen SigLIP 2 picture model in `STARBASE_ML_MODELS`, and a word file. A missing picture model is downloaded by the server once AI tags are on (the pinned release file, size and SHA-256 checked; an outgoing HTTPS request; tried again after an hour if it fails). By default the worker fetches `tag_words.bin` once into the models folder from this project's release on GitHub (an outgoing HTTPS request, 1.7 MB) and checks its pinned SHA-256; a copy with another checksum is fetched again. `STARBASE_TAGS_WORDS` names another word file instead: a path (`STARBASE_TAGS_WORDS_SHA256` optional), or an `https://` address fetched once into the models folder (`STARBASE_TAGS_WORDS_SHA256` required). No usable word file: the worker logs that once and does nothing. How the models and the word file are made: `scripts/photos-models/README.md`.

Word file: a header line `starbase-tag-words 1 <words> 768`, one word per line, then each word's fingerprint (768 little-endian 32-bit floats per word, same order).

## AI tags (API)

AI tags are kept in the index, apart from people's own labels (which stay in the XMP sidecar). An AI tag becomes a label only when someone presses "keep". Code: `crates/server/src/photos/tags_api.rs`. All routes need a signed-in person.

| Call | Answer |
|---|---|
| `GET /api/photos/tags` | `{"on", "can_toggle", "model": "standard" or "light", "models": [{"key", "name", "size", "have", "current"}], "can_download", "download": {"busy", "file", "got", "total", "error"}, "note", "missing", "progress": {"done", "all", "tags"}}`. `download`, `missing` and `can_download` are for the server's owner only (others get `null`, `[]`, `false`). The download state is shared with the face models: one download runs at a time |
| `POST /api/photos/tags` `{"on": bool}` and/or `{"model": "standard"\|"light"}` | The owner only (403 otherwise); the same answer as `GET`. Turning on starts the model download when the file is missing (an outgoing HTTPS request, see above) |
| `POST /api/photos/tags/models` | The owner only: download the picture model now; the same answer as `GET` |
| `GET /api/photos/tags/FILE` | `{"on", "tags": [{"word", "score"}]}`, best first, for a picture the caller may see (403 otherwise). Empty while AI tags are off |
| `POST /api/photos/tags/FILE/remove` `{"word"}` | The tag is wrong: it goes for good, never suggested for that picture again (by any model). Needs the right to edit the picture. `{"tags": [..]}` left; 404 when the word is not one of the picture's tags |
| `POST /api/photos/tags/FILE/keep` `{"word"}` | Adds the word to the picture's labels (its sidecar, the same save as the Info panel's, so a sidecar that changed meanwhile gives 409) and takes it off the suggestions. `{"labels": [..], "tags": [..]}`. A word that is already a label (any case) is only taken off the suggestions |
| `GET /api/photos/info/ID` | gains `"ai_tags": [{"word", "score"}]` (`[]` while off), next to `"info"` (their labels), never mixed with it |
| picture lists (folder, everything) | each picture that has AI tags gains `"ai": ["word", ..]` (only while AI tags are on): the search box can match them like labels |

Tags belong to a picture's content, and every answer is limited to pictures the caller may see right now, so nobody reads tags of a picture they cannot open. The progress counts are for the whole server. Removed tags are kept per picture; a model switch tags the pictures again with the other model.

## People (faces)

Off by default. The server owner turns it on in Photos › People (`POST /api/photos/faces {"on": true}`), or `STARBASE_PHOTOS_FACES=on|off` decides. Needs a build with `--features ml` (ONNX Runtime) and the model files in `STARBASE_ML_MODELS` (default `<photos cache>/models`): `face_detection_yunet_2023mar.onnx` (YuNet, MIT) and `glintr100.onnx` (AuraFace v1, Apache-2.0) or, with `STARBASE_FACES_MODEL=sface`, `face_recognition_sface_2021dec.onnx` (Apache-2.0). `STARBASE_ML_THREADS` sets the ONNX threads (default a quarter of the cores). Faces, embeddings and names are kept in the photo index in the cache folder, never in anyone's folder. A name is per account: only the account that gave it sees it (someone else who can see the same picture sees the face unnamed, or with their own name).

- `GET /api/photos/faces`, `POST /api/photos/faces {"on"}` (owner): on/off, missing model files, progress.
- `GET /api/photos/people`: named `people` and unnamed `groups` (the first 300; `?groups=N` asks for more, `groups_total` is how many there are; a face with no person and no group is a one-face entry `f<face id>` that opens, names, merges and assigns like a group), each `{"id", "name", "count", "cover": {"id", "v", "box"}}`; only faces in pictures I may see.
- `GET /api/photos/people/ID`: its `faces` and `photos`.
- `POST /api/photos/people/ID/name {"name"}`, `/merge {"into"}`.
- `POST /api/photos/people/ID/remove`, `/ignore`, `/notface`, `/confirm` with `{"faces": [..]}`
  (at most 500; `remove` also takes `"photos"` and `"move_to_name"`), and `people/faces/ignore`,
  `/notface`: what they change is put down first (person, given or matched, group, question,
  hidden, confirmed). They answer `"changed"`, `"left"` (faces that had changed meanwhile and were
  left alone), `"theirs"` and `"record"`. `"theirs"` is how many of `left` stayed because another account
  that has the same picture named their person: `/ignore` always leaves those, `/remove` and
  `/notface` only while the caller has not named that person too (`/notface` without `faces`, the whole person, always leaves them). No name or account is given. `"send"` (1 to 64 letters and digits) is the page's own name for the action:
  sent again it is not done twice and gets the first answer.
- `POST /api/photos/people/undo {"sends": [..]}`: undoes the caller's actions with those names.
  `{"back", "left", "yes", "early"}`: faces put back exactly as they were; faces left alone because
  somebody or the grouping changed them since, or because the person they would go back to only had
  them through a merge, move or answer that somebody asked to undo meanwhile (also when that Undo was
  refused); how many of `left` are a "Yes, this is Sam" that stays because nothing else says any more
  that it is Sam; actions that hadn't arrived, which will then not
  be done (409 "That was undone already."). Undo of one undone already is fine.
- A confirmed face stays with its person: grouping leaves it alone. A confirmation that doesn't say
  whom it was about (from before card 666, or back from the decisions file) counts on a face given
  by hand only; on a guess it is asked again. Taking it away or marking it
  ends the confirmation. `/ID/take` and `/ID/unconfirm` (before card 666) answer 409.
- `POST /api/photos/people/merge {"ids": [ID, ..], "into": ID}`: several people, groups and
  one-face entries into one, as ONE merge (all or nothing; a person among `ids` is kept when
  `into` is a group). Answers `{"person", "merge", "pictures", "left", "theirs"}`: `left` (the same number
  as `theirs`) people stayed apart because another account gave them and the kept person two different
  names; 409 when nothing is left to join. `/ID/merge` and a "Same
  person?" yes also answer `"merge"`. Every merge is recorded (`merges` table, never deleted).
- `POST /api/photos/people/merges/ID/undo`: undoes the caller's latest merge (404 for someone
  else's; 409 "Can't undo: …" when a newer merge exists, it was undone, or its faces were all
  moved by hand since). Faces moved or confirmed since, or with a person another account named since,
  stay where they are. A `"record"` of the
  calls above is undone the same way, in any order. Answers `{"person", "back", "left"}`.
- `GET /api/photos/people/ID/alike`: every other entry the caller may see, most alike first:
  `[{"id", "name", "count", "cover", "sim"}]` (cosine of mean face embeddings, at most 2000).

## Descriptive search (card 144)

Off by default (index setting `ai_describe`); only the owner switches it (`POST /api/photos/tags` `{"describe": true}`), and it needs AI tags on. Turning it on starts the download of SigLIP 2's text model (1.13 GB, this project's release) and its tokenizer (34 MB, pinned Hugging Face revision): outgoing HTTPS requests, size and SHA-256 checked, one download at a time with the other models. The text model is loaded on the first search, checked against the word file's own fingerprints, and dropped after 5 minutes without searches. `POST /api/photos/tags/describe` `{"q": "red car at night", "v": ["<v>", …]}` ranks the caller's own pictures (their list's `v`s) by the stored picture fingerprints: `{"q", "found": [{"v", "score"}]}`, best first, at most 300, cosine at least 0.06. 409 while off; 503 while the text model is missing, downloading or failed its check. Off: nothing changes (tag-word search as before).
