#!/usr/bin/env python3
"""Builds office/StarbaseSymbols-Regular.ttf (card 626): the arrows, mathematical signs and shapes that
none of the fonts Docs always has can draw, so that Insert > Special characters can offer them.

Cut from Noto Sans Math and Noto Sans Symbols 2 (SIL Open Font License 1.1, no Reserved Font Name), hinting
and the MATH table dropped, joined into one file under a name of its own: a document that asks for "Noto
Sans Math" must not get this small part of it. Its line is Roboto's (0.928 + 0.244 em), so that a line with
one of these characters is no higher than the lines around it.
Run: python3 build_symbols_font.py NotoSansMath-Regular.ttf NotoSansSymbols2-Regular.ttf
(needs fonttools; the two files are checked against the sha256 below)
"""
import hashlib, io, os, sys
from fontTools import merge, subset
from fontTools.ttLib import TTFont

HERE = os.path.dirname(os.path.abspath(__file__))
REPO = os.path.join(HERE, "..", "..", "..")
OUT = os.path.join(HERE, "office", "StarbaseSymbols-Regular.ttf")
SHA = {
    "NotoSansMath-Regular.ttf": "3f495fe933c06786e4d5f6d86b8ee70b6753a68ee3b9d87528726de0f6e2c47d",
    "NotoSansSymbols2-Regular.ttf": "7d5fb73b7ca67a6798101741f5d280a3d016a56a197afcd4199dbb57b4b82a21",
}
# What Docs has from its first frame or fetches at once: none of these characters is taken again.
HAS = [
    os.path.join(REPO, "starsheets/crates/design/roboto/Roboto-Regular.ttf"),
    os.path.join(HERE, "Arimo-Regular.ttf"),
    os.path.join(HERE, "NotoEmoji-Regular.ttf"),
    os.path.join(HERE, "office/Carlito-Regular.ttf"),
    os.path.join(HERE, "office/Caladea-Regular.ttf"),
] + [
    os.path.join(REPO, "stardocs/upstream/wordcraft/assets/fonts", f"{n}-Regular.ttf")
    for n in ("SourceSans3", "SourceSerif4", "Inter", "JetBrainsMono")
]
WANT = {*range(0x2190, 0x2300), *range(0x25A0, 0x2600), *range(0x27F0, 0x2800), 0x2612,
        0x2662, 0x2664, 0x2667, 0x266C, 0x266E, 0x27A2, 0x27A4}  # 27A2 is also the "Arrowhead" bullet
KEEP = {"GlyphOrder", "head", "hhea", "maxp", "OS/2", "hmtx", "cmap", "loca", "glyf", "name", "post"}
NAME = "Starbase Symbols"

have = set()
for p in HAS:
    have |= set(TTFont(p, lazy=True).getBestCmap())
left, parts = WANT - have, []
for path in sys.argv[1:3]:
    data = open(path, "rb").read()
    if hashlib.sha256(data).hexdigest() != SHA[os.path.basename(path)]:
        sys.exit(f"{path}: not the pinned file")
    f = TTFont(io.BytesIO(data))
    take = left & set(f.getBestCmap())
    left -= take
    o = subset.Options()
    o.hinting, o.layout_features, o.glyph_names, o.notdef_outline = False, [], False, True
    o.drop_tables += ["MATH", "GSUB", "GPOS", "GDEF"]
    o.bidi_closure = False  # or it adds mirrored signs that other fonts have already
    s = subset.Subsetter(o)
    s.populate(unicodes=take)
    s.subset(f)
    for t in [t for t in f.keys() if t not in KEEP]:
        del f[t]
    f["OS/2"].version = 1  # the two files have different ones, and later fields can't be joined
    f["OS/2"].fsSelection &= 0x7F
    b = io.BytesIO()
    f.save(b)
    b.seek(0)
    parts.append(b)
f = merge.Merger().merge(parts)
em = f["head"].unitsPerEm
up, down = round(0.927734375 * em), round(0.244140625 * em)  # Roboto's hhea: 1900 and 500 of 2048
f["hhea"].ascent, f["hhea"].descent, f["hhea"].lineGap = up, -down, 0
os2 = f["OS/2"]
os2.sTypoAscender, os2.sTypoDescender, os2.sTypoLineGap = up, -down, 0
os2.usWinAscent, os2.usWinDescent = up, down
names = f["name"]
for n in list(names.names):
    if n.nameID in (1, 3, 4, 6, 16, 17):
        names.removeNames(nameID=n.nameID)
for i, text in ((1, NAME), (2, "Regular"), (3, NAME + " Regular"), (4, NAME), (6, "StarbaseSymbols-Regular")):
    names.setName(text, i, 3, 1, 0x409)
f["head"].created = f["head"].modified = 0
f.recalcTimestamp = False
f.save(OUT)
print(f"{len(WANT - have) - len(left)} characters, {os.path.getsize(OUT)} bytes; nobody has {sorted(map(hex, left))}")
