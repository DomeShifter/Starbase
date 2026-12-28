### Fixed
- **A server that nobody could use now says so and stops**: after a move, a restore or a rebuild Starbase could look healthy while every sign-in failed, or look new because the disk with the files wasn't connected. Now it doesn't start, changes nothing, and the last lines of its log name the folder and the repair, most often `chown -R 1000:1000` on your data folder. Servers that work start as before.
- **Files and folders Starbase can't read or write** that only some people need are named in the log at the start, with the command that repairs them.
- **Commands in the log name the folder on your machine**: "the folder you connected at /data" instead of only a path inside the container.
- **Making the first account**: when another disk is connected where your own folder has to be, the message offers the easy way, another username. Folders of a NAS (`#recycle` and the like) with files in them are named once, because Drive no longer shows those files.
- **The log no longer says "nobody sees these"** about folders that are Starbase's own, such as the face models.

Can now: read in the log what is wrong and how to repair it when Starbase doesn't start after a move, an update or a rebuild
Area: Server
