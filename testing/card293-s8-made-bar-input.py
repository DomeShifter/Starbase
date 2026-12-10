"""Card 293 S8 real input: the "Made ... Open" bar (browser blocked the new tab) in Docs, Sheets and Slides, dark and
light, 1280 wide. Shots: s8-<theme>-<kind>-bar.png. Reuses the S7 E-check set-up (seed a file, File > New, Create).
Run via the kit:  SLOT=b293s8 ~/.claude/tools/starbase-browser-kit run b293s8 testing/card293-s8-made-bar-input.py
Exit 1 on any FAIL; a target that cannot be found exits 3 (INVALID)."""
import json, os, sys, time
from starbase_browser import session

FAILS = []
HOOKS = {"sheet": ("starsheets", "/"), "doc": ("stardocs", "/docs/"), "slides": ("starslides", "/slides/")}

def check(ok, what):
    print(("PASS " if ok else "FAIL ") + what, flush=True)
    if not ok:
        FAILS.append(what)
    return ok


def invalid(msg):
    print("INVALID: " + msg, flush=True)
    raise SystemExit(3)


def targets(p, hook=None):
    h = "window." + hook if hook else "(window.starsheets||window.stardocs||window.starslides)"
    # 10 Dec: right after Create the page is still loading the new app, so the hook can be undefined for a moment.
    p.wait_for_function(f"() => !!({h})", timeout=60000)
    got = json.loads(p.evaluate(f"async () => {{ const h = {h}; return await h.wait(h.state()); }}"))
    return (got.get("ok") or {}).get("targets") or {}


def wait(fn, secs=30):
    end = time.time() + secs
    while time.time() < end:
        try:
            v = fn()
            if v:
                return v
        except Exception:
            pass
        time.sleep(0.4)
    return None


def click_t(p, name, secs=15):
    xy = wait(lambda: targets(p).get(name), secs)
    if not xy:
        return False
    p.mouse.click(xy[0], xy[1])
    return True



def bar_for(s, kind, path, theme):
    p = s.page
    made = s.ctx.request.post(s.base + f"/api/new?kind={kind}&name={s.unique('S8' + kind)}&folder=&token=s8-{kind}-{theme}-{int(time.time())}")
    if not made.ok:
        invalid(f"seed {kind}: {made.status}")
    fid = made.json().get("id") or ""
    s.goto(f"{path}?file={fid}&test"); time.sleep(3)
    p.evaluate("window.open = () => null")
    before = set(targets(p))
    if not click_t(p, "menu:File") and not click_t(p, "File"):
        invalid(f"{kind}: no File menu")
    time.sleep(1)
    now = targets(p)
    cand = [k for k in now if k not in before and "new" in k.lower() and "templ" not in k.lower()]
    if not cand:
        invalid(f"{kind}: no File > New row")
    p.mouse.click(*now[sorted(cand, key=len)[0]]); time.sleep(1.5)
    t = targets(p)
    if "new:create" not in t:
        invalid(f"{kind}: no Create button")
    p.mouse.click(*t["new:create"]); time.sleep(4)
    s.shot(f"s8-{theme}-{kind}-bar")
    print(f"PASS {theme} {kind}: bar shot taken", flush=True)


with session() as s:
    print("SBK browser:", s.browser.browser_type.name, flush=True)
    s.page.set_viewport_size({"width": 1280, "height": 800})
    s.goto("/?test"); time.sleep(3)
    for theme in ("dark", "light"):
        s.ensure_theme(theme == "dark")
        for kind, (hook, path) in HOOKS.items():
            bar_for(s, kind, path, theme)
sys.exit(1 if FAILS else 0)
