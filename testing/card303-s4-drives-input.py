#!/usr/bin/env python3
"""Card 303 step 4 browser check: Shared drives in Drive's side menu, drive pages, the drive Bin.
Run (per browser): SBK_BROWSER=chromium|firefox SLOT=<slot> ~/.claude/tools/starbase-browser-kit run JOB testing/card303-s4-drives-input.py
Seed: ada (Manager) makes a drive, adds bob as Viewer and eve as Editor, puts a folder in it and bins a file.
Checks with real clicks: Shared drives section in the side menu with each row's role; click the drive in the menu;
the drive page shows the bar (members, role, Bin, Members); the Viewer's New and Bin are greyed, never hidden;
the Editor's Bin lets Restore but not Delete forever; the Manager's Bin has all three; "New shared drive" from the
Shared drives page makes a drive and opens it. Exit 1 on any FAIL."""
import json, os, secrets, sys, time
from urllib.parse import quote
from starbase_browser import session, _store_js, _login, J

FAILS = []
def check(ok, what, d=""):
    print(("PASS " if ok else "FAIL ") + what, str(d)[:300], flush=True)
    if not ok: FAILS.append(what)
    return ok

def state(p):
    p.wait_for_function("window.starsheets", timeout=180_000)
    return (json.loads(p.evaluate("async () => await starsheets.wait(starsheets.state())")).get("ok") or {})

def home(p): return state(p).get("home") or {}
def drives(p): return home(p).get("shared_drives") or {}
def targets(p): return state(p).get("targets") or {}

def wait(fn, secs=40):
    end = time.time() + secs
    while time.time() < end:
        try:
            v = fn()
            if v: return v
        except Exception: pass
        time.sleep(0.5)
    return None

def click(p, name):
    tg = wait(lambda: targets(p).get(name), 30)
    if not check(bool(tg), f"target {name} exists", sorted(k for k in targets(p) if k.startswith("drive:"))[:12]): return False
    p.mouse.move(*tg[:2]); time.sleep(0.3); p.mouse.click(*tg[:2]); time.sleep(0.8); return True

def open_as(s, user, pw, dark, w=1300):
    c = s.browser.new_context(color_scheme="dark" if dark else "light", viewport={"width": w, "height": 900})
    c.add_init_script(_store_js(dark)); _login(c, s.base, user, pw)
    p = c.new_page(); s.goto("/?test", page=p); return c, p

def snap(s, p, name, theme):
    f = os.path.join(s.shots, f"{name}-{theme}.png"); p.screenshot(path=f); print("shot", f, flush=True)

def main():
    b = os.environ.get("SBK_BROWSER") or "chromium"
    with session(browser=b, verify_theme=False) as s:
        own = s.owner_ctx()
        users = {}
        for tag in ("bobk", "evek"):
            u, pw = tag + secrets.token_hex(3), "sbk-" + secrets.token_hex(6)
            r = own.request.post(s.base + "/api/users", headers=J, data=json.dumps({"username": u, "name": tag, "password": pw}))
            check(r.status in (200, 201), f"seed: account {tag}", r.status); users[tag] = (u, pw)
        D = s.unique("c303-drive")
        r = own.request.post(s.base + "/api/drives", headers=J, data=json.dumps({"name": D}))
        d = r.json(); did = d.get("id"); check(r.status in (200, 201) and bool(did), "seed: drive made (ada is Manager)", r.status)
        r = own.request.put(s.base + f"/api/drives/{did}/members", headers=J, data=json.dumps(
            {"members": [["ada", "manager"], [users["bobk"][0], "viewer"], [users["evek"][0], "editor"]], "version": d.get("version")}))
        check(r.status == 200, "seed: bob Viewer, eve Editor", r.status)
        r = own.request.post(s.base + f"/api/folders?path={quote('+' + did)}&name=Trips"); check(r.status in (200, 201), "seed: folder in the drive", r.status)
        r = own.request.post(s.base + f"/api/files?folder={quote('+' + did)}&name=old.txt&as_is=1", data=b"old")
        check(r.status in (200, 201), "seed: file in the drive", r.status)
        fid = (r.json() or {}).get("id")
        r = own.request.delete(s.base + f"/api/files/{fid}")
        check(r.status == 200, "seed: bin the file", r.status)
        r = own.request.post(s.base + f"/api/files?folder={quote('+' + did)}&name=live.txt&as_is=1", data=b"live")
        check(r.status in (200, 201), "seed: a live file in the drive", r.status)

        def expand_drives(p):
            # Shared drives starts closed on purpose (card 316): open it the way a person does.
            wait(lambda: "Shared drives" in (home(p).get("tree") or {}).get("labels", []), 40)
            if "h:drives" not in ((home(p).get("tree") or {}).get("expanded") or []):
                click(p, "drive:tree:toggle:h:drives")

        def side(p, who, role):
            expand_drives(p)
            t = wait(lambda: (lambda t: t if D in " ".join(t.get("labels", [])) else None)((home(p).get("tree") or {}), ), 40) or (home(p).get("tree") or {})
            labels, notes = t.get("labels", []), t.get("notes", [])
            check("Shared drives" in labels, f"{who}: Shared drives heading in the side menu", labels[:8])
            if "Shared drives" in labels and "Shared with me" in labels:
                check(labels.index("Shared drives") > labels.index("Shared with me"), f"{who}: below Shared with me")
            i = labels.index(D) if D in labels else -1
            check(i >= 0 and role in (notes[i] if i >= 0 else ""), f"{who}: drive row says {role}", notes[i] if i >= 0 else None)

        def open_drive(p):
            wait(lambda: drives(p).get("drives"))
            return click(p, f"drive:tree:row:d:+{did}")

        # Viewer: New and Bin greyed with reasons, never hidden
        u, pw = users["bobk"]; c, p = open_as(s, u, pw, False); side(p, "viewer", "Viewer")
        open_drive(p)
        hd = (home(p).get("tree") or {}).get("head") or {}
        tg0 = targets(p)
        check("drive:share" not in tg0 and "drive:head:chip" not in tg0 and "drive:head:note" not in tg0 and hd.get("share") is None
              and "owner" not in str(hd.get("count")) and hd.get("note") is None and hd.get("reason") is None, "viewer: drive page has no Share and no owner line", hd)
        check("drive:bar:members-button" in tg0 and "drive:bar:role" in tg0, "viewer: Members button and the role bar are there", None)
        sh = drives(p).get("shown") or {}
        check(sh.get("name") == D and sh.get("role") == "Viewer", "viewer: clicking the drive opens it, role Viewer", sh)
        tg = targets(p)
        check("drive:menu:new:reason" in tg, "viewer: New greyed with its reason", None)
        check("drive:bar:bin" in tg and "drive:bar:viewer-note" in tg, "viewer: Bin drawn (greyed) and the note shows", None)
        snap(s, p, f"c303-{b}-viewer", "light"); c.close()
        # Editor: Bin has Restore, Delete forever greyed
        u, pw = users["evek"]; c, p = open_as(s, u, pw, True); side(p, "editor", "Editor")
        open_drive(p)
        if click(p, "drive:bar:bin"):
            time.sleep(1.5); tg = targets(p)
            check("bin:restore:old.txt" in tg and "bin:purge:old.txt" in tg, "editor: Restore and greyed Delete forever drawn", sorted(k for k in tg if k.startswith("bin:"))[:8])
            check(drives(p).get("bin_purge") is False, "editor: may not delete for good", drives(p))
            hd = (home(p).get("tree") or {}).get("head") or {}
            check(hd.get("action_reason") == "Only a Manager can delete forever", "editor: Empty bin greyed with its reason", hd.get("action_reason"))
            check(bool(targets(p).get("drive:head:action")), "editor: Empty bin button drawn (greyed), not hidden", None)
            snap(s, p, f"c303-{b}-editor-bin", "dark")
        c.close()
        # Manager: all three; then New shared drive from the Shared drives page
        c, p = open_as(s, "ada", "adapassword", False); side(p, "manager", "Manager")
        open_drive(p)
        if click(p, "drive:bar:bin"):
            time.sleep(1.5); check(drives(p).get("bin_purge") is True, "manager: may delete for good", drives(p))
            snap(s, p, f"c303-{b}-manager-bin", "light")
        # Stale Empty-bin dialog: open it in the drive's Bin, leave for My bin; it must be gone and the drive's bin untouched.
        if click(p, "bin:empty"):
            check(home(p).get("bin_confirm") == "all", "manager: Empty bin asks first in the drive's Bin", home(p).get("bin_confirm"))
            # The dialog is modal, so the side menu can't be clicked: leave the page the way the browser's own Back does.
            p.go_back(); time.sleep(1.5)
            check("bin_purge:ok" not in targets(p), "stale Empty-bin dialog is not drawn once the drive's Bin is left", sorted(k for k in targets(p) if k.startswith("bin_purge")))
            click(p, "drive:bin"); time.sleep(1.5)
            check(home(p).get("bin_confirm") is None and "bin_purge:ok" not in targets(p), "stale Empty-bin dialog is closed on My bin (never asks to empty the drive's bin)", home(p).get("bin_confirm"))
            r = own.request.get(s.base + f"/api/bin?drive={did}")
            check(r.status == 200 and "old.txt" in r.text(), "stale dialog never emptied the drive's bin (old.txt still there)", r.text()[:120])
        # Card 303 data review round 3: right-click on a drive file (as Manager) offers no Share.
        if click(p, f"drive:tree:row:d:+{did}"):
            it = wait(lambda: targets(p).get("item:live.txt"), 30)
            if check(bool(it), "manager: the drive file is listed", None):
                p.mouse.move(it[0], it[1]); p.mouse.click(it[0], it[1], button="right"); time.sleep(1.0)
                tg = targets(p)
                check("Open" in tg and "Share…" not in tg, "manager: right-click on a drive file has no Share", sorted(k for k in tg if not k.startswith(("drive:", "item:")))[:12])
                snap(s, p, f"c303-{b}-drive-file-menu", "light")
                p.keyboard.press("Escape")
        N = s.unique("c303-new")
        p.reload(); time.sleep(2); wait(lambda: drives(p).get("drives"))
        if click(p, "drive:tree:row:h:drives"):
            if click(p, "drive:menu:new"):
                check("New shared drive" in targets(p), "manager: New menu has New shared drive", None)
                p.keyboard.press("Escape"); time.sleep(0.5)
        if click(p, "drive:drives:new"):
            check(all(f"drive:drives:col:{c}" in targets(p) for c in ("Name", "Your role", "Members")), "drives table has the columns Name, Your role, Members", None)
            p.keyboard.type(N); time.sleep(0.5); snap(s, p, f"c303-{b}-create", "light")
            click(p, "Create")
            sh = wait(lambda: (lambda x: x if x.get("name") == N else None)(drives(p).get("shown") or {}), 30) or {}
            check(sh.get("role") == "Manager", "manager: New shared drive made and opened, I am its Manager", sh)
            names = [x.get("name") for x in drives(p).get("drives") or []]
            check(N in names and D in names, "side-menu list now has both drives", names)
        c.close()
    print("SBK result", "FAIL" if FAILS else "PASS", FAILS, flush=True)
    sys.exit(1 if FAILS else 0)

main()
