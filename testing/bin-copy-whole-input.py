#!/usr/bin/env python3
"""Drive, card 598: a file of more than 64 MB is replaced while the disk that holds the Bin is nearly full.
ada has two films of 70 MB, and 100 MB of room in her Bin. In Drive > Version history > Upload new version she replaces
1 the first one: it goes, and the Bin has the earlier film, whole (every byte);
2 the second one: there is no room left. A sentence says so, the film stays as it was, and the Bin lists the first film only;
  the same after a second try.
Run: SSTEST_ENV='--tmpfs /data/ada/.bin:size=100m' SSTEST_MEM=2g SLOT=<slot> TESTN=<n> starsheets-testserver.sh up, then
     TESTN=<n> SBK_SKIP_UP=1 SBK_BROWSER=chromium|firefox starbase-browser-kit run JOB testing/bin-copy-whole-input.py
Exit 1 on any FAIL, 3 when the test itself is broken."""
import hashlib, os, secrets, sys, time
from pathlib import Path

sys.path.insert(0, str(Path.home() / ".claude/tools"))
from starbase_browser import session, _store_js, _login  # noqa: E402
from starbase_ui import context_menu, drive_search, targets  # noqa: E402

NEEDS = {"binds": [], "seed": None, "features": [], "users": ["ada"]}
B = os.environ.get("SBK_BROWSER") or "chromium"
MB = 1024 * 1024
SAID = "There isn't enough space on the server to keep the earlier version in the Bin, so nothing was replaced."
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


def sha(data): return hashlib.sha256(data).hexdigest()[:16]


def main():
    with session(headless=B == "chromium", browser=B, verify_theme=False) as s:
        c = s.browser.new_context(color_scheme="light", viewport={"width": 1280, "height": 800})
        c.add_init_script(_store_js(False)); _login(c, s.base, "ada", "adapassword")
        api = c.request

        def in_bin(): return api.get(s.base + "/api/bin").json()
        def data(fid): return api.get(f"{s.base}/api/files/{fid}", timeout=120000).body()

        def film(tag):
            name, body = s.unique("film" + tag) + ".bin", secrets.token_bytes(70 * MB)
            r = api.post(f"{s.base}/api/files?as_is=1&name={name}", data=body, timeout=180000,
                         headers={"Content-Type": "application/octet-stream"})
            if not r.ok: invalid(f"upload {r.status} {r.text()[:200]}")
            return dict(name=name, id=r.json()["id"], body=body)

        def spot(p, target):
            last = None
            for _ in range(60):
                at = targets(p).get(target)
                if at and at == last: return at[:2]
                last = at; time.sleep(0.25)
            invalid(f"{target} is not there: {sorted(targets(p))[:60]}")

        def replace(f, tag):
            """Version history > Upload new version, by real mouse; the server's answer."""
            p = c.new_page(); s.goto("/?test", page=p); time.sleep(2)
            drive_search(p, f["name"][:-4]); context_menu(p, f["name"], "Version history")
            if not wait(lambda: "history:upload" in targets(p), 20): invalid("Version history did not open")
            picked = Path(f"/tmp/c598-{B}-{secrets.token_hex(4)}.bin"); picked.write_bytes(b"the newer film " + f["name"].encode())
            up = spot(p, "history:upload"); choosers, answers = [], []
            p.on("filechooser", lambda x: choosers.append(x))
            p.on("response", lambda r: answers.append(r) if r.request.method == "PUT" and f["id"] in r.url else None)
            for _ in range(3):
                if not choosers: p.mouse.move(up[0] - 3, up[1]); time.sleep(0.5); p.mouse.click(*up); p.wait_for_timeout(4000)
            if not choosers: invalid("Upload new version opened no file chooser")
            choosers[-1].set_files(str(picked))
            for _ in range(300):
                if answers: break
                p.wait_for_timeout(200)
            if not answers: invalid("no answer to the new version")
            p.wait_for_timeout(700); p.screenshot(path=os.path.join(s.shots, f"{B}-{tag}.png")); new = picked.read_bytes(); picked.unlink()
            a = answers[0]; return p, a.status, (a.text() if a.status >= 400 else ""), new

        if in_bin(): invalid("ada's Bin is not empty")
        one, two = film("one"), film("two")
        p, code, _, new = replace(one, "1-room"); p.close()
        check("with room: the first film is replaced", code == 200 and data(one["id"]) == new, code)
        rows = in_bin(); check("with room: the Bin lists the earlier film", [r["name"] for r in rows] == [one["name"]], rows)
        for again in ("2-full", "3-full-again"):
            p, code, text, _ = replace(two, again)
            check(f"{again}: refused, in words", code == 507 and SAID in text, (code, text))
            check(f"{again}: the second film is what it was", sha(data(two["id"])) == sha(two["body"]), "")
            check(f"{again}: the Bin lists the first film only", [r["name"] for r in in_bin()] == [one["name"]], [r["name"] for r in in_bin()])
            if again == "2-full": p.close()
        p.close(); p = c.new_page(); s.goto("/?test", page=p); time.sleep(3)
        nav = [t for t in targets(p) if t.lower().endswith("bin")]
        print("ways to the Bin:", nav, flush=True)
        if not nav: invalid(f"no way to the Bin: {sorted(targets(p))[:80]}")
        p.mouse.click(*spot(p, nav[0]))
        back = "bin:restore:" + one["name"]
        check("the Bin's page lists the first film, not the second",
              bool(wait(lambda: back in targets(p), 20)) and not any(two["name"][:-4] in t for t in targets(p)), [t for t in targets(p) if "bin:" in t])
        p.screenshot(path=os.path.join(s.shots, f"{B}-4-bin.png"))
        before = {f["id"] for f in api.get(s.base + "/api/files").json()["files"]}
        p.mouse.click(*spot(p, back))
        # The Bin is on a disk of its own here: an empty file holds the name until the copy is there.
        got = wait(lambda: [f for f in api.get(s.base + "/api/files").json()["files"] if f["id"] not in before and f.get("size")], 60)
        check("Put back gives the whole earlier film", bool(got) and sha(data(got[0]["id"])) == sha(one["body"]), got and got[0].get("size"))
    print(f"DONE {B}: failed {FAILS}", flush=True)
    sys.exit(1 if FAILS else 0)


if __name__ == "__main__":
    main()
