#!/usr/bin/env python3
"""Card 446 browser check: my Bin and a shared drive's Bin never mix.
Run per browser with the shared browser kit (SBK_BROWSER=chromium|firefox).
Seed: ada makes a drive (she is its Manager) and bins files in it and in her own space; one name is in both Bins.
Real clicks: open both Bins, the browser's own Back with the drive's list held by the network, Empty bin and its Yes;
a slow answer for the other Bin; Restore, Delete forever and Empty bin on the right Bin. What is left is read from the
server's own Bin lists (`GET api/bin`), with a control that the same read does see a delete. Exit 1 on any FAIL."""
import json, os, sys, time
from urllib.parse import quote
import starbase_ui as U
from starbase_browser import session, _store_js, _login, J

NEEDS = {"binds": [], "seed": None, "features": [], "users": ["ada"]}
FAILS = []


def check(ok, what, d=""):
    print(("PASS " if ok else "FAIL ") + what, str(d)[:300], flush=True)
    if not ok:
        FAILS.append(what)
    return ok


def state(p):
    p.wait_for_function("window.starsheets", timeout=180_000)
    return json.loads(p.evaluate("async () => await starsheets.wait(starsheets.state())")).get("ok") or {}


def home(p): return state(p).get("home") or {}
def targets(p): return state(p).get("targets") or {}
def shown(p): return sorted(k[len("bin:restore:"):] for k in targets(p) if k.startswith("bin:restore:"))


def wait(p, fn, secs=40):
    end = time.time() + secs
    while time.time() < end:
        v = fn()
        if v:
            return v
        p.wait_for_timeout(400)
    return None


def click(p, name):
    tg = wait(p, lambda: targets(p).get(name), 30)
    if not check(bool(tg), f"target {name} exists", sorted(targets(p))[:12]):
        return False
    p.mouse.move(*tg[:2]); p.wait_for_timeout(300); p.mouse.click(*tg[:2]); p.wait_for_timeout(900)
    return True


class Hold:
    """Keeps matching Bin reads waiting, as a slow server folder does, until let go."""
    def __init__(self, page):
        self.page, self.kept, self.want = page, [], None
        page.route("**/api/bin*", self.on)

    def on(self, route):
        r = route.request
        if r.method == "GET" and self.want and self.want(r.url):
            self.kept.append(route)
        else:
            route.continue_()

    def let_go(self):
        self.want, kept, self.kept = None, self.kept, []
        for r in kept:
            r.continue_()
        self.page.wait_for_timeout(2500)
        return len(kept)


def main():
    b = os.environ.get("SBK_BROWSER") or "chromium"
    with session(browser=b, verify_theme=False) as s:
        with U.setup_phase("seed and open"):
            own = s.owner_ctx()
            D, tag = s.unique("c446-drive"), s.unique("c446")
            did = own.request.post(s.base + "/api/drives", headers=J, data=json.dumps({"name": D})).json()["id"]
            both, diary, minutes = f"{tag}-Budget.txt", f"{tag}-Diary.txt", f"{tag}-Minutes.txt"

            def binned(folder, name, text):
                r = own.request.post(s.base + f"/api/files?folder={quote(folder)}&name={quote(name)}&as_is=1", data=text)
                assert r.status in (200, 201), (r.status, r.text())
                r = own.request.delete(s.base + f"/api/files/{r.json()['id']}")
                assert r.status == 200, (r.status, r.text())

            # A clean Bin of her own (a throwaway test server): an earlier browser's rows would push these off the page.
            assert own.request.delete(s.base + "/api/bin").status == 200
            for i in range(20):
                binned("ada", f"{tag}-old{i:02}.txt", b"o")
            for f, n in (("ada", both), ("ada", diary), ("+" + did, both), ("+" + did, minutes)):
                binned(f, n, f"{f} {n}".encode())

            def left(drive):
                r = own.request.get(s.base + "/api/bin" + (f"?drive={did}" if drive else ""))
                assert r.status == 200, r.status
                return sorted(x["name"] for x in r.json() if drive or x["name"].startswith(tag))

            team = sorted([both, minutes])
            assert left(True) == team and both in left(False) and diary in left(False), (left(True), left(False))
            print("seed: drive", did, "its Bin:", left(True), flush=True)
            c = s.browser.new_context(color_scheme="dark", viewport={"width": 1300, "height": 900})
            c.add_init_script(_store_js(True))
            _login(c, s.base, "ada", "adapassword")
            p = c.new_page()
            hold = Hold(p)
            s.goto("/?test", page=p)
            wait(p, lambda: "Shared drives" in (home(p).get("tree") or {}).get("labels", []))
            if "h:drives" not in ((home(p).get("tree") or {}).get("expanded") or []):
                click(p, "drive:tree:toggle:h:drives")

        def shot(n):
            f = os.path.join(s.shots, f"c446-{b}-{n}.png"); p.screenshot(path=f); print("shot", f, flush=True)

        def open_team():
            click(p, f"drive:tree:row:d:+{did}"); click(p, "drive:bar:bin")

        def open_mine():
            click(p, "drive:bin")

        def press_empty():
            t = targets(p).get("drive:head:action") or targets(p).get("bin:empty")
            check(bool(t), "Empty bin is drawn")
            p.mouse.click(*t[:2]); p.wait_for_timeout(900)

        open_team()
        check(wait(p, lambda: shown(p) == team), "the drive's Bin lists its two files", shown(p))
        open_mine()
        check(wait(p, lambda: diary in shown(p)) and minutes not in shown(p), "my Bin lists mine", shown(p)[:4])
        y = targets(p)[f"bin:restore:{both}"][1]
        p.mouse.move(700, 600); p.mouse.wheel(0, 400); p.wait_for_timeout(900)
        now = targets(p).get(f"bin:restore:{both}")
        check(now is None or now[1] != y, "smoke: the wheel scrolls the list", (y, now))

        # The worst case: Back to the drive's Bin while its list is slow, Empty bin, Yes.
        hold.want = lambda u: "drive=" in u
        p.go_back(); p.wait_for_timeout(2000)
        crumbs = home(p).get("crumbs")
        check(D in str(crumbs), "Back shows the drive's Bin page", crumbs)
        shot("back")
        check(shown(p) == [], "Back: no row of my Bin stands under the drive's name", shown(p)[:4])
        press_empty()
        ok = targets(p).get("bin_purge:ok")
        check(ok is None, "Empty bin asks nothing while the drive's list is not there")
        if ok:
            shot("question"); p.mouse.click(*ok[:2]); p.wait_for_timeout(2500)
        check(left(True) == team, "nothing was deleted from the drive's Bin", left(True))
        if ok:
            print("SBK result FAIL", FAILS, flush=True)
            sys.exit(1)
        check(hold.let_go() >= 1, "Back asked for the drive's Bin")
        check(wait(p, lambda: shown(p) == team), "its rows show once they are there", shown(p))

        # A slow answer for my Bin lands on the drive's Bin page.
        hold.want = lambda u: "drive=" not in u
        open_mine()
        n, empty = len(hold.kept), home(p).get("empty")
        check(n >= 1 and empty != "bin" and shown(p) == [], "my Bin being read: no rows, not called empty", (n, empty))
        open_team(); wait(p, lambda: shown(p) == team); hold.let_go()
        check(shown(p) == team, "my Bin's late answer changes nothing on the drive's page", shown(p))

        # The same name in both: each button reaches the Bin shown.
        click(p, f"bin:purge:{both}")
        q = (home(p).get("bin") or {}).get("question") or ["", ""]
        check(both in q[1] and D in q[1], "the question names the file and the drive", q); shot("one")
        click(p, "bin_purge:ok")
        check(wait(p, lambda: left(True) == [minutes]), "Delete forever took the drive's Budget (control: the read sees a delete)", left(True))
        check(both in left(False), "my own Budget is still in my Bin")
        open_mine(); wait(p, lambda: both in shown(p)); click(p, f"bin:restore:{both}")
        check(wait(p, lambda: both not in left(False)), "Restore took mine out of my Bin")
        back = [f["folder"] for f in own.request.get(s.base + "/api/files").json()["files"] if f["name"] == both]
        check(back == ["ada"], "and it is back in my files", back)
        open_team(); wait(p, lambda: shown(p) == [minutes]); press_empty()
        q = (home(p).get("bin") or {}).get("question") or ["", ""]
        check(q[0] == f"Empty the bin of {D}?" and q[1].startswith("1 item "), "Empty bin names the drive and the number", q); shot("empty")
        click(p, "bin_purge:ok")
        check(wait(p, lambda: left(True) == []), "Empty bin emptied the drive's Bin", left(True))
        check(diary in left(False), "and left mine alone")
        check(wait(p, lambda: home(p).get("empty") == "bin"), "the page says the bin is empty", home(p).get("empty"))
        c.close()
    print("SBK result", "FAIL" if FAILS else "PASS", FAILS, flush=True)
    sys.exit(1 if FAILS else 0)


main()
