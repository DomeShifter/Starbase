#!/usr/bin/env python3
"""Writes starsheets/app/licences.html: the notices of everything Starbase is built with, on one page.
"Open-source licences" in the About window opens it (starbase-design, about.rs), in every app.

Run it after an engine's pin (upstream.pin) or a bundled font or word list changed, with the engines
fetched (each app's scripts/fetch-upstream.sh):

    python3 starsheets/scripts/make-licences.py [--engines DIR]

DIR holds stardocs/upstream/wordcraft, starsheets/upstream/gridcraft and slides/upstream/deckcraft
(default: this repository). Each app has a test that goes red when its engine's notices aren't on the
page. A file that is missing stops the script: a notice is never left out in silence."""
import argparse
import html
import pathlib

REPO = pathlib.Path(__file__).resolve().parents[2]
WORD, GRID, DECK = "stardocs/upstream/wordcraft", "starsheets/upstream/gridcraft", "slides/upstream/deckcraft"

# (heading, [files]); a path under an engine is looked up in --engines.
SECTIONS = [
    ("Starbase", ["NOTICE", "starsheets/NOTICE", "LICENSE-MIT"]),
    ("WordCraft (Docs)", [f"{WORD}/{f}" for f in ("NOTICE", "ATTRIBUTION.md", "LICENSE-MIT")]),
    ("GridCraft (Sheets)", [f"{GRID}/{f}" for f in ("NOTICE", "ATTRIBUTION.md", "LICENSE-MIT")]),
    ("DeckCraft (Slides)", [f"{DECK}/{f}" for f in ("NOTICE", "ATTRIBUTION.md", "LICENSE-MIT", "licenses/pdf-writer/LICENSE-ICC.txt")]),
    ("Apache License 2.0", ["LICENSE-APACHE"]),
    ("Word lists", ["starsheets/crates/spell/data/en-gb/LICENCE-SCOWL.txt", "starsheets/crates/spell/data/en-us/LICENCE-SCOWL.txt"]),
    ("Names of characters", ["starsheets/crates/design/src/ui/character_picker/LICENSE-UNICODE.txt"]),
    (
        "Fonts",
        ["starsheets/crates/design/roboto/OFL.txt"]
        + [f"{WORD}/assets/fonts/OFL-{f}.txt" for f in ("Inter", "JetBrainsMono", "SourceSans3", "SourceSerif4")]
        + ["stardocs/app/fonts/office/LICENSE-OFL-*.txt", "stardocs/app/fonts/web/LICENSE-*.txt", "stardocs/app/fonts/emoji/LICENSE-OFL-*.txt", "slides/app/fonts/more/LICENSE-OFL-*.txt"],
    ),
]

STYLE = """:root{color-scheme:light dark}
body{font:14px/1.5 Roboto,system-ui,sans-serif;max-width:46rem;margin:0 auto;padding:24px 16px}
h1{font-size:22px;font-weight:400}h2{font-size:16px;margin-top:40px}h3{font-size:14px;margin-top:24px}
pre{font:12px/1.5 ui-monospace,monospace;white-space:pre-wrap;overflow-wrap:anywhere}"""


def files(pattern, engines):
    root = engines if "/upstream/" in pattern else REPO
    found = sorted(root.glob(pattern))
    if not found:
        raise SystemExit(f"missing: {root / pattern}")
    return [(f.relative_to(root).as_posix(), f.read_text(encoding="utf-8")) for f in found]


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--engines", type=pathlib.Path, default=REPO)
    engines = ap.parse_args().engines
    nav, body, seen = [], [], set()
    for n, (title, patterns) in enumerate(SECTIONS):
        nav.append(f'<li><a href="#s{n}">{html.escape(title)}</a></li>')
        body.append(f'<h2 id="s{n}">{html.escape(title)}</h2>')
        for name, text in (f for p in patterns for f in files(p, engines)):
            if text in seen:
                continue
            seen.add(text)
            body.append(f"<h3>{html.escape(name.replace('/upstream/', '/'))}</h3>\n<pre>{html.escape(text, quote=False)}</pre>")
    # The engines point at the Apache text we show once: it has to be that text.
    ours = (REPO / "LICENSE-APACHE").read_text(encoding="utf-8")
    for d in (WORD, GRID, DECK):
        if files(f"{d}/LICENSE-APACHE", engines)[0][1] != ours:
            raise SystemExit(f"{d}/LICENSE-APACHE differs from ours: add it to SECTIONS")
    page = f"""<!doctype html>
<html lang="en">
<!-- Made by starsheets/scripts/make-licences.py: don't edit. -->
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>Open-source licences - Starbase</title>
<style>
{STYLE}
</style>
</head>
<body>
<h1>Open-source licences</h1>
<p>Starbase is built with the work of many people. These are their notices and licences.
The licences of the fonts in Sheets' font menu are in <a href="webfonts/NOTICE.txt">their own list</a>.</p>
<ul>
{chr(10).join(nav)}
</ul>
{chr(10).join(body)}
</body>
</html>
"""
    out = REPO / "starsheets/app/licences.html"
    out.write_text(page, encoding="utf-8")
    print(f"{out.relative_to(REPO)}: {len(page) // 1024} KB")


main()
