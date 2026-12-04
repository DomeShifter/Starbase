#!/usr/bin/env python3
# Last updated: 2026-12-04
"""Real-input check, card 247 (the loading splash follows Light / Dark / Match system, per app, no slowdown).
Run: card247_splash_input.py http://<host>:<port> --browser chromium|firefox  (ships itself to CT105 like the other card scripts).
Needs no sign-in: it holds the app's wasm file back so the splash stays up, then reads the page's own colours.
Keep this script (a journey-style check of the loading screen); delete only if the splash is removed."""
import os, sys, time
sys.path.insert(0, os.path.expanduser("~/.claude/tools"))
from starbase_ui import Session, ship_and_run

APPS = [  # path, name on the splash, logo file, always dark
    ("/", "Starbase Drive", "stardrive.svg", False),
    ("/?app=photos", "Starbase Photos", "starphotos.svg", True),
    ("/docs/", "Starbase Docs", "favicon.svg", False),
    ("/slides/", "Starbase Slides", "favicon.svg", False),
]
PROBE = """(() => {
  const b = (e) => getComputedStyle(e).backgroundColor.match(/\\d+/g).slice(0, 3).map(Number);
  const l = document.querySelector('[id$=_loading]'); const img = l && l.querySelector('img');
  const lum = (c) => 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
  const text = l ? getComputedStyle(l).color.match(/\\d+/g).slice(0, 3).map(Number) : [0, 0, 0];
  return {shown: !!l, html: lum(b(document.documentElement)), body: lum(b(document.body)), text: lum(text),
          name: l ? l.children[1].textContent : '', logo: img ? (img.getAttribute('src') || '') : '',
          size: l ? parseFloat(getComputedStyle(l.querySelector('small')).fontSize) : 0};
})()"""


def main():
    a = sys.argv[1:]; remote = "--remote" in a
    a = [x for x in a if x != "--remote"]; base = a[0]
    br = a[a.index("--browser") + 1] if "--browser" in a else "chromium"
    if not remote:
        out = os.path.expanduser("~/.cache/starbase-shots/c247")
        sys.exit(ship_and_run(os.path.abspath(__file__), a, "/tmp/card247", pyname="card247_splash_input.py", shots_to=out))
    res = []
    def rec(n, ok, d=""): res.append(ok); print(("PASS " if ok else "FAIL ") + n, d, flush=True)
    with Session(br, base=base, theme="light") as s:
        browser = s.ctx.browser
        for path, name, logo, always_dark in APPS:
            for choice in ("dark", "light", "system"):
                for computer in ("dark", "light"):
                    ctx = browser.new_context(color_scheme=computer, viewport={"width": 1000, "height": 640})
                    ctx.add_init_script(f"try{{localStorage.setItem('starbase.scheme','{choice}')}}catch(e){{}}")
                    ctx.route("**/*.wasm", lambda r: (time.sleep(6), r.continue_()))  # keeps the splash up
                    want_dark = always_dark or choice == "dark" or (choice == "system" and computer == "dark")
                    for how in ("fresh", "duplicate"):
                        pg = ctx.new_page(); pg.goto(base + path, wait_until="commit"); pg.wait_for_selector("[id$=_loading]", timeout=30000)
                        time.sleep(0.5); p = pg.evaluate(PROBE)
                        tag = f"{path} choice={choice} computer={computer} {how}"
                        rec(f"{tag}: background dark={want_dark}", (p["html"] < 128) == want_dark and (p["body"] < 128) == want_dark, p)
                        rec(f"{tag}: logo, name, 14px+ text", p["name"] == name and p["logo"] == logo and p["size"] >= 14 and (p["text"] < 128) != want_dark, p)
                        if how == "duplicate" and path in ("/", "/?app=photos") + ("/slides/",) and computer == "dark" and choice == "system":
                            pg.screenshot(path=f"shots/{br}-{path.strip('/?=').replace('/', '-') or 'drive'}-{choice}-{computer}.png")
                        pg.close()
                    ctx.close()
        # first paint must not be slower than the page without the script would be: report five runs
        for path, *_ in APPS:
            ctx = browser.new_context(color_scheme="dark"); ts = []
            for _ in range(5):
                pg = ctx.new_page(); pg.goto(base + path, wait_until="commit"); pg.wait_for_selector("[id$=_loading]", timeout=30000)
                ts.append(round(pg.evaluate("performance.getEntriesByType('paint').filter(e=>e.name==='first-paint').map(e=>e.startTime)[0]||-1")))
                pg.close()
            ctx.close(); print("first-paint ms", path, ts, flush=True)
    print("ALL PASS" if all(res) else "FAILED", sum(res), "/", len(res)); sys.exit(0 if all(res) else 1)


if __name__ == "__main__":
    main()
