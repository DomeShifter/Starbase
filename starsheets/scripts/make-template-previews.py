#!/usr/bin/env python3
"""Draws the small preview pictures on the New popup's template cards (card 293 step 7).

One 240x144 PNG per template in crates/templates/previews/ (shown at about 120x72), a simplified
picture of the real file's first page, original artwork. Needs Pillow. Run: python3 scripts/make-template-previews.py
"""
import os
from PIL import Image, ImageDraw

W, H = 240, 144
OUT = os.path.join(os.path.dirname(__file__), "..", "crates", "templates", "previews")
INK, SOFT, ACC, PAPER, LINE = (110, 114, 124), (200, 203, 210), (46, 98, 214), (255, 255, 255), (222, 224, 230)


def new():
    im = Image.new("RGB", (W, H), PAPER)
    return im, ImageDraw.Draw(im)


def bar(d, x, y, w, h=7, c=INK):
    d.rounded_rectangle([x, y, x + w, y + h], 3, fill=c)


def lines(d, x, y, widths, gap=14, c=SOFT):
    for w in widths:
        bar(d, x, y, w, 6, c)
        y += gap
    return y


def cv():
    im, d = new()
    d.rectangle([0, 0, 70, H], fill=(236, 240, 250))
    d.ellipse([20, 14, 52, 46], fill=ACC)
    lines(d, 12, 62, [46, 40, 46, 30], 13, SOFT)
    bar(d, 84, 16, 100, 11, INK)
    lines(d, 84, 40, [130, 110, 125], 12)
    bar(d, 84, 80, 60, 8, ACC)
    lines(d, 84, 98, [130, 100, 120], 12)
    return im


def letter():
    im, d = new()
    lines(d, 150, 14, [70, 60, 66], 11, INK)
    lines(d, 24, 14, [60, 50], 11, INK)
    bar(d, 24, 56, 90, 7, ACC)
    lines(d, 24, 74, [190, 180, 192, 170, 120], 12)
    return im


def meeting():
    im, d = new()
    bar(d, 20, 12, 120, 11, INK)
    bar(d, 20, 34, 70, 7, ACC)
    lines(d, 34, 50, [150, 120], 12)
    bar(d, 20, 80, 70, 7, ACC)
    for i in range(3):
        y = 96 + i * 14
        d.rectangle([22, y, 31, y + 9], outline=INK, width=2)
        bar(d, 40, y + 2, 110 - i * 14, 6, SOFT)
    return im


def report():
    im, d = new()
    bar(d, 20, 12, 110, 11, INK)
    bar(d, 20, 30, 74, 6, SOFT)
    bar(d, 20, 50, 60, 7, ACC)
    for i, w in enumerate([84, 96, 66, 90, 74]):
        x, y = 34 if i in (2, 3) else 20, 68 + i * 14
        bar(d, x, y, w, 6, SOFT)
        for dot in range(x + w + 10, 204, 8):
            d.rectangle([dot, y + 3, dot + 1, y + 4], fill=SOFT)
        bar(d, 210, y, 10, 6, INK)
    return im


def sheet(heads, rows):
    im, d = new()
    cw, rh = 56, 20
    for r in range(7):
        for c in range(4):
            x, y = 12 + c * cw, 10 + r * rh
            head = r == 0
            d.rectangle([x, y, x + cw, y + rh], fill=ACC if head else PAPER, outline=LINE)
            if head and c < heads:
                bar(d, x + 8, y + 7, 30, 6, (255, 255, 255))
            elif not head and c < rows[r % len(rows)]:
                bar(d, x + 8, y + 7, 20 + (r * 7 + c * 11) % 24, 6, SOFT)
    return im


def budget():
    im = sheet(4, [3, 4, 4])
    d = ImageDraw.Draw(im)
    d.rectangle([12 + 56 * 3, 10 + 20 * 6, 12 + 56 * 4, 10 + 20 * 7], fill=(226, 236, 252), outline=LINE)
    return im


def todo():
    im, d = new()
    bar(d, 14, 10, 110, 11, INK)
    for i in range(5):
        y = 36 + i * 19
        d.rectangle([14, y, 26, y + 12], outline=ACC if i < 2 else INK, width=2, fill=ACC if i < 2 else PAPER)
        bar(d, 38, y + 3, 120 - i * 10, 6, SOFT)
        d.rounded_rectangle([186, y, 226, y + 12], 6, fill=(214, 238, 220) if i < 2 else (246, 236, 208))
    return im


def deck():
    im, d = new()
    d.rectangle([0, 0, W, H], fill=(240, 243, 252))
    d.rectangle([24, 22, 216, 122], fill=PAPER, outline=LINE)
    bar(d, 44, 46, 120, 14, ACC)
    bar(d, 44, 72, 90, 8, SOFT)
    bar(d, 44, 90, 70, 8, SOFT)
    return im


os.makedirs(OUT, exist_ok=True)
for key, f in [("cv", cv), ("letter", letter), ("meeting-notes", meeting), ("report", report), ("monthly-budget", budget), ("todo-tracker", todo), ("plain-deck", deck)]:
    f().save(os.path.join(OUT, key + ".png"), optimize=True)
