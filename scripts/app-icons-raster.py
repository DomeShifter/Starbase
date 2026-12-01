#!/usr/bin/env python3
"""Rebuild the .ico favicons and 180 px touch icons from the app logo SVGs (needs rsvg-convert).
Run from the repo root after changing starsheets/app/icons/star<app>.svg or its -small.svg."""
import struct, subprocess, sys, pathlib

ICONS = pathlib.Path("starsheets/app/icons")

def png(svg, px):
    return subprocess.run(["rsvg-convert", "-w", str(px), "-h", str(px), str(svg)], check=True, capture_output=True).stdout

def ico(svg, dest, sizes=(16, 32, 48)):
    imgs = [png(svg, s) for s in sizes]
    head = struct.pack("<HHH", 0, 1, len(imgs))
    off = 6 + 16 * len(imgs)
    dirs = b""
    for s, d in zip(sizes, imgs):
        dirs += struct.pack("<BBBBHHII", s, s, 0, 0, 1, 32, len(d), off)
        off += len(d)
    pathlib.Path(dest).write_bytes(head + dirs + b"".join(imgs))

# (app icon name, .ico, 180 px touch icon or None)
OUT = [
    ("starsheets", "starsheets/app/favicon.ico", "starsheets/app/apple-touch-icon.png"),
    ("stardocs", "stardocs/app/favicon.ico", "stardocs/app/apple-touch-icon.png"),
    ("stardrive", "starsheets/app/stardrive.ico", "starsheets/app/stardrive-touch-icon.png"),
    ("starphotos", "starsheets/app/starphotos.ico", "starsheets/app/starphotos-touch-icon.png"),
    ("starkanban", "starsheets/app/starkanban.ico", None),
    ("starnotes", "starsheets/app/starnotes.ico", None),
]
for name, i, touch in OUT:
    ico(ICONS / f"{name}-small.svg", i)
    if touch:
        pathlib.Path(touch).write_bytes(png(ICONS / f"{name}.svg", 180))
print("ok")
