# House style

The one style guide for every Starbase app: Drive, Photos, Sheets, Docs, Slides, Notes, Kanban, Music and
Settings. It replaces the three card 139 design plans (actions, navigation, states). When code and this page
disagree, this page wins and the code gets a card.

- **Design:** our own, from the [Principles](#principles) below, then compared with Google, Microsoft and
  others. The look is Roboto and a navy main colour (the Deep Space palette).
- **Dark mode:** follows the system ("Match system") by default. Photos is always dark.
- **Where the values live:** colours, spacing, corners and text sizes are in `crates/design` (`deep_space`,
  `guide`). The pieces built from them are in `app/src/house.rs` (Sheets, Drive, Photos, Notes, Kanban, Music,
  Settings) and `starbase_design::ui` (shared with Docs and Slides). Build new UI from those pieces, never
  with numbers of your own. The blocks check (`crates/design/src/blocks_check.rs`) counts hand-made values.
- **Status words in this page:** *exists* = in the code today; *new* = planned, see the build plan at the
  end.

Mockups:

| Mockup | Shows |
|---|---|
| [Settings > Folders](images/style/settings-folders.svg) | Settings section, list card, list rows, icon buttons, confirm in the row, snackbar (dark, 800 px) |
| [Move to… dialog](images/style/move-dialog-tree.svg) | Size M dialog in a 600 px high window, pinned title and buttons, folded breadcrumbs, folder tree, scroll bar, edge shades (dark) |

## Principles

We make our own designs from the person's point of view first, then compare them with Google, Microsoft,
Apple, Linear, Figma and others to see whether they found a better way (James, 2026-11-30). Copying is not
the goal; sometimes ours is better (the "+ New" button is one example). The look is our own (Roboto, the
navy Deep Space colours); placement and behaviour follow the principles below, which often, but not
always, agree with Google and Microsoft.

| # | Principle | Test question (the answer must be yes) |
|---|---|---|
| P1 | **Content first.** The person's work (sheet, page, photos) gets the space; every control earns its place by how often it is used. | Is every always-visible control used often enough to deserve its spot? Could anything rarer move into a menu, search or a side panel? |
| P2 | **Stable places.** Things don't jump, vanish or reflow when the name, window width, mode or data changes. | At 1280, 960 and 640 px wide, with a 150-character name, does every control stay reachable and in the same relative place? |
| P3 | **Always a way back.** Every hide, delete, mode or accident can be undone from something visible on screen, not only a shortcut. | If I press the shortcut by accident, or delete by mistake, can I see how to get back? |
| P4 | **Two ways to everything.** Each action has a visible home and can also be found by search, the command palette or the keyboard. | Can this action be found both by looking and by typing? |
| P5 | **One pattern per job across the suite.** Same thing, same place, same word, same icon in every app. | Does this reuse the [pattern library](#pattern-library) entry for this job? If not, is the new pattern argued for and going to James? |
| P6 | **Show state, never hide it.** Saved or not, who can see this, what is selected, what is loading, what failed. | Can the person always see save state, sharing, selection and errors without hunting? |
| P7 | **Habits are a cost, not a law.** Breaking a strong habit (Ctrl+C, the File menu, right-click) must buy a clear gain and needs a bridge: the old route still works or points to the new one. | If this differs from what people know elsewhere, is the gain stated, and does the old habit still lead somewhere sensible? |
| P8 | **Fewer, clearer choices.** Sensible defaults; advanced options one step away; plain words, no jargon. | Can a first-time user do the main job without reading anything or opening settings? |
| P9 | **Respond at once, forgive mistakes.** Visible feedback within about 100 ms; a destructive action confirms in place or offers Undo. | Does every click show a response at once? Is every destructive action undoable or confirmed? |
| P10 | **Everyone, everywhere.** Keyboard only, touch (targets at least 32 px, nothing only on hover), light and dark (text contrast at least 4.5:1), viewer, editor and owner. | Does it work by keyboard, by touch, in dark, and for a viewer who can't edit? |

**Stress cases.** Every design and every click-through test tries:

1. A 150-character file, album or board name.
2. Windows 1280, 960 and 640 px wide (960 × 600 must fully work; below that things may scroll).
3. Empty, one item, 10,000 items.
4. Viewer, editor, owner, and someone on a shared link who isn't signed in.
5. Keyboard only.
6. Touch.
7. Light and dark.
8. Slow loading, a failure, being offline.
9. An accidental shortcut or click: is there a way back?

**Process for anything people see or use.** Bug fixes and invisible work skip steps 1 to 5.

| Step | Who | Result |
|---|---|---|
| 1 Jobs | Designer | Who uses it, how often, what they are trying to do; ranked |
| 2 Options | Designer | Two or three designs made from the principles (at least one bold), mock-ups at 1280, 960 and 640 px, light and dark, with a long name |
| 3 Compare | Designer | Score each option against P1 to P10; then how Google, Microsoft, Apple, Linear, Figma and others solve the same job, with sources. Take what is better, keep ours where ours is better, and say why |
| 4 Critics | Two reviewers who did not design it: one asks "will people be confused?", the other "is this too timid?" | Problems, most serious first, with sources; verdict: build, build with changes, or rethink |
| 5 Decide | Claude if it reuses a pattern library entry; **James** if it is a new pattern (one mock-up and three lines of reasoning) | Go-ahead |
| 6 Build and test | Builder and checker | The real-input test includes the stress cases above |
| 7 Learn | Claude | After James has tried it: a pattern library entry |

Critics don't re-open what James has already decided (the table below, and choices like Photos being always
dark, a deliberate exception to light and dark in P10); they flag only a new risk inside such a decision.

## Decisions already taken

| Decision | Rule |
|---|---|
| Main button colour | Navy (`accent`) in every app. Sheets green appears only in the Sheets logo and in spreadsheet content. The old blue variant (`house::BLUE`) folds into `accent` too. |
| Folder tree arrows | Filled triangles (▸ closed, ▾ open), as Google Drive. Chevrons keep meaning "go into". |
| Drive list rows | 48 px; 40 px with the Compact density. |
| Smallest window | 960 × 600 must fully work (Chromium and Firefox, desktop). Below that, things may scroll. No phone layouts. |
| When to ask "Are you sure?" | **Ask whenever an action is unlikely to be done often AND has large consequences** (James, 2026-11-30). See [Confirm and Undo](#confirm-and-undo). |
| Deleting a note | Notes go to the Bin like files: "Move to bin", kept 30 days, restore from the Bin (James, 2026-11-30). |

---

# 1. Foundations

## Colour

Palette `deep_space` in `crates/design/src/lib.rs`. Contrast ratios are measured with the WCAG formula
against the page (`bg`) unless another surface is named. Text needs 4.5:1; control edges, focus rings and
icons need 3:1; dividers and disabled things are exempt.

| Token | Use | Light | Dark | Contrast (light / dark) | Status |
|---|---|---|---|---|---|
| `accent` | Links, chosen tab, focused field outline, drop targets | #25338F | #AEB8FF | 10.8 / 9.8 | exists |
| `fill` | Main (filled) button | #25338F | #AEB8FF | | exists |
| `on` | Text and icons on `fill` | #FFFFFF | #101A4A | 10.8 / 8.7 on `fill` | exists |
| `hover` / `pressed` | Main button hover / pressed | #1E2A78 / #18215F | #C3CBFF / #97A2F0 | | exists |
| `sel` | Selected row, chip or item | #E4E7F8 | #26305F | | exists |
| `sel_text` | Text on `sel` | #1A2470 | #D7DCFF | 11.2 / 9.3 on `sel` | exists |
| `focus` | Keyboard focus ring | #4F5FD6 | #C3CBFF | 5.3 / 11.7 | exists |
| `bg` | Page | #FFFFFF | #0E1226 | | exists |
| `chrome` | Top bar, side list, cards | #F4F5FA | #151A33 | | exists |
| `pill` | Hover fill of rows and icon buttons, skeleton blocks | #E9EBF5 | #1F2543 | | exists |
| `line` | Dividers only (too faint for a control edge) | #DADDEA | #2C3254 | 1.4 / 1.5 | exists |
| `text` | Body text | #161A2E | #E8EAF6 | 17.2 / 15.5 | exists |
| `muted` | Help text, second lines, icons at rest | #5A6078 | #A0A6C2 | 6.2 / 7.7 (5.7 / 7.1 on `chrome`) | exists |
| `outline` | Edges of text boxes, drop-downs, outlined buttons, chips | #767B93 | #7A80A6 | 4.2 / 4.8 | new |
| `error` | Error text and outlines, danger button fill, dot badge | #B3261E | #F2B8B5 | 6.5 / 10.9 | new (today `house::ERROR` #B3261E in both modes: 2.8:1 in dark, fails) |
| `on_error` | Text on a danger button | #FFFFFF | #601410 | 6.5 / 7.7 on `error` | new |
| `success` | "Valid" ticks, done states (text and icons only, never a button) | #1E6B3A | #8FD5A4 | 6.5 / 10.8 | new |
| `warning` | Warning icons and lines | #8A5300 | #F5C26B | 6.3 / 11.3 | new |
| `toast_bg` | Snackbar background (inverse of the page) | #2E3350 | #E8EAF6 | | new |
| `toast_text` | Snackbar text | #FFFFFF | #161A2E | 12.3 / 14.4 on `toast_bg` | new |
| `toast_action` | Snackbar action (Undo) | #C3CBFF | #25338F | 7.8 / 9.0 on `toast_bg` | new |
| `tip_bg` | Tooltip, white text | #3C4043 | #3C4043 | 10.5 | exists (house) |
| `scrim` | Behind a dialog | black 32 % | black 50 % | | new |
| Disabled | Content at 38 % of `text`, container at 12 % | | | 2.4 / 3.2 (exempt) | new (`disabled_text=38`, `disabled_fill=12`) |
| State layers | Tint of the content colour over the resting fill: hover 8 %, pressed 12 %, dragged 16 % | | | | new (`state_hover`, `state_pressed`) |

Rules:
- Colours come only from the palette. No `Color32::from_*` in app code (the blocks check counts them).
- App colours (Sheets green, Docs blue) only in logos.
- Links use `accent`, never a fixed blue (Photos' #0B57D0 on near-black is 3.0:1, fails).
- Photos uses the dark palette whatever the setting.
- Still the old look until card #55 reaches that app: the spreadsheet grid itself (cell selection border
  #1A73E8 with a light blue fill) and the dark filter view bar (#3C4043).

## Type

Roboto everywhere, editors' default font too. Six sizes only (`guide::text`); weights regular and bold.

| Size | Token | Use |
|---|---|---|
| 22 px | `PAGE_TITLE` | Page title, page breadcrumbs, dialog title |
| 18 px | `FILE_NAME` | File name in an editor's top bar |
| 16 px bold | `SECTION_TITLE` | Section heading, empty-state heading, search bar text |
| 14 px | `BODY` | Body, list rows, menus, buttons, field labels (bold), dialog breadcrumbs |
| 12 px | `SMALL` | Help lines, second lines of rows, errors, menu shortcuts, table header labels, notes |
| 11 px bold | `TINY` | Small capitals (a sub-group inside a section), counters |

Off-scale sizes in use today move to the nearest role: 13 → 12 or 14, 15 → 14, 17 and 20 → 18, 28 and 30 → 22.

## Corners

| Radius | Used for |
|---|---|
| 4 px | Text boxes, drop-downs, checkboxes, tooltips, bubbles |
| 8 px | Cards, menus, chips, thumbnails, snackbars |
| 12 px | Dialogs, list cards |
| Pill | Buttons, counters, search bar, tree and nav selection |

Nothing else (today there are 11 different values).

## Spacing

4 px grid (`guide::space`).

| Size | Name | Used for |
|---|---|---|
| 4 | XS | Small gaps: between swatches, icon to label in a drop-down |
| 8 | S | Between related controls, between buttons, list to its add button |
| 12 | M | Inside controls and text boxes |
| 16 | L | Side padding of rows, menus, panels and cards; help line to rows |
| 24 | XL | Dialog padding, between groups, page side margin, above a dialog's buttons |
| 32 | XXL | Below a section divider |

## Elevation

| Level | What | Shadow |
|---|---|---|
| 0 | Pages, panels (they have a divider instead) | none |
| 1 | Menus, cards, snackbars, drag card | y 2, blur 6, black 15 % |
| 2 | Dialogs | y 8, blur 24, black 20 % |

In dark, shadow alpha × 1.5, and a raised thing also uses a lighter surface (`chrome` or `pill`). New tokens
`shadow.menu`, `shadow.dialog`; no shadows defined by hand.

## Motion

| Token | Time | Used for |
|---|---|---|
| `motion.fast` | 100 ms | Hover and pressed fades; things leaving |
| `motion.normal` | 150 ms | Menus, tooltips, snackbars coming in (fade + 4 px slide) |
| `motion.slow` | 200 ms | Side panels, dialogs |
| `motion.spinner_delay` | 300 ms | Before a spinner may show |

Nothing else moves (lists do not animate a reorder). The spinner is the only looping motion. With the
browser's "reduce motion" on, all times are 0.

## Icons

- One family: Material Symbols Rounded, weight 400; outlined at rest, filled when selected or on.
- Sizes: 20 px in rows, menus, trees and toolbars (`ui::ICON_SIZE`), 24 px in top bars (house `ICON`),
  48 px in empty states.
- Colour: `muted` at rest, `text` on hover, `sel_text` when selected, 38 % when disabled.
- Arrows are always icons, never typed characters (› ▾ ▸ ‹ ← →), through one helper `house::chevron` (new):

| Meaning | Icon |
|---|---|
| Go into, next, sub-menu | `chevron_right` |
| Back in a page header | `arrow_back` |
| Previous / next in a pager or viewer | `chevron_left` / `chevron_right` (white versions on photos) |
| Opens a menu or drop-down | `arrow_drop_down`, 4 px right of the label |
| Tree closed / open | `arrow_right` / `arrow_drop_down` (filled triangles) |
| Expand / collapse a section or card | `expand_more` / `expand_less` |
| Sorted column | `arrow_upward` / `arrow_downward`, 18 px |

Arrows inside sentences ("File › Open", "A → Z") stay as text.

## Pointers

| Pointer | Where |
|---|---|
| Hand | Only links and link-like text (breadcrumb parts). Buttons, rows and icons keep the arrow. |
| Text | Text fields |
| Grab / Grabbing | Drag grips / while dragging |
| Resize | Split and column handles |
| Not allowed | Over a refused drop |
| Wait | Never; show a spinner instead |

---

# 2. Components

One section per house piece. Light and dark always come from the tokens above, so only the exceptions are
listed.

## Buttons

| Kind | Look | Where | Status |
|---|---|---|---|
| Main (`house::primary`) | `fill` pill, `on` text | One per place, far right | exists, colour changes from green to navy (new) |
| Other (`house::secondary`) | 1 px `outline` edge, `accent` text | Left of the main one | exists, colour change (new) |
| Text (`house::link`, `house::text_button`) | `accent` text, no edge | Low emphasis: in and under lists | exists / new |
| Danger (`house::danger`) | `error` fill, `on_error` text | Only the confirming button of a confirm | new (design crate has `ui::danger_button`) |
| Add (`house::add_button`) | Text button with a plus icon, "+ Add folder" | Directly under its list, 8 px above, left edge of the card | new |

Sizes: 36 px high, 24 px side padding, at least 88 px wide (text buttons 64), 8 px apart.

- Do: say the action on the button ("Remove", "Move to bin").
- Do not: use `ui.button`; put two main buttons in one place; make anything red at rest.

## Icon buttons (`house::icon_button`, `house::row_action`)

| Icon | Meaning | Tooltip example |
|---|---|---|
| Pencil (`edit`) | Edit or rename | "Change folder" |
| ✕ (`close`) | Remove from this list (the thing itself stays) | "Remove from list" |
| Bin (`delete`) | Delete for good, or move to the bin | "Move to bin" |
| ⋮ (`more_vert`) | More: a row with 3+ actions keeps at most 2 visible and puts the rest here | "More actions" |

- 20 px glyph in a 40 px round hit area (today 36: new), 8 px apart, 16 px from the row's edge.
- `muted` at rest, `text` on hover, hover circle `pill`, focus ring 2 px `focus`.
- Every one has a tooltip: verb + object, plus the shortcut if any ("Delete (Del)").
- `house::icon_button` exists; `house::row_action` with `Action::{Edit, Remove, Delete, More}` is new.

## Text fields and drop-downs (`house::field`, `house::select`)

Exists. 36 px high, 4 px corners, 1 px `outline` edge, 2 px `accent` while focused, `error` when wrong.
Text 14 px, centred top to bottom, 12 px inside. Search bars: 48 px, pill, 16 px text, search icon. A
rename box inside a row is inset at least 4 px all round.

A drop-down shows every choice at once with a ✓ by the current one, as tall as the window allows, then
scrolls. Toolbar drop-downs use `shell::pick_rows` (same rows as menus); a box with a list keeps its
`arrow_drop_down` inside the box. Never fill a list with plain egui buttons.

## Switches, checkboxes, radios

| Piece | Use | Size | Status |
|---|---|---|---|
| Switch (`house::switch`, `switch_row`) | A setting that applies at once | 40 × 22 (kept), row 48 | exists |
| Checkbox (`house::checkbox`) | Picking several items, or an option in a form applied by its button | 18 px box, 40 px hit area, `fill` with an `on` tick | new (28 plain `ui.checkbox` today) |
| Radio row (`house::radio_row`) | One of up to 5 choices that should stay visible; more than 5 = drop-down | 20 px, 40 px hit area, row 48 | new |

The label is part of the hit area.

## Settings section (`house::settings_section`)

16 px bold heading, one 12 px `muted` help line 4 px under it, 16 px above the rows. Sections are split by a
full-width 1 px `line` divider (`house::divider`) with 24 px above and 32 px below. Small capitals only for
a sub-group inside a section, never as the heading.

- Do: put "your files stay safe" sentences in the help line or the confirm.
- Do not: leave a loose note at the bottom of a tab.

Status: `section`, `section_gap`, `caps` exist; `settings_section` and `divider` are new.

## List card and list row (`house::list`, `house::list_row`)

New. See the Settings > Folders mockup.

| Part | Rule |
|---|---|
| Card | One outlined card per list: 12 px corners, 1 px `line`, fill `chrome`; rows split by 1 px lines, no gaps |
| Row height | 48 px one line, 56 px two lines; 16 px side padding |
| Leading icon | 20 px in a 56 px column |
| Name | 14 px `text`, one line, cut with … and the full name as a tooltip |
| Second line | 12 px `muted` (path, size); a problem shows a warning icon and `error` text ("Not available: …") |
| Actions | Icon buttons at the right. Shown all the time in settings and dialogs; on hover and keyboard focus only in dense content lists (Drive, Photos) |
| Hover | Whole row `pill` |
| Empty | One 14 px `muted` line inside the card ("No folders yet"); the add button stays under it |
| Test hook | Every row and action registers a target name |

## Menus (`house::menu`, `menu_row`, `menu_sep`, `menu_inset`)

Exist. Every menu (menu bar, right-click, ⋮, the New button, the avatar menu, pickers, and Docs' and Slides'
menus) is built from these rows.

- Rows run edge to edge, 32 px tall, 16 px side padding, `pill` on hover, no rounded rows; 8 px above the
  first row and below the last. A row has an icon, the label, and a 12 px `muted` shortcut at the right.
  A row without an icon in a menu with icons passes `Some("")` so labels line up. Disabled rows at 38 %.
- Danger rows use `menu_row_danger`.
- Width: 220 px plain, 260–320 px with icons or shortcuts. Menus of names (not commands) fit their content:
  `house::fit_width` = widest label + 16 px each side + icon column + 12 px, between 80 and 480 px.
- Every row in a menu is the same kind of row: a command added under a list of names ("Edit rule") uses the
  list's own row (`MENU_LOOK.list_row`) and counts towards `fit_width`.
- Dividers (`menu_sep`) are 1 px with 8 px above and below, always as wide as the menu (`menu_sep_width`).
- Anything that is not a row (a palette, a heading) sits inside `menu_inset`.
- Sub-menu row (`house::sub_menu`, new): ends in `arrow_right` where the shortcut would go; opens after
  200 ms hover or on Right; Left or Esc closes it.
- Never taller than the window minus 16 px: it scrolls. Right-click menus open at the pointer and flip to
  stay inside the window.
- **Check before Done:** one screenshot of the menu open; every label on one line, on the same left edge,
  highlight as wide as the menu.

## Dialogs (`house::dialog`, `house::confirm`)

| Size | Width | Use |
|---|---|---|
| `DIALOG_S` | 400 px | Questions, confirms, one field |
| `DIALOG_M` | 560 px | Forms, pickers, Share |
| `DIALOG_L` | 800 px | Large content; wider than this = a full page (like the photo editor) |

- Never taller than the window: at most window height − 48 (24 px gap top and bottom; 16 px when the window
  is under 600 px high).
- Title row (22 px title at the top left, ✕ at the top right) and button row are pinned; only the body
  scrolls.
- 24 px padding, 12 px corners, elevation 2, `scrim` behind.
- Esc = ✕ / Cancel. Enter = the main button, when it is enabled and focus is not in a multi-line box.
- Buttons: main far right, others to its left 8 px apart; a side action (New folder) at the far left of the
  same row.
- A dialog with tabs keeps one size across its tabs.

Status: `house::dialog` exists with free widths (15+ different ones today) and no height cap; `Size::{S, M,
L}`, the cap, the pinned footer and Enter are new. Docs and Slides get the same dialog from the design crate.

## Tabs (`house::tabs`, `icon_tabs`)

Exist. Horizontal: row 48 px, 14 px labels at least 88 px wide, the chosen one `accent` and bold with a 3 px
bar under it, 1 px `line` under the row, 16 px below; pinned above the scrolling body. Vertical (Settings):
fixed left list, 40 px rows, pill selection, does not scroll away. Left/Right (Up/Down for vertical) move
between tabs (new).

## Side panels and splits

Fixed widths: `PANEL_S` 280 px (Drive and Photos folder lists), `PANEL_M` 360 px (Sheets side panels,
details, info; today 320 px of content with 16 px padding). Header pinned, body scrolls, only one right-hand
panel open at a time, changes show on the sheet straight away. Collapse with a `chevron_left` icon button in
the header ("Hide folders"), bring back with `chevron_right`. A resizable panel (none yet) gets a 1 px divider
with an 8 px grab zone, min 240, max 480, double-click resets, width remembered (`house::split`, new when first
needed).

## Folder tree (`house::tree`)

New, used by the Drive sidebar, the Photos folder list and the folder picker. See the Move to… mockup.

| Part | Rule |
|---|---|
| Row | 32 px; indent 16 px per level up to 8 levels, then no more indent |
| Layout | Expander box 24, folder icon 20, 8 gap, name |
| Expander | Filled triangles (`arrow_right` / `arrow_drop_down`); shown on every folder whose children are not known yet; disappears if it turns out empty |
| Loading | Opening shows a "Loading…" child row with a 16 px spinner |
| Name | One line, …, full name as tooltip; never wraps |
| Selected / hover | Pill in `sel` / `pill`, inset 8 px from the panel edges |
| Keyboard | Up/Down move; Right opens or goes to the first child; Left closes or goes to the parent; Enter opens; Home/End; type-ahead (1 s) |
| Drop | See [Drag and drop](#drag-and-drop); a closed folder opens after 800 ms of drag hover |

## Breadcrumbs (`house::breadcrumbs`)

New. Separator `chevron_right` 20 px `muted`, 4 px each side. Every part but the last is a button (hover pill,
8 px side padding) and a drop target; the last is plain `text`. Too narrow: keep the first part and the last
two, fold the middle into a "…" button that opens a menu of the hidden folders. Page breadcrumbs 22 px text,
parts 36 px high; dialog breadcrumbs 14 px, parts 24 px high.

## Tables and file lists (`house::table_header`)

New. Header row 40 px, pinned, 12 px `muted` labels. A sortable header is a button: click sorts, again
reverses, arrow after the sorted label. Column resize: 8 px grab zone on a header's right edge, min 80 px
(Name 160). Rows: Drive lists 48 px (Compact 40 px); dense lists (tables in dialogs) 32 px. Names end in …,
never wrap. List/grid toggle: two-part button at the right of the toolbar row (exists). Grid tiles: 8 px
gaps (16 px between Drive cards), label under the tile, one line.

## Scroll bars (`house::scroll`)

| Part | Size | Light / dark |
|---|---|---|
| Handle | 8 px, 12 px under the pointer or while dragging; at least 32 px long; round ends | #DADCE0, hover #BDC1C6 / #5F6368, hover #80868B |
| Lane | 12 px, reserved (a bar never covers content); room kept 16 px (`SCROLL_ROOM`) | page colour |
| Edges | When content is hidden past an edge: 1 px divider + 6 px shade there (`EDGE_SHADE`) | `line`; shade black 12 % / 45 % fading out |

Every scrolling area shows a solid bar, always visible, when the content does not fit: Docs and Slides too.
The only exception is the Sheets tab strip (thin, on hover). `house::scroll` is new and replaces raw
`ScrollArea::vertical()` in app code; the scroll style moves into the design crate so Docs and Slides share it.

## Snackbar (`house::snackbar`)

New; replaces `house::toast` (kept as a wrapper) and Drive's and Notes' own Undo lines.

| Rule | Value |
|---|---|
| Place | Bottom-left, 24 px from the left and bottom edges |
| Size | 48 px high (two lines at most), 344–480 px wide, 8 px corners, elevation 1 |
| Colours | `toast_bg`, `toast_text`, action in `toast_action` |
| Time | 4 s; 8 s with an action (Undo); stays while hovered |
| Count | One at a time; a new one replaces the old |
| Use | Only for things that already happened ("Moved to Reports", "Link copied"). Never for an error that needs a fix |
| Test hook | Keeps `toast_text`; the action is a target |

## Status line (`house::status_line`)

Exists. One line at the top of the content area for loading and for page or panel errors: error icon +
"Couldn't load your photos. Check your connection." + Try again (when retrying can help, new) + Dismiss ✕.

## Loading (`house::loading`)

New; the piece owns the timer, not the screen.

| Time | Show |
|---|---|
| Under 300 ms | Nothing |
| 300 ms – 1 s | Spinner only |
| Over 1 s | Spinner + "Loading…" (or what: "Loading folders…") |
| Over 15 s | "Taking longer than usual." + Try again |
| Failed | Error line (status line) |
| Known length | Progress bar with "3 of 40" (one house piece, new) |
| Known layout (Drive list, Photos grid) | Skeleton rows or tiles in `pill`, instead of a spinner; never both |

## Empty states (`house::empty_state`, `empty_page`, `ui::empty_state_with_icon`)

Exist. 48 px `muted` icon, 16 px bold heading saying what goes here, 14 px line saying how, at most one main
button. An empty list inside a card: one 14 px `muted` line. Search with no hits is not an empty state:
"No results for 'x'" + a Clear search link.

## Field errors (`house::field_error`)

New (same look as today's labels, one helper). 12 px `error` text right under the field, and the field
outline turns `error`. Shown when the field loses focus or on submit, cleared as soon as the value is fixed.
The main button stays enabled and shows the errors on click.

## Tooltips

0.5 s delay, then instant on the next control along a toolbar. Below the target, flipped above at the screen
edge. `tip_bg`, white text, 4 px corners, 8 px side padding, at most 240 px wide (wraps). Hide on pointer leave.
Any cut text shows its full text as a tooltip.

## Long text (`house::middle_ellipsis`)

New. Names: one line, … at the end. Paths and file names where the end matters: … in the middle
("Reports/…/Q3 budget.xlsx"). Never cut mid-character, never wrap a name in a row. Dialog titles may wrap to
two lines.

## Badges, counters, chips

Counter: pill, 16 px high, 11 px bold, `fill` / `on`, capped at "99+". Dot badge: 8 px `error`. Filter chips:
32 px high, 8 px corners, `outline` edge; selected = `sel` fill + check icon, no edge.

## Drag and drop

| Part | Rule |
|---|---|
| Drag card (`house::drag_card`, new) | Icon + name (thumbnail for photos), 40 px high, at most 240 px wide, 90 % opacity, elevation 1; a navy 20 px count badge when several. The item left behind dims to 38 %. Esc cancels |
| Drop target (`house::drop_highlight`, new) | 2 px `accent` outline and 8 % `accent` fill; a target that refuses shows nothing and the pointer becomes Not allowed |
| Insertion line (`house::insert_line`, new) | Re-ordering (Kanban cards and columns, sheet tabs, slides, albums): 2 px `accent` line with a 6 px dot at its start; neighbours do not jump until the drop |
| Auto-scroll | A 48 px zone at each edge of a scrolling area scrolls it during a drag, faster nearer the edge (up to one screen a second) |

## Folder colours

Folders can have one of 14 colours (`house::FOLDER_COLOURS`): muted, easy to tell apart, readable on white
and on the card fill, never a plain primary.

| Name | Hex | Name | Hex |
|---|---|---|---|
| Slate | #5B6B7F | Coral | #E07A5F |
| Ink | #34495E | Terracotta | #B5523B |
| Ocean | #2E7DA3 | Sand | #B08D57 |
| Periwinkle | #6C7FD1 | Mustard | #C9A227 |
| Lavender | #8E7CC3 | Olive | #8A9A3B |
| Plum | #8E4A87 | Sage | #6E9E75 |
| Rose | #C2577A | Teal | #2A9D8F |

A coloured folder is a filled folder in its colour (`folder_fill`); one without a colour is the grey outline.
Swatches: 22 px circles on a 32 px grid, 7 to a row, a dark ring round the current one. The colour is
personal, as in Drive.

## Component gallery (`house::gallery`)

New. A hidden page (`?gallery` on the web build, only with the test hook on, no menu entry) that shows every
house piece in light and dark side by side plus a "Photos dark" strip, in each state (rest, hover, pressed,
focused, disabled, error) forced by a flag. Includes the six text sizes and the palette swatches with their
contrast ratios. A kittest test keeps light and dark snapshot images of it, so any change to a house piece
shows as an image diff in its PR. Every new piece adds a row here.

---

# 3. Patterns

## Pattern library

One entry per settled pattern. New designs start from these entries (P5); a new pattern is argued for and
goes to James. Each entry: the problem, our solution, why, the stress cases it has passed, what others do,
and James's verdict (blank until he has tried it).
The "what others do" lines are a first look; add sources when a pattern
is revisited (process step 3).

### "+ New" button

| | |
|---|---|
| Problem | People need one obvious place to make or add something, in every app, without hunting. |
| Our solution | One "+ New" button in the top bar, where the search bar used to start, with the search bar to its right. It is only as wide as its icon and word need. The menu under it lists what this app can make. Only one filled main button per screen. |
| Why | P5 (same place in every app), P2 (it doesn't move when the side bar is hidden or narrow), P1 (no extra row). It sits next to search, where the eye already is. |
| Stress cases | Not yet run as a full set. |
| What others do | Google Drive and OneDrive put New / Create at the top of the left side bar; Linear and Figma put a compose or + button in the side bar header. Ours stays put when the side bar is hidden. |
| James's verdict | Works really well (2026-11-30). |

### Folder tree arrows

| | |
|---|---|
| Problem | In a folder tree, people must tell "open this folder here" from "go into this folder". |
| Our solution | Filled triangles (▸ closed, ▾ open) open and close a folder in the tree. Chevrons (›) keep meaning "go into". The triangle shows on every folder whose contents aren't known yet and disappears if it turns out empty. |
| Why | P5 (one meaning per symbol), P7 (people know triangles from file managers). |
| Stress cases | Not yet run as a full set. |
| What others do | Google Drive, Windows Explorer and macOS Finder use triangles or small arrows for open/close. |
| James's verdict | Chosen (see [Decisions already taken](#decisions-already-taken)). |

### List rows

| | |
|---|---|
| Problem | Lists of settings and lists of files need to be easy to scan and act on, and names can be very long. |
| Our solution | Settings and dialog lists: one outlined card with 48 px rows (56 px with a second line). Content lists (Drive, Photos): a table header and 48 px rows (40 px Compact) or a grid. Names never wrap; they end in … with the full name as a tooltip. At most two icon buttons on a row, then ⋮. See [List card and list row](#list-card-and-list-row-houselist-houselist_row). |
| Why | P2 (rows keep one height with long names), P1 (dense content lists show actions only on hover or focus), P10 (keyboard focus shows the actions too). |
| Stress cases | Long name and empty list planned in the Settings > Folders test. |
| What others do | Google settings pages and Material 3 lists use outlined cards with dividers; Drive uses 48 px rows. |
| James's verdict | |

### Confirm in the row

| | |
|---|---|
| Problem | A rare action with large consequences inside a settings list (removing a folder from Settings > Folders) needs a check, but a pop-up dialog takes people away from the list. |
| Our solution | The row itself turns into the question, says what stays safe, and offers Cancel and the action in a red button. See [Confirm and Undo](#confirm-and-undo). |
| Why | P9 (confirmed in place), P3 (Cancel is right there), and James's rule: ask only when an action is rare AND has large consequences. |
| Stress cases | Not yet run as a full set. |
| What others do | Most apps use a dialog for this. |
| James's verdict | |

### Snackbar with Undo

| | |
|---|---|
| Problem | Frequent, small actions (move to bin, take a photo out of an album) should happen at once, but a mistake must be easy to put back. |
| Our solution | Do it at once and show one message at the bottom left ("Moved to Reports") with Undo for 8 s; Ctrl+Z also undoes it. Never used for errors that need a fix. See [Snackbar](#snackbar-housesnackbar). |
| Why | P9 (no question for small things, Undo instead), P3 (a visible way back), P6 (the person sees what happened). |
| Stress cases | Not yet run as a full set. |
| What others do | Gmail, Google Drive and Material 3 use the same bottom-left snackbar with Undo. |
| James's verdict | |

### Empty state

| | |
|---|---|
| Problem | An empty page or list looks broken unless it says what goes there and how to start. |
| Our solution | A 48 px grey icon, a bold heading saying what goes here, one line saying how, and at most one main button. Inside a card: one grey line. A search with no results is not an empty state: "No results for 'x'" and a Clear search link. See [Empty states](#empty-states-houseempty_state-empty_page-uiempty_state_with_icon). |
| Why | P8 (the first-time user knows what to do), P6 (empty is shown as empty, not as loading or failed). |
| Stress cases | Not yet run as a full set. |
| What others do | Google Drive, Notion and Linear show an illustration or icon with one line and one button. |
| James's verdict | |

## Lists

Settings and dialog lists are a list card with list rows; content lists (Drive, Photos) use the table header
and 48 px rows or a grid. Names never wrap. An add action sits under its list. Actions on a row are icon
buttons, at most two visible plus ⋮.

## Confirm and Undo

**The rule (James, 2026-11-30): ask "Are you sure?" whenever an action is unlikely to be done often AND has
large consequences.** Everything else happens at once, with Undo when it can be undone.

| Situation | What happens | Example |
|---|---|---|
| Rare + large consequences, inside a settings list | **Confirm in the row** (`house::confirm_inline`, new): the row turns into the question, what stays safe, Cancel (text button) and the action in a danger button. Row 56 px | Removing a folder from Settings > Folders: "Take "Music" off this list? Your files stay where they are." [Cancel] [Remove] |
| Frequent, small, easy to put back, inside an app | **Do it at once + snackbar with Undo** (8 s), and Ctrl+Z also undoes it | Photo out of an album, a label off a card, a checklist item, Move to bin |
| Permanent, many items at once, affects other people, or resets things | **Confirm dialog** (`house::confirm`, size S): the question names the thing; the red button repeats the action name | Delete forever, Empty bin, deleting many items, revoking a share, resetting settings |

Wording: the question names the thing; the button repeats the verb ("Remove", "Delete forever"), never
"OK" or "Yes"; red only on the confirming button. Never "Click again to …".

## Sections

Settings pages are a stack of settings sections. Inside panels and dialogs, a group of fields gets a 16 px
bold heading (not a bold label); 24 px between groups.

## Dialogs

Pick the size by content (S, M, L), never a number. Fit the window; only the body scrolls. One main button.
A dialog with live changes closes with Done; one that applies on click has Cancel + the action.

## Trees and navigation

Folder trees use `house::tree`, paths use `house::breadcrumbs`. In a page: breadcrumbs above the list, tree in
the 280 px left list. In a picker dialog (Move to…): breadcrumbs under the title, tree in the scrolling body.

## Menus

See the menu component. Top menus, ⋮ menus and right-click menus are the same object.

## Scrolling

Pinned: app top bar, toolbars, dialog title and button rows, tab rows, table and list header rows,
breadcrumbs, side-panel headers, the Sheets tab strip. Only the body between them scrolls. Never a scroll
area inside a scroll area, never a whole dialog or panel scrolling with its header.

## Loading, empty and error

Loading through `house::loading` (with its deadline), empty through the empty-state pieces, errors in the
right place:

| Error kind | Where |
|---|---|
| A wrong value in a field | Field error under the field |
| A page or panel could not load | Status line at the top, with Try again |
| A step failed after the user did something | Snackbar with Try again, or the status line |
| Never | A loose coloured label in the page; an error dismissed with "OK" |

## Messages

Done messages ("Folder added.") are a snackbar, with Undo when the step can be undone. A message that needs
reading ("Heads up") is a size S dialog with an OK button, in Starbase's words (never "GridCraft").

## Keyboard

Reading order: top bar, left list, page title actions, content, right panel. In dialogs: fields first, then
the footer left to right with the main button last. Arrow keys move inside lists, grids, menus and tabs (one
Tab stop per group). Esc closes the top dialog or menu. Focus ring on keyboard focus only (2 px `focus`, 2 px
outside the shape); a focused text field shows its 2 px `accent` outline instead.

## Narrow and short windows

Designed at 1280 × 800, must work down to 960 × 600. Collapse in this order: (1) left list to icons below
1100 px, (2) toolbar items into "More" (`ui::overflow_toolbar`), (3) right panel overlays instead of pushing,
below 1000 px, (4) page-title actions into a ⋮ menu. Short windows: dialog bodies scroll, titles and buttons
stay visible.

## Paste

Every app's menu Paste follows one standard from crate `starbase-clipboard` (decisions.md 2026-11-26): the
app's own copy pastes at once while the tab kept focus; otherwise https reads the clipboard (the browser may
ask); on http or a refused read a small card "Press Ctrl+V now" shows at the top, with one reason line and a
"Don't explain again" tick. It is not a modal: Ctrl+V pastes where the menu was opened and closes it.

## Live preview

Where a change can be shown before it is applied (colours, formats), show it straight away; Cancel puts it back.

## Photos left list

Above the divider: views (Photos, Albums, People, Places, Timeline, Events). Below: tools and settings
(Duplicates, Locked, future tools). No "More" menu. Defined by `nav_rows` in `app/src/home/photos/albums.rs`.

---

# 4. Wording

Sentence case everywhere ("Move to bin"). A trailing "…" only when the command asks for more before acting
("Rename…" in a menu, not on the dialog's button). Buttons say the action, never "OK"/"Yes".

| Word | Use it for | Never for |
|---|---|---|
| Move to bin | Anything that goes to the Bin and can come back (files, folders, photos, notes, boards, notebooks) | Things with no bin |
| Delete forever | Only inside the Bin, and "Empty bin" | Anything outside the Bin |
| Delete | Destroying a part of a document that has no bin but has Undo: rows, columns, sheet tabs, comments, filter views, slides, albums ("pictures stay") | Files, photos and notes |
| Remove | Taking something out of a container without destroying it: from an album, a board column, a person from sharing, a word from My words, a song from the queue, a folder from a Settings list | Destroying anything |
| New | Making a fresh empty item from a New menu (New folder, New album) | Putting existing things in |
| Add | Putting existing things into something (Add photos, Add to album, Add comment; "Add a comment" only as a field hint) | Making a new empty item |
| Create | Only the main button of a dialog that makes something ("Create", "Create account"), and Sheets' "Create a filter" | Menu items (use New) |
| Rename | The menu item ("Rename…") and its dialog's main button | "Save" in a rename dialog |
| Share | Opening the share dialog; its main button is "Send" when inviting, "Done" otherwise | Copying a link ("Copy link") |
| Save | Main button of a form that applies only when clicked (Settings pages); not "Save settings" | Panels that apply live |
| Done | Closing a panel or dialog whose changes already applied | Forms that apply on click |
| Apply | Applying a choice to the selection while the panel stays open | Closing |
| Cancel | Leaving a dialog and throwing its choices away | Closing with nothing to lose (use Close / ✕) |
| Close | Leaving a view with nothing to lose; the ✕ tooltip | Discarding edits |
| OK | Only on a pure message with nothing to decide ("Heads up") | Anything that does something; dismissing an error |
| Yes / No | Only answering a question about a fact ("Is this Sam?") | Confirming an action |
| Dismiss | Hiding a message or error line | Cancelling a dialog |
| Got it | Hiding a one-time hint | Anything that does something |
| Undo / Try again | Undo in snackbars; Try again after a failure that may pass | "Retry" |
| Error sentence | "Couldn't <verb> <thing>. <What to do>." | "Could not", "Failed", "Error:", raw server text |
| Sign in / Sign out | The account | "Log in", "Log out" |
| Bin | The place ("Bin", "Empty bin") | "Trash" |

**Notes:** a whole note is moved to the Bin ("Move to bin", kept 30 days, as Google Keep), like files
(James, 2026-11-30). Today it says "Delete" with an inline Undo line (`home/notes/wall.rs`); build step 20
changes it.

---|---|---|---|
| A. Notes go to the Bin (recommended in the plan) | "Move to bin", kept 30 days, as Google Keep | One rule for every app; the Bin covers mistakes found later | Notes need a Bin view and restore |
| B. Notes stay deleted directly | "Delete" + Undo snackbar (8 s) | No new Bin work | The only content in Starbase with no Bin; a mistake found after 8 s is lost |

---

# 5. Build plan

One plan merging the three card 139 plans; each line is one PR unless split. Size: S under a day, M 1–2 days,
L 3+ days. Every step with UI adds its pieces to the gallery and a click test (`starbase_ui.py`) checked in
Chromium and Firefox, light and dark, at 1280 × 800 and 960 × 600.

| Step | What | Size | Runs | Overlaps |
|---|---|---|---|---|
| 1 | **Foundations and first user.** New tokens in `deep_space` (error, on_error, success, warning, outline, disabled, state layers, toast, scrim, shadows, motion) + contrast test; button colours to navy in house.rs (fixes ~125 calls at once); new pieces: `settings_section`, `divider`, `list`, `list_row`, `row_action`, `confirm_inline`, `danger`, `add_button`, `text_button`, `checkbox`, `radio_row`, `field_error`, `snackbar`; component gallery + snapshot test; blocks check gains `raw-colour`, `raw-radius`, `raw-shadow`, `raw-loading`, `ok-button`; Settings > Folders rebuilt with them (+ its real-input script) | L (split into 1a tokens + contrast test + blocks check, 1b pieces + gallery, 1c Settings > Folders) | First; blocks everything below except 138 | #55 (gets the full token set; does not redo the button colour), #70 (blocks check), #138 |
| 2 | Scroll bars everywhere: house scroll style in the design crate, Docs and Slides use it, dark handle fixed; `house::scroll` with edge shades | S | After 1, parallel | |
| 3 | `house::chevron` and the arrow set; replace 18 glyph variants; filled-triangle tree expanders | S–M | After 1, parallel | #78 K (Kanban chevron), #127 (viewer and back arrows) |
| 4 | States: one `state_fill`, keyboard focus ring, disabled look, in icon_button, list_row, menu_row, quiet, chips | M | After 1, parallel | #78 L, Q |
| 5 | Dialog sizes S/M/L, height cap, pinned footer, Enter; move ~56 dialogs file by file; Docs/Slides `Modal`s to the shared dialog | M | After 1; touches many files, keep to one lane | #137 (Settings frame only, not its tabs), #78 T, #138 |
| 6 | `house::tree` + `house::breadcrumbs`; folder picker first, then Drive sidebar (32 px rows, no wrap, keyboard), Photos folder list, file browser | L | After 3; build them once | **#138 owns the folder picker: build the pieces there or here, never twice** |
| 7 | One message system: snackbar takes over Drive's Undo note and the Notes Undo line; Ctrl+Z | M | After 1, parallel | #127 (Photos undo) |
| 8 | `house::loading` (delay, 15 s deadline, Try again), skeletons for Drive list and Photos grid, one progress bar; replace the 47 strings app by app | M | After 1, parallel | #127 step 1 (Photos frame) |
| 9 | Errors and wording: status line Try again; "OK" → Dismiss or the action; "Could not"/"Failed" → "Couldn't"; wording test | S | After 1, parallel | |
| 10 | `house::middle_ellipsis` + truncation tooltips | S | After 1, parallel | Step 6 breadcrumbs |
| 11 | Menus outside house rows (Slides, chart/cf/dv panels, date picker year list) + `sub_menu` | S–M | After 1, parallel | #78 P |
| 12 | Drive list: pinned 40 px sortable header, 48 / 40 px rows | M | After 5 | Drive app step |
| 13 | Drag and drop: drag card, drop highlight, insertion line, auto-scroll; Kanban first, then Drive and the tree | M | After 6 | #115, #78 K, L |
| 14 | Pointers: hand only on links; Grabbing, Not allowed | S | Any time after 1 | |
| 15 | Settings, the other tabs: `messages()` → snackbar, "Click again" → inline confirm, radios, sections | M | After 1 | **#137 (same file): run #137 first or in the same PR**; #78 F, T |
| 16 | Sheets panels and dialogs: checkboxes, radios, Edit/Delete links → icons, field errors, My words list | M | After 1, parallel | #78 Q |
| 17 | Drive: Delete forever buttons → danger in confirm, loose error, green bits | S | After 1 and 7 | |
| 18 | Photos: people confirm, loose errors, section headings | S | Inside #127's jobs | **#127** (same screens) |
| 19 | Kanban: checklist ✕ + Undo, column ⋮ menu, Remove column confirm, "+ Add column" | S | With #115 | **#115** (same code), #78 K, L, M |
| 20 | Notes: notes go to the Bin ("Move to bin" on a note, Bin view with restore and Delete forever, 30-day clean-up, Undo snackbar instead of the inline Undo line) + icon buttons in the note dialog, checkboxes, sections | S–M | After 1, parallel | #78 N |
| 21 | Docs + Slides: house buttons via the design crate, loose error | S | After 1 | #55 |
| 22 | Type sweep to six sizes | M | Per app, with #55 | #55, #78 G |
| 23 | Colour sweep, one PR per app (Photos, Drive previews, Music, Sheets panels, Docs, Slides) | L | Per app | #127, #55, #78 O, P, R, T |
| 24 | Narrow-window collapse order, checked at 960 × 600 | M | Last | Steps 5, 11 |

Parallel lanes after step 1: (a) steps 2, 3 → 6 → 13; (b) 4, 10, 14; (c) 5 → 12; (d) 7, 8, 9; (e) app
steps 15–21 as their overlapping cards allow. #78 items (F, G, K, L, M, N, O, P, Q, R, T) are ticked off in
the steps named above.
