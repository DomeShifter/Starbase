#!/usr/bin/env python3
"""Card 535 browser check, second part. Real clicks and keys in Drive and Photos (SBK_BROWSER=chromium|firefox).

  A  A shared folder is removed on the disk, outside Starbase, and ada makes a new one of that name with New folder,
     or gives a new folder that name (F2). Bob, who had the old folder, must not see the new one,
     nor what is put in it. Whether he does is asked of the SERVER as bob, and read from his page.
     Control: a shared folder nobody removed, and one that was away for a moment, are still bob's.
  B  Ctrl+V in a Photos folder, then another folder is opened before the clipboard answers (made slow here):
     what is pasted lands where the keys were pressed. A picture on the computer's clipboard, and Starbase's own copy.
Exit 1 on any FAIL, 3 (INVALID) when the scene itself could not be made."""
import io, json, os, secrets, shutil, subprocess, sys, time
from pathlib import Path
from urllib.parse import quote, urlsplit
import starbase_ui as U
from starbase_browser import session, _store_js, _login, J

NEEDS = {"binds": [], "seed": None, "features": [], "users": ["ada"]}
B = os.environ.get("SBK_BROWSER") or "chromium"
FAILS = []


def check(ok, what, d=""):
    print(("PASS " if ok else "FAIL ") + f"[{B}] {what}", str(d)[:300], flush=True)
    if not ok:
        FAILS.append(what)


def must(ok, what, d=""):
    if not ok:
        print("INVALID: " + what, str(d)[:400], flush=True)
        sys.exit(3)


def wait(fn, secs=30):
    end = time.time() + secs
    while time.time() < end:
        v = fn()
        if v:
            return v
        time.sleep(0.3)
    return None


def picture(i):
    from PIL import Image
    b = io.BytesIO()
    Image.effect_noise((90, 60), 60).resize((600, 400)).convert("RGB").rotate(i * 3).save(b, "PNG")
    return b.getvalue()


with session(browser=B, verify_theme=False, fresh_user=True) as s:
    p, base, me = s.page, s.base, s.user
    disk = Path(f"/srv/build/testdata/sstest{int(base.rsplit(':', 1)[1]) - 3100}/data")

    def ask(ctx, method, path, want=(200, 201), **kw):
        r = getattr(ctx.request, method)(base + path, **kw)
        must(r.status in want, f"{method} {path}", f"{r.status} {r.text()[:200]}")
        return r

    def api(method, path, **kw): return ask(p.context, method, path, **kw).json()
    def folder(parent, name): return api("post", f"/api/folders?path={quote(parent)}&name={quote(name)}")["path"]
    def put(where, name, data=b"a,b\n1,2\n"): return api("post", f"/api/files?folder={quote(where)}&name={quote(name)}&as_is=1", data=data, headers={"content-type": "application/octet-stream"})

    bob, bpw = "bobn" + secrets.token_hex(3), "sbk-" + secrets.token_hex(6)
    ask(s.owner_ctx(), "post", "/api/users", headers=J, data=json.dumps({"username": bob, "name": "Bobn", "password": bpw}))
    c = s.browser.new_context(color_scheme="light", viewport={"width": 1300, "height": 900})
    c.add_init_script(_store_js(False))
    _login(c, base, bob, bpw)

    def bobs():
        """What bob is given, folders and files, by the server: "Name", "Name/file" (he gets each shared folder under a
        mark of its own, "~mark/Name", never ada's path)."""
        v = ask(c, "get", "/api/files").json()
        rows = [f if isinstance(f, str) else f["path"] for f in v["folders"]] + [f"{f['folder']}/{f['name']}" for f in v["files"]]
        return sorted(x.split("/", 1)[1] for x in rows if x.startswith("~") and "/" in x)

    kept, hold = [], [False]

    def lists(route):
        if hold[0] and route.request.method == "GET":
            kept.append(route)
        else:
            route.continue_()

    p.route(lambda u: urlsplit(u).path.endswith("/api/files"), lists)

    def let_go():
        hold[0] = False
        while kept:
            kept.pop().continue_()

    # ---- A
    for tag, name, typed in (("new", "New folder", None), ("typed", "Plans", "Plans")):
        with U.setup_phase("scene " + tag):
            top = folder(me, s.unique("c535n" + tag))
            old, stays, away = folder(top, name), folder(top, "Stays"), folder(top, "Away")
            for f in (old, stays, away):
                put(f, "in.csv")
                api("post", f"/api/folders/sharing?path={quote(f)}", headers=J, data=json.dumps({"people": {bob: "view"}}))
            must({name, "Stays", "Away", name + "/in.csv"} <= set(bobs()), "bob has the three folders", bobs())
            s.goto(f"/?test&dir={quote(top)}")
            must(wait(lambda: "item:Stays" in U.targets(p)), "ada's page shows the folder", U.home(p).get("folders"))
            hold[0] = True  # no list, so no walk, between the removal and New folder
            must((disk / old).is_dir(), "the folder is on this disk", disk / old)
            shutil.rmtree(disk / old)
        U.click_target(p, "drive:menu:new", settle=1.0)
        row = wait(lambda: next((k for k in U.targets(p) if k.endswith("New folder") and not k.startswith("item:")), None), 10)
        must(row, "the New menu has New folder", sorted(U.targets(p))[:60])
        U.click_target(p, row, settle=1.5)
        let_go()
        must(wait(lambda: (disk / top / "New folder").is_dir(), 15), "New folder made one", os.listdir(disk / top))
        must(wait(lambda: "item:New folder" in U.targets(p) or U.home(p).get("renaming"), 40), "the page shows the new folder", sorted(U.targets(p))[:40])
        time.sleep(1.0)
        p.keyboard.press("Enter")  # the name box it opens with keeps the name
        if typed:
            U.click_target(p, "item:New folder", settle=1.0)
            p.keyboard.press("F2"); time.sleep(1.0)
            p.keyboard.press("Control+a")
            p.keyboard.type(typed, delay=50)
            p.keyboard.press("Enter")
        if not wait(lambda: (disk / old).is_dir(), 60):
            s.shot(f"c535n-{B}-{tag}-noname")
            print("page:", {k: U.home(p).get(k) for k in ("error", "renaming", "selected", "view", "folders")}, flush=True)
        must((disk / old).is_dir(), "it has the old one's name", os.listdir(disk / top))
        put(old, "private.csv")
        s.shot(f"c535n-{B}-{tag}")
        got = bobs()
        check(not [x for x in got if x == name or x.startswith(name + "/")], f"{tag}: bob is not given the new folder or what is in it", got)
        def given(where): return [x["username"] for x in api("get", f"/api/folders/sharing?path={quote(where)}")["people"]]
        check(bob in given(stays) and bob not in given(old), f"{tag}: ada's Share shows bob at the folder that stayed, not at the new one", given(old))
        check("Stays/in.csv" in got, f"{tag}: control: the folder that stayed is still his", got)
        # Away for a moment, with nobody looking: the same folder comes back.
        (disk / away).rename(disk / f"{me}-c535-away-{tag}")
        (disk / f"{me}-c535-away-{tag}").rename(disk / away)
        check("Away/in.csv" in bobs(), f"{tag}: control: the folder that was away for a moment is still his")
        bp = c.new_page()
        s.goto("/?test", page=bp)
        U.click_target(bp, "drive:shared", settle=2.0)
        must(wait(lambda: "item:Stays" in U.targets(bp)), "bob's page shows what he is given", sorted(U.targets(bp))[:40])
        check(f"item:{name}" not in U.targets(bp), f"{tag}: bob's page does not show it", [k for k in U.targets(bp) if k.startswith("item:")])
        s.shot(f"c535n-{B}-{tag}-bob", page=bp)
        bp.close()
        api("delete", f"/api/folders?path={quote(top)}")

    # ---- B
    def names(where): return sorted(f["name"] for f in api("get", "/api/files")["files"] if f["folder"] == where)
    def shown(): return (U.home(p).get("photos") or {}).get("folder")

    with U.setup_phase("pictures"):
        one, two = folder(me, "One"), folder(me, "Two")
        put(one, "one.png", picture(1)); put(two, "two.png", picture(2))
        api("post", f"/api/photos/enable?folder={me}")
        must(wait(lambda: sum(x.get("state") == "ready" for x in api("get", "/api/photos?all=1").get("photos") or []) >= 2, 120), "the pictures got ready")

    def to(where):
        U.click_target(p, f"photos:tree:row:{where}", settle=1.0)
        must(wait(lambda: shown() == where and "photos:tile:0" in U.targets(p), 20), f"{where} is open", shown())

    def slow():
        """The clipboard answers after 4 seconds."""
        p.evaluate("""() => { const real = window.__sbPasteImages; window.__asked = 0; window.__told = 0;
            window.__sbPasteImages = async k => { window.__asked++; const v = await real(k); await new Promise(r => setTimeout(r, 4000)); window.__told++; return v; }; }""")

    def paste_and_leave(what, came):
        """Ctrl+V in One, then Two is opened while the clipboard is still busy."""
        was = names(two)
        n = len(names(one))
        p.keyboard.press("Control+v")
        must(wait(lambda: p.evaluate("() => window.__asked") == 1, 3), what + ": the page asked the clipboard")
        to(two)
        must(p.evaluate("() => window.__told") == 0, what + ": Two was open before the clipboard answered")
        wait(lambda: len(names(one)) > n or names(two) != was, 40)
        time.sleep(1.5)
        check(len(names(one)) == n + 1 and came(names(one)), what + ": it lands in One, where the keys were pressed", names(one))
        check(names(two) == was, what + ": and nothing in Two", names(two))

    with U.setup_phase("clipboard"):
        s.goto("/?app=photos&test")
        if not wait(lambda: f"photos:tree:row:{one}" in U.targets(p), 8):
            U.click_target(p, f"photos:tree:toggle:{me}", settle=1.0)  # the folders under My files
        to(one)
        png = Path(os.environ.get("SBK_SHOTS", "shots")) / "c535n-clip.png"
        png.write_bytes(picture(7))
        subprocess.run(["xclip", "-selection", "clipboard", "-t", "image/png", "-i", str(png)], check=True, timeout=10)
        time.sleep(0.5)
        slow()
    paste_and_leave("a picture from the computer", lambda v: any(x.startswith("Pasted image") for x in v))
    s.shot(f"c535n-{B}-paste")
    with U.setup_phase("own copy"):
        to(two)
        U.click_target(p, "photos:tile:0", settle=0.5)
        p.keyboard.press("Escape"); time.sleep(0.8)
        t = U.targets(p)
        (x, y), (sx, sy) = t["photos:tile:0"][:2], t["photos:tile-star:0"][:2]
        p.mouse.click(sx - 2, 2 * y - (sy + 18) + 16)  # its tick circle
        must(wait(lambda: ((U.home(p).get("photos") or {}).get("albums") or {}).get("selected"), 5), "the picture is ticked")
        p.keyboard.press("Control+c"); time.sleep(1.0)
        to(one)
        p.evaluate("() => { window.__asked = 0; window.__told = 0; }")
    paste_and_leave("Starbase's own copy", lambda v: "two.png" in v)

print(f"RESULT {B}: {len(FAILS)} failed", FAILS)
sys.exit(1 if FAILS else 0)
