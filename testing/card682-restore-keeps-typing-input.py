#!/usr/bin/env python3
"""Card 682: what somebody typed a moment ago is kept when somebody else puts another version of the file in its place.
Bob and ada have the same spreadsheet open, ada has Drive open too. Bob types and, before that is saved, ada
 1 restores the first version in Drive > Version history
 2 uploads a file in Drive > Version history > Upload new version
Checked each time: the file is ada's version, bob's words are in a copy next to it and in one in his own files (he can't open
ada's folder), and both open sheets say what happened and where their copy is. 3: ada restores with nothing unsaved: no copy, and the sheets only say it was opened again.
Run: TESTN=<n> SBK_SKIP_UP=1 SBK_BROWSER=chromium|firefox starbase-browser-kit run JOB testing/card682-restore-keeps-typing-input.py
Exit 1 on any FAIL, 3 when the test itself is broken (also when bob's words were saved before ada was there)."""
import io, json, os, secrets, sys, time, zipfile
from pathlib import Path
from urllib.parse import quote

sys.path.insert(0, str(Path.home() / ".claude/tools"))
from starbase_browser import session, _store_js, _login, J  # noqa: E402
from starbase_ui import click_target, context_menu, drive_search, targets  # noqa: E402

NEEDS = {"binds": [], "seed": None, "features": [], "users": ["ada", "bob"]}
B = os.environ.get("SBK_BROWSER") or "chromium"
RESTORED = "An earlier version of this file was restored"
UPLOADED = "A new version of this file was uploaded"
FAILS = []


def invalid(why): print("INVALID: " + str(why), flush=True); sys.exit(3)


def check(name, ok, seen=""):
    print(f"{'PASS' if ok else 'FAIL'} {B} | {name} | {seen}", flush=True)
    if not ok: FAILS.append(name)


def wait(fn, secs=30):
    end = time.time() + secs
    while time.time() < end:
        v = fn()
        if v: return v
        time.sleep(0.2)
    return None


def state(p): return json.loads(p.evaluate("async () => await starsheets.wait(starsheets.state())")).get("ok") or {}


def said(p): return (state(p).get("arrived") or {}).get("text") or ""


def has(data, word):
    if data[:4] != b"PK\x03\x04": return word.encode() in data
    z = zipfile.ZipFile(io.BytesIO(data))
    return any(word.encode() in z.read(n) for n in z.namelist())


def main():
    with session(headless=B == "chromium", browser=B, verify_theme=False) as s:
        def ctx(user, pw):
            c = s.browser.new_context(color_scheme="light", viewport={"width": 1280, "height": 800})
            c.add_init_script(_store_js(False)); _login(c, s.base, user, pw); return c

        ca, cb = ctx("ada", "adapassword"), ctx("bob", "bobspassword")
        api = ca.request

        def files(): return api.get(s.base + "/api/files").json()["files"]
        def versions(fid): return api.get(f"{s.base}/api/files/{fid}/history").json()["versions"]
        def data(fid): return api.get(f"{s.base}/api/files/{fid}").body()
        def old(fid, v): return api.get(f"{s.base}/api/files/{fid}/versions/{v}").body()

        def openp(c, fid):
            p = c.new_page(); s.goto(f"/?file={fid}&test", page=p)
            if not wait(lambda: state(p).get("fileId") == fid and state(p).get("live"), 90): invalid("no live connection")
            return p

        def typed(p, words, y):
            """A cell of its own row, by real mouse and keys; Enter puts it in."""
            p.bring_to_front(); p.mouse.click(600, y); p.keyboard.type(words); p.keyboard.press("Enter")

        def scene(tag, how):
            """A new sheet with an older version, open at both; returns what the case needs."""
            name = s.unique("c682" + tag)
            r = api.post(s.base + f"/api/new?kind=sheet&name={quote(name)}&folder=&token=r{secrets.token_hex(5)}")
            if not r.ok: invalid(f"new {r.status}")
            fid = r.json()["id"]
            r = api.post(s.base + f"/api/files/{fid}/sharing", headers=J, data=json.dumps({"people": {"bob": "edit"}}))
            if not r.ok: invalid(f"share {r.status}")
            pa, pb = openp(ca, fid), openp(cb, fid)
            typed(pa, "FirstWords", 500)
            if not wait(lambda: has(data(fid), "FirstWords"), 40): invalid("the first words were not saved")
            time.sleep(3)
            typed(pa, "SecondWords", 540)
            if not wait(lambda: has(data(fid), "SecondWords"), 40): invalid("the second words were not saved")
            first = wait(lambda: next((v["v"] for v in versions(fid) if has(old(fid, v["v"]), "FirstWords") and not has(old(fid, v["v"]), "SecondWords")), None), 20)
            if first is None: invalid(f"no older version with only the first words: {versions(fid)}")
            full = next(f["name"] for f in files() if f["id"] == fid)
            pd = ca.new_page(); s.goto("/?test", page=pd); time.sleep(2)
            drive_search(pd, name); context_menu(pd, full, "Version history")
            if not wait(lambda: "history:upload" in targets(pd), 20): invalid("Version history did not open in Drive")
            return dict(name=name, full=full, fid=fid, pa=pa, pb=pb, pd=pd, first=first, how=how)

        def spot(p, target):
            """Where it is, after it stopped moving."""
            last = None
            for _ in range(40):
                at = targets(p).get(target)
                if at and at == last: return at[:2]
                last = at; time.sleep(0.25)
            invalid(f"{target} is not there")

        def copies(c): return [f for f in files() if f["id"] != c["fid"] and c["name"] in f["name"]]

        def restore_ready(c):
            # The rows are numbered from the top; the current version is row 0 and not in the server's list.
            row = 1 + [v["v"] for v in versions(c["fid"])].index(c["first"])
            click_target(c["pd"], f"history:menu-{row}")
            return spot(c["pd"], "history:menu:restore")

        def outcome(c, tag, words):
            check(f"{tag}: the file is ada's version", bool(wait(lambda: data(c["fid"]) == old(c["fid"], c["first"]), 30)), len(data(c["fid"])))
            if any(has(old(c["fid"], v["v"]), words) for v in versions(c["fid"])): invalid("bob's words were saved before ada was there")
            home = next(f["folder"] for f in files() if f["id"] == c["fid"])
            got = wait(lambda: len(copies(c)) >= 2 and copies(c), 30) or copies(c)
            # Bob typed last and can't open ada's folder: he has one in his own files as well (live_away.rs, `Own`).
            places = sorted(f["folder"] for f in got)
            check(f"{tag}: one copy next to it and one in bob's own files", places == sorted([home, "bob"]) and home != "bob", places)
            check(f"{tag}: bob's words are in both", len(got) == 2 and all(has(data(f["id"]), words) for f in got), "")
            check(f"{tag}: and not in the file", not has(data(c["fid"]), words), "")
            for who, p, where in (("bob", c["pb"], "at the top of your own files"), ("ada", c["pa"], "in the same folder")):
                p.bring_to_front()
                ok = wait(lambda: c["how"] in said(p) and bool(got) and f"“{got[0]['name']}” {where}." in said(p), 20)
                check(f"{tag}: {who}'s sheet says what happened, the copy's name and where it is", bool(ok), said(p))
                p.screenshot(path=os.path.join(s.shots, f"{B}-{tag}-{who}.png"))

        def close(c):
            for k in ("pa", "pb", "pd"): c[k].close()

        # 1. bob types, ada restores at once
        c = scene("r", RESTORED); at = restore_ready(c)
        typed(c["pb"], "BobsWords", 580)
        c["pd"].bring_to_front(); c["pd"].mouse.click(*at)
        outcome(c, "restore", "BobsWords")

        # 3. on the same file, everything saved: no second copy, and no word of one
        before = len(copies(c)); time.sleep(3)
        typed(c["pa"], "ThirdWords", 620)
        if not wait(lambda: has(data(c["fid"]), "ThirdWords"), 40): invalid("the third words were not saved")
        time.sleep(3)
        c["pd"].close(); c["pd"] = ca.new_page(); s.goto("/?test", page=c["pd"]); time.sleep(2)
        drive_search(c["pd"], c["name"]); context_menu(c["pd"], c["full"], "Version history")
        at = restore_ready(c)
        c["pb"].bring_to_front(); c["pb"].mouse.click(600, 660); c["pb"].keyboard.type("HalfTyped")  # no Enter: still in the cell
        c["pd"].bring_to_front(); c["pd"].mouse.click(*at)
        c["pb"].bring_to_front()
        ok = wait(lambda: said(c["pb"]) == RESTORED + ", so it was opened again.", 30)
        check("nothing unsaved: bob's sheet only says it was opened again", bool(ok), said(c["pb"]))
        check("nothing unsaved: no copy is made", len(copies(c)) == before, [f["name"] for f in copies(c)])
        c["pb"].screenshot(path=os.path.join(s.shots, f"{B}-half-typed.png")); c["pb"].keyboard.press("Enter")
        ok = wait(lambda: has(data(c["fid"]), "HalfTyped") or "HalfTyped" in said(c["pb"]), 20)
        check("a half-typed cell: Enter puts it in the restored version, or a message has it", bool(ok), said(c["pb"]))
        close(c)

        # 2. bob types, ada uploads at once
        c = scene("u", UPLOADED); up = spot(c["pd"], "history:upload")
        picked = Path(f"/tmp/c682-{B}-{secrets.token_hex(4)}.xlsx"); picked.write_bytes(old(c["fid"], c["first"]))
        c["pd"].bring_to_front(); choosers = []
        c["pd"].on("filechooser", lambda f: choosers.append(f))
        for _ in range(3):  # a busy page can swallow the first click
            if not choosers: c["pd"].mouse.move(up[0] - 3, up[1]); time.sleep(0.5); c["pd"].mouse.click(*up); c["pd"].wait_for_timeout(4000)
        if not choosers: invalid("the button Upload new version opened no file chooser")
        typed(c["pb"], "BobsOther", 580)
        choosers[-1].set_files(str(picked))
        outcome(c, "upload", "BobsOther"); picked.unlink(); close(c)
    print(f"DONE {B}: failed {FAILS}", flush=True)
    sys.exit(1 if FAILS else 0)


if __name__ == "__main__":
    main()
