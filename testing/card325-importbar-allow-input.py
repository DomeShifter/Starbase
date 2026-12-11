#!/usr/bin/env python3
"""Real-input check of card 325: the bar's Allow button (IMPORTRANGE to another file) is visible, inside the bar and a
real click on it makes the other file's values appear. Run through the kit:
  starbase-browser-kit run c325 testing/card325-importbar-allow-input.py    (`firefox` as an argument for Firefox)
Seeds two sheets (api/new): the source holds values, the destination holds an IMPORTRANGE of it; positive control: the
destination shows #REF! before Allow, the source's values after. Both at the kit's normal window size and at a narrow one."""
import os, sys, time
sys.path.insert(0, os.path.expanduser("~/.claude/tools"))
sys.path.insert(0, os.path.expanduser("~/.claude/tools/lib"))
from starbase_ui import Session

FAILS = []
VALS = {"A1": "alpha325", "B1": "beta325", "A2": "gamma325", "B2": "delta325"}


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
        for a1, v in VALS.items(): s.hook("cell.set", cell=a1, input=v)
        check(bool(s.wait_for(lambda: s.snapshot("saveIcon") == "saved", 60, 0.3)), f"{b}: source saved")
        dst = newfile(s, tag + "-dst"); open_file(s, dst)
        s.hook("cell.set", cell="D1", input=f'=IMPORTRANGE("{s.base}/?file={src}","Sheet1!A1:B2")')
        check(bool(s.wait_for(lambda: s.snapshot("saveIcon") == "saved", 60, 0.3)), f"{b}: destination saved")
        open_file(s, dst)
        check(bool(s.wait_for(lambda: imports(s).get("bar") == "allow", 30)), f"{b}: the bar asks for Allow ({imports(s)})")
        check(cellv(s, "D1") == "#REF!", f"{b}: before Allow D1 is #REF! (control), got {cellv(s, 'D1')!r}")
        t = (s.snapshot("targets") or {})
        a, bar = t.get("imports:allow"), t.get("imports:text")
        check(a is not None and 0 < a[0] < 1300 and 0 < a[1] < 200, f"{b}: the Allow target is on screen ({a})")
        s.shot(f"c325-{b}-before")
        s.click_text("imports:allow")
        ok = s.wait_for(lambda: cellv(s, "D1") == VALS["A1"], 40, 0.5)
        got = [cellv(s, c) for c in ("D1", "E1", "D2", "E2")]
        check(bool(ok) and got == [VALS[k] for k in ("A1", "B1", "A2", "B2")], f"{b}: after a real click on Allow the imported values appear {got}")
        s.shot(f"c325-{b}-after")


if __name__ == "__main__":
    b = sys.argv[1] if len(sys.argv) > 1 and sys.argv[1] in ("firefox", "chromium") else os.environ.get("SBK_BROWSER", "chromium")
    run(b, os.environ.get("SBK_BASE", "http://localhost:3099"))
    print("RESULT", "FAIL" if FAILS else "PASS", FAILS, flush=True)
    sys.exit(1 if FAILS else 0)
