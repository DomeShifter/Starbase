#!/usr/bin/env python3
"""Card 340 slice 2d (list E: wasm-only save path, real network; data safety): the folder icon and the title
row on an open .rtf act on the .docx its first Save makes, never on the .rtf.

Real input: seed a long .rtf and a folder (API) -> open the .rtf in Docs -> folder icon: click the folder's row, Move here
(nothing moves on the server) -> click the name, type a new one with ".rtf" on the end, Enter -> SMOKE: click into the
page, wheel-scroll, type -> the save makes exactly ONE new file, `<new name>.docx`, in the picked folder; the .rtf keeps
its name, folder and bytes -> a second edit saves into the same .docx -> folder icon again: now the .docx really
moves, the .rtf still doesn't. Values are read from the app's test state and the server's file list.
Run: SLOT=<slot> starbase-browser-kit run <job> testing/card340-s2d-rtf-first-save-input.py chromium
"""
import io, json, re, secrets, sys, time, zipfile
from urllib.parse import quote
from starbase_browser import session

BAD = []
def check(ok, *a):
    print("PASS" if ok else "FAIL", *a, flush=True)
    if not ok: BAD.append(a)
    return ok
def wait(fn, secs=20):
    end = time.time() + secs
    while time.time() < end:
        try:
            v = fn()
            if v: return v
        except Exception: pass
        time.sleep(0.4)
    return None
def st(p):
    p.wait_for_function("window.stardocs", timeout=180_000)
    r = json.loads(p.evaluate("async () => await stardocs.wait(stardocs.state())"))
    if "ok" not in r: print("FACT hook gave no state:", str(r)[:200], flush=True)
    x = r.get("ok") or {}
    return {**x, **(x.get("shell") or {})}  # pageRects lives under "shell"
def rtf(first):
    body = "".join(r"\pard " + f"Line {i} of the old letter.\\par\n" for i in range(1, 80))
    return (r"{\rtf1\ansi\deff0{\fonttbl{\f0 Arial;}}\f0\fs24 \pard " + first + r"\par" + "\n" + body + "}").encode()

def main():
    browser = sys.argv[1] if len(sys.argv) > 1 else "chromium"
    with session(browser=browser, verify_theme=False) as s:
        api = s.base + "/api/files"
        req = s.ctx.request
        stem = s.unique("c340d letter")
        dest_name = s.unique("c340d dest")
        plan = s.unique("c340d plan")
        r = req.post(f"{s.base}/api/folders?name={quote(dest_name)}")
        if r.status not in (200, 201): print("INVALID: folder seed failed", r.status, r.text()[:200]); sys.exit(3)
        dest = r.json()["path"]
        seed = rtf("Dear Ada, this is the old letter.")
        r = req.post(f"{api}?folder=&name={quote(stem)}.rtf&as_is=1", data=seed)
        if r.status not in (200, 201): print("INVALID: seed failed", r.status, r.text()[:200]); sys.exit(3)
        rid, top = r.json()["id"], r.json()["folder"]
        def files():
            g = req.get(api)
            if g.status != 200: raise RuntimeError(f"file list {g.status}")
            return g.json()["files"]
        before = {f["id"] for f in files()}
        if rid not in before: print("INVALID: the seed is not in the list"); sys.exit(3)
        body = lambda fid: req.get(f"{api}/{fid}").body()
        new = lambda: [f for f in files() if f["id"] not in before]
        def original_kept(when):
            f = next((f for f in files() if f["id"] == rid), {})
            check((f.get("name"), f.get("folder")) == (f"{stem}.rtf", top), f"{when}: the .rtf keeps its name and folder", f.get("name"), f.get("folder"))
            check(body(rid) == seed, f"{when}: the .rtf is byte for byte unchanged")
        p = s.page
        s.goto(f"/docs/?file={rid}&test", page=p)
        check(bool(wait(lambda: "old letter" in json.dumps(st(p).get("text", "")), 60)), "the rtf text shows in Docs")
        place = lambda: st(p).get("place") or {}
        tg = lambda: st(p).get("targets") or {}
        def press(key, secs=20):
            at = wait(lambda: tg().get(key), secs)
            if not check(bool(at), f"{key} is on screen"):
                print("FACT targets", [k for k in tg() if "move" in k or "bar:" in k][:20], flush=True)
                s.shot("c340d-missing", page=p); raise SystemExit(1)
            p.mouse.move(at[0], at[1]); time.sleep(0.3); p.mouse.click(at[0], at[1]); time.sleep(0.8)

        # 1) The folder icon before the first save: only picks where that save goes.
        check(bool(wait(lambda: place().get("first_save") and place().get("place"), 40)), "the folder icon knows this is a first save", place())
        press("bar:place")
        check(bool(wait(lambda: place().get("open"), 15)), "the Move picker opens")
        press(f"docs:move:row:{dest_name}")
        press("docs:move:main")
        check(bool(wait(lambda: place().get("picked") and place().get("folder") == dest, 15)), "the picked folder is kept for the first save", place())
        check(new() == [], "picking a folder makes no file", new())
        original_kept("after the pick")

        # 2) The title row before the first save: sets the name; a typed .rtf ending gives no double ending.
        press("header:name_text")
        p.keyboard.type(f"{plan}.rtf", delay=30); p.keyboard.press("Enter")
        check(bool(wait(lambda: f"{plan}.docx" in str(st(p).get("notice")), 10)), "one line says the name the first save makes", repr(st(p).get("notice")))
        check(new() == [], "renaming makes no file", new())
        original_kept("after the rename")

        # 3) SMOKE: click into the page, wheel-scroll, type; each asserted. Then the first save.
        r0 = (st(p).get("pageRects") or [[400, 100, 600, 800]])[0]
        p.mouse.click(r0[0] + r0[2] / 2, r0[1] + 120); time.sleep(0.6)
        y0 = ((st(p).get("pageRects") or [[0, -1]])[0])[1]
        p.mouse.move(r0[0] + r0[2] / 2, r0[1] + 200); p.mouse.wheel(0, 600); time.sleep(1.5)
        y1 = ((st(p).get("pageRects") or [[0, y0]])[0])[1]
        check(y1 < y0 - 50, "wheel scrolls the page", y0, "->", y1)
        p.mouse.click(r0[0] + r0[2] / 2, 250); time.sleep(0.6)
        word = "edit" + secrets.token_hex(3)
        p.keyboard.type(word, delay=40)
        check(bool(wait(lambda: word in json.dumps(st(p).get("text", "")), 10)), "typing reaches the page")
        made = wait(new, 40) or []
        check([(f["name"], f["folder"]) for f in made] == [(f"{plan}.docx", dest)], "the save made exactly one file: the typed name, one ending, the picked folder", [(f["name"], f["folder"]) for f in made])
        check(bool(wait(lambda: f'Saved as "{plan}.docx" in' in str(st(p).get("notice")), 10)), "one line says where it saved", repr(st(p).get("notice")))
        original_kept("after the first save")
        s.shot("c340d-first-save", page=p)
        did = made[0]["id"] if made else ""
        def has(w):
            z = zipfile.ZipFile(io.BytesIO(body(did))); return any(w.encode() in z.read(n) for n in z.namelist())
        check(bool(did) and bool(wait(lambda: has(word), 20)), "the .docx holds the typed word")

        # 4) A later edit stays in that one .docx.
        more = "more" + secrets.token_hex(3)
        p.keyboard.type(" " + more, delay=40)
        check(bool(did) and bool(wait(lambda: has(more), 40)), "a second edit is saved into the same .docx")
        check([f["id"] for f in new()] == [did], "still exactly one new file", [(f["name"], f["folder"]) for f in new()])

        # 5) The folder icon after the save moves the .docx itself (positive control: Move does move), not the .rtf.
        check(bool(wait(lambda: place().get("id") == did and not place().get("first_save") and place().get("place"), 20)), "the folder icon now follows the .docx", place())
        press("bar:place")
        check(bool(wait(lambda: place().get("open") and place().get("saving") is False, 15)), "the Move picker opens again", place())
        # It opens on the list the file's own folder is in (My files, the top, so no Back arrow): Move here goes there.
        press("docs:move:main")
        check(bool(wait(lambda: [f["folder"] for f in new()] == [top], 20)), "the .docx moved", [(f["name"], f["folder"]) for f in new()])
        last = "last" + secrets.token_hex(3)
        p.mouse.click(r0[0] + r0[2] / 2, 250); time.sleep(0.6)
        p.keyboard.type(" " + last, delay=40)
        check(bool(did) and bool(wait(lambda: has(last), 40)), "an edit after the move is saved into the .docx")
        check([(f["id"], f["name"]) for f in new()] == [(did, f"{plan}.docx")], "still one file, one ending", [f["name"] for f in new()])
        original_kept("at the end")

        # 6) Slow answers (the page's own requests held back): Move to bin before the .rtf has been read does nothing
        # to it; a name typed while the first save is on its way is the new file's name.
        cmd = lambda q, cid, params: q.evaluate("async ([c, v]) => await stardocs.wait(stardocs.run(c, v))", [cid, params])
        stem2 = s.unique("c340d slow")
        r = req.post(f"{api}?folder=&name={quote(stem2)}.rtf&as_is=1", data=seed)
        if r.status not in (200, 201): print("INVALID: second seed failed", r.status); sys.exit(3)
        rid2 = r.json()["id"]
        names2 = lambda: sorted(f["name"] for f in files() if stem2 in f["name"] or f["name"].startswith("typed "))
        held = []
        q = s.ctx.new_page()
        q.route(re.compile(rf"/api/files/{rid2}$"), lambda route: held.append(route))
        s.goto(f"/docs/?file={rid2}&test", page=q)
        check(bool(wait(lambda: (q.evaluate("1"), held)[1], 20)), "control: the .rtf's own read is held back", len(held))
        cmd(q, "stardocs.bin", {})
        check(bool(wait(lambda: "isn't open yet" in str(st(q).get("notice")), 10)), "Move to bin before it is read says so", repr(st(q).get("notice")))
        check(f"{stem2}.rtf" in names2(), "Move to bin before it is read leaves the .rtf", names2())
        for route in held: route.continue_()
        q.unroute(re.compile(rf"/api/files/{rid2}$"))
        check(bool(wait(lambda: "old letter" in json.dumps(st(q).get("text", "")), 60)), "then it opens")
        posts = []
        q.route(re.compile(rf"/api/files/{rid2}/docx"), lambda route: posts.append(route))
        x = (st(q).get("pageRects") or [[400, 100, 600, 800]])[0]
        q.mouse.click(x[0] + x[2] / 2, x[1] + 120); time.sleep(0.5); q.keyboard.type("slow", delay=40)
        check(bool(wait(lambda: (q.evaluate("1"), posts)[1], 20)), "control: the first save is on its way", len(posts))  # evaluate: routes only run inside a Playwright call
        typed = "typed " + secrets.token_hex(3)
        cmd(q, "stardocs.rename", {"name": typed}); time.sleep(1)
        for route in posts: route.continue_()
        check(bool(wait(lambda: names2() == sorted([f"{stem2}.rtf", f"{typed}.docx"]), 25)), "a name typed during the first save is the new file's name", names2())
        q.close()

        # 7) Someone who may only view: no folder pick, and no "its first save" line.
        own = s.owner_ctx()
        r = own.request.post(f"{api}?folder=&name={quote(stem2)} view.rtf&as_is=1", data=seed)
        if r.status not in (200, 201): print("INVALID: viewer seed failed", r.status); sys.exit(3)
        vid = r.json()["id"]
        r = own.request.post(f"{api}/{vid}/sharing", headers={"Content-Type": "application/json"}, data=json.dumps({"people": {s.user: "view"}}))
        if r.status != 200: print("INVALID: share failed", r.status, r.text()[:200]); sys.exit(3)
        v = s.ctx.new_page(); s.goto(f"/docs/?file={vid}&test", page=v)
        vp = lambda: st(v).get("place") or {}
        check(bool(wait(lambda: st(v).get("viewOnly") is True and vp().get("place"), 40)), "a viewer's .rtf is open, view only", vp())
        check(vp().get("can_move") is False, "a viewer gets no folder pick", vp())
        cmd(v, "stardocs.rename", {"name": "nope"}); time.sleep(1)
        check("irst save" not in str(st(v).get("notice")), "a viewer reads nothing about a first save", repr(st(v).get("notice")))
    print("RESULT", "FAIL" if BAD else "PASS", f"{len(BAD)} failed", flush=True)
    sys.exit(1 if BAD else 0)
main()
