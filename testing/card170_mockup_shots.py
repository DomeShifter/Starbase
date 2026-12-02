#!/usr/bin/env python3
# Last updated: 2026-12-02T00:29:21Z
"""Mockup gate helper, card 170: render the approved side-menu mockup's Photos frames in Chromium and Firefox
(Playwright on CT105) and pull them back as PNGs, one per frame, for a mockup | live side-by-side.
Usage: card170_mockup_shots.py MOCKUP_HTML OUT_DIR"""
import os, sys
sys.path.insert(0, os.path.expanduser("~/.claude/tools"))

if "--remote" in sys.argv:
    from playwright.sync_api import sync_playwright
    with sync_playwright() as p:
        for name in ("chromium", "firefox"):
            b = getattr(p, name).launch(); pg = b.new_page(viewport={"width": 1500, "height": 1000})
            pg.goto("file://" + os.path.abspath("m.html")); pg.wait_for_timeout(800)
            for i, f in enumerate(pg.query_selector_all("figure")):
                cap = (f.query_selector("figcaption").inner_text() if f.query_selector("figcaption") else "").strip()
                if not cap.startswith("Photos") or "loading" in cap or "Settings" in cap:
                    continue
                slug = cap.split("·", 1)[1].strip().replace(" ", "").replace("×", "x").replace(",", "-")[:30]
                f.screenshot(path=f"shots/mock-{name}-{i:02d}-{slug}.png"); print("shot", name, i, cap)
            b.close()
else:
    import starbase_ui as ui
    html, out = sys.argv[1], os.path.expanduser(sys.argv[2])
    sys.exit(ui.ship_and_run(os.path.abspath(__file__), [], "/tmp/c170p-mock", pyname="p.py", extra={"m.html": open(html, "rb").read()}, shots_to=out))
