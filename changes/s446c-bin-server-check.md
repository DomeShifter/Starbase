### Fixed
- Card 446: before the server deletes something in a Bin for good it checks that it is what the page showed. Delete forever is refused when another file lies in the Bin under that name (another place or delete time). Empty bin leaves files deleted after the page was read, and is refused when the rest isn't what the page showed. In a shared drive's Bin a page opened before this update is asked to reload. A delete for good that removed nothing, or failed, now says so instead of OK. The batch call for the Bin only restores.

Can now: delete something in the Bin for good knowing that only what was on the screen goes, also when someone else changes the Bin meanwhile.
Area: drive
