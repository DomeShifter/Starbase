### Fixed
- Install guides: the nginx lines now let files over 1 MB through and keep live editing working, and there are steps for Nginx Proxy Manager.
- Unraid: the template has a folder for Photos. Without it, Photos didn't start there. For a container you already have, the Unraid guide says how to add it.
- Proxmox and Docker guides: they say when Photos needs a `/cache` folder of its own (your files are on a NAS share).
- Photos: when it can't use its cache folder, the owner is told which folder it is, which user must own it, and what to do. Before, the message always said user 1000, also on Unraid and TrueNAS.
- When the data folder or Photos' cache folder isn't there, the advice is to connect or make it. Before, it could be to give away the folder above it, even the whole disk of the machine.
- Docs, Slides, profile picture: when a proxy refuses something as too large, the message says so.
- Docker: when the data folder isn't connected to a folder of the machine, so that an update would lose your files, the server's log and Settings now say so, and the guide says how to save them.
- Backups: a folder inside the container, which the next update would empty, is refused with the reason. One chosen earlier goes on, with a warning in Settings.

Can now: Follow the nginx, Unraid or Proxmox guide and have uploads and Photos work, and be told before an update when your files or backups would be lost.
Area: Drive, Photos, Settings
