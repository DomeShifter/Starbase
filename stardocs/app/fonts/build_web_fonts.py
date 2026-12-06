#!/usr/bin/env python3
"""Builds app/fonts/web/: the stand-in fonts Docs fetches on demand (card 283).

Sources are pinned: google/fonts at one commit, each file with its sha256 (a changed upstream file
stops the build). Static files (Lato, Tinos, Cousine) are copied unmodified; variable files (the rest)
are cut at weight 400 and 700 (width 100, other axes at their default) and subset to Latin, Latin
Extended, Greek, Cyrillic and common punctuation, hinting dropped. Run: python3 build_web_fonts.py
(needs fonttools + brotli; downloads need network). Output names: <Family>-<Regular|Bold|Italic|BoldItalic>.ttf
"""
import hashlib, os, sys, urllib.parse, urllib.request
from fontTools.ttLib import TTFont
from fontTools.varLib import instancer
from fontTools import subset

PIN = "4662aa00aa3cbe69de11428b65ead922c2ab9683"  # google/fonts main, 2026-12-06
BASE = f"https://raw.githubusercontent.com/google/fonts/{PIN}/"
OUT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "web")
RANGES = "U+0000-024F,U+0370-03FF,U+0400-052F,U+1E00-1EFF,U+2000-206F,U+20A0-20CF,U+2100-214F,U+2190-21FF,U+2200-22FF,U+25A0-25FF"

# family: (dir in google/fonts, kind, upright source, italic source or None, bold/regular static names)
VARIABLE = {
    "OpenSans": ("ofl/opensans", "OpenSans[wdth,wght].ttf", "OpenSans-Italic[wdth,wght].ttf"),
    "Merriweather": ("ofl/merriweather", "Merriweather[opsz,wdth,wght].ttf", "Merriweather-Italic[opsz,wdth,wght].ttf"),
    "Montserrat": ("ofl/montserrat", "Montserrat[wght].ttf", "Montserrat-Italic[wght].ttf"),
    "PlayfairDisplay": ("ofl/playfairdisplay", "PlayfairDisplay[wght].ttf", "PlayfairDisplay-Italic[wght].ttf"),
    "NotoSerif": ("ofl/notoserif", "NotoSerif[wdth,wght].ttf", "NotoSerif-Italic[wdth,wght].ttf"),
    "Gelasio": ("ofl/gelasio", "Gelasio[wght].ttf", "Gelasio-Italic[wght].ttf"),
    "RobotoSlab": ("apache/robotoslab", "RobotoSlab[wght].ttf", None),
}
STATIC = {"Lato": "ofl/lato", "Tinos": "ofl/tinos", "Cousine": "ofl/cousine"}
FACES = ["Regular", "Bold", "Italic", "BoldItalic"]
# sha256 of every downloaded source (filled by `--pin`, checked on every build)
SHA = {}
PINFILE = os.path.join(os.path.dirname(os.path.abspath(__file__)), "web-sources.sha256")


def get(path):
    with urllib.request.urlopen(BASE + urllib.parse.quote(path), timeout=120) as r:
        data = r.read()
    h = hashlib.sha256(data).hexdigest()
    if os.path.exists(PINFILE) and "--pin" not in sys.argv:
        want = {l.split(None, 1)[1].strip(): l.split()[0] for l in open(PINFILE).read().splitlines()}
        if want.get(path) != h:
            sys.exit(f"{path}: sha256 {h} is not the pinned one")
    SHA[path] = h
    return data


def cut(data, weight, name):
    f = TTFont(__import__("io").BytesIO(data))
    limits = {}
    for a in f["fvar"].axes:
        limits[a.axisTag] = weight if a.axisTag == "wght" else (100 if a.axisTag == "wdth" else a.defaultValue)
    f = instancer.instantiateVariableFont(f, limits, updateFontNames=False)
    opts = subset.Options()
    opts.hinting = False
    opts.layout_features = ["*"]
    opts.name_IDs = ["*"]
    opts.notdef_outline = True
    opts.glyph_names = False
    opts.legacy_kern = True
    s = subset.Subsetter(opts)
    s.populate(unicodes=subset.parse_unicodes(RANGES))
    s.subset(f)
    f.save(os.path.join(OUT, name))


os.makedirs(OUT, exist_ok=True)
for fam, (d, up, it) in VARIABLE.items():
    for src, faces in ((up, ("Regular", "Bold")), (it, ("Italic", "BoldItalic"))):
        if src is None:
            continue
        data = get(f"{d}/{src}")
        for face, w in zip(faces, (400, 700)):
            cut(data, w, f"{fam}-{face}.ttf")
for fam, d in STATIC.items():
    for face in FACES:
        open(os.path.join(OUT, f"{fam}-{face}.ttf"), "wb").write(get(f"{d}/{fam}-{face}.ttf"))
if "--pin" in sys.argv:
    open(PINFILE, "w").write("".join(f"{h}  {p}\n" for p, h in sorted(SHA.items())))
