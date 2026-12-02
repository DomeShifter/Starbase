#!/usr/bin/env python3
# Last updated: 2026-12-01T23:09:57Z
"""Put a mockup and a live screenshot side by side (mockup | live), both scaled to one height.
Run: <venv with Pillow>/python -I testing/side_by_side.py MOCKUP.png LIVE.png OUT.png [height]"""
import sys
from PIL import Image

m, l = Image.open(sys.argv[1]).convert("RGB"), Image.open(sys.argv[2]).convert("RGB")
h = int(sys.argv[4]) if len(sys.argv) > 4 else 600
m = m.resize((m.width * h // m.height, h)); l = l.resize((l.width * h // l.height, h))
out = Image.new("RGB", (m.width + l.width + 8, h), (255, 0, 160))
out.paste(m, (0, 0)); out.paste(l, (m.width + 8, 0)); out.save(sys.argv[3])
