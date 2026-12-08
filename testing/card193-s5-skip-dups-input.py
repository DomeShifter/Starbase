#!/usr/bin/env python3
"""Real-input check of card 193 step 5 (skip my own duplicates), Chromium then Firefox:
  starbase-browser-kit run b193s5 testing/card193-s5-skip-dups-input.py [firefox]
A fresh account holds 2 pictures (own folder, Photos on). Photos > Upload picks 4 files through the real file chooser:
2 are byte-identical copies of the ones held (other names), 2 are new. Expect: the card names the 2 and offers
"Skip them" / "Upload anyway"; nothing of the 2 is sent before the click; "Skip them" -> they are listed as skipped and
only the 2 new files are saved (the library holds exactly 4 pictures afterwards). NEEDS: file chooser (list E)."""
import json, os, secrets, struct, sys, time, zlib
sys.path.insert(0, os.path.expanduser("~/.claude/tools"))
sys.path.insert(0, os.path.expanduser("~/.claude/tools/lib"))
from starbase_ui import Session
from starbase_browser import CheckError

FAILS = []


def check(ok, what):
    print(("PASS " if ok else "FAIL ") + what, flush=True)
    if not ok:
        FAILS.append(what)
    return ok


def png(path, seed):
    w = h = 64
    raw = b"".join(b"\x00" + b"".join(bytes(((x * 3 + seed * 11) % 256, (y * 4 + seed * 7) % 256, (x + y + seed * 5) % 256)) for x in range(w)) for y in range(h))
    def ch(t, d): return struct.pack(">I", len(d)) + t + d + struct.pack(">I", zlib.crc32(t + d))
    open(path, "wb").write(b"\x89PNG\r\n\x1a\n" + ch(b"IHDR", struct.pack(">IIBBBBB", w, h, 8, 2, 0, 0, 0)) + ch(b"IDAT", zlib.compress(raw)) + ch(b"IEND", b""))


def cnt(j):
    if isinstance(j, list):
        return len(j)
    if isinstance(j, dict):
        for v in j.values():
            if isinstance(v, list) and v:
                return len(v)
    return -1


def tg(s):
    try:
        return s.snapshot("targets") or {}
    except Exception:
        return {}


def run(b, base):
    with Session(b, base=base, outdir=os.environ.get("SBK_SHOTS", "shots"), theme="dark") as s:
        user, pw = "c193" + secrets.token_hex(3), "pw-" + secrets.token_hex(6)
        s.sign_in("ada")
        r = s.ctx.request.post(s.base + "/api/users", data=json.dumps({"username": user, "name": "C193", "password": pw}), headers={"content-type": "application/json"})
        assert r.status in (200, 201), f"create user {r.status}"
        s.sign_in(user, pw)
        d = os.environ.get("SBK_SHOTS", "shots"); os.makedirs(d, exist_ok=True)
        tag = f"c193{b[:2]}{int(time.time()) % 100000}"
        have = [f"{d}/{tag}-have{i}.png" for i in range(2)]
        copies = [f"{d}/{tag}-copy{i}.png" for i in range(2)]
        new = [f"{d}/{tag}-new{i}.png" for i in range(2)]
        for i, p in enumerate(have): png(p, i + 1)
        for i, p in enumerate(copies): png(p, i + 1)          # same bytes as have0/have1, other names
        for i, p in enumerate(new): png(p, i + 40)
        post = lambda path, body=b"": s.ctx.request.post(s.base + path, data=body, headers={"content-type": "application/octet-stream"})
        fr = post("/api/folders?name=" + tag); assert fr.status in (200, 201), f"folder {fr.status}"
        folder = (fr.json() or {}).get("path") or tag
        for p in have:
            r = post("/api/files?folder=%s&name=%s&as_is=1" % (folder, os.path.basename(p)), open(p, "rb").read()); assert r.status in (200, 201), f"upload {r.status}"
        assert post("/api/photos/enable?folder=" + folder).status in (200, 201, 204)
        s.open("drive", tab="photos")
        if not s.wait_for(lambda: "photos:tile:1" in tg(s), secs=90):
            raise CheckError("the 2 held pictures never showed as tiles (not indexed)")
        time.sleep(5)  # the index has their fingerprints
        with s.pg.expect_file_chooser(timeout=20000) as fc:
            s.click("photos:menu:upload"); time.sleep(0.8)
            s.click("photos:upload:files")
        fc.value.set_files(copies + new)
        ok = s.wait_text("Skip them", secs=40) and "Upload anyway" in tg(s)
        s.shot(f"c193-{b}-card")
        check(ok, f"{b}: the card offers Skip them and Upload anyway (text itself read from the shot)")
        s.wait_for(lambda: cnt(s.ctx.request.get(s.base + "/api/photos?all=1&sort=taken").json()) >= 4, secs=40)
        before = s.ctx.request.get(s.base + "/api/photos?all=1&sort=taken").json()
        n_before = cnt(before)
        check(n_before == 4 and "copy0" not in json.dumps(before) and "copy1" not in json.dumps(before), f"{b}: before the click only the 2 new files were saved, no copy (library {n_before}, wanted 2 held + 2 new)")
        s.click_text("Skip them"); time.sleep(1)
        check(s.wait_for(lambda: "Skip them" not in tg(s), secs=20), f"{b}: the card closed after Skip them (listing + '2 already here' read from the shot)")
        s.shot(f"c193-{b}-skipped")
        time.sleep(8)
        after = s.ctx.request.get(s.base + "/api/photos?all=1&sort=taken").json()
        n_after = cnt(after)
        check(n_after == 4, f"{b}: exactly the 2 new files were added (library has {n_after}, wanted 4)")
        fl = s.ctx.request.get(s.base + "/api/photos?all=1&sort=taken").text()
        print("files:", fl[:300], flush=True)
        check("copy0" not in fl and "copy1" not in fl and "new0" in fl and "new1" in fl, f"{b}: the copies are not in the folder, the new ones are")


if __name__ == "__main__":
    br = "firefox" if "firefox" in sys.argv[1:] else "chromium"
    base = os.environ.get("SBK_BASE")
    run(br, base)
    sys.exit(1 if FAILS else 0)
