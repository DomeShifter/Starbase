### Changed
- Photos: the top bar holds only search, Upload (was "+ New") and the account picture; View options and Slideshow are in a ⋮ menu at the right of the picture grid; "Scan now" is "Scan for new photos now" in Settings > Photos; the Drive logo top left replaces "Return to Drive" (card 127, step 1).
- Photos: one shared empty page (icon, heading, one line, main and secondary button) for "Show this folder as photos?" (Show as files is now a button), Albums empty, People off and search "No matches". The piece lives in the design crate (`ui::empty_page`).
- Photos: Albums, People, Places, Moments and Duplicates share one page title row: the 22 px title at the content edge and the page's buttons (New album; Places' List, Fit all, −, +) at the right end (card 127, step 1).

### Fixed
- Settings > Photos "Scan for new photos now" works whether or not Photos is open in that tab: Settings calls the server's scan route itself.
