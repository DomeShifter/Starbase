#!/usr/bin/env python3
"""Card 340 slice 2c (list E: wasm-only save path, real network): an .rtf opens in Docs, Save writes
Name.docx beside it and never touches the original.

Real input: seed a long .rtf (POST api/files?as_is=1, as Drive's upload does) -> open it in Docs ->
SMOKE: click into the page, wheel-scroll (the page moves), type a word -> the save makes `<stem>.docx` in the
same folder, the .rtf bytes are unchanged, the title row says where it saved; a second edit saves to the
.docx (still one .docx, the .rtf still unchanged). Values are read from the app's test state.
Run: SLOT=<slot> starbase-browser-kit run <job> testing/card340-s2c-rtf-docs-input.py chromium
"""
import io, json, secrets, sys, time, zipfile
from starbase_browser import session

BAD = []
def check(ok, *a):
    print("PASS" if ok else "FAIL", *a, flush=True)
    if not ok: BAD.append(a)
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
    return {**x, **(x.get("shell") or {})}  # pageRects lives under "shell" (testhook.rs:235)
def rtf(first):
    body = "".join(r"\pard " + f"Line {i} of the old letter.\\par\n" for i in range(1, 80))
    return (r"{\rtf1\ansi\deff0{\fonttbl{\f0 Arial;}}\f0\fs24 \pard " + first + r"\par" + "\n" + body + "}").encode()

def main():
    browser = sys.argv[1] if len(sys.argv) > 1 else "chromium"
    with session(browser=browser, verify_theme=False) as s:
        api = s.base + "/api/files"
        req = s.ctx.request
        stem = s.unique("c340 old letter")
        seed = rtf("Dear Ada, this is the old letter.")
        r = req.post(f"{api}?folder=&name={stem}.rtf&as_is=1", data=seed)
        print("FACT seed", r.status, r.text()[:120], flush=True)
        if r.status not in (200, 201): print("INVALID: seed failed"); sys.exit(3)
        rid = r.json()["id"]
        files = lambda: req.get(api).json()["files"]
        body = lambda fid: req.get(f"{api}/{fid}").body()
        p = s.page
        s.goto(f"/docs/?file={rid}&test", page=p)
        check(bool(wait(lambda: "old letter" in json.dumps(st(p).get("text", "")), 60)), "the rtf text shows in Docs")
        # SMOKE: click into the page, wheel-scroll, type; each asserted.
        sv = st(p)
        r0 = (sv.get("pageRects") or [[400, 100, 600, 800]])[0]
        p.mouse.click(r0[0] + r0[2] / 2, r0[1] + 120); time.sleep(0.6)
        y0 = ((st(p).get("pageRects") or [[0, -1]])[0])[1]
        p.mouse.move(r0[0] + r0[2] / 2, r0[1] + 200); p.mouse.wheel(0, 600); time.sleep(1.5)
        y1 = ((st(p).get("pageRects") or [[0, y0]])[0])[1]
        check(y1 < y0 - 50, "wheel scrolls the page", y0, "->", y1)
        p.mouse.click(r0[0] + r0[2] / 2, 250); time.sleep(0.6)
        word = "edit" + secrets.token_hex(3)
        p.keyboard.type(word, delay=40)
        check(bool(wait(lambda: word in json.dumps(st(p).get("text", "")), 10)), "typing reaches the page")
        copy = f"{stem}.docx"
        check(bool(wait(lambda: any(f["name"] == copy for f in files()), 40)), "Save made Name.docx beside the original", [f["name"] for f in files() if stem in f["name"]])
        check(body(rid) == seed, "the .rtf is byte for byte unchanged")
        note = f'Saved as "{copy}" beside "{stem}.rtf", which is unchanged.'
        shell = lambda: st(p).get("shell") or {}
        check(bool(wait(lambda: note in str(shell().get("notice")), 10)), "one line says where it saved", repr(shell().get("notice")))
        s.shot("c340-rtf", page=p)
        did = next((f["id"] for f in files() if f["name"] == copy), "")
        def has(w):
            b = body(did)
            if w.encode() in b: return True
            z = zipfile.ZipFile(io.BytesIO(b)); return any(w.encode() in z.read(n) for n in z.namelist())
        check(bool(did) and bool(wait(lambda: has(word), 20)), "the copy holds the typed word")
        p.keyboard.type(" more" + secrets.token_hex(2), delay=40); time.sleep(6)
        names = sorted(f["name"] for f in files() if f["name"].startswith(stem))
        check(names == sorted([copy, f"{stem}.rtf"]), "a later save stays in the one .docx", names)
        check(body(rid) == seed, "the .rtf is still unchanged")
    print("RESULT", "FAIL" if BAD else "PASS", f"{len(BAD)} failed", flush=True)
    sys.exit(1 if BAD else 0)
main()
