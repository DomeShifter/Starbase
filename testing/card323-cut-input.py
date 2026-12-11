#!/usr/bin/env python3
"""Card 323: Drive right-click > Cut puts the file on Starbase's clipboard, then Paste into folder moves it.
Run: SBK_BROWSER=chromium|firefox ~/.claude/tools/starbase-browser-kit run JOB testing/card323-cut-input.py
Variants: A click by the home.menu rect, B click by the "Cut" target if any, C Ctrl+X on a selected file. Exit 1 on FAIL."""
import json, os, sys, time
from urllib.parse import quote
from starbase_browser import session, _store_js, _login

FAILS = []
def check(ok, what, d=""):
    print(("PASS " if ok else "FAIL ") + what, str(d)[:300], flush=True)
    if not ok: FAILS.append(what)
    return ok
def state(p):
    p.wait_for_function("window.starsheets", timeout=180_000)
    return (json.loads(p.evaluate("async () => await starsheets.wait(starsheets.state())")).get("ok") or {})
def home(p): return state(p).get("home") or {}
def targets(p): return state(p).get("targets") or {}
def wait(fn, secs=30):
    end = time.time() + secs
    while time.time() < end:
        try:
            v = fn()
            if v: return v
        except Exception: pass
        time.sleep(0.5)
    return None

def main():
    b = os.environ.get("SBK_BROWSER") or "chromium"
    with session(browser=b, verify_theme=False) as s:
        own = s.owner_ctx()
        def api(m, path, **kw): return getattr(own.request, m)(s.base + path, **kw)
        names = {k: s.unique("c323" + k) + ".txt" for k in "ABC"}
        FOLD = s.unique("c323dest")
        api("post", f"/api/folders?path=&name={quote(FOLD)}")
        for n in names.values(): api("post", f"/api/files?folder=&name={quote(n)}&as_is=1", data=b"x")
        c = s.browser.new_context(color_scheme="dark", viewport={"width": 1300, "height": 900})
        c.add_init_script(_store_js(True)); _login(c, s.base, "ada", "adapassword")
        p = c.new_page(); s.goto("/?test", page=p)
        def right(name):
            it = wait(lambda: targets(p).get(f"item:{name}"))
            if not check(bool(it), f"item {name} listed"): return False
            p.mouse.move(it[0], it[1]); p.mouse.click(it[0], it[1], button="right"); time.sleep(1.0); return True
        def menu(p): return home(p).get("menu") or []
        def clip(p): return home(p).get("clipboard")
        def where(n): return [x.get("folder") for x in api("get", "/api/files").json().get("files", []) if x.get("name") == n]
        # A: rect click
        if right(names["A"]):
            m = next((m["rect"] for m in menu(p) if m["label"] == "Cut"), None)
            s.shot("c323-menu-open-" + b, page=p)
            print("INFO viewport", p.viewport_size, "Cut rect", m, "Cut target", targets(p).get("Cut"), "menu labels", [x["label"] for x in menu(p)], "targets with Cut", [k for k in targets(p) if "ut" in k][:5], flush=True)
            if check(m is not None, "A: Cut row in menu state"):
                p.mouse.click((m[0] + m[2]) / 2, (m[1] + m[3]) / 2); time.sleep(1.5)
                check(bool(clip(p)), "A: clipboard set after clicking Cut by rect", clip(p))
                print("INFO after A menu rows:", [x["label"] for x in menu(p)], flush=True)
        p.keyboard.press("Escape"); time.sleep(0.5)
        # B: target click
        if right(names["B"]):
            t = wait(lambda: targets(p).get("Cut"), 3)
            print("INFO Cut target", t, flush=True)
            if t:
                p.mouse.move(t[0], t[1]); p.mouse.click(t[0], t[1]); time.sleep(1.5)
                check(bool(clip(p)), "B: clipboard set after clicking Cut by target", clip(p))
        p.keyboard.press("Escape"); time.sleep(0.5)
        # C: Ctrl+X
        it = wait(lambda: targets(p).get(f"item:{names['C']}"))
        if it:
            p.mouse.move(it[0], it[1]); p.mouse.click(it[0], it[1]); time.sleep(0.8)
            p.keyboard.press("Control+x"); time.sleep(1.0)
            check(bool(clip(p)), "C: clipboard set after Ctrl+X", clip(p))
        # Paste into folder after A-style cut of file A
        if right(names["A"]):
            m = targets(p).get("Cut")
            if m: p.mouse.click(m[0], m[1]); time.sleep(1.5)
            if right(FOLD):
                m = targets(p).get("Paste into folder")
                print("INFO Paste target", m, flush=True)
                if m: p.mouse.click(m[0], m[1]); time.sleep(4)
                w = where(names["A"]); check(any(str(f).endswith(FOLD) for f in w), "A moved into the folder on the server", w)
        # Positive control: drag-and-drop move works.
        p.keyboard.press("Escape"); time.sleep(0.5)
        src = wait(lambda: targets(p).get(f"item:{names['B']}")); dst = wait(lambda: targets(p).get(f"item:{FOLD}"))
        if src and dst:
            p.mouse.move(src[0], src[1]); p.mouse.down(); p.mouse.move(src[0] + 10, src[1] + 10, steps=3)
            p.mouse.move(dst[0], dst[1], steps=10); time.sleep(0.5); p.mouse.up(); time.sleep(4)
            w = where(names["B"]); check(any(str(f).endswith(FOLD) for f in w), "control: drag-and-drop moved B into the folder", w)
        s.shot(f"c323-{b}", page=p)
    print("SBK result", "FAIL" if FAILS else "PASS", FAILS, flush=True)
    sys.exit(1 if FAILS else 0)
main()
