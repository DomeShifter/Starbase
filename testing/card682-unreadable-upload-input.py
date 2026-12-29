#!/usr/bin/env python3
"""Card 682, step 2: a version Starbase can't open is put in the place of a spreadsheet that is open.
Bob and ada have the same spreadsheet open, ada has Drive open too. Ada uploads a workbook with a password in Drive > Version history
> Upload new version: 1 while everything is saved, 2 right after bob typed something.
Checked each time: both sheets say so in one sentence (2: with the copy's name and where it is), what bob types next does not go in, the file
on the server stays byte for byte ada's, somebody who opens it then reads that it can't be opened, and after the version before is
restored the sheet opens again and typing is saved.
Run: TESTN=<n> SBK_SKIP_UP=1 SBK_BROWSER=chromium|firefox starbase-browser-kit run JOB testing/card682-unreadable-upload-input.py
Exit 1 on any FAIL, 3 when the test itself is broken."""
import io, json, os, secrets, sys, time, zipfile
from pathlib import Path
from urllib.parse import quote

sys.path.insert(0, str(Path.home() / ".claude/tools"))
from starbase_browser import session, _store_js, _login, J  # noqa: E402
from starbase_ui import click_target, context_menu, drive_search, targets  # noqa: E402

NEEDS = {"binds": [], "seed": None, "features": [], "users": ["ada", "bob"]}
B = os.environ.get("SBK_BROWSER") or "chromium"
RESTORED = "An earlier version of this file was restored"
DAMAGED = ("A new version of this file was uploaded, but Starbase can't open it: it may have a password or be damaged. You're seeing "
           "the file as it was before, to view only, until a version that opens is restored or uploaded")
HALF = "This spreadsheet became view only while you were typing, so this was not entered:\n\nHalfTyped"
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

        def scene(tag):
            """A new sheet with saved words, open at both, with its versions open in Drive."""
            name = s.unique("c682" + tag)
            r = api.post(s.base + f"/api/new?kind=sheet&name={quote(name)}&folder=&token=r{secrets.token_hex(5)}")
            if not r.ok: invalid(f"new {r.status}")
            fid = r.json()["id"]
            r = api.post(s.base + f"/api/files/{fid}/sharing", headers=J, data=json.dumps({"people": {"bob": "edit"}}))
            if not r.ok: invalid(f"share {r.status}")
            pa, pb = openp(ca, fid), openp(cb, fid)
            typed(pa, "FirstWords", 500)
            if not wait(lambda: has(data(fid), "FirstWords"), 40): invalid("the first words were not saved")
            full = next(f["name"] for f in files() if f["id"] == fid)
            pd = ca.new_page(); s.goto("/?test", page=pd); time.sleep(2)
            drive_search(pd, name); context_menu(pd, full, "Version history")
            if not wait(lambda: "history:upload" in targets(pd), 20): invalid("Version history did not open in Drive")
            return dict(name=name, full=full, fid=fid, pa=pa, pb=pb, pd=pd)

        def spot(p, target):
            """Where it is, after it stopped moving."""
            last = None
            for _ in range(40):
                at = targets(p).get(target)
                if at and at == last: return at[:2]
                last = at; time.sleep(0.25)
            invalid(f"{target} is not there")

        def copies(c): return [f for f in files() if f["id"] != c["fid"] and c["name"] in f["name"]]

        def upload(c, tag, words):
            """Ada picks a workbook with a password; `words`: what bob types just before it goes."""
            bad = b"\xD0\xCF\x11\xE0\xA1\xB1\x1A\xE1" + secrets.token_bytes(3000)
            picked = Path(f"/tmp/c682-{B}-{secrets.token_hex(4)}.xlsx"); picked.write_bytes(bad)
            up = spot(c["pd"], "history:upload"); choosers = []
            c["pd"].bring_to_front(); c["pd"].on("filechooser", lambda f: choosers.append(f))
            for _ in range(3):  # a busy page can swallow the first click
                if not choosers: c["pd"].mouse.move(up[0] - 3, up[1]); time.sleep(0.5); c["pd"].mouse.click(*up); c["pd"].wait_for_timeout(4000)
            if not choosers: invalid("the button Upload new version opened no file chooser")
            if words: typed(c["pb"], words, 580); time.sleep(0.5)  # on its way, not saved yet
            else: c["pb"].bring_to_front(); c["pb"].mouse.click(600, 580); c["pb"].keyboard.type("HalfTyped"); time.sleep(0.5)  # no Enter
            choosers[-1].set_files(str(picked)); c["pd"].bring_to_front()
            if not wait(lambda: data(c["fid"]) == bad, 30): invalid(f"{tag}: the upload did not arrive")
            picked.unlink(); return bad

        def case(tag, words):
            c = scene(tag); before = len(versions(c["fid"])); bad = upload(c, tag, words)
            if words and any(has(old(c["fid"], v["v"]), words) for v in versions(c["fid"])): invalid("bob's words were saved before ada was there")
            got = (wait(lambda: len(copies(c)) >= 2 and copies(c), 30) or copies(c)) if words else copies(c)
            check(f"{tag}: {'bob\'s words are in a copy next to it and one of his own' if words else 'no copy is made'}",
                  len(got) == (2 if words else 0) and all(has(data(f["id"]), words) for f in got), [f["name"] for f in got])
            if not words:
                c["pb"].bring_to_front()
                ok = wait(lambda: said(c["pb"]) == HALF, 20); check(f"{tag}: the cell bob was typing in is closed, a message has his words", bool(ok), said(c["pb"]))
                c["pb"].screenshot(path=os.path.join(s.shots, f"{B}-{tag}-half.png"))
                if ok: click_target(c["pb"], "arrived:close")
            for who, p, where in (("bob", c["pb"], "at the top of your own files"), ("ada", c["pa"], "in the same folder")):
                want = DAMAGED + (f"; the changes made here that weren't saved yet are kept in “{got[0]['name'] if got else '?'}” {where}." if words else ".")
                p.bring_to_front(); ok = wait(lambda: said(p) == want, 20)
                check(f"{tag}: {who}'s sheet says it, word for word", bool(ok), said(p))
                p.screenshot(path=os.path.join(s.shots, f"{B}-{tag}-{who}.png"))
            typed(c["pb"], "TypedAfter", 620); time.sleep(1); now = state(c["pb"])
            check(f"{tag}: what bob types next doesn't go in: view only", str(now.get("saveStatus")).startswith("View only") and not now.get("typing"),
                  [now.get("saveStatus"), now.get("typing"), said(c["pb"])])
            c["pb"].screenshot(path=os.path.join(s.shots, f"{B}-{tag}-refused.png"))
            time.sleep(12)  # longer than a room waits before it saves
            check(f"{tag}: the file is still ada's, byte for byte", data(c["fid"]) == bad, len(data(c["fid"])))
            fresh = cb.new_page(); s.goto(f"/?file={c['fid']}&test", page=fresh)
            ok = wait(lambda: str(state(fresh).get("saveStatus")).startswith("View only"), 40)
            check(f"{tag}: opened fresh, the page says it isn't open", bool(ok), state(fresh).get("saveStatus"))
            fresh.screenshot(path=os.path.join(s.shots, f"{B}-{tag}-fresh.png")); fresh.close()
            check(f"{tag}: and that changed nothing", data(c["fid"]) == bad, "")
            # The version before it, in Drive again (a page opened now lists the upload).
            c["pd"].close(); c["pd"] = ca.new_page(); s.goto("/?test", page=c["pd"]); time.sleep(2)
            drive_search(c["pd"], c["name"]); context_menu(c["pd"], c["full"], "Version history")
            v = next((i for i, v in enumerate(versions(c["fid"])) if has(old(c["fid"], v["v"]), "FirstWords")), None)
            if v is None: invalid(f"the version before is not kept: {before} {versions(c['fid'])}")
            click_target(c["pd"], f"history:menu-{v + 1}"); at = spot(c["pd"], "history:menu:restore"); c["pd"].mouse.click(*at)
            c["pb"].bring_to_front(); ok = wait(lambda: said(c["pb"]) == RESTORED + ", so it was opened again.", 30)
            check(f"{tag}: restored, bob's sheet opens again", bool(ok), said(c["pb"]))
            for _ in range(3):
                if state(c["pb"]).get("message"): c["pb"].keyboard.press("Escape"); time.sleep(0.5)
            typed(c["pb"], "BackAgain", 660)
            check(f"{tag}: and what bob types is saved", bool(wait(lambda: has(data(c["fid"]), "BackAgain"), 40)), state(c["pb"]).get("message"))
            for k in ("pa", "pb", "pd"): c[k].close()

        case("saved", "")
        case("typed", "BobsWords")
    print(f"DONE {B}: failed {FAILS}", flush=True)
    sys.exit(1 if FAILS else 0)


if __name__ == "__main__":
    main()
