#!/usr/bin/env python3
"""Card 303 (list E: wasm-only role watch, real network): an open Docs or Slides file follows a role change.

bob (drive Editor) has the file open. Positive controls: bob's Editor typing is saved, and ada's typing
after the change is saved. Then, per app:
  demote: bob made a Viewer, no typing -> within 12 s View only, reason "You are a Viewer in <drive>".
  type:   bob made a Viewer and types at once -> View only, the not-saved line, his word still on screen.
  remove: bob taken out of the drive -> within 12 s View only and "You can't open this ... any more".
Values are read from the app's test state (what the header and title row paint).
Run: SLOT=<slot> starbase-browser-kit run <job> testing/card303-docs-slides-role.py chromium|firefox
"""
import io, json, os, secrets, sys, time, zipfile
from urllib.parse import quote
from starbase_browser import session, _store_js, _login, J

def wait(fn, secs=20):
    end = time.time() + secs
    while time.time() < end:
        try:
            v = fn()
            if v: return v
        except Exception: pass
        time.sleep(0.4)
    return None
def st(p, hook):
    p.wait_for_function(f"window.{hook}", timeout=180_000)
    r = json.loads(p.evaluate(f"async () => await {hook}.wait({hook}.state())"))
    if "ok" not in r: print("FACT hook gave no state (app frozen?):", str(r)[:200], flush=True)
    return r.get("ok") or {}
BAD = []
def check(ok, *a):
    print("PASS" if ok else "FAIL", *a, flush=True)
    if not ok: BAD.append(a)
def say(*a): print("FACT", *a, flush=True)

def main():
    browser = sys.argv[1] if len(sys.argv) > 1 else "chromium"
    print("SBK browser:", browser, flush=True)
    with session(browser=browser, verify_theme=False) as s:
        own = s.owner_ctx()
        api = lambda m, path, **kw: getattr(own.request, m)(s.base + path, **kw)
        bob, bpw = "bobk" + secrets.token_hex(3), "sbk-" + secrets.token_hex(6)
        api("post", "/api/users", headers=J, data=json.dumps({"username": bob, "name": "Bobk", "password": bpw}))
        did = api("post", "/api/drives", headers=J, data=json.dumps({"name": s.unique("b303 " + browser[:2])})).json()["id"]
        def setroles(bobrole):
            d = api("get", f"/api/drives/{did}").json()
            ms = [[m["username"], m["role"]] for m in d["members"] if m["username"] != bob]
            if bobrole: ms.append([bob, bobrole])
            r = api("put", f"/api/drives/{did}/members", headers=J, data=json.dumps({"members": ms, "version": d["version"]}))
            say("members ->", bobrole, r.status, r.text()[:80] if r.status!=200 else "")
        def mk(kind):
            r = api("post", f"/api/new?kind={kind}&name={quote(s.unique('b303-'+kind))}&folder={quote('+'+did)}&token=t{secrets.token_hex(4)}")
            say("new", kind, r.status, r.text()[:80]); return (r.json() or {}).get("id")
        def has(fid, w):
            r = api("get", f"/api/files/{fid}")
            if r.status != 200: raise SystemExit(f"read error {r.status}")
            b = r.body()
            if w.encode() in b: return True
            try:
                z = zipfile.ZipFile(io.BytesIO(b)); return any(w.encode() in z.read(n) for n in z.namelist())
            except Exception: return False
        def ctx_for(u, pw):
            c = s.browser.new_context(color_scheme="light", viewport={"width": 1300, "height": 900})
            c.add_init_script(_store_js(False)); _login(c, s.base, u, pw); return c
        ca = ctx_for("ada", "adapassword"); cb = ctx_for(bob, bpw)
        NOT_SAVED = "Your latest changes were not saved"
        for kind, app, hook in (("doc", "docs", "stardocs"), ("slides", "slides", "starslides")):
            for scenario in ("demote", "type", "remove"):
                setroles("editor")
                fid = mk(kind)
                if not fid: check(False, kind, "cannot create"); continue
                url = f"/{app}/?file={fid}&test"
                pa = ca.new_page(); s.goto(url, page=pa); st(pa, hook)
                pb = cb.new_page(); s.goto(url, page=pb); st(pb, hook); time.sleep(4)
                def typeword(p, w):
                    sv = st(p, hook)
                    if kind == "doc":
                        r = (sv.get("pageRects") or [[400, 100, 600, 800]])[0]
                        p.mouse.click(r[0] + r[2] / 2, r[1] + 150)
                    else:
                        r_ = json.loads(p.evaluate("async () => await starslides.wait(starslides.run('insert.textBox',{rect:[100,60,500,60]}))")).get("ok") or {}
                        p.evaluate(f"async () => await starslides.wait(starslides.run('text.edit',{{id:{json.dumps(r_.get('id'))}}}))")
                    time.sleep(0.8); p.keyboard.type(w, delay=40); time.sleep(0.5)
                def sh(p):
                    return st(p, hook).get("shell") or {}
                tag = f"{browser} {kind} {scenario}:"
                w1 = "ed" + secrets.token_hex(3)
                typeword(pb, w1)
                check(bool(wait(lambda: has(fid, w1), 30)), tag, "control: Editor typing saved")
                v0 = sh(pb)
                # The hook must answer with the server link's state (saved is a string then); viewOnly
                # false = editable. A missing answer or no link fails here, so later checks aren't blind.
                check(isinstance(v0.get("saved"), str) and v0.get("viewOnly") is False, tag,
                      "control: editable before the change (viewOnly, saved):", v0.get("viewOnly"), repr(v0.get("saved")))
                setroles(None if scenario == "remove" else "viewer")
                t0 = time.time()
                w3 = "bv" + secrets.token_hex(3)
                if scenario == "type":
                    typeword(pb, w3)
                got = wait(lambda: sh(pb).get("viewOnly") is True, 14)
                took = round(time.time() - t0, 1)
                check(bool(got), tag, f"View only within 14 s (took {took} s)")
                time.sleep(2)
                v = sh(pb)
                s.shot(f"c303-{browser}-{kind}-{scenario}", page=pb)
                if scenario == "demote":
                    check("Viewer in" in str(v.get("viewReason")), tag, "reason names the drive:", v.get("viewReason"))
                    check(NOT_SAVED not in str(v.get("notice")), tag, "no not-saved line without typing:", v.get("notice"))
                if scenario == "type":
                    check(NOT_SAVED in str(v.get("notice")), tag, "not-saved line:", v.get("notice"))
                    check(w3 in json.dumps(st(pb, hook)), tag, "typed word still on screen")
                    check(not has(fid, w3), tag, "typed word not on the server (refused)")
                if scenario == "remove":
                    check("any more" in str(v.get("saved")), tag, "no-access line:", v.get("saved"))
                w2 = "ad" + secrets.token_hex(3); pa.reload(); time.sleep(5); typeword(pa, w2)
                check(bool(wait(lambda: has(fid, w2), 30)), tag, "control: ada typing saved after the change")
                pa.close(); pb.close()
    print("RESULT", "FAIL" if BAD else "PASS", f"{len(BAD)} failed", flush=True)
    sys.exit(1 if BAD else 0)
main()
