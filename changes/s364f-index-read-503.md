### Fixed
- Photos: when the server can't read its picture index, Albums, an album, a shared album, Places, Moments, Locked and the Shared page now answer "try again shortly" (503) instead of an empty or partial list that looked like "no pictures" (card 364, slice 4c-1). The shared folders' counts built from a failed read are no longer kept until the next change.
