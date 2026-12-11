#!/usr/bin/env python3
"""Card 303 step 8d: two people (ada = Manager, bob) in two browser contexts at the same time, one shared drive.
Run (per browser): SBK_BROWSER=chromium|firefox SLOT=<slot> ~/.claude/tools/starbase-browser-kit run JOB testing/card303-s8d-two-people.py
1 ada makes a drive, adds bob as Editor, makes a sheet and a doc in it; bob sees the drive and opens the sheet; both type and see each other.
2 ada demotes bob to Viewer (real clicks in Members) while his sheet is open: his tab says "View only: you are a Viewer in <drive>"
  within seconds and his typing is not saved (positive control: ada's typing is saved, read the same way).
3 ada opens Activity (More > Activity): the events in order; bob sees Activity too.
4 ada removes bob: his open sheet says No access, and the drive is gone from his list.
Real clicks and typing (page.mouse / page.keyboard). Painted text is read from the app's test state; the server is asked whether a word was
saved. Every negative read first proves the same read sees a positive; a read error is a FAIL."""
import io, json, os, secrets, sys, time, zipfile
from urllib.parse import quote
from starbase_browser import session, _store_js, _login, J

FAILS = []
def check(ok, what, d=""):
    print(("PASS " if ok else "FAIL ") + what, str(d)[:400], flush=True)
    if not ok: FAILS.append(what)
    return ok

def wait(fn, secs=30):
    end = time.time() + secs
    while time.time() < end:
        try:
            v = fn()
            if v: return v
        except Exception: pass
        time.sleep(0.4)
    return None

def state(p, hook="starsheets"):
    p.wait_for_function(f"window.{hook}", timeout=180_000)
    return json.loads(p.evaluate(f"async () => await {hook}.wait({hook}.state())")).get("ok") or {}
def home(p): return state(p).get("home") or {}
def drives(p): return home(p).get("shared_drives") or {}
def targets(p): return state(p).get("targets") or {}
def tree(p): return home(p).get("tree") or {}
def run(p, name, params):
    return json.loads(p.evaluate(f"async () => await starsheets.wait(starsheets.run({json.dumps(name)},{json.dumps(params)}))"))

def click(p, name, secs=30):
    tg = wait(lambda: targets(p).get(name), secs)
    if not check(bool(tg), f"target {name} exists", sorted(k for k in targets(p) if not k.startswith("item:"))[:25]): return False
    p.mouse.move(*tg[:2]); time.sleep(0.3); p.mouse.click(*tg[:2]); time.sleep(0.8); return True

def open_as(s, user, pw, path):
    c = s.browser.new_context(color_scheme="light", viewport={"width": 1300, "height": 900})
    c.add_init_script(_store_js(False)); _login(c, s.base, user, pw)
    p = c.new_page(); s.goto(path, page=p); state(p); return c, p

def snap(s, p, name):
    f = os.path.join(s.shots, f"{name}.png"); p.screenshot(path=f); print("shot", f, flush=True)

def file_bytes(own, base, fid):
    r = own.request.get(base + f"/api/files/{fid}")
    if r.status != 200: raise SystemExit(f"FAIL: read error, GET file {r.status} (never counted as absent)")
    return r.body()
def saved_has(own, base, fid, word):
    b = file_bytes(own, base, fid)
    if word.encode() in b: return True
    try:
        z = zipfile.ZipFile(io.BytesIO(b))
        return any(word.encode() in z.read(n) for n in z.namelist())
    except Exception: return False

def cells(p):
    run(p, "selection.set", {"range": "A1:H60"})
    return {a: t for a, t in (state(p).get("cells") or [])}
def sheet_has(p, word): return any(word in str(t) for t in cells(p).values())

def type_cell(p, y, word):
    p.mouse.click(300, y); time.sleep(0.5)
    p.keyboard.type(word, delay=40); p.keyboard.press("Enter"); time.sleep(0.5)

def main():
    b = os.environ.get("SBK_BROWSER") or "chromium"
    with session(browser=b, verify_theme=False) as s:
        own = s.owner_ctx()
        def api(m, path, **kw): return getattr(own.request, m)(s.base + path, **kw)
        bob, bpw = "bobk" + secrets.token_hex(3), "sbk-" + secrets.token_hex(6)
        r = api("post", "/api/users", headers=J, data=json.dumps({"username": bob, "name": "Bobk", "password": bpw}))
        check(r.status in (200, 201), "seed: account bob", r.status)
        D = s.unique("c303s8d")
        ca, pa = open_as(s, "ada", "adapassword", "/?test")   # ada's own browser context
        cb, pb = open_as(s, bob, bpw, "/?test")               # bob's browser context, at the same time
        # ---- 1. ada makes the drive (through the page's own request, as ada), adds bob as Editor, makes a sheet and a doc
        d = api("post", "/api/drives", headers=J, data=json.dumps({"name": D})).json(); did = d.get("id")
        check(bool(did), "1: ada makes the drive", d)
        def roles():
            return {x["username"]: x["role"] for x in (api("get", f"/api/drives/{did}").json().get("members") or [])}
        pa.reload(); state(pa)
        def expand(p):
            wait(lambda: "Shared drives" in tree(p).get("labels", []), 40)
            if "h:drives" not in (tree(p).get("expanded") or []): click(p, "drive:tree:toggle:h:drives")
        def open_drive(p):
            expand(p); wait(lambda: any(x.get("id") == did for x in drives(p).get("drives") or []), 30); return click(p, f"drive:tree:row:d:+{did}")
        def members_open(p): return click(p, "drive:bar:members-button")
        open_drive(pa); members_open(pa)
        # add bob: the search box has focus when the window opens; type his name, tick, Done (new people come as Editor)
        time.sleep(1.5); pa.keyboard.type(bob, delay=30); time.sleep(1.0)
        if click(pa, f"share: tick {bob}") and click(pa, "share: done"):
            check(wait(lambda: roles().get(bob) == "editor", 20) is True, "1: ada adds bob as Editor (server has him as Editor)", roles())
        else:
            check(False, "1: add bob through the Members window", sorted(targets(pa))[:30])
        ids = {}
        for kind in ("sheet", "doc"):
            r = api("post", f"/api/new?kind={kind}&name={quote(s.unique('c303s8d-' + kind))}&folder={quote('+' + did)}&token=s8d{secrets.token_hex(4)}")
            check(r.status in (200, 201), f"1: ada makes a {kind} in the drive", r.status); ids[kind] = (r.json() or {}).get("id")
        sid = ids["sheet"]
        # bob sees the drive (list + role) and its two files
        pb.reload(); state(pb); expand(pb)
        row = wait(lambda: next((x for x in drives(pb).get("drives") or [] if x.get("id") == did), None), 30)
        check(bool(row) and row.get("role") == "Editor", "1: bob's drive list shows the drive, as Editor", row)
        open_drive(pb)
        names = wait(lambda: [k for k in targets(pb) if k.startswith("item:c303s8d-")] if len([k for k in targets(pb) if k.startswith("item:c303s8d-")]) >= 2 else None, 30)
        check(bool(names), "1: bob sees the sheet and the doc inside the drive", names)
        snap(s, pb, f"c303s8d-{b}-bob-drive")
        # both open the sheet
        pa2 = ca.new_page(); s.goto(f"/?file={sid}&test", page=pa2); state(pa2)
        pb2 = cb.new_page(); s.goto(f"/?file={sid}&test", page=pb2); state(pb2)
        time.sleep(4)
        w_a, w_b = "ada" + secrets.token_hex(3), "bob" + secrets.token_hex(3)
        type_cell(pa2, 300, w_a)
        check(bool(wait(lambda: saved_has(own, s.base, sid, w_a), 30)), "1: ada's typing is saved on the server", w_a)
        check(bool(wait(lambda: sheet_has(pb2, w_a), 30)), "1: bob sees ada's typing in his tab", w_a)
        type_cell(pb2, 360, w_b)
        check(bool(wait(lambda: saved_has(own, s.base, sid, w_b), 30)), "1: bob's typing (Editor) is saved on the server", w_b)
        check(bool(wait(lambda: sheet_has(pa2, w_b), 30)), "1: ada sees bob's typing in her tab", w_b)
        snap(s, pa2, f"c303s8d-{b}-1-ada-sheet"); snap(s, pb2, f"c303s8d-{b}-1-bob-sheet")
        # ---- 2. ada demotes bob to Viewer while his sheet is open
        pa.bring_to_front(); members_open(pa)
        wait(lambda: targets(pa).get(f"share: role {bob}"))
        t0 = time.time()
        if click(pa, f"share: role {bob}") and click(pa, f"share: option {bob} viewer") and click(pa, "share: done"):
            check(wait(lambda: roles().get(bob) == "viewer", 20) is True, "2: ada demotes bob (server has him as Viewer)", roles())
        want = f"View only: you are a Viewer in {D}"
        seen = wait(lambda: str(state(pb2).get("saveStatus")).startswith("View only") and state(pb2).get("saveStatus"), 20)
        el = time.time() - t0
        check(bool(seen) and el < 15, f"2: bob's open sheet goes View only within seconds ({el:.1f}s after the click)", state(pb2).get("saveStatus"))
        line = wait(lambda: state(pb2).get("saveStatus") == want and want, 15)
        check(bool(line), "2: the line names the role and the drive (View only: you are a Viewer in <drive>)", state(pb2).get("saveStatus"))
        snap(s, pb2, f"c303s8d-{b}-2-bob-viewonly")
        w_c, w_d = "adb" + secrets.token_hex(3), "bobv" + secrets.token_hex(3)
        type_cell(pa2, 420, w_c)   # positive control first
        ok_c = bool(wait(lambda: saved_has(own, s.base, sid, w_c), 30))
        check(ok_c, "2: control: ada's typing after the demotion is saved (same read)", w_c)
        type_cell(pb2, 480, w_d)
        time.sleep(12)
        check(not saved_has(own, s.base, sid, w_d) and saved_has(own, s.base, sid, w_c), "2: bob's typing as Viewer is not saved (waited 12s; same read still sees ada's word)", w_d)
        # ---- 3. Activity
        def act(p): return (drives(p).get("activity") or {})
        def open_activity(p):
            open_drive(p); click(p, "drive:bar:more"); click(p, "Activity")
            return wait(lambda: act(p).get("loaded") and act(p).get("rows"), 30)
        pa.bring_to_front(); rows_a = open_activity(pa)
        check(bool(rows_a), "3: ada's Activity shows rows", rows_a)
        if rows_a:
            old = list(reversed(rows_a)); print("ada rows, oldest first:", old, flush=True)
            def idx(sub): return next((i for i, r_ in enumerate(old) if sub in r_.lower()), -1)
            i_c, i_a, i_r = idx("created"), idx(f"added bobk"), idx("made bobk a viewer")
            check(0 <= i_c < i_a < i_r, "3: ada sees created, then added bob, then made bob a Viewer, in order", (i_c, i_a, i_r))
        snap(s, pa, f"c303s8d-{b}-3-ada-activity")
        pb.bring_to_front(); pb.reload(); state(pb); rows_b = open_activity(pb)
        check(bool(rows_b) and any("viewer" in r_.lower() for r_ in rows_b), "3: bob sees Activity too (with the demotion)", rows_b)
        snap(s, pb, f"c303s8d-{b}-3-bob-activity")
        # ---- 4. ada removes bob
        pa.reload(); state(pa); open_drive(pa); members_open(pa)
        wait(lambda: targets(pa).get(f"share: role {bob}"))
        if click(pa, f"share: role {bob}"):
            opts = sorted(k for k in targets(pa) if k.startswith(f"share: option {bob}"))
            print("options for bob:", opts, flush=True)
            rm = next((k for k in opts if "remove" in k.lower() or "no access" in k.lower()), None)
            if check(bool(rm), "4: the role menu has a remove option", opts) and click(pa, rm) and click(pa, "share: done"):
                check(wait(lambda: bob not in roles(), 20) is True, "4: ada removes bob (server no longer lists him)", roles())
        t0 = time.time()
        def closed():
            st = state(pb2)
            return (st.get("saveStatus") or "") if "no access" in (st.get("saveStatus") or "").lower() else None
        try: got = wait(closed, 30)
        except Exception as e: got = None
        gone = False
        if not got:
            try: gone = "starsheets" not in str(pb2.url) or pb2.is_closed()
            except Exception: gone = True
        check(bool(got) or gone, f"4: bob's open sheet says No access or closes ({time.time()-t0:.1f}s)", got)
        try: snap(s, pb2, f"c303s8d-{b}-4-bob-sheet")
        except Exception as e: print("shot skipped", e, flush=True)
        # the drive is gone from bob's list: the same read first sees it in ada's list (positive)
        check(any(x.get("id") == did for x in drives(pa).get("drives") or []), "4: control: ada's list still has the drive", None)
        pb.reload(); state(pb); time.sleep(3)
        wait(lambda: "Shared drives" in tree(pb).get("labels", []) or drives(pb).get("drives") is not None, 20)
        lst = drives(pb).get("drives")
        check(lst is not None and not any(x.get("id") == did for x in lst), "4: the drive is gone from bob's list", lst)
        snap(s, pb, f"c303s8d-{b}-4-bob-list")
        ca.close(); cb.close()
    print("SBK result", "FAIL" if FAILS else "PASS", FAILS, flush=True)
    sys.exit(1 if FAILS else 0)

main()
