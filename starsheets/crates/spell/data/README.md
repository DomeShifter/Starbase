# Spelling data

| File | Source | Licence |
|---|---|---|
| `en-gb/spelling.aff`, `en-gb/spelling.dic` | craft-i18n `language-data/en-gb` at commit 1e515422afdda2f317af430c1f9d68a5f83935b4 (SCOWL en_GB-ise, size 60) | SCOWL licence, `en-gb/LICENCE-SCOWL.txt` |
| `en-us/spelling.aff`, `en-us/spelling.dic` | craft-i18n `language-data/en-us`, same commit (SCOWL en_US, size 60) | SCOWL licence, `en-us/LICENCE-SCOWL.txt` |
| `en-us/en-extra.txt` | craft-i18n `language-data/en-us`, same commit (WordCraft's supplement of modern words) | MIT OR Apache-2.0 |
| `modern-words.txt` | Starbase's own add-on list | MIT OR Apache-2.0 (this repo) |

Files are copied unchanged. To update: copy the same paths from a newer craft-i18n commit and
change the commit above. The web build serves `<lang>/spelling.aff` and `<lang>/spelling.dic`
as static files and loads only the language the user picked (about 183 KB gzip each).

## Another language

1. Put its `spelling.aff` and `spelling.dic` in a folder here, unchanged, with its licence, and add a line to the table above.
2. Add a row to `ROWS` in `src/languages.rs`. Settings, the menus, what the server accepts, the downloads and grammar read it from there.
3. Add a line for the folder to `starsheets/app/index.html`, as for `en-gb`: it puts the files under the site's `/spell/`, where every app fetches them.

Docs still asks this checker about English only: text in another language is checked by the engine (card 633, step L2a).
`src/pretend.rs` holds languages that don't exist, for tests only; a program for the browser with them doesn't compile.
