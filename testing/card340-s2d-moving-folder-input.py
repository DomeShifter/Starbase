#!/usr/bin/env python3
"""Card 340 slice 2d (list E: wasm-only save path, real network, a race; data safety): a save refused because a folder is
being moved is an ordinary failed save: the text is kept, the server's reason shows, nothing becomes a conflicted copy.

Needs a server with another disk at ada/starbase-mounts/Library (SSTEST_BINDS) and, before the run, a folder of ada's
with very many small files in it (the move to the other disk must last over 20 s): its name is the 2nd argument.
Real input, three pages, all before one real move of that folder:
  A  ada's .rtf (elsewhere), the moving folder picked for its first save, then typed in
  B  a commenter's .rtf inside the folder, with a new comment
  C  ada's own .docx inside the folder, typed in
While it moves: each says "is being moved", none makes a file, none reopens. After: B and C are saved by themselves;
A's folder is gone, so it says so, still warns on leaving, and another folder can be picked, where it then lands.
Run: SBK_SKIP_UP=1 TESTN=<n> starbase-browser-kit run <job> testing/card340-s2d-moving-folder-input.py chromium <folder>
"""
import io, json, secrets, sys, time, zipfile
from urllib.parse import quote
from starbase_browser import session, _login

NEEDS = {"binds": ["ada/starbase-mounts/Library"], "seed": None, "features": [], "users": ["ada"]}
J = {"Content-Type": "application/json"}
BAD = []
def check(ok, *a):
    print("PASS" if ok else "FAIL", *a, flush=True)
    if not ok: BAD.append(a)
    return ok
def invalid(*a):
    print("INVALID:", *a, flush=True); sys.exit(3)
def wait(fn, secs=20):
    end = time.time() + secs
    while time.time() < end:
        try:
            v = fn()
            if v: return v
        except Exception: pass
        time.sleep(0.3)
    return None
def st(p):
    p.wait_for_function("window.stardocs", timeout=180_000)
    x = json.loads(p.evaluate("async () => await stardocs.wait(stardocs.state())")).get("ok") or {}
    return {**x, **(x.get("shell") or {})}
def rtf(first):
    return (r"{\rtf1\ansi\deff0{\fonttbl{\f0 Arial;}}\f0\fs24 \pard " + first + r"\par Second line.\par}").encode()

def main():
    browser = sys.argv[1]
    F = sys.argv[2]
    with session(browser=browser, verify_theme=False) as s:
        own = s.owner_ctx(); req = own.request; api = s.base + "/api"
        def files(r=req):
            g = r.get(f"{api}/files")
            if g.status != 200: raise RuntimeError(f"file list {g.status}")
            return [f for f in g.json()["files"] if "/Filler" not in f["folder"]]
        def seed(folder, name, data):
            r = req.post(f"{api}/files?folder={quote(folder)}&name={quote(name)}&as_is=1", data=data)
            if r.status not in (200, 201): invalid("seed", name, r.status, r.text()[:200])
            return r.json()["id"]
        tag = secrets.token_hex(3)
        lib = "ada/starbase-mounts/Library"
        r = req.post(f"{api}/server-folders", headers=J, data=json.dumps({"path": lib, "access": "change", "to": "ada"}))
        print("FACT server folder", r.status, r.text()[:120], flush=True)
        other = f"Other {tag}"
        r = req.post(f"{api}/folders?name={quote(other)}&path=ada")
        if r.status not in (200, 201): invalid("folder", r.status, r.text()[:200])
        a_id = seed("ada", f"Aletter {tag}.rtf", rtf("Dear Ada, the old letter."))
        b_id = seed(f"ada/{F}", f"Bletter {tag}.rtf", rtf("Dear Bob, please comment."))
        r = req.post(f"{api}/new?kind=doc&name={quote('Cplan ' + tag)}&folder={quote('ada/' + F)}&token=t{tag}")
        c_id = (r.json() or {}).get("id") if r.status in (200, 201) else invalid("new doc", r.status, r.text()[:200])
        bob, pw = "bob" + tag, "sbk-" + secrets.token_hex(6)
        req.post(f"{api}/users", headers=J, data=json.dumps({"username": bob, "name": "Bob", "password": pw}))
        r = req.post(f"{api}/files/{b_id}/sharing", headers=J, data=json.dumps({"people": {bob: "comment"}}))
        if r.status != 200: invalid("share", r.status, r.text()[:200])
        cb = s.browser.new_context(viewport={"width": 1300, "height": 900}); _login(cb, s.base, bob, pw)
        own.new_page().close()
        pages = {}
        for k, ctx, fid, word in (("A", own, a_id, "old letter"), ("B", cb, b_id, "please comment"), ("C", own, c_id, None)):
            p = ctx.new_page(); p.set_viewport_size({"width": 1300, "height": 900})
            s.goto(f"/docs/?file={fid}&test", page=p); pages[k] = p
            if word: check(bool(wait(lambda: word in json.dumps(st(p).get("text", "")), 60)), k, "is open")
            wait(lambda: st(p).get("pageRects"), 30)
        A, B, C = pages["A"], pages["B"], pages["C"]
        place = lambda p: st(p).get("place") or {}
        def press(p, key, secs=20):
            p.bring_to_front()
            at = wait(lambda: (st(p).get("targets") or {}).get(key), secs)
            if not check(bool(at), f"{key} is on screen"):
                print("FACT targets", [k for k in (st(p).get("targets") or {}) if "move" in k][:20], flush=True)
                s.shot("c340m-missing", page=p); raise SystemExit(1)
            p.mouse.move(at[0], at[1]); time.sleep(0.3); p.mouse.click(at[0], at[1]); time.sleep(0.6)
        def pick(p, name):
            press(p, "bar:place")
            check(bool(wait(lambda: place(p).get("open"), 30)), "the Move picker opens")
            press(p, f"docs:move:row:{name}"); press(p, "docs:move:main")
        def typeword(p, w):
            p.bring_to_front()
            x = (st(p).get("pageRects") or [[400, 100, 600, 800]])[0]
            p.mouse.click(x[0] + x[2] / 2, x[1] + 120); time.sleep(0.4); p.keyboard.type(w, delay=20)
        def has(r, fid, w):
            g = r.get(f"{api}/files/{fid}")
            if g.status != 200: return False
            z = zipfile.ZipFile(io.BytesIO(g.body())); return any(w.encode() in z.read(n) for n in z.namelist())
        saved, notice = (lambda p: str(st(p).get("saved"))), (lambda p: str(st(p).get("notice")))

        check(bool(wait(lambda: place(A).get("first_save") and place(A).get("place"), 40)), "A: the folder icon knows this is a first save")
        pick(A, F)
        check(bool(wait(lambda: place(A).get("folder") == f"ada/{F}", 15)), "A: the folder is picked", place(A).get("folder"))
        ids0, bob0 = {f["id"] for f in files()}, {f["id"] for f in files(cb.request)}

        wa, wb, wc = ("w" + k + secrets.token_hex(3) for k in "abc")
        # C is typed in just before the move starts (its save comes 2 s later): once a move runs, its page turns read-only.
        typeword(C, wc)
        r = req.post(f"{api}/folders/move?path={quote('ada/' + F)}&to={quote(lib)}")
        v = r.json() if r.status == 200 else {}
        if not v.get("moving"): invalid("the move is not a job", r.status, r.text()[:200])
        job, t0 = v["job"], time.time()
        def state(): return req.get(f"{api}/transfers/{job}").json().get("state")
        running = lambda: state() in ("waiting", "counting", "copying", "finishing")
        typeword(A, wa)
        B.bring_to_front()
        r = json.loads(B.evaluate("async (w) => await stardocs.wait(stardocs.run('review.newComment', {text: w}))", wb))
        print("FACT comment", json.dumps(r)[:160], flush=True)
        for k, p in pages.items():
            p.bring_to_front()
            check(bool(wait(lambda: "being moved" in saved(p), 12)), k, "says the folder is being moved", repr(saved(p)))
            check("reopened" not in notice(p) and "opened again" not in notice(p) and "Someone" not in notice(p), k, "no false 'someone changed it'", repr(notice(p)))
            s.shot(f"c340m-moving-{k}", page=p)
        now = files()
        mid = running()
        if not mid: invalid(f"the move ended after {time.time() - t0:.0f} s, before the checks: use a bigger folder")
        print(f"FACT still moving at {time.time() - t0:.0f} s", flush=True)
        check(len(ids0) >= 3 and {f["id"] for f in now} == ids0, "no file was made while it moved", len(ids0), [f["name"] for f in now if f["id"] not in ids0])
        check(len(st(B).get("balloons") or []) == 1, "B: the comment is still on screen", st(B).get("balloons"))
        check(wa in json.dumps(st(A).get("text", "")), "A: the typed word is still on screen")

        if not wait(lambda: not running(), 600): invalid("the move never ended", state())
        print(f"FACT move ended {state()} at {time.time() - t0:.0f} s", flush=True)
        at = req.get(f"{api}/files/{c_id}").headers.get("x-folder", "")
        check(at.strip('"') == f"{lib}/{F}", "control: the folder really moved", at)
        C.bring_to_front()
        check(bool(wait(lambda: has(req, c_id, wc), 60)), "C: the typed word is saved by itself, in the same .docx")
        B.bring_to_front()
        def bobs(): return [f for f in files(cb.request) if f["id"] not in bob0]
        made = wait(bobs, 60) or []
        check([f["name"] for f in made] == [f"Bletter {tag}.docx"], "B: one new .docx, in the commenter's own files", [(f["name"], f["folder"]) for f in made], repr(saved(B)))
        check(bool(made) and has(cb.request, made[0]["id"], wb), "B: the comment is in it")
        A.bring_to_front()
        check(bool(wait(lambda: "Another folder can be picked" in saved(A), 45)), "A: says its folder is gone and another can be picked", repr(saved(A)))
        warned = []
        A.on("dialog", lambda d: (warned.append(d.type), d.dismiss()))
        try: A.reload(timeout=5000)
        except Exception as e: print("FACT reload:", str(e).splitlines()[0][:100], flush=True)
        check("beforeunload" in warned, "A: leaving still warns", warned)
        s.shot("c340m-refused-A", page=A)
        pick(A, other)
        new = wait(lambda: [f for f in files() if f["id"] not in ids0 and f["folder"].startswith("ada")], 20) or []
        check([(f["name"], f["folder"]) for f in new] == [(f"Aletter {tag}.docx", f"ada/{other}")], "A: one file, in the second pick, at once", [(f["name"], f["folder"]) for f in new])
        check(bool(new) and has(req, new[0]["id"], wa), "A: it holds the typed word")
        check(not [f["name"] for f in files() + bobs() if "conflicted" in f["name"] and tag in f["name"]], "no conflicted copy anywhere")
        s.shot("c340m-end-A", page=A)
    print("RESULT", "FAIL" if BAD else "PASS", f"{len(BAD)} failed", flush=True)
    sys.exit(1 if BAD else 0)
main()
