#!/usr/bin/env python3
# Last updated: 2026-12-04
"""Timing gate, card 247: page as served vs the same page with the two inline splash scripts removed (old behaviour), same server.
Run: card247_timing.py http://<host>:<port> --browser chromium|firefox. Reports medians of: first-paint, first-contentful-paint (Chromium),
DOMContentLoaded, and the app's first frame (the splash element is removed when the app has started drawing)."""
import os, re, sys, statistics
sys.path.insert(0, os.path.expanduser("~/.claude/tools"))
from starbase_ui import Session, ship_and_run

WATCH = """(() => { const t = setInterval(() => { const l = document.querySelector('[id$=_loading]');
  if (l) window.__seen = true; else if (window.__seen) { window.__gone = performance.now(); clearInterval(t); } }, 4); })();"""
JS = """(() => ({fp: (performance.getEntriesByName('first-paint')[0]||{}).startTime ?? -1,
  fcp: (performance.getEntriesByName('first-contentful-paint')[0]||{}).startTime ?? -1,
  dcl: performance.getEntriesByType('navigation')[0].domContentLoadedEventEnd, frame: window.__gone ?? -1}))()"""


def strip(html):  # old behaviour: no scheme script, no logo script
    return re.sub(r"<script>(?:(?!</script>).)*?(?:starbase\.scheme|ss_splash_logo).*?</script>", "", html, flags=re.S)


def main():
    a = sys.argv[1:]; remote = "--remote" in a
    a = [x for x in a if x != "--remote"]; base = a[0]
    br = a[a.index("--browser") + 1] if "--browser" in a else "chromium"
    if not remote:
        out = os.path.expanduser("~/.cache/starbase-shots/c247t")
        sys.exit(ship_and_run(os.path.abspath(__file__), a, "/tmp/card247t", pyname="card247_timing.py", shots_to=out))
    with Session(br, base=base, theme="light") as s:
        browser = s.ctx.browser
        for path in ("/", "/?app=photos", "/docs/", "/slides/"):
            rows = {"served": [], "old": []}
            for _ in range(5):
                for kind in ("served", "old"):
                    ctx = browser.new_context(color_scheme="dark")
                    ctx.add_init_script(WATCH + "try{localStorage.setItem('starbase.scheme','dark')}catch(e){}")
                    if kind == "old":
                        def h(route):
                            if route.request.resource_type != "document":
                                return route.continue_()
                            r = route.fetch(); route.fulfill(response=r, body=strip(r.text()))
                        ctx.route("**/*", h)
                    pg = ctx.new_page(); pg.goto(base + path, wait_until="commit")
                    try: pg.wait_for_function("window.__gone !== undefined", timeout=90000)
                    except Exception: pass
                    r = pg.evaluate(JS); rows[kind].append(r); ctx.close()
            for k in ("fp", "fcp", "dcl", "frame"):
                m = {kind: round(statistics.median(x[k] for x in rows[kind])) for kind in rows}
                print(f"{path} {k}: served {m['served']} ms, old {m['old']} ms, diff {m['served'] - m['old']}", flush=True)


if __name__ == "__main__":
    main()
