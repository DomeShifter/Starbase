#!/usr/bin/env python3
"""Real-input check of card 325 (follow-up): the 'External content is blocked' bar's Allow button is on screen, inside the
bar, and a real click on it allows (the bar goes away, verdict Allowed). Run through the kit:
  starbase-browser-kit run c325 testing/card325b-external-bar-input.py    (`firefox` as an argument for Firefox)
Seeds a sheet with an IMAGE formula and a COPY of it (a copy is blocked for its maker); control: bar + verdict Blocked before.
"""
import os, sys, time
sys.path.insert(0, os.path.expanduser("~/.claude/tools"))
sys.path.insert(0, os.path.expanduser("~/.claude/tools/lib"))
from starbase_ui import Session

FAILS = []


def check(ok, what):
    print(("PASS " if ok else "FAIL ") + what, flush=True)
    if not ok: FAILS.append(what)
    return ok


def newfile(s, name):
    r = s.pg.request.post(s.base + "/api/new?kind=sheet&name=%s&folder=&token=c325%d" % (name, int(time.time() * 1000)))
    assert r.status == 201, f"api/new {r.status}"
    return r.json()["id"]


def open_file(s, fid):
    s.pg.goto(f"{s.base}/?file={fid}&test", wait_until="commit")
    s.pg.wait_for_function("window.starsheets", timeout=180000); time.sleep(3)


def cellv(s, a1):
    s.hook("selection.set", range=a1); time.sleep(0.4)
    return str((s.snapshot("cell") or {}).get("value") or "")


def imports(s):
    return s.snapshot("imports") or {}


def run(b, base):
    with Session(b, base=base, outdir=os.environ.get("SBK_SHOTS", "shots"), theme="dark") as s:
        s.sign_in("ada")
        tag = s.unique("c325")[:20]
        src = newfile(s, tag + "-src"); open_file(s, src)
        s.hook("cell.set", cell="D1", input='=IMAGE("https://example.invalid/c325.png")')
        check(bool(s.wait_for(lambda: s.snapshot("dirty") is True, 20, 0.2)), f"{b}: the edit is pending a save")
        check(bool(s.wait_for(lambda: s.snapshot("dirty") is False and s.snapshot("saveIcon") == "saved", 60, 0.3)), f"{b}: source saved")
        r = s.pg.request.post(f"{s.base}/api/files/{src}/copy")
        check(r.status in (200, 201), f"{b}: copy made ({r.status})")
        cp = r.json()["id"]; open_file(s, cp)
        ext = lambda: (s.snapshot("external") or {})
        check(bool(s.wait_for(lambda: ext().get("verdict") == "Blocked" and ext().get("held", 0) > 0, 30)), f"{b}: control, the bar is up ({ext()})")
        t = (s.snapshot("targets") or {})
        a = t.get("external:allow")
        check(a is not None and 0 < a[0] < 1300 and 0 < a[1] < 200, f"{b}: the Allow target is on screen ({a})")
        s.shot(f"c325b-{b}-before")
        s.click_text("external:allow")
        ok = s.wait_for(lambda: ext().get("verdict") == "Allowed", 30, 0.5)
        check(bool(ok), f"{b}: after a real click on Allow the verdict is Allowed ({ext()})")
        s.shot(f"c325b-{b}-after")


if __name__ == "__main__":
    b = sys.argv[1] if len(sys.argv) > 1 and sys.argv[1] in ("firefox", "chromium") else os.environ.get("SBK_BROWSER", "chromium")
    run(b, os.environ.get("SBK_BASE", "http://localhost:3099"))
    print("RESULT", "FAIL" if FAILS else "PASS", FAILS, flush=True)
    sys.exit(1 if FAILS else 0)
