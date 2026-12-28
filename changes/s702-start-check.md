### Fixed
- **A server that would look new, or can't read its accounts, now says so and stops**: when the folder chosen in Settings for your files isn't connected or was copied without `.starsheets`, or when its lists of accounts or files can't be read. It changes nothing, and the last lines of its log name the folder and the repair. A data folder that isn't connected itself looks like a new server, and Starbase starts. Beside "No accounts yet" the log now asks whether this server had accounts before, and says to connect the disk or copy `.starsheets` first.
- **Files and folders Starbase can't read or write** are named in the log at the start, with the repair, most often `chown -R 1000:1000` on your data folder. When Starbase's own records can't be written nobody new can sign in and saving can fail, but Starbase still starts, so files can often still be looked at.
- **Commands in the log name the folder on your machine**: "the folder you connected at /data" instead of only a path inside the container.
- **Making the first account**: when another disk is connected where your own folder has to be, the message offers the easy way, another username. Folders of a NAS (`#recycle` and the like) with files in them are named once, because Drive no longer shows those files.
- **The log no longer says "nobody sees these"** about folders that are Starbase's own, such as the face models.

Can now: read in the log what is wrong and how to repair it when Starbase doesn't start after a move, an update or a rebuild
Area: Server
