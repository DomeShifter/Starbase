#!/usr/bin/env python3
"""Real-input check of card 675 (every file of an upload arrives, or the person is told which didn't):
  starbase-browser-kit run b675 testing/card675-upload-arrives-input.py [firefox] [light]
1 New > Upload folder with a real folder: the same picture in two sub-folders and under two names, and one file that is
  deleted from the disk before the browser reads it. Expect: three copies saved, the fourth file named on the bar.
2 A file dropped in one folder, then a double click into another before its bytes are read. Expect: it is in the first.
3 New > Upload folder in a folder ada shared with bob; ada takes the right to change it away while "Secret" is made and
  gives it back after. Expect: the server's words, Secret's files named, the other files saved, nothing in My files.
4 New > Upload file with four files, one of them held in its read. Expect: the three others are saved, the bar counts
  four and says one is still being read; when the read goes on, all four are saved. Then the same, ended with Cancel:
  the file is named and not saved, also when its bytes come after all.
The browser's read of ONE file is held up (Blob.arrayBuffer waits) so that 1, 2 and 4 happen in a fixed order; the read itself,
its failure, the server's answers and the clicks are real. The drop is a DragEvent made in the page."""
import json, os, sys, time
from urllib.parse import quote, urlparse, parse_qs
sys.path.insert(0, os.path.expanduser("~/.claude/tools"))
sys.path.insert(0, os.path.expanduser("~/.claude/tools/lib"))
from starbase_ui import Session

NEEDS = {"binds": [], "seed": None, "features": [], "users": ["ada", "bob"]}
J = {"content-type": "application/json"}
FAILS = []
HOLD = """(() => {
  const read = Blob.prototype.arrayBuffer;
  window.__held = {}; window.__asked = {};
  window.__hold = n => { let go; const p = new Promise(r => go = r); window.__held[n] = {p, go}; };
  Blob.prototype.arrayBuffer = async function () {
    const h = this.name && window.__held[this.name];
    if (h) { window.__asked[this.name] = true; await h.p; }
    return read.call(this);
  };
})()"""


def check(ok, what, detail=""):
    print(("PASS " if ok else "FAIL ") + what + ("" if ok or detail == "" else f" ({str(detail)[:400]})"), flush=True)
    if not ok:
        FAILS.append(what)
    return ok


def listing(req, base, under):
    """Every file at or below `under`, as "sub/name" from there."""
    v = req.get(base + "/api/files").json()
    return sorted(f"{f['folder']}/{f['name']}"[len(under) + 1:] for f in v["files"] if f"{f['folder']}/".startswith(under + "/"))


def main(browser, theme):
    with Session(browser, outdir=os.environ.get("SBK_SHOTS", "shots"), theme=theme) as s:
        tag = f"{browser}-{theme}"
        with s.setup():
            ada = s.pw.request.new_context()
            r = ada.post(s.base + "/api/login", data=json.dumps({"username": "ada", "password": "adapassword"}), headers=J)
            s.need(r.ok, "ada signed in", r.status)
            s.sign_in("bob")
            bob = s.ctx.request
            box = s.new_folder("Inbox")
            inner = bob.post(f"{s.base}/api/folders?path={quote(box)}&name=Later").json()["path"]
            team = ada.post(f"{s.base}/api/folders?path=ada&name={quote(s.unique('Team'))}").json()["path"]

            def right(what):
                r = ada.post(f"{s.base}/api/folders/sharing?path={quote(team)}", data=json.dumps({"people": {"bob": what}}), headers=J)
                assert r.ok, (r.status, r.text()[:200])
            tops = lambda: set(bob.get(s.base + "/api/files").json()["shared"]["folders"])
            before = tops()
            right("edit")
            new = tops() - before
            s.need(len(new) == 1, "bob sees the shared folder", new)
            team_of_bob = new.pop()  # his own name for it ("~id"): ada's path means nothing to him
            disk = os.path.abspath(os.path.join(s.outdir, s.unique("disk")))

            def put(path, data):
                path = os.path.join(disk, path)
                os.makedirs(os.path.dirname(path), exist_ok=True)
                open(path, "wb").write(data)
                return path
            logo = os.urandom(3000)
            for p in ("Trip/One/logo.bin", "Trip/One/logo copy.bin", "Trip/Two/logo.bin"):
                put(p, logo)
            gone = put("Trip/Two/gone.bin", b"never read")
            for p in ("Report/top.txt", "Report/Open/c.txt", "Report/Secret/a.txt", "Report/Secret/deep/b.txt"):
                put(p, p.encode())
            s.pg.add_init_script(HOLD)

        def open_folder(path):
            s.open("drive", path=f"/?test&dir={quote(path)}")
            s.need(s.wait_for(lambda: "New" in (s.snapshot("targets") or {}), 60), f"{path} is open")
            time.sleep(2)

        def asked(name):
            return s.wait_for(lambda: s.pg.evaluate("n => !!window.__asked[n]", name), 30, 0.2)

        def left():
            return {f["name"]: f["why"] for f in s.snapshot("home.uploads.left_out") or []}

        # 1: a real folder, one file of it gone before it is read
        open_folder(box)
        s.pg.evaluate("__hold('gone.bin')")
        s.upload([os.path.join(disk, "Trip")], target="Upload folder", opener="New")
        s.need(asked("gone.bin"), "the browser is about to read gone.bin")
        os.remove(gone)
        s.pg.evaluate("__held['gone.bin'].go()")
        want = ["Trip/One/logo copy.bin", "Trip/One/logo.bin", "Trip/Two/logo.bin"]
        s.wait_for(lambda: listing(bob, s.base, box) == want, 30)
        time.sleep(2)
        got = listing(bob, s.base, box)
        check(got == want, f"{tag} 1: the same file is saved in both folders and under both names", got)
        check(list(left()) == ["Trip/Two/gone.bin"], f"{tag} 1: the file that couldn't be read is named", left())
        s.shot(f"675-{tag}-1-unread")

        # 2: dropped here, read when another folder is open
        open_folder(box)
        s.pg.evaluate("__hold('film.bin')")
        s.pg.evaluate("""() => {
            const t = new DataTransfer(); t.items.add(new File([new Uint8Array(5000).fill(7)], 'film.bin'));
            const c = document.querySelector('canvas'), r = c.getBoundingClientRect();
            for (const kind of ['dragenter', 'dragover', 'drop'])
                c.dispatchEvent(new DragEvent(kind, {bubbles: true, cancelable: true, dataTransfer: t, clientX: r.x + r.width / 2, clientY: r.y + r.height / 2}));
        }""")
        s.need(asked("film.bin"), "the dropped file is being read")
        s.double_click_text("item:Later")
        s.need(s.wait_for(lambda: "item:Later" not in (s.snapshot("targets") or {}), 20), "the other folder is open")
        s.pg.evaluate("__held['film.bin'].go()")
        s.wait_for(lambda: any(f.endswith("film.bin") for f in listing(bob, s.base, box)), 30)
        film = [f for f in listing(bob, s.base, box) if f.endswith("film.bin")]
        check(film == ["film.bin"], f"{tag} 2: the drop is in the folder it was dropped on, not {inner.split('/')[-1]}", film)

        # 3: a sub-folder the server refuses
        mine = listing(bob, s.base, "bob")
        open_folder(team_of_bob)

        def secret(route):
            q = parse_qs(urlparse(route.request.url).query)
            if route.request.method != "POST" or q.get("name") != ["Secret"]:
                return route.continue_()
            # The files of folders made before are on their way already: only Secret is to be refused.
            seen, since = None, time.time()
            while time.time() - since < 2:
                now = listing(ada, s.base, team)
                if now != seen:
                    seen, since = now, time.time()
                time.sleep(0.2)
            right("view")
            answer = route.fetch()
            right("edit")
            print("server on Secret:", answer.status, answer.text()[:120], flush=True)
            route.fulfill(response=answer)
        s.pg.route("**/api/folders?*", secret)
        s.upload([os.path.join(disk, "Report")], target="Upload folder", opener="New")
        want = ["Report/Open/c.txt", "Report/top.txt"]
        s.wait_for(lambda: set(want) <= set(listing(ada, s.base, team)), 30)
        s.wait_for(lambda: len(left()) >= 2, 30)  # Secret is answered last
        time.sleep(3)
        got = listing(ada, s.base, team)
        check(got == want, f"{tag} 3: the other files are saved, Secret's are not", got)
        why = left()
        check(sorted(why) == ["Report/Secret/a.txt", "Report/Secret/deep/b.txt"], f"{tag} 3: Secret's files are named", why)
        check(all("Report/Secret" in w and "You can only view that" in w for w in why.values()) and why, f"{tag} 3: with the server's words", why)
        now = listing(bob, s.base, "bob")
        check(now == mine, f"{tag} 3: nothing landed in My files", [f for f in now if f not in mine])
        s.shot(f"675-{tag}-3-refused")

        # 4: one read that takes long beside three quick files
        def four(kind, held):
            paths = [put(f"{kind}/{kind}-{n}.txt", n.encode()) for n in ("a", "b", "c")] + [put(f"{kind}/{held}", b"x" * 9000)]
            s.pg.evaluate("n => __hold(n)", held)
            s.upload(paths, target="Upload file", opener="New")
            s.need(asked(held), f"{held} is being read")
            quick = [f"{kind}-{n}.txt" for n in ("a", "b", "c")]
            s.wait_for(lambda: set(quick) <= set(listing(bob, s.base, folder)), 30)
            time.sleep(3)
            return quick
        folder = bob.post(f"{s.base}/api/folders?path={quote(box)}&name=Four").json()["path"]
        open_folder(folder)
        quick = four("slow", "slow-film.bin")
        got = listing(bob, s.base, folder)
        check(got == quick, f"{tag} 4: the three quick files are saved", got)
        up = s.snapshot("home.uploads") or {}
        check((up.get("total"), up.get("done")) == (4, 3), f"{tag} 4: the bar counts four files, three saved", up)
        check("reading" in json.dumps(up), f"{tag} 4: one is still being read", up)
        s.shot(f"675-{tag}-4-reading")
        s.pg.evaluate("n => __held[n].go()", "slow-film.bin")
        s.wait_for(lambda: "slow-film.bin" in listing(bob, s.base, folder), 30)
        got = listing(bob, s.base, folder)
        check(got == sorted(quick + ["slow-film.bin"]), f"{tag} 4: then the fourth too", got)
        open_folder(folder)
        four("stop", "stop-film.bin")
        s.click_text("Cancel")
        s.wait_for(lambda: "stop-film.bin" in left(), 20)
        check("you cancelled" in left().get("stop-film.bin", ""), f"{tag} 4: Cancel ends the read and names the file", left())
        s.pg.evaluate("n => __held[n].go()", "stop-film.bin")
        time.sleep(3)
        check("stop-film.bin" not in listing(bob, s.base, folder), f"{tag} 4: bytes that come after Cancel are not saved")
        s.shot(f"675-{tag}-4-cancelled")


if __name__ == "__main__":
    main("firefox" if "firefox" in sys.argv[1:] else os.environ.get("SBK_BROWSER") or "chromium", "light" if "light" in sys.argv[1:] else "dark")
    print("FAILED: " + "; ".join(FAILS) if FAILS else "ALL PASS", flush=True)
    sys.exit(1 if FAILS else 0)
