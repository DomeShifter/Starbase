### Fixed
- **Making the first account with a second disk connected**: with another disk or folder connected inside Starbase's data folder, "Create account" could fail half way, hide some of the files, and after that Starbase never started again. Now an empty disk is left where it is, and one with files in it is named, with what to do, before anything is changed.
- **Servers stuck by that fault**: the files that were hidden come back by themselves at the next start.

Can now: make the owner's account on a server where another disk is connected, or read what is in the way
Area: Drive
