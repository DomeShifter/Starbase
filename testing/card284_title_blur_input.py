#!/usr/bin/env python3
"""Real input for card 284: renaming a Doc's title, then clicking into the page saves the name.
Chromium or Firefox: python3 -I testing/card284_title_blur_input.py --testn N [--browser firefox]
Main path: click the title (header:name), type a new name, click into the page (no Enter): the box is closed, the title
shows the new name, the caret is in the page, typing goes to the page.
Smoke: click into the page, type, wheel-scroll."""
import argparse, os, subprocess, sys, time
sys.path.insert(0, os.path.expanduser("~/.claude/tools"))
import starbase_ui as sb

ap = argparse.ArgumentParser(); ap.add_argument("--testn", type=int, required=True); ap.add_argument("--browser", default="chromium")
ap.add_argument("--remote", action="store_true"); a = ap.parse_args()
res = []
def rec(n, ok, d=""): res.append(bool(ok)); print(("PASS " if ok else "FAIL ") + n, str(d)[:300], flush=True)
st = lambda s: s.snapshot() or {}
def val(s, k):  # a snapshot value at the top level or under "shell" (Docs and Slides keep theirs there)
    q = st(s); return q.get(k) if q.get(k) is not None else (q.get("shell") or {}).get(k)
def main():
    with sb.Session(testn=a.testn, browser=a.browser) as s:
        s.sign_in("ada"); s.open("docs")
        s.wait_for(lambda: (st(s).get("targets") or {}).get("header:name"), 30)
        new = sb.unique_name("Blur")
        s.click_xy(*st(s)["targets"]["header:name"])
        rec("box opens", (st(s).get("shell") or {}).get("renaming") is not None, (st(s).get("shell") or {}).get("renaming"))
        s.pg.keyboard.press("Control+a"); s.pg.keyboard.insert_text(new); time.sleep(0.5)
        pg = (st(s).get("pages") or [None])[0]
        rec("a page is drawn", pg, pg)
        s.click_xy(pg[0] + pg[2] / 2, pg[1] + 200)  # into the document, no Enter
        time.sleep(1.5)
        q = st(s)
        rec("box closed", (q.get("shell") or {}).get("renaming") is None, (q.get("shell") or {}).get("renaming"))
        rec("new name shows", q.get("title") == new, (q.get("title"), new))
        rec("cursor placed in the page", bool(q.get("caret")), q.get("caret"))
        s.shot(f"{a.browser}-blur")
        s.pg.keyboard.insert_text("Hello"); time.sleep(1)
        rec("typing goes to the page, not the name", "Hello" in (st(s).get("text") or "") and st(s).get("title") == new, (st(s).get("title")))
        s.pg.mouse.move(pg[0] + 100, pg[1] + 300); s.pg.mouse.wheel(0, 600); time.sleep(1)
        rec("smoke: wheel does not break the page", bool(st(s).get("pages")), "")
    for app in ("sheets", "slides"):  # smoke: the shared header behaves the same in the other apps
        with sb.Session(testn=a.testn, browser=a.browser) as s:
            s.sign_in("ada"); s.open(app)
            s.wait_for(lambda: (st(s).get("targets") or {}).get("header:name"), 60)
            new = sb.unique_name("Blur" + app)
            s.click_xy(*st(s)["targets"]["header:name"])
            s.pg.keyboard.press("Control+a"); s.pg.keyboard.insert_text(new); time.sleep(0.5)
            vp = s.pg.viewport_size or {"width": 1280, "height": 800}
            s.click_xy(vp["width"] / 2, vp["height"] * 0.6); time.sleep(2)
            rec(app + ": clicking the page saves the name", s.wait_for(lambda: val(s, "title") == new or new in str(st(s).get("file")), 20), (val(s, "title"), str(st(s).get("file"))[:120]))
    print("ALL PASS" if res and all(res) else "FAILED"); sys.exit(0 if res and all(res) else 1)

if __name__ == "__main__":
    if a.remote:
        main()
    else:
        sys.exit(sb.ship_and_run(os.path.abspath(__file__), sys.argv[1:], f"/tmp/c284-{os.getpid()}", pyname="p.py", shots_to=os.path.expanduser("~/.cache/starbase-shots/c284")))
