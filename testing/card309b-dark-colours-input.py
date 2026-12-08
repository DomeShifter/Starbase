#!/usr/bin/env python3
"""Card 309 part B (list E: browser-drawn pixels): the white-sheet "Add more rows" line and the filter menu in dark mode.
Run: starbase-browser-kit run c309b testing/card309b-dark-colours-input.py   (append `firefox` for Firefox)
Takes a shot of each; the unit proof is dark_colours_tests (kittest). Shots are looked at by eye."""
import os, sys, time
sys.path.insert(0, os.path.expanduser("~/.claude/tools"))
sys.path.insert(0, os.path.expanduser("~/.claude/tools/lib"))
from starbase_ui import Session

with Session(testn=int(os.environ["SBK_TESTN"]), outdir=os.environ.get("SBK_SHOTS", "shots"), theme="dark") as s:
    s.sign_in("ada")  # test-server owner, as card 167 does
    s.open("sheets"); time.sleep(5)
    # Which build is served: the wasm named in index.html, the wasm the page actually loaded, and whether it holds the probe.
    print("BUILD", s.pg.evaluate("""async () => {
        const html = await (await fetch(location.pathname, {cache: 'no-store'})).text();
        const named = (html.match(/[\\w.-]+_bg\\.wasm/g) || []);
        const loaded = performance.getEntriesByType('resource').map(e => e.name).filter(n => n.endsWith('.wasm'));
        const url = loaded[0] || named[0];
        const buf = new Uint8Array(await (await fetch(url, {cache: 'no-store'})).arrayBuffer());
        const txt = new TextDecoder('latin1').decode(buf);
        return JSON.stringify({named, loaded, bytes: buf.length, probeKey: txt.includes('gridcraft.add_rows_probe'), hookKey: txt.includes('addRowsProbe')});
    }"""), flush=True)
    k = s.pg.keyboard
    s.pg.mouse.click(300, 300); time.sleep(0.5)
    k.press("Control+Home")
    # One key at a time with a pause, so each cell edit commits before the next key (a fast burst scrambled the cells).
    def key(name): k.press(name); time.sleep(0.35)
    for a, b in (("Name", "Score"), ("Ada", "3"), ("Bo", "9")):
        k.type(a, delay=60); key("Tab"); k.type(b, delay=60); key("Enter"); key("Home")
    print("selection", s.snapshot().get("selection"), flush=True)
    k.press("Control+Home"); k.press("Shift+ArrowRight"); k.press("Shift+ArrowDown"); k.press("Shift+ArrowDown")
    k.press("Control+Shift+l"); time.sleep(1); k.press("Control+Home")
    # No registered target exists for the grid's filter arrow (the hook's targets list has none), so click where
    # filter_button_rect puts it: bottom-right of A1, from the centres of A1, B1 and A2 the hook reports.
    def xy(ref):
        k.press("Control+Home")
        for _ in range(int(ref[1:]) - 1): k.press("ArrowDown")
        if ref[0] == "B": k.press("ArrowRight")
        time.sleep(0.4); return s.snapshot()["activeXY"]
    a1, b1, a2 = xy("A1"), xy("B1"), xy("A2")
    w, h = b1[0] - a1[0], a2[1] - a1[1]
    bs = min(max(h - 4, 10), 18)
    s.click_xy(a1[0] + w / 2 - 2 - bs / 2, a1[1] + h / 2 - 2 - bs / 2); time.sleep(1.5)
    s.pg.screenshot(path=os.path.join(s.outdir, f"filter-menu-{s.br}.png")); print("shot filter-menu", flush=True)
    k.press("Escape"); k.press("Control+End"); time.sleep(1); k.press("Control+ArrowDown")
    for _ in range(6):
        s.pg.mouse.move(640, 500); s.pg.mouse.wheel(0, 2000); time.sleep(0.4)
    time.sleep(1)
    s.pg.screenshot(path=os.path.join(s.outdir, f"add-rows-{s.br}.png")); print("shot add-rows", flush=True)
    for i in range(4):
        print("PROBE", i, s.snapshot().get("addRowsProbe"), flush=True); time.sleep(0.5)
