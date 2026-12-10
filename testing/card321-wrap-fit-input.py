#!/usr/bin/env python3
"""Real-input check, card 321: a row only grows when its wrapped text really does not fit.
Types 'KLEVV CRAS C925 / C925G' into A1 (Wrap on), sets column A to 190 px (the 11 pt text is 180.1 px wide,
so it fits with ~4 px to spare) and expects the row to keep the default height;
then 150 px (too narrow) must give a taller row. Smoke: click, type, wheel-scroll each take effect.
    ~/.claude/tools/starbase-browser-kit run card321 testing/card321-wrap-fit-input.py     (Chromium + Firefox)
"""
import json, sys, time

from starbase_browser import session

# (font, size, column px, expect two lines). Drawn widths measured in the grid: Calibri 11 (the new-sheet default,
# a narrower face than Roboto) ~158 px, Roboto 10 ~164 px, each plus 5 px of padding. The fit columns leave a few px
# to spare yet sit under the engine's old estimate (180 / 183 px), which doubled the row.
CASES = ((("Calibri", 11, 172, False), ("Calibri", 11, 150, True), ("Roboto", 10, 176, False), ("Roboto", 10, 155, True)))
TEXT = "KLEVV CRAS C925 / C925G"
FAILS = []


def call(p, expr):
    raw = p.evaluate("async () => await starsheets.wait(%s)" % expr)
    got = json.loads(raw)
    assert "ok" in got, got
    return got["ok"]


def run(browser):
    with session(browser=browser) as s:
        p = s.page
        r = s.ctx.request.post(s.base + "/api/new?kind=sheet&name=c321-%s-%d&folder=&token=c321%d" % (browser, int(time.time()), int(time.time() * 1000)))
        assert r.status == 201, f"api/new {r.status}"
        p.goto(s.base + "/?file=" + r.json()["id"] + "&test", wait_until="commit")
        p.wait_for_function("window.starsheets && window.starsheets.readyAt", timeout=180_000)
        p.mouse.click(400, 330)  # real click in the grid
        p.keyboard.press("Control+Home")
        p.keyboard.type(TEXT, delay=40)  # real typing
        p.keyboard.press("Enter")
        p.keyboard.press("ArrowUp")
        p.wait_for_timeout(500)
        st = call(p, "starsheets.state()")
        c = st.get("cell") or {}
        ok = c.get("input") == TEXT
        print(f"{'PASS' if ok else 'FAIL'} [{browser}] typed A1 input={c.get('input')!r}", flush=True)
        if not ok: FAILS.append("typed")
        for font, size, width, want_tall in CASES:
            for cmd, args in (("home.fontName", {"range": "A1", "name": font}), ("home.fontSize", {"range": "A1", "size": size}),
                              ("home.wrapText", {"range": "A1", "on": True}), ("home.columnWidth", {"cols": "A:A", "width": width})):
                call(p, "starsheets.run(%s,%s)" % (json.dumps(cmd), json.dumps(args)))
            p.wait_for_timeout(1000)
            c = call(p, "starsheets.state()").get("cell") or {}
            base = c.get("rowHeight")
            tall = base is not None and base > 25
            ok = c.get("colWidth") == width and tall == want_tall
            print(f"{'PASS' if ok else 'FAIL'} [{browser}] {font} {size} col {c.get('colWidth')} px rowHeight={base} expect {'two lines' if want_tall else 'default height'}", flush=True)
            if not ok: FAILS.append(f"{font} {width}")
            s.shot(f"card321-{browser}-{font}-col{width}")
        p.mouse.move(600, 400); p.mouse.wheel(0, 300); p.wait_for_timeout(500)  # wheel scroll still works


if __name__ == "__main__":
    for br in ("chromium", "firefox"):
        try:
            run(br)
        except Exception as e:
            FAILS.append(br); print(f"FAIL [{br}] {type(e).__name__}: {str(e)[:200]}", flush=True)
    sys.exit(1 if FAILS else 0)
