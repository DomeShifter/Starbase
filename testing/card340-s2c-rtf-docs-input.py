#!/usr/bin/env python3
"""Card 340 slice 2c (list E: wasm-only save path, real network): an .rtf opens in Docs, Save writes
Name.docx beside it and never touches the original.

Real input (Chromium): seed a long .rtf (POST api/files, as Drive's upload does) -> open it in Docs ->
SMOKE: click into the page, wheel-scroll (page moves), type a word -> the save makes `<stem>.docx` in the
same folder, the .rtf bytes are unchanged, the title row says where it saved, a second edit saves to the
.docx (still one .docx, .rtf still unchanged).

Run: sb-run-script testing/card340-s2c-rtf-docs-input.py --testn <n> --up   (SLOT=<slot>)
"""
import argparse
import os
import sys
import time
from pathlib import Path
from uuid import uuid4

sys.path.insert(0, str(Path.home() / ".claude/tools"))
from starbase_ui import Session, ship_and_run

NEEDS = {"binds": [], "seed": None, "features": [], "users": ["ada"]}


def rtf(first):
    body = "".join(r"\pard " + f"Line {i} of the old letter.\\par\n" for i in range(1, 80))
    return (r"{\rtf1\ansi\deff0{\fonttbl{\f0 Arial;}}\f0\fs24 \pard " + first + r"\par" + "\n" + body + "}").encode()


def run(br, testn):
    res = []

    def rec(n, ok, d=""):
        res.append(bool(ok))
        print(("PASS " if ok else "FAIL ") + f"{br}: {n}", d, flush=True)

    stem = f"Old letter {uuid4().hex[:6]}"
    seed = rtf("Dear Ada, this is the old letter.")
    with Session(br, testn=testn, outdir="shots") as s:
        with s.setup():
            s.sign_in("ada")
            api = s.base + "/api/files"
            r = s.pg.request.post(f"{api}?folder=&name={stem}.rtf&as_is=1", data=seed)
            s.need(r.status in (200, 201), "rtf seeded", f"{r.status} {r.text()[:120]}")
            rid = r.json()["id"]
            s.pg.goto(s.base + f"/docs/?file={rid}&test", wait_until="commit")
            s.pg.wait_for_function("window.stardocs", timeout=180000)
            s.hookname = "stardocs"
            s.need(s.wait_for(lambda: "old letter" in (s.snapshot("text") or ""), 60), "rtf text shows in Docs")

        def files():
            return s.pg.request.get(api).json()["files"]

        def same(fid, want):
            return s.pg.request.get(f"{api}/{fid}").body() == want

        # SMOKE: click into the page, wheel-scroll, type (each asserted).
        st = s.snapshot() or {}
        r0 = (st.get("pageRects") or [[400, 100, 600, 800]])[0]
        y0 = r0[1]
        s.pg.mouse.click(r0[0] + r0[2] / 2, r0[1] + 120)
        s.pg.wait_for_timeout(500)
        s.pg.mouse.wheel(0, 500)
        s.pg.wait_for_timeout(800)
        y1 = ((s.snapshot() or {}).get("pageRects") or [[0, y0]])[0][1]
        rec("wheel scrolls the page", y1 != y0, f"{y0} -> {y1}")
        s.pg.mouse.click(r0[0] + r0[2] / 2, max(r0[1], 0) + 120 if y1 == y0 else 200)
        s.pg.wait_for_timeout(500)
        word = "edit" + uuid4().hex[:5]
        s.pg.keyboard.type(word, delay=40)
        rec("typing reaches the page", s.wait_for(lambda: word in (s.snapshot("text") or ""), 10))

        copy = f"{stem}.docx"
        got = s.wait_for(lambda: any(f["name"] == copy for f in files()), 40)
        rec("Save made Name.docx beside the original", got, str([f["name"] for f in files() if stem in f["name"]]))
        rec("the .rtf is byte for byte unchanged", same(rid, seed))
        note = f'Saved as "{copy}" beside "{stem}.rtf", which is unchanged.'
        shown = s.wait_for(lambda: note in str(s.snapshot("shell.notice") or ""), 10)
        rec("one line says where it saved", shown, repr(s.snapshot("shell.notice")))
        s.shot(f"c340-rtf-{br}")
        docx = [f for f in files() if f["name"] == copy]
        did = docx[0]["id"] if docx else ""
        rec("the copy holds the typed word", bool(did) and s.wait_for(lambda: word.encode() in s.pg.request.get(f"{api}/{did}").body() or _zip_has(s, f"{api}/{did}", word), 20))
        # A second edit goes to the .docx, never to the .rtf and never to a second .docx.
        s.pg.keyboard.type(" more" + uuid4().hex[:4], delay=40)
        s.pg.wait_for_timeout(6000)
        names = [f["name"] for f in files() if f["name"].startswith(stem)]
        rec("a later save stays in the one .docx", sorted(names) == sorted([copy, f"{stem}.rtf"]), str(names))
        rec("the .rtf is still unchanged", same(rid, seed))
        print(f"SBK browser: {br}", flush=True)
    return all(res)


def _zip_has(s, url, word):
    import io, zipfile
    try:
        z = zipfile.ZipFile(io.BytesIO(s.pg.request.get(url).body()))
        return any(word.encode() in z.read(n) for n in z.namelist())
    except Exception:
        return False


if __name__ == "__main__":
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--testn", type=int, required=True)
    ap.add_argument("--remote", action="store_true")
    a = ap.parse_args()
    if not a.remote:
        sys.exit(ship_and_run(__file__, sys.argv[1:], "/tmp/starbase-c340-rtf", env="set -o pipefail &&", shots_to=os.path.expanduser("~/.cache/starbase-shots/k340c")))
    ok = run("chromium", a.testn)
    print("RESULT", "PASS" if ok else "FAIL", flush=True)
    sys.exit(0 if ok else 1)
