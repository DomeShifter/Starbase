#!/usr/bin/env python3
# Last updated: 2026-12-04
"""Real input for card 246: share files in a linked (account mount) folder.
Run:  python3 testing/card246_mount_share_input.py --testn N [--browser chromium|firefox]
Setup BEFORE running: on test server N, ada's linked folder ada/starbase-mounts/Linked is a REAL bind mount
(SSTEST_ENV='-v <dir>:/data/ada/starbase-mounts/Linked' on `starsheets-testserver.sh up`) holding
"Server Tasks.kanban" (a board JSON), "Notes.docx", "Secret.txt" and "Sub/Inside.txt". The script gives the
folder to ada itself (api/server-folders) and, at the end, takes it away and gives it back.
Checks: ada shares the .kanban and the .docx (Can edit) and the folder Sub (Can view) with bob; bob opens and
edits both in the browser (kanban card added, docx text typed, both saved), cannot reach Secret.txt (API and
direct address), never sees "starbase-mounts" on screen or in what the server sends, downloads Sub as a zip
holding only Inside.txt; ada's public link on the .docx opens signed out and stops when turned off; taking the
folder away and giving it back leaves no share and no public link behind.
Smoke: click into Drive's file list, type in its search, wheel-scroll.
Keep at merge: no (one-off; the unit test mounts::tests::linked_folder_items_can_be_shared... is the lasting check)."""
import argparse
import io
from pathlib import Path
import sys
import time
import urllib.parse
import zipfile

sys.path.insert(0, str(Path.home() / ".claude/tools"))
from starbase_ui import Session, dig  # noqa: E402

FETCH = """async ([m, p, b]) => { const r = await fetch(p, {method: m, headers: {'Content-Type': 'application/json'},
 body: b === null ? undefined : JSON.stringify(b)}); let j = null; try { j = await r.json(); } catch (e) {} return [r.status, j]; }"""
RAW = """async (p) => { const r = await fetch(p.startsWith('/') ? p : '/' + p); const b = new Uint8Array(await r.arrayBuffer());
 let s = ''; for (const x of b) s += String.fromCharCode(x); return [r.status, btoa(s)]; }"""
ROOT = "ada/starbase-mounts/Linked"
SUB = ROOT + "/Sub"
BOARD, DOC, SECRET = "Server Tasks.kanban", "Notes.docx", "Secret.txt"
MOUNT = "starbase-mounts"


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--testn", type=int, required=True)
    ap.add_argument("--browser", default="chromium")
    ap.add_argument("--remote", action="store_true")
    a = ap.parse_args()
    br = a.browser
    fails = []

    def ok(name, cond, d=""):
        print(("PASS " if cond else "FAIL ") + f"[{br}] {name}" + ("" if cond else f" ({str(d)[:300]})"), flush=True)
        if not cond:
            fails.append(name)
        return cond

    def api(s):
        return lambda *x: s.pg.evaluate(FETCH, list(x))

    def raw(s, p):
        import base64
        st, b = s.pg.evaluate(RAW, p)
        return st, base64.b64decode(b)

    def st(s):
        x = s.snapshot() or {}
        return {**x, **(x.get("shell") or {})}

    def leaks(x, p=""):
        # Every value holding the mount directory, except the shared folder's own id (its owner
        # path, as for every shared folder: see the PR body) and paths inside it.
        if isinstance(x, dict):
            return [h for k, v in x.items() for h in leaks(v, f"{p}.{k}")] + [f"{p} key {k}" for k in x if MOUNT in str(k) and SUB not in str(k)]
        if isinstance(x, list):
            return [h for i, v in enumerate(x) for h in leaks(v, f"{p}[{i}]")]
        return [f"{p}={x}"] if MOUNT in str(x) and SUB not in str(x) else []

    def screen_clean(s, where):
        snap = s.snapshot()
        ok(f"bob: no mount path on screen ({where})", not leaks(snap), leaks(snap)[:5])

    ids, token = {}, None
    with Session(br, testn=a.testn) as s:
        s.sign_in("ada"); s.open("drive")
        call = api(s)
        st_, body = call("POST", "api/server-folders", {"path": ROOT, "to": "ada", "access": "change"})
        ok("setup: ada holds the linked folder", st_ in (200, 409) or "already" in str(body), (st_, body))
        st_, listing = call("GET", "api/files?folder=" + urllib.parse.quote(ROOT), None)
        for f in (listing or {}).get("files", []):
            name = (f.get("path") or f.get("name") or "").rsplit("/", 1)[-1]
            if name in (BOARD, DOC, SECRET):
                ids[name] = f.get("id")
        ok("setup: three files with ids", len(ids) == 3, (st_, ids))
        for name in (BOARD, DOC):
            st_, body = call("POST", f"api/files/{ids.get(name)}/sharing", {"people": {"bob": "edit"}})
            ok(f"ada shares {name} with bob (Can edit)", st_ == 200, body)
        st_, body = call("POST", "api/folders/sharing?path=" + urllib.parse.quote(SUB), {"people": {"bob": "view"}})
        ok("ada shares the folder Sub with bob (Can view)", st_ == 200, body)
        st_, body = call("POST", f"api/files/{ids.get(DOC)}/sharing", {"public": {"on": True}})
        st_, body = call("GET", f"api/files/{ids.get(DOC)}/sharing", None)
        token = dig(body or {}, "public", "token") or dig(body or {}, "token")
        ok("ada turns on a public link for Notes.docx", bool(token), body)
        s.shot(f"card246-{br}-ada-shared")

    word, card = f"Bob typed {int(time.time())}", f"Bob card {int(time.time())}"
    with Session(br, testn=a.testn) as s:
        s.sign_in("bob"); s.open("drive")
        call = api(s)
        st_, shared = call("GET", "api/files", None)
        text = str(shared)
        ok("bob: the server sends no mount path beyond the shared folder's id", not leaks(shared), leaks(shared)[:5])
        rows = {f.get("id"): f.get("name") for f in (shared or {}).get("files", [])}
        ok("bob: both shared files are in his list", rows.get(ids.get(BOARD)) == BOARD and rows.get(ids.get(DOC)) == DOC, rows)
        st_, sub = call("GET", "api/files?folder=" + urllib.parse.quote(SUB), None)
        ok("bob opens the shared folder Sub: only Inside.txt", st_ == 200 and [f.get("name") for f in (sub or {}).get("files", [])] == ["Inside.txt"], (st_, str(sub)[:200]))
        ok("bob: never sees the sibling", SECRET not in text, text[:200])
        screen_clean(s, "drive")
        # Smoke: click into the file list, type in search, wheel-scroll.
        s.pg.mouse.click(640, 400); time.sleep(0.5)
        s.pg.keyboard.type("Notes"); time.sleep(0.8)
        s.pg.mouse.wheel(0, 300); time.sleep(0.5)
        ok("smoke: app still answers", s.snapshot() is not None)
        s.shot(f"card246-{br}-bob-drive")
        # Sibling: not by API, not by direct address.
        st_, _ = call("GET", f"api/files/{ids.get(SECRET)}", None)
        ok("bob cannot download Secret.txt", st_ in (403, 404), st_)
        st_, _ = call("GET", "api/files?folder=" + urllib.parse.quote(ROOT), None)
        ok("bob cannot list the linked folder", st_ in (403, 404), st_)
        s.open("docs", path=f"/docs/?file={ids.get(SECRET)}&test"); time.sleep(3)
        ok("bob: direct address of Secret.txt shows nothing of it", "secret sibling" not in str(s.snapshot()), str(st(s).get("text"))[:120])
        # Zip of the shared folder: only what is in it.
        shared_folders = dig(shared or {}, "shared", "folders") or []
        zpath = next((f for f in shared_folders if str(f).rstrip("/").endswith("Sub")), None)
        zst, zb = raw(s, "api/zip?folders=" + urllib.parse.quote(str(zpath or SUB)))
        names = []
        try:
            names = zipfile.ZipFile(io.BytesIO(zb)).namelist()
        except Exception as e:  # noqa: BLE001
            names = [f"not a zip: {e}"]
        ok("bob downloads Sub as a zip with only Inside.txt", zst == 200 and [n.rsplit("/", 1)[-1] for n in names if not n.endswith("/")] == ["Inside.txt"], (zst, zpath, names))
        ok("zip names hold no mount path", all(MOUNT not in n for n in names), names)
        # Edit the .docx in Docs.
        s.open("docs", path=f"/docs/?file={ids.get(DOC)}&test"); time.sleep(3)
        r = (st(s).get("pageRects") or [[400, 100, 600, 800]])[0]
        s.click_xy(r[0] + r[2] / 2, 300); s.hook("caret.docStart")
        s.pg.keyboard.type(word + " "); time.sleep(1)
        ok("bob types into Notes.docx", s.wait_for(lambda: word in (st(s).get("text") or ""), secs=10), (st(s).get("text") or "")[:120])
        ok("Notes.docx saves", s.wait_for(lambda: dig(st(s), "bar", "save") == "saved" and not st(s).get("dirty"), secs=30), dig(st(s), "bar", "save"))
        screen_clean(s, "docs")
        s.shot(f"card246-{br}-bob-docx")
        s.open("docs", path=f"/docs/?file={ids.get(DOC)}&test"); time.sleep(3)
        ok("bob's text is there after reopening", s.wait_for(lambda: word in (st(s).get("text") or ""), secs=20), (st(s).get("text") or "")[:120])
        # Edit the board in Kanban.
        s.open("drive", path=f"/?test&board={ids.get(BOARD)}"); time.sleep(4)
        tg = lambda: s.snapshot("targets") or {}  # noqa: E731
        ok("the board opens for bob", s.wait_for(lambda: "kanban:add:0" in tg(), secs=30), sorted(k for k in tg() if k.startswith("kanban"))[:10])
        s.click("kanban:add:0", expect=lambda: "kanban:card-title" in tg())
        s.click("kanban:card-title"); s.pg.keyboard.type(card); time.sleep(0.5)
        apply = next((k for k in ("kanban:apply-card", "kanban:save-card") if k in tg()), None)
        if apply:
            s.click(apply)
        time.sleep(2)
        saved = lambda: card.encode() in raw(s, f"api/files/{ids.get(BOARD)}")[1]  # noqa: E731
        if not s.wait_for(saved, secs=15):
            save = next((k for k in tg() if k.startswith("kanban:save:")), None)
            if save:
                s.click_text(save)
        ok("bob's card is saved in the board file", s.wait_for(saved, secs=20), sorted(k for k in tg() if k.startswith("kanban"))[:12])
        screen_clean(s, "kanban")
        s.shot(f"card246-{br}-bob-kanban")

    with Session(br, testn=a.testn) as s:  # signed out
        s.pg.goto(s.base + f"/api/public/{token}", wait_until="load"); time.sleep(2)
        body = s.pg.content()
        ok("public link opens signed out", "Notes" in body and MOUNT not in body, body[:200])
        s.pg.screenshot(path=f"{s.outdir}/card246-{br}-public.png")

    with Session(br, testn=a.testn) as s:
        s.sign_in("ada"); s.open("drive")
        call = api(s)
        call("POST", f"api/files/{ids.get(DOC)}/sharing", {"public": {"on": False}})
        st_, _ = s.pg.evaluate("async (p) => { const r = await fetch(p, {credentials: 'omit'}); return [r.status, null]; }", s.base + f"/api/public/{token}")
        ok("public link stops when turned off", st_ == 404, st_)
        # Take it away and give it back: nothing old comes back.
        call("POST", f"api/files/{ids.get(DOC)}/sharing", {"public": {"on": True}})
        _, body = call("GET", f"api/files/{ids.get(DOC)}/sharing", None)
        token2 = dig(body or {}, "public", "token") or dig(body or {}, "token")
        st_, body = call("DELETE", "api/server-folders", {"path": ROOT, "from": "ada"})
        ok("ada's linked folder is taken away", st_ == 200, (st_, body))
        call("POST", "api/server-folders", {"path": ROOT, "to": "ada", "access": "change"})
        st_, _ = s.pg.evaluate("async (p) => { const r = await fetch(p, {credentials: 'omit'}); return [r.status, null]; }", s.base + f"/api/public/{token2}")
        ok("after take + give back, the old public link stays dead", st_ == 404, st_)
        for name in (BOARD, DOC):
            _, body = call("GET", f"api/files/{ids.get(name)}/sharing", None)
            ok(f"after take + give back, {name} is shared with nobody", "bob" not in str(body), body)
    with Session(br, testn=a.testn) as s:
        s.sign_in("bob"); s.open("drive")
        _, shared = api(s)("GET", "api/files", None)
        ok("bob's Shared with me is empty of ada's linked files", not any(k in str(shared) for k in (BOARD, DOC, "Inside.txt")), str(shared)[:200])
    print("ALL PASS" if not fails else f"FAILED: {fails}")
    sys.exit(1 if fails else 0)


if __name__ == "__main__":
    main()
