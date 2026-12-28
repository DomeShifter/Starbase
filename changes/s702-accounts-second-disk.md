### Fixed
- **Making the first account with a second disk connected**: with another disk or folder connected inside Starbase's data folder, "Create account" could fail half way, hide some of the files, and after that Starbase never started again. Now an empty disk is left where it is, and one with files in it is named, with what to do, before anything is changed. The same goes for a disk connected where the owner's own folder has to be.
- **Folders Starbase can't look into**: they stay where they are and the log names them, with the command that gives Starbase access. Once it can read them, the log says at the next start when nobody sees the files in them.
- **Folders of a NAS** (`@eaDir`, `#recycle`, `#snapshot` and the like) stay where they are.
- **Servers stuck by that fault**: the files that were hidden come back by themselves at the next start. After a power cut in the middle the next start does the same; files that were being put into the owner's folder at that moment can then be one folder deeper, in a folder with the owner's username. After such a power cut files can also have lost their earlier versions and shares; the files themselves are all there.

Can now: make the owner's account on a server where another disk is connected, or read what is in the way
Area: Drive
