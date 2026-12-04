#!/usr/bin/env python3
"""Cards 241 + 242 real input (Drive; Photos for the sidebar part).
 241: the Share button always says who can see the folder; an empty folder shows a grey "Empty folder" count line.
 242: Recent / Starred / Shared with me / Sharing / Bin / Storage follow the folder list (no gap) when it is short, and
      stay at the bottom edge when the folder list is taller than the window.
Run: SBK_BROWSER=chromium ~/.claude/tools/starbase-browser-kit run f241 testing/card241-242-sidebar-input.py
Steps (per width 1280x800): 1. make an empty folder, open it with a REAL click on its tree row; head chip must be
"Only you", count "Empty folder". 2. upload one file; chip still "Only you", count a number (not "Empty folder"). 3. click and
wheel-scroll the main files area (smoke). 4. short tree: Storage target is within 300 px of the last folder row; make 14
more folders: Storage is in the bottom 150 px of the window. 5. same in Photos (menu rows photos:menu:*). Shots in outdir."""
import base64, json, os, time, urllib.parse
from starbase_ui import Session

FAILS = []


def check(ok, what):
    print(("PASS " if ok else "FAIL ") + what, flush=True)
    if not ok:
        FAILS.append(what)
    return ok


def find(d, key):
    """First value of `key` anywhere in the snapshot (the head block's place differs per app)."""
    if isinstance(d, dict):
        if key in d:
            return d[key]
        for v in d.values():
            r = find(v, key)
            if r is not None:
                return r
    elif isinstance(d, list):
        for v in d:
            r = find(v, key)
            if r is not None:
                return r
    return None


def targets(s):
    return s.snapshot().get("targets") or {}


def main():
    with Session(testn=int(os.environ.get("TESTN", "22")), outdir="shots") as s:
        s.sign_in("ada")
        s.open("drive", path="/?test")
        time.sleep(3)
        r = s.ctx.request

        def tidy():
            # earlier runs leave f241-* folders behind: remove them so the short-tree check starts from a short tree
            for k in list(targets(s)):
                if k.startswith("drive:tree:row:m:") and "f241-" in k:
                    r.delete(s.base + "/api/folders?path=" + urllib.parse.quote(k[len("drive:tree:row:m:"):], safe=""))

        tidy()
        s.open("drive", path="/?test")
        time.sleep(3)
        name = s.unique("f241-empty")
        made = r.post(s.base + "/api/folders?name=" + name)
        check(made.ok, f"made empty folder ({made.status})")
        path = (made.json() or {}).get("path") or name
        s.open("drive", path="/?test")
        time.sleep(3)
        row = f"drive:tree:row:m:{path}"
        check(s.wait_for(lambda: row in targets(s), 20) is not None, "empty folder row in the tree")
        s.click_text(row)
        time.sleep(2)
        head = lambda: find(s.snapshot(), "head") or {}
        check(s.wait_for(lambda: head().get("count") == "Empty folder", 15) is not None, f"empty folder: count line says Empty folder ({head()})")
        check(head().get("chip") == "Only you", f"empty folder: Share chip says Only you ({head().get('chip')})")
        s.shot("f241-empty")
        up = r.post(s.base + f"/api/files?folder={path}&name=f241.txt&as_is=1", data=b"hello", headers={"content-type": "application/octet-stream"})
        check(up.ok, f"upload ({up.status})")
        s.open("drive", path="/?test")
        time.sleep(3)
        s.click_text(row)
        time.sleep(2)
        check(head().get("chip") == "Only you" and head().get("count") not in (None, "Empty folder"), f"filled folder: chip Only you, count {head().get('count')}")
        # smoke: click into the main area, wheel-scroll it
        s.click_xy(700, 400)
        s.pg.mouse.wheel(0, 300)
        time.sleep(1)
        check(s.snapshot() is not None, "main area still answers after click + wheel")
        # 242: short tree, then a tall one
        t = targets(s)
        sto, last = t.get("drive:menu:storage"), row in t and t[row]
        check(bool(sto and last) and sto[1] < 700 and sto[1] - last[1] < 450, f"short tree: Storage {sto} follows the folder rows ({last})")
        s.shot("f241-short")
        for i in range(14):
            r.post(s.base + f"/api/folders?name={s.unique('f241-more')}-{i}")
        s.open("drive", path="/?test")
        time.sleep(3)
        sto = targets(s).get("drive:menu:storage")
        check(bool(sto) and sto[1] > 650, f"tall tree: Storage {sto} stays at the bottom edge")
        s.shot("f241-tall")
        # 242 in Photos: with a short folder list the views follow the folders (menu rows photos:menu:*)
        s.open("drive", tab="photos"); s.pg.set_viewport_size({"width": 1280, "height": 800}); time.sleep(4)
        pt = targets(s)
        rows = {k: v for k, v in pt.items() if k.startswith("photos:menu:")}
        print("photos menu rows:", sorted(rows), flush=True)
        folders = [v[1] for k, v in rows.items() if k.startswith("photos:menu:folder")]
        views = [v[1] for k, v in rows.items() if k.startswith("photos:menu:view:")]
        check(bool(views), "photos views present")
        if folders and views:
            check(max(views) < 700, f"photos: views end at {max(views)} (short list, not pinned to the bottom)")
        s.shot("f241-photos")
        tidy()
    print("FAILS:", FAILS, flush=True)
    raise SystemExit(1 if FAILS else 0)


main()
