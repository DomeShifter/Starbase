# Fonts

Arimo (Regular, Bold, Italic, Bold Italic) by Steve Matteson, from the ChromeOS core fonts release
`croscorefonts-1.31.0` (https://commondatastorage.googleapis.com/chromeos-localmirror/distfiles/croscorefonts-1.31.0.tar.bz2),
licensed under the Apache License 2.0 (`LICENSE-APACHE`). Arimo is drawn to Arial's widths, so
Starbase Docs draws Arial text (a new document's default font) in it and lines break where they do in
Word and Google Docs. WordCraft already treats Arimo as Arial's twin; the app only has to load it
(`stardocs/app/src/bundled_fonts.rs`).

Changed only by removing the hinting tables, which keeps every glyph and every width (1.3 MB instead
of 2.3 MB), with fontTools 4.55.3:
`pyftsubset Arimo-X.ttf --glyphs='*' --unicodes='*' --no-hinting --layout-features='*' --name-IDs='*' --name-languages='*' --notdef-outline --glyph-names --legacy-kern --drop-tables+=DSIG`

## office/: Carlito and Caladea

NOTICE: Carlito (Regular, Bold, Italic, Bold Italic), Copyright 2013 The Carlito Project Authors
(https://github.com/googlefonts/carlito), with Reserved Font Name "Carlito", licensed under the SIL
Open Font License 1.1 (`office/LICENSE-OFL-Carlito.txt`). Unmodified files from Google Fonts
(https://github.com/google/fonts, `ofl/carlito`): the Reserved Font Name allows no changed copy
under the name "Carlito", and "Carlito" is the name WordCraft looks for.

NOTICE: Caladea (Regular, Bold, Italic, Bold Italic), Copyright 2012 The Caladea Project Authors
(https://github.com/huertatipografica/Caladea), licensed under the SIL Open Font License 1.1
(`office/LICENSE-OFL-Caladea.txt`). From Google Fonts (`ofl/caladea`), with the hinting tables
removed by the same `pyftsubset` command as Arimo (it has no Reserved Font Name; 216 KB instead of
333 KB).

Carlito is drawn to Calibri's widths and Caladea to Cambria's (Word's default fonts since 2007).
WordCraft already treats them as twins, so documents written in Calibri or Cambria keep their line
breaks. The desktop program carries them inside it. The web app fetches them from beside the page
(`office/`, copied there by Trunk) after it starts, so the program download stays the same size
(together they are 3.0 MB, 0.83 MB brotli).

## office/StarbaseSymbols-Regular.ttf (card 626)

260 arrows, mathematical signs and shapes that none of the fonts above has, for Insert > Special characters
and for documents that have them. Cut from Noto Sans Math (Copyright 2022 Google LLC) and Noto Sans
Symbols 2 (Copyright 2022 The Noto Project Authors, https://github.com/notofonts/symbols; SIL Open Font License 1.1, no Reserved Font Name, `office/LICENSE-OFL-StarbaseSymbols.txt`)
by `build_symbols_font.py` (it checks the sha256 of both), with Roboto's line height, under a name of its own:
a document that asks for Noto Sans Math must not get this small part of it. Fetched after start, like Carlito.

## NotoEmoji-Regular.ttf

Noto Emoji (monochrome), Copyright The Noto Project Authors, SIL Open Font License 1.1
(https://github.com/google/fonts, `ofl/notoemoji`), unmodified (the copy egui bundles). Added by
`bundled_fonts.rs` as the page's emoji fallback.

## emoji/NotoColorEmoji-b8e25ea68db82f9e.ttf (card 625)

Noto Color Emoji 2.057 (COLRv1: drawings, not pictures), Copyright The Noto Project Authors, SIL Open Font
License 1.1 (`emoji/LICENSE-OFL-NotoColorEmoji.txt`, https://github.com/googlefonts/noto-emoji), unmodified.
5.0 MB, 2.4 MB as sent (brotli). Fetched only when a document has an emoji. The name ends in the first 16 digits of
the file's SHA-256, so that a browser may keep it for a year: a new version gets its own name.

## web/ (card 283: fetched on demand, never at start)

Word and Google Docs stand-ins, built by `build_web_fonts.py` from google/fonts at one pinned commit
(each file's sha256 in `web-sources.sha256`). Licence files are the upstream ones, byte for byte:
Tinos and Cousine (googlefonts/tinos, googlefonts/cousine), Lato, Open Sans, Merriweather, Montserrat,
Playfair Display, Noto Serif and Gelasio are SIL OFL 1.1 (`web/LICENSE-OFL-*.txt`; Tinos is OFL at
the pinned commit, not Apache); Roboto Slab is Apache 2.0 (`web/LICENSE-APACHE-RobotoSlab.txt`).
