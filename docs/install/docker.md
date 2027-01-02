# Install Starbase with Docker

Starbase is one container, `ghcr.io/domeshifter/starbase`. It holds Starbase Sheets
(spreadsheets) with Starbase Drive (the home screen with your files) at `/`, Starbase Docs
(documents) at `/docs/`, Starbase Slides (presentations) at `/slides/`, and the small server that keeps your files. It runs on any 64-bit Linux
machine with Docker, Intel/AMD or ARM (a Raspberry Pi 4 or 5 works). Other guides:
[Proxmox](proxmox.md), [TrueNAS SCALE](truenas.md), [Unraid](unraid.md).

Settings start with `STARBASE_`. Older guides used `STARSHEETS_` (the suite's earlier name): those
names still work, and when both are set the `STARBASE_` one wins.

| What | Where |
|---|---|
| Web page | port `8080` in the container |
| Your files (`.xlsx`, `.docx`, versions, accounts) | `/data` in the container |
| Backups (optional, recommended) | `/backups` in the container: best another disk or share |
| Photos' list of pictures and previews | `/cache` in the container, on a disk of the machine itself. Needed when your files are on a NAS share: Photos can't keep its list there. Otherwise optional: without it the list is kept in the data folder |
| One server per data folder | never point two Starbase servers (or two containers) at the same data folder: each keeps its own unsaved lists and they would overwrite each other |
| User the server runs as | `1000` (named `starbase` inside the container; change with `--user`, see below) |

**`sudo` or not:** the commands below use `sudo` where they need root. If you are already root
(a Proxmox container, a minimal Debian, a NAS shell) and there is no `sudo`, leave the word out:

```sh
sudo chown 1000:1000 ~/starbase/data    # as a normal user
chown 1000:1000 /root/starbase/data     # as root, no sudo
```

## Quick start: `docker run`

Make a folder for your files and one for backups (best on another disk; any folder works to
start with), give both to user 1000, then start Starbase:

```sh
mkdir -p ~/starbase/data ~/starbase/backups
sudo chown 1000:1000 ~/starbase/data ~/starbase/backups
docker run -d --name starbase --restart unless-stopped -p 8080:8080 \
  --memory 1536m --memory-swap 1536m \
  -v ~/starbase/data:/data -v ~/starbase/backups:/backups \
  ghcr.io/domeshifter/starbase:latest
docker logs starbase   # shows the setup code
```

Open `http://<your server>:8080`. Keep `--restart unless-stopped`: the server restarts itself
when the owner moves where files are kept. The `--memory` cap stops one enormous file from
pushing the whole machine into swap; leave it out if you prefer.

Forgot the `chown`? The container stops, and `docker logs starbase` says
`Starbase can't start: it can't write in /data`: run the `chown`, then `docker start starbase`.
More under [Starbase doesn't start](#starbase-doesnt-start).

## Docker Compose

Download [docker/compose.yml](../../docker/compose.yml) into an empty folder, then:

```sh
mkdir starbase-data photos-cache && sudo chown 1000:1000 starbase-data photos-cache
docker compose up -d
docker compose logs starbase   # shows the setup code
```

The compose file already has the memory cap, and the optional settings written in as comments:
your own setup code, the web address used from outside, and a backups folder. Compose names the
container `<folder>-starbase-1`, so use `docker compose logs starbase` (run in that folder), not
`docker logs starbase`.

## First sign-in

The first visit makes the **owner's** account. The server asks for a **setup code**, so that
nobody else on your network can claim the server first:

- By default a random code is printed in the log on first start: `docker logs starbase`, or
  `docker compose logs starbase` with Compose. Look for `setup code:`.
- Or choose your own with `-e STARBASE_PASSWORD="a-long-code-only-you-know"` (12 characters or
  more; the server refuses to start with a shorter one). It isn't needed once the owner exists.

Everyone with an account has a folder of their own in the data folder. Files that are in the data
folder already go into the owner's when that account is made. If another disk or folder with files is
connected inside `/data` (say `-v /mnt/films:/data/films`), Starbase can't move those and says so instead
of making the account. Take that `-v` or `volumes` line out, recreate the container and make the account;
then connect the folder as in
[Separate Starbase Drive and Photos locations](#separate-starbase-drive-and-photos-locations).

The owner then adds other people (avatar › People), or turns on sign-up. Everyone signs in with a
username and password kept on your server.

### The owner can't sign in

Forgotten the owner's password, or lost the phone for two-step sign-in? Make a one-time code on the
server. This needs 0.6.0 or newer, so [update](#updating) first: an older one doesn't know
the command and would start a second server on your files.

1. On the server:

   ```sh
   docker exec starbase starsheets-server way-in           # docker run
   docker compose exec starbase starsheets-server way-in   # Compose, in its folder
   ```

   In a console of the container itself, type only `starsheets-server way-in`. With more than one
   owner, put the username behind it.
2. On Starbase's sign-in page, choose **Run this server and can't get in? Use a code from the server.**
3. Type the code and, twice, a new password.

The code works once, for 15 minutes, and only for an owner; a new code replaces the one before it.
Using it turns two-step sign-in off (turn it on again afterwards) and signs out your other devices.
Your files, and a [single sign-on](../../starsheets/docs/oidc.md) link, stay as they are; when there is a
link, Starbase shows whose it is, so you can remove one that isn't yours. If your reverse proxy asks for a
sign-in of its own, that comes first; or open Starbase by its address at home.

"Too many tries"? Wait a minute. Behind a reverse proxy that isn't named in `STARBASE_TRUSTED_PROXY`
everybody shares one limit, so somebody else's tries count too: name it, or use the address at home.

Somebody else who can't sign in: the owner sets a new password in avatar › People.

### Sign in with your own login service

Already run a sign-in service such as Authelia, Authentik, Keycloak or Pocket ID? Starbase can
use it (OpenID Connect) alongside its own passwords: see
[starsheets/docs/oidc.md](../../starsheets/docs/oidc.md).

## Separate Starbase Drive and Photos locations

In the browser, open **Settings → Photos** to choose a folder inside Starbase Drive as
your Photos library. With a separate library, the Photos folder tree and features
such as People and Moments use that library. The Starbase Drive tree still lets you
browse your other images and videos.

An administrator can also assign Docker bind mounts to an individual account.
Create the account first. To assign a mount for an account called `ann`:

1. Add a bind mount in Compose from your storage directory to
   `/data/ann/starbase-mounts/Library`. Give the container's user access to the
   source directory. Use a dedicated target here and keep other mounts out of
   its subtree.
2. In the data volume, add a `mount_account` field to
   `.starsheets/people/ann.json`, preserving its other settings. Keep the
   existing field if present. Otherwise generate a new value with
   `openssl rand -hex 16`. Make changes to preference files while Starbase is
   stopped so writes from the app cannot overwrite them.
3. Add the assignment to `.starsheets/mounts.json` in the same data volume,
   preserving entries for other accounts. Substitute the account key from step 2.

   ```json
   {
     "<mount_account>": {
       "library": "ann/starbase-mounts/Library"
     }
   }
   ```

4. Recreate the container with Compose. Sign in as the assigned account and
   choose the mount in **Settings → Photos**. Select **Same as Starbase Drive** to
   use one location for both.

Starbase includes mounted files in its backup. The browser's Restore command
skips private mount folders. Restore them with restic to staging storage, then
copy them back to the original private mount with the container stopped.

### Extra folders and Starbase's own backup

Starbase's daily backup (Settings → Backups) covers every account's files, and by
default also each extra folder you connected in `mounts.json`, **except** folders
that are network shares (`cifs`, `smb3`, `nfs`, `nfs4`, read from the container's
mount table): a NAS usually keeps its own snapshots, and a large share could fill
the backup disk. The owner can switch each folder on or off under
**Settings → Backups → Extra folders** ("<account> › <name>"). The choice is kept
in `.starsheets/mount-backup.json` (`{"<account>/starbase-mounts/<name>": true|false}`);
`mounts.json` itself is unchanged and keeps its plain string entries. Each backup
records which extra folders it included (`last.folders` in `GET /api/backup`).

## Backups

Starbase backs itself up once a day, encrypted, to the folder mounted as `/backups`. It keeps the
last 7 days, 4 weeks and 12 months.

1. **Mount a backups folder** (the Quick start already does). Best on another disk or a NAS
   share than your files. (Settings says that the data folder won't last? First
   [copy your files out](#a-folder-that-wont-last): these commands remove the container.)
   To add one to a container that is already running, make the folder,
   give it to user 1000, and recreate the container with both `-v` lines (your files stay in the
   data folder):

   ```sh
   mkdir -p /mnt/backup-disk/starbase-backups
   sudo chown 1000:1000 /mnt/backup-disk/starbase-backups
   docker stop -t 30 starbase && docker rm starbase
   docker run -d --name starbase --restart unless-stopped -p 8080:8080 \
     --memory 1536m --memory-swap 1536m \
     -v ~/starbase/data:/data -v /mnt/backup-disk/starbase-backups:/backups \
     ghcr.io/domeshifter/starbase:latest
   ```

   With Compose: make the folder and give it to user 1000 (the first two commands above), remove the
   `#` in front of the `/backups` line in `compose.yml` and put your folder there, then
   `docker compose up -d`.

   Don't skip this step: without a mounted folder the backups would be written inside the container and be
   gone after the next update, so Starbase refuses that.
2. **As the owner:** avatar › Settings… › Backups, check the folder (`/backups` is filled in), pick the hour
   and press **Set up backups**. The first backup starts straight away (within a minute); after
   that it runs daily at the hour you chose. Pick an empty folder. If the folder already holds backups you
   still need, read [the warning below](#server-lost-rebuild-from-a-backup) first: this server would
   delete some of them.
3. **Keep the recovery key** (Show recovery key › Copy or Download) somewhere other than this
   server. Backups can't be opened without it.

**Time zone.** The hour is the server's time, and the dialog shows which zone that is, e.g.
"server time (Etc/UTC)". The container uses UTC unless you give it your zone: add
`-e TZ=Europe/London` to the `docker run` (with Compose, `TZ: "Europe/London"` under
`environment:`), using your own zone name. Check the dialog afterwards to see it took.

**"Starbase can't tell whether that folder lies outside its own files"**: a new backup folder has to lie
outside the data folder, and Starbase reads `/proc/self/mountinfo` to check that. The message means it
could not (`/proc` is not there in a bare chroot, for example); the server's log has the reason. Run
Starbase in its container or as an ordinary service. Backups that are set up already go on.

**Restoring files.** Restore (same dialog) copies files from a backup into a new folder, "Restored
from backup <date>", so nothing is overwritten. The folder appears when everything is in it; if the
server stops before that, nothing is restored. A file whose data in the backup is missing or damaged
is left out, and all the others come back; the file "Not restored.txt" in the folder names every one
that was left out (if it can't be written, the page says so and the names are in the server's log). Under **Whose files** the owner picks their own,
one other person's, or everyone's.

**Shared drives.** A restore leaves out every shared drive you are not in, also for the server's
owner, and says how many were left out. A drive you are a Manager of can be picked under **Whose
files**; its files come back into a new folder in that drive.

- When a drive's Managers' accounts are removed, the member who joined first becomes its Manager;
  when nobody is left in it, the server's owner does, and can then restore it.
- When the server itself is lost, rebuild it from a backup as below: accounts, drives and who is in
  them come back together, so every drive's members have it again.
- A drive that was deleted, or whose member list is damaged, can't be restored in the app. Someone
  with access to the machine and the recovery key puts it back by hand, as below.

### Put a deleted shared drive back

A shared drive is the folder `+<id>` in the data folder; its name and its members are in the file
`.drive.json` inside it. With that folder back in its place the drive is there again for everyone who
was in it when the backup was made (not for accounts removed since).

1. Find a backup from when the drive still held its files, and take the drives out of it:

   ```sh
   restic -r /mnt/backup-disk/starbase-backups snapshots
   restic -r /mnt/backup-disk/starbase-backups restore <backup> --target /tmp/drives --include '/starbase/+*'
   grep -oH '"name": *"[^"]*"' /tmp/drives/starbase/+*/.drive.json      # which folder is which drive
   ```

2. Stop Starbase, copy the drive's folder into the data folder, give it to Starbase's user and start
   again:

   ```sh
   docker stop starbase
   ls -d ~/starbase/data/+<id>      # must say there is no such folder
   sudo cp -a /tmp/drives/starbase/+<id> ~/starbase/data/
   sudo chown -R 1000:1000 ~/starbase/data/+<id>
   docker start starbase
   ```

   When the folder is still there and only its member list is damaged, copy just that file:
   `sudo cp /tmp/drives/starbase/+<id>/.drive.json ~/starbase/data/+<id>/`, then the last two lines.
3. Then check the drive's members: someone taken out since the backup is in it again.
4. Delete `/tmp/drives`: it holds the files of every shared drive.

### With restic, without Starbase

The backups are a standard [restic](https://restic.net) repository, so restic can open them even
if Starbase is gone:

```sh
restic -r /mnt/backup-disk/starbase-backups snapshots              # list the backups
restic -r /mnt/backup-disk/starbase-backups restore latest --target /tmp/sb
```

restic asks for the password: type the recovery key exactly as shown, dashes included (or set
`RESTIC_PASSWORD='xxxx-xxxx-…'` first). The files land under `/tmp/sb/starbase/<username>/…`,
one folder per person; `/tmp/sb/starbase/` also holds the accounts and versions (hidden
folders).

### Server lost? Rebuild from a backup

The restored `starbase` folder is a complete data folder: use it as the new `/data` and everyone's
accounts, passwords and files come back.

**With Starbase 0.5.0 or older, don't connect the new server to the old backups folder while you still need
what is in it.** After each backup those versions thin out *every* backup in the folder, also those another
server made: of each day only the newest stays, then the last 7 days, 4 weeks and 12 months. So the first
backup of a new, nearly empty server can delete the good one from that morning, for good. From 0.6.0 on, a
backup only thins out the backups of its own server. A new, empty backups folder, as in step 4, is right with
every version.

1. On the new machine, install Docker and restic, and reach the old backups folder (the disk or
   share). Don't start Starbase yet.
2. Say where everything is (use your own paths), and list the backups:

   ```sh
   DATA=~/starbase/data                        # the new data folder: empty, or not there yet
   RESTORED=~/starbase/restored                # not there yet; needs room for all your files
   BACKUPS=/mnt/backup-disk/starbase-backups   # the old backups
   OWNER=1000:1000                             # Unraid: 99:100, TrueNAS: 568:568
   sudo restic -r "$BACKUPS" snapshots
   ```

   With the [Proxmox guide](proxmox.md) the data folder is `/srv/starbase`. You are root there, so leave out
   `sudo`. `RESTORED` can be on any disk with enough room.

   Pick the last good backup: usually the newest, but if a new server has already backed up into this
   folder, one from before that.
3. In the same terminal, put the ID of that backup in the first line, then paste the whole block. It
   restores beside the data folder and then copies the files in, so for a while they take up room twice.
   It never writes into a folder that already holds something, and when a step fails it stops and says why:

   ```sh
   BACKUP=1a2b3c4d
   (
     stop() { echo "Stopped: $1" >&2; exit 1; }
     if [ "$(id -u)" = 0 ]; then as_root() { "$@"; }; else as_root() { sudo "$@"; }; fi
     [ -n "$DATA" ] && [ -n "$RESTORED" ] && [ -n "$BACKUPS" ] && [ -n "$OWNER" ] || stop "do step 2 in this terminal first."
     as_root test ! -e "$RESTORED" || stop "$RESTORED is already there. Delete it or choose another place."
     as_root mkdir -p "$DATA" || stop "can't make $DATA."
     inside=$(as_root ls -A "$DATA") || stop "can't look into $DATA."
     inside=$(printf '%s\n' "$inside" | grep -vxF lost+found)
     [ -z "$inside" ] || stop "$DATA is not empty."
     as_root restic -r "$BACKUPS" restore "$BACKUP" --target "$RESTORED" || stop "the restore failed. $DATA is still empty."
     as_root test -d "$RESTORED/starbase" || stop "there is no starbase folder in that backup."
     as_root cp -a "$RESTORED/starbase/." "$DATA/" || stop "copying failed. Empty $DATA before you try again."
     as_root chown -R "$OWNER" "$DATA" || stop "can't give $DATA to $OWNER."
     echo "Ready: start Starbase."
   )
   ```

   If it stops during or after the restore, delete `RESTORED` before you try again: it may hold half a
   backup. If it says that `RESTORED` is *already there*, the block did not make it: look what is in it
   first, or choose another place.
4. In the same terminal, make a new, empty backups folder that Starbase can write in (use your own path):

   ```sh
   sudo mkdir -p /mnt/backup-disk/starbase-backups-new
   sudo chown "$OWNER" /mnt/backup-disk/starbase-backups-new
   ```

   Then start Starbase the way your install guide does (Unraid, TrueNAS: in the app's settings), with
   the `DATA` folder as `/data` and this new folder as `/backups`.
   The log says `Sign-in is on (N accounts)`; sign in with your old username and password.
   Photos starts with the copy of its list from the backup: which folders it is on for, people's names, albums
   and its settings are as they were when the backup was made. It then makes the previews again, which can
   take hours for a large library.
5. The backup settings and recovery key are not part of the backup, so set backups up again:
   avatar › Settings… › Backups › **Set up backups**. You get a new recovery key: keep it, and keep the
   old key as long as you keep the old backups.
6. When all your files are there, delete the `RESTORED` folder: it holds everyone's files.

To go on in the old folder all the same, first copy that whole folder to another place. Then use it as
the `/backups` folder, give it to Starbase's user (`sudo chown -R "$OWNER" <folder>`), and in step 5 tick
**That folder has backups from before** and type the old key.

(Don't set up a fresh owner on an empty server and use Restore in the app for this: accounts and
shared drives don't come back that way.)

### Adding or taking away the `/cache` folder

You can add a folder at `/cache` later, choose another one, or take it away. Photos keeps its list of
pictures there: the folders it is on for, AI tags you took off, faces and its settings. If the list isn't in
the new place, or an older one is still there, Photos takes the newest good copy it finds in the data folder.

- That copy is usually from the last night, so a choice made in Photos since then may have to be made again.
  To lose nothing, stop Starbase, copy everything from the old cache folder to the new one, and start it again.
- Face data that was deleted after the copy was made stays deleted, and People and the AI tags are on or off
  as you left them. That is kept in `.starsheets/photos-choices.json` in the data folder. If Photos needs a
  copy and can't read that file, it doesn't start and tells the owner; bring the file back from a backup. Or
  move every file the message names to another folder, also the list itself, or Photos may not start with an
  empty list.
- Coming from a version without that file, Photos makes it at its first start. If that start already needs a
  copy, only "Delete all face data…" for everyone is still known, and only if somebody had been named. Look in
  Photos › People then, and delete the face data again if it is back.
- If you restore a whole older backup, that file is as old as the backup: face data deleted since then comes
  back with it, so delete it again. AI tags deleted since the copy can come back too.
- The previews are made again. That can take hours for a large library.
- A list of several GB takes some minutes. Starbase works meanwhile, and Photos says that it is getting its
  list ready; the log says how far it is. Let it finish.
- When there are copies and none can be used, Photos doesn't start empty: it tells the owner which files it
  tried and why, and leaves them as they are. The rest of Starbase works.

## Updating

With `docker run` you need the command you installed Starbase with again, with the same `-v`, `-p`, `--user`
and other settings. Lost it? `docker inspect starbase` shows them, but only until you remove the container.
"No such container"? `docker ps` says what yours is called: use that name below. For Compose, Unraid and
TrueNAS, see under the commands.

Finish the cell you are typing in, and close every open Starbase tab before you update. Reload any tab that was
still open afterwards.

**First look where your files are.** With `docker run` or Compose (`docker ps` says the name of the container):

```sh
docker inspect -f '{{range .Mounts}}{{if eq .Destination "/data"}}{{.Type}} {{.Name}} {{.Source}}{{end}}{{end}}' starbase
```

- It shows `bind` and a folder of your machine, or `volume` and a name that you chose, such as `starbase`: go on.
- It shows nothing, or `volume` and a long row of letters and digits? **Stop here.** No folder was connected at
  `/data`, and the new container would start empty. Don't stop, update or remove the old one, as that can lose your
  files, and don't clean up Docker volumes. Copy your files out first; not sure how, then
  [ask](https://github.com/DomeShifter/Starbase/issues) before you go on.

Coming from 0.4.0 or older: first wait until every open spreadsheet says Saved, then close it. From 0.5.0
on, Starbase saves open spreadsheets itself when it is stopped.

Does Settings or the log say that the data folder won't last? Then don't update yet, as that can lose your files:
[copy them out first](#a-folder-that-wont-last).

```sh
docker pull ghcr.io/domeshifter/starbase:latest
docker stop -t 30 starbase   # gives Starbase time to save open spreadsheets
docker rm starbase           # your files stay in the folder or volume you connected at /data
# then your own docker run command again
```

Does your command name a version, such as `starbase:0.5.0`? Write the new number there, or `latest`; otherwise
the old version starts again. If the browser then asks for a first account, make none: the `-v` for `/data`
isn't the one you had. Remove the new container and run the command with the right one.

With Compose, in the folder with your `compose.yml`: `docker compose pull && docker compose up -d`. If the
file names a version, change it there first.

On [Unraid](unraid.md#updating) and [TrueNAS](truenas.md#updating) you update on their own pages. What stands
above about 0.4.0 or older holds there too.

To stay on one version, use a tag such as `ghcr.io/domeshifter/starbase:0.6.0` instead of `latest`.

To go back to an earlier version, make a backup first (**Back up now** in Settings › Backups), then do the same
steps with the older tag. Going back from 0.6.0 to 0.5.0 or from 0.5.0 to 0.4.0 keeps
accounts, files and sharing. Backups made by 0.6.0 can be restored with 0.5.0; this was tried on a small server with
one account and no shared drive.

**Your backups when you go back:** 0.5.0 and older thin out *every* backup in the backups folder again, also those of
another server and those 0.6.0 had left alone. If you want to keep them all, copy that folder somewhere else before you
start the older version.

## Starbase doesn't start

Starbase stops at the start when the folder chosen for your files in Settings isn't there, when it
can't read its lists of accounts or files, or when it can't make its own folder
`.starsheets`. It changes nothing then, and the last lines of its log say which folder is wrong and
what to do: `docker logs --tail 20 starbase`, or
`docker compose logs --tail 20 starbase` with Compose. Mend it, then `docker start starbase` or
`docker compose up -d`.

The paths in the log are the ones inside the container: `/data` is the folder in front of `:/data`
in your Docker command or Compose file. Commands like `chown` are run on the machine itself, on that
folder: with `-v ~/starbase/data:/data` it is `sudo chown -R 1000:1000 ~/starbase/data`.

| The log says | What to do |
|---|---|
| `can't write in …`, `can't read …` or `can't look into …`, and `Give it to the user Starbase runs as` | After a copy, a restore or a move to another machine the files are often somebody else's. Run the `chown -R` from the log, or start Starbase as the user it names (`--user`); the folders at `/cache` and `/backups` must then belong to that user too |
| `… its rights are closed` | Run the `chmod -R u+rwX` from the log |
| `It is connected read-only` | Take `:ro` out of the line of that folder and make the container again: `docker rm -f starbase` and the same `docker run`, or `docker compose up -d`. Your files are in the folder, not in the container |
| `something else forbids it` | A share of a NAS (SMB): `chown` does nothing there. Mount it on the machine with `uid=1000,gid=1000`, or allow the user on the NAS. Fedora, RHEL and the like (SELinux): write `:Z` at the end of the line, as in `-v ~/starbase/data:/data:Z` |
| `your files are kept in …, and that folder is missing or empty` | The disk with your files isn't connected. Mount it on the machine, look whether the files are there, then start Starbase again |
| `… the folder .starsheets is missing there` | The files were copied without Starbase's own folder, which holds the accounts, versions and shares. Its name begins with a dot, so `cp data/*` leaves it out; `cp -a data/. new/` takes it along |
| `it can't read the accounts in …, and … is missing` | Two files of `.starsheets` are damaged or missing: `users.json` (the accounts) and `layout.json` (it says that everyone has a folder of their own). Put both back from the same backup, with the steps below: take `layout.json` in the same way as `users.json`. No good copy of `layout.json`? Only if everyone's files are in folders with their usernames already, make the file yourself, with just `{"layout": "spaces"}` in it. Don't start Starbase with only one of them back |
| `It looks as if everyone has a folder of their own already, and …` | `layout.json` in `.starsheets` is missing, empty or damaged, for example after a copy or a restore of only some files. Put it back from a backup, with the steps below: take `layout.json` in the same way as `users.json`. Without a backup, look into the data folder. Are everyone's files in folders with their usernames? Then write `{"layout": "spaces"}` into `layout.json` as its only text. If the log says so, folders from before there were accounts can get other names instead |
| `.starsheets-root says which folder your files are in, and it can't be used` | Write the name of that folder into it as its only text, or empty the file when your files are at the top of the data folder |

**Proxmox**, with Docker in an unprivileged container: a folder that comes from the Proxmox host
needs other numbers there, 100000 more: `chown -R 101000:101000`. The log names both.

Everything else is named in the log, and Starbase starts. With a full disk: sign in and make room.
When it can't write its own records (`:ro`, or files that are somebody else's) nobody new can sign
in and saving can fail, but whoever is still signed in, and public links, can often still look at files.

**It starts as if it were new** (the browser asks for a first account, the log says `No accounts yet`),
and this server had accounts before? Make no account. When the disk behind `/data` isn't connected, or the files were copied without
`.starsheets` (`cp data/*` leaves it out), Starbase can't tell that from a new server. Stop it,
connect the disk or copy `.starsheets` too, and start it again.

**The browser says that Starbase can't read its records, and it stays so?** The server's log names the
file. When it says that the file isn't whole, a crash or a full disk may have damaged it. Starbase leaves
it as it is and waits for a good copy, for example from a backup. For `users.json`, the list of accounts,
take it out of a backup with the steps further below; without a good copy, see the next paragraph. For `sharing.json`, who your files are shared with, take that name in the same
steps. Without a good copy of `sharing.json`, move it out of `.starsheets` and start Starbase again: what you shared with
people is then no longer shared, and you share it again.

**`users.json` is damaged and there is no good copy?** Then you make the accounts again. Everyone's files
stay where they are. You need to be the owner of this server, and you use your own path in the first line:

1. Stop Starbase and keep a copy of `.starsheets` (it holds password hashes, so keep it private). The last
   command must show `"layout": "spaces"`. If it doesn't, stop here: put `layout.json` right first, as
   the table above says.

   ```sh
   DATA=~/starbase/data                        # the data folder
   docker stop starbase
   sudo cp -a "$DATA/.starsheets" ~/starsheets-copy
   sudo cat "$DATA/.starsheets/layout.json"
   ```

   Without a good copy of `layout.json`, and only if everyone's files are in folders with their usernames
   already, this makes it anew:

   ```sh
   echo '{"layout": "spaces"}' | sudo tee "$DATA/.starsheets/layout.json"
   sudo chown --reference="$DATA/.starsheets" "$DATA/.starsheets/layout.json"
   ```

2. Move the damaged list away, start Starbase, and read the setup code in its log (if you chose a setup code
   yourself, with `STARBASE_PASSWORD`, it is that one):

   ```sh
   sudo mv "$DATA/.starsheets/users.json" ~/users-damaged.json
   docker start starbase
   sleep 5; docker logs --tail 20 starbase
   ```

3. Open Starbase in the browser. It says "This server had accounts before" and tells you to make no account
   yet. This time you do make it: with **the username you had yourself** and a new password. Your files are
   there again. `ls "$DATA"` shows everyone's username, as each has a folder with that name.

4. Make the other people again (avatar › People). Starbase refuses their old usernames, as their files
   are still there, so give each a new one. Then move their files into the new folder, here from `carol` to
   `carol2`:

   ```sh
   sudo find "$DATA/carol" -mindepth 1 -maxdepth 1 ! -name ".*" -exec mv -n -t "$DATA/carol2/" {} +
   ```

   Shares don't come along, neither what `carol` had shared nor what others had shared with `carol`: share
   those again. Earlier versions of the moved files don't come along either, and photos that were in Locked
   show among the others again.

   What is still in `carol` was not moved: a name that `carol2` has already, and the Bin. Look there before
   you delete the folder. If your `docker run` line or compose file puts a folder into
   `carol/starbase-mounts/`, change `carol` to `carol2` in that line too.

**The browser says "This server had accounts before"?** Make no account, as that would start a new
list (only when you follow the steps just above, you do). The list of accounts, `.starsheets/users.json` in the data folder, is missing. If your
files were copied or moved here, stop Starbase, keep a copy of `.starsheets`, and copy `.starsheets` again
from the old place (`cp -a`). If not, take `users.json` out of a backup, as below. You need the
[recovery key](#backups) for that. The app can't show it while you are locked out, so use the copy you
kept somewhere else; without one, it is also in the file `.starsheets-backup.json` in the folder you gave
Docker as `/data`, in the field `key` (`sudo cat` it). The commands are for bash (Linux, also WSL), and
you use your own paths:

1. Say where things are, and stop Starbase. If you chose another folder for the files in Settings, that
   folder is `DATA`: `.starsheets` lies there.

   ```sh
   DATA=~/starbase/data                        # the data folder
   BACKUPS=/mnt/backup-disk/starbase-backups   # the folder with the backups
   docker stop starbase
   ```

2. Keep a copy of `.starsheets`. It holds password hashes, so keep it private:

   ```sh
   sudo cp -a "$DATA/.starsheets" ~/starsheets-copy
   ```

3. List the backups, and choose one from before the trouble. Backups go on every day, so the newest may
   already hold the damaged list. Docker runs restic for you, so you install nothing. It asks for the
   recovery key: type it as shown, dashes included (you don't see it as you type):

   ```sh
   read -rsp "Recovery key: " RESTIC_PASSWORD; export RESTIC_PASSWORD; echo
   docker run --rm -e RESTIC_PASSWORD -v "$BACKUPS":/repo:ro restic/restic -r /repo --no-lock snapshots
   ```

   Take the ID of the backup (first column) and take only `users.json` out of it. If it doesn't help:
   stop Starbase, type the key again (first line of this step), and choose the backup before it:

   ```sh
   ID=0123abcd                                 # the ID you chose
   mkdir -p ~/users-back
   docker run --rm -e RESTIC_PASSWORD -v "$BACKUPS":/repo:ro -v ~/users-back:/out \
     restic/restic -r /repo --no-lock restore "$ID" --target /out --include /starbase/.starsheets/users.json
   ```

4. Put it in place, owned by the same user as the other files of `.starsheets`, and readable only by that user (it holds password hashes):

   ```sh
   sudo cp ~/users-back/starbase/.starsheets/users.json "$DATA/.starsheets/users.json"
   sudo chown --reference="$DATA/.starsheets" "$DATA/.starsheets/users.json"
   sudo chmod 600 "$DATA/.starsheets/users.json"
   ```

5. Start Starbase, and delete the temporary folder, as it holds password hashes:

   ```sh
   docker start starbase
   unset RESTIC_PASSWORD
   sudo rm -rf ~/users-back
   ```

Everyone signs in with the password they had when that backup was made. Accounts made after it are not
in it, and Starbase refuses their old username, as more of their data is still there. Make such a person
again with a new username. Their old files stay in their folder in the data folder, and you move them by
hand into the new person's folder, for example `sudo mv "$DATA/carol/Sums.txt" "$DATA/carol2/"`. With
Compose, use `docker compose stop`, `docker compose start` and the container name that `docker ps` shows.

**The browser asks for a first account (no warning), but this server had accounts?** Then the whole
`.starsheets` folder was lost, and Starbase made an empty one at its start, so it can't tell this from a
new server. You can recognise it: `ls -a "$DATA/.starsheets"` has no `users.json` and no `layout.json`,
while `ls "$DATA"` still shows the folders of your people. Make no account: stop Starbase, move the empty
folder away, copy the old one in, and start it again (with only a backup, [rebuild the server from
it](#server-lost-rebuild-from-a-backup)):

```sh
DATA=~/starbase/data                        # the data folder
docker stop starbase
sudo mv "$DATA/.starsheets" ~/starsheets-empty
sudo cp -a /old/place/.starsheets "$DATA/.starsheets"
docker start starbase
```

### A folder that won't last

The log or Settings says `The data folder /data won't last` when no folder of the machine is connected
there: your files are in the container, in a Docker volume without a name, or in memory, and the next update
can lose them. **Don't stop, update or remove the container yet**: stopping alone can already empty the
folder. Copy everything out first, with Starbase frozen, so that nothing changes meanwhile.

**1. Close every open file** in Starbase, in every browser. Does something restart containers that look
unhealthy (autoheal, for example)? Switch that off until you are done.

**2. Say what to copy, and where to.** The copy gets a new folder, on a disk with room for all of it:

| You use | `C`: the container's name | `NEW`: the new folder |
|---|---|---|
| `docker run` | `starbase`, or what `docker ps` says under NAMES | `~/starbase-saved` |
| Compose | what `docker compose ps` says, such as `office-starbase-1` | `"$PWD/starbase-saved"`, in the folder with your `compose.yml` |
| Unraid | the name on the Docker page | `/mnt/user/appdata/starbase-saved`. Never `~`: that is in memory there. Leave out `sudo` below |
| TrueNAS | what `docker ps` says | a folder on your pool, such as `/mnt/tank/starbase-saved` |

```sh
C=starbase
NEW=~/starbase-saved
DIRS="data"
```

Settings says that the backups in `/backups` won't last either? Write `DIRS="data backups"`, or `DIRS="backups"`
when it is only them. For another folder than `/data`, say `/files`, write `files` here and `/files` in step 5.

**3. Freeze Starbase and copy**, in the same terminal (bash):

```sh
mkdir "$NEW" && docker kill --signal=STOP "$C" &&
docker exec -u 0 "$C" sh -c 'kill -STOP -1 2>/dev/null; true' &&
for d in $DIRS; do
  mkdir -p "$NEW/$d"
  docker exec -u 0 "$C" tar -C "/$d" -cf - . | sudo tar -C "$NEW/$d" --numeric-owner -xpf -
done
```

Starbase stands still from now on, until step 5 or the lines that wake it in step 4. Stopped half way? Type step 2
again, then those lines; never `docker restart`. (If you gave the container `--pid=host`, ask for help first: these
lines would freeze other programs of the machine too.)

`File exists`? Then nothing was done: choose another name for `NEW`. The files keep their owner, so you need no
`chown`. Folders connected inside `/data` are copied too; of a link to a folder elsewhere in the container, only
the link is.

**4. Look at the copy:**

```sh
for d in $DIRS; do
  sudo ls -A "$NEW/$d"
  docker exec -u 0 "$C" find "/$d/" -type f | wc -l    # how many files there are
  sudo find "$NEW/$d/" -type f | wc -l                 # how many were copied
done
```

Go on only if step 3 gave no error, the two numbers are **the same**, and the list has `.starsheets` and your
files in it (for backups: `config`, `keys` and `snapshots`). If not, nothing is lost. Wake Starbase up, put it
right, and start again at step 2 with another new folder:

```sh
docker exec -u 0 "$C" sh -c 'kill -CONT -1 2>/dev/null; true'
docker kill --signal=CONT "$C"
```

**5. Make the container again with the copy.** With Compose, Unraid, TrueNAS or `--rm` the old container goes
now, and the copy is the only one. In a new terminal, type the lines of step 2 again first.

**Copied only the backups?** Then leave your line for `/data` (on Unraid: *Files*) exactly as it is, and change only
the one for `/backups`.

*`docker run`:* put the old container aside:

```sh
docker update --restart=no "$C"
docker stop -t 1 "$C"
docker rename "$C" "$C-old"    # "No such container" is fine: it was started with --rm
```

Then run your own `docker run` command again, with everything you had in it and `-v "$NEW/data:/data"`, and for
copied backups `-v "$NEW/backups:/backups"`. Take out another `-v` or `--tmpfs` for the same place.

*Compose:* in `compose.yml`, under `volumes:` of Starbase, these lines take the place of the ones for `/data` and
`/backups` (also of one under `tmpfs:`). For what you didn't copy, your own line stays. Then `docker compose up -d`.

```yaml
      - ./starbase-saved/data:/data
      - ./starbase-saved/backups:/backups
```

*Unraid:* Docker › starbase › **Edit**: put `/mnt/user/appdata/starbase-saved/data` in *Files* (no such field? Add
a *Path* with container path `/data`), for copied backups `/mnt/user/appdata/starbase-saved/backups` in *Backups*,
then **Apply**.

*TrueNAS:* change the same `volumes` lines in the app's YAML, with the whole path of the new folder.

**6. Sign in and look at your files.** If the browser asks for a first account, make none: the new folder isn't
connected at `/data`, so look at that line again. If Starbase doesn't start, do what the log says: with rootless
Docker, say, the folder needs another owner. When all is well, and with `docker run`, remove the old container:
`docker rm starbase-old`. Leave the new folder where it is: your files are in it now.

Starbase refuses a folder that won't last for new backups; one that was chosen earlier goes on, and Settings says it.
If you connect an empty folder at `/backups` instead of a copy, press **Back up now** once: until then the daily
backup stops, because the old backups aren't there.

Starbase says nothing when it can't tell, for example in Kubernetes.

## From outside your home

Put it behind your reverse proxy with HTTPS (browsers only allow full clipboard use on secure
pages) and set:

- `STARBASE_PUBLIC_URL=https://office.example.com`: the address people use from outside, as the browser shows it.
  Is there a port in it? Then here too: `https://office.example.com:8443`. From then on Starbase answers only to
  that name and to IP addresses.
- `STARBASE_ALLOWED_HOSTS=nas,nas.lan`: the other names you use for it at home, if any.
- `STARBASE_TRUSTED_PROXY=172.17.0.1`: your proxy's address as Starbase sees it (a range such as `172.16.0.0/12`
  works too). Then the limit on sign-in tries counts each visitor on their own.

The proxy must pass the `Host` name and WebSockets (live editing, who else has a file open) through, and
let large files in. Caddy does all of this by itself.

### nginx

By itself nginx refuses everything over 1 MB, so larger files can't be uploaded or saved. Put these lines
in the `location /` block for Starbase, with your own address in the last one:

```nginx
client_max_body_size 0;          # no limit here: Starbase has its own
proxy_http_version 1.1;          # these three: live editing (WebSockets)
proxy_set_header Upgrade $http_upgrade;
proxy_set_header Connection "upgrade";
proxy_set_header Host $host;
proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for;
proxy_set_header X-Forwarded-Proto $scheme;
proxy_read_timeout 600s;         # a large file or a restore can take minutes
proxy_send_timeout 600s;
proxy_pass http://192.0.2.10:8080;
```

Then `nginx -t && nginx -s reload`. Leave `proxy_request_buffering` as it is (on): nginx then takes in a
slow upload by itself and hands it to Starbase in one go. For that it needs some room on its own disk:
Drive uploads in pieces of 8 MB, and saving one very large document can take up to 200 MB.

### Nginx Proxy Manager

1. **Hosts › Proxy Hosts › Add Proxy Host**. On **Details**: your name, `http`, the address of the machine
   Starbase runs on, port `8080`. Turn **Websockets Support** on, and leave **Cache Assets** off.
2. On **SSL**: choose or request a certificate, and turn **Force SSL** on.
3. In the field for your own nginx settings (**Advanced**, or the cog wheel in newer versions), paste:

   ```nginx
   client_max_body_size 0;
   proxy_read_timeout 600s;
   proxy_send_timeout 600s;
   ```

It sends the other lines from the nginx block by itself, so don't paste those.

**"Too large for the server, or for a proxy in front of it"** when you upload or save something, while it
works by the address at home? Then the size line is missing in the proxy, or in a second one in front of it.

**"Refused: this page's address isn't the one this server knows"** when you sign in? Then `STARBASE_PUBLIC_URL`
is missing, or its port is: some proxies don't pass the port on. Set it and make the container again.

More settings for proxies: [deploy.md, Security settings](../../starsheets/docs/deploy.md).

## Other settings

| Setting | What it does |
|---|---|
| `STARBASE_PASSWORD` | Your own setup code for the owner's account (12+ characters) |
| `STARBASE_AUTH=off` | No sign-in at all, for a private network you trust |
| `STARBASE_OIDC_*` | Single sign-on through your own sign-in service ([details](../../starsheets/docs/oidc.md)) |
| `STARBASE_PUBLIC_URL` | The address people use from outside, with its port if it has one, e.g. `https://office.example.com` |
| `STARBASE_LANGUAGETOOL_URL` | Grammar checking on the server by LanguageTool, e.g. `http://languagetool:8010` (see below). Not set: off |
| `STARBASE_MAP_DIR` | Another folder for the world map of Photos > Places. Not needed: the map is in the image. Only the map files this version knows are used. A larger map the owner downloads (Settings › Photos › **Map detail**) is kept with Photos' previews, in `/cache` when that is mounted |
| `TZ` | Time zone for the backup hour, e.g. `Europe/London` (default UTC) |
| `LOCATION` | How the apps tell people where files are kept ("Saved to …"; default "the server") |
| `KEEP` | The most earlier versions kept per file (default 100). All versions from the last day are kept, then one an hour for a week, then one a day; past the limit the ones closest together go first. Named versions are always kept |
| `--user 1234:1234` | Run as another user, so the files belong to that user on the host (then `chown` the folders to that user instead of 1000) |

## Grammar checking with LanguageTool (optional)

The apps check grammar in the browser on their own. For a second, stronger check, run
LanguageTool next to Starbase: `docker/compose.yml` has it as an optional service.

1. Uncomment `STARBASE_LANGUAGETOOL_URL: "http://languagetool:8010"` under `starbase`.
2. Start both: `docker compose --profile grammar up -d`.

LanguageTool needs about 1 GB of memory (Java heap 768 MB, container capped at 1.2 GB) and
1.2 GB of disk. It has no published port: only Starbase reaches it, over an internal network.
Starbase sends it the paragraphs being checked (signed-in people only, 20,000 characters at a time,
British or American English as chosen for spelling) and keeps nothing: no text is stored or logged.
Spelling, style and typography suggestions are left out (Starbase's own spell check does spelling).
