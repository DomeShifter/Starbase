# Icons

Material Symbols (Outlined, 24 px, weight 400) from https://github.com/google/material-design-icons,
licensed under the Apache License 2.0. Unchanged except for `fill="#444746"` added to each `<svg>`.
To add one: download `symbols/web/<name>/materialsymbolsoutlined/<name>_24px.svg`, add the same
fill, and list it in `app/src/icons.rs`.
- `language.svg` (a globe) stands for every site on the link card: Starbase never fetches a site's own icon.
- `white_*.svg` are copies with `fill="#FFFFFF"`, for the photo viewer's dark bar.
- `numbers_123.svg` has a tighter `viewBox` (the glyph drawn a third larger), so "123" is as big as the other menu icons.
- `folder_fill.svg` has `fill="#FFFFFF"` instead, so it can be tinted (folder colours).
- `starsheets.svg`, `stardocs.svg`, `starslides.svg` and `stardrive.svg`, `starnotes.svg` (Notes header, tab and .notes files) and `starkanban.svg` (Kanban header, tab and .kanban file icon; also `app/starkanban.svg`) and `starphotos.svg` (Photo Mode's header and tab icon; also `app/starphotos.svg`) are our own logos, not Material Symbols. `stardrive.svg`
  (the home screen's logo; all five share the space-card design, a dark rounded square with a coloured planet glow, a star and a white symbol) is also `app/stardrive.svg`, its tab icon.
- `star<app>-small.svg` (seven files) are the simplified drawings of the same logos for 24 px and below: `design::topbar::app_logo` picks them at <= 24 px, and they are also each app's tab icon (`app/favicon.svg`, `app/stardrive.svg`, `app/starkanban.svg`, `app/starnotes.svg`, `app/starphotos.svg`, `stardocs/app/favicon.svg`, `slides/app/favicon.svg`). The `.ico` favicons and 180 px touch icons are rendered from them with `scripts/app-icons-raster.py` (needs `rsvg-convert`).
- `key.svg`, `verified_user.svg`, `devices.svg`, `logout.svg`, `computer.svg`, `smartphone.svg` (card 215, the account menu and the "Sign-in and security" window) are the 20 px (opsz 20) Outlined files, so they stay sharp at the menu's 16 px; same licence (Apache License 2.0), same added fill.
