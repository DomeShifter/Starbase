#!/usr/bin/env python3
"""Card 535 browser check, two people: ada renames a folder and makes another one with the old name; bob's page has not
noticed. What bob then does to the folder he chose must never reach ada's new folder.
Run per browser with the shared browser kit (SBK_BROWSER=chromium|firefox). Real clicks and keys by bob; ada's side goes
through her own requests. Bob's lists are held by the network, so his page certainly shows the old folder. Which folders
and files there are is read from ada's own list. Control: with nothing replaced, the same clicks do act. Exit 1 on any FAIL."""
import json, os, secrets, sys, time
from urllib.parse import quote, urlsplit
from starbase_browser import session, _store_js, _login, J

NEEDS = {"binds": [], "seed": None, "features": [], "users": ["ada"]}
FAILS = []


def check(ok, what, d=""):
    print(("PASS " if ok else "FAIL ") + what, str(d)[:400], flush=True)
    if not ok:
        FAILS.append(what)
    return ok


def must(ok, what, d=""):
    if not ok:
        print("INVALID: " + what, str(d)[:400], flush=True)
        sys.exit(3)


def state(p):
    p.wait_for_function("window.starsheets", timeout=180_000)
    return json.loads(p.evaluate("async () => await starsheets.wait(starsheets.state())")).get("ok") or {}


def home(p): return state(p).get("home") or {}
def targets(p): return state(p).get("targets") or {}


def wait(p, fn, secs=30):
    end = time.time() + secs
    while time.time() < end:
        v = fn()
        if v:
            return v
        p.wait_for_timeout(300)
    return None


def click(p, name, button="left", double=False):
    tg = wait(p, lambda: targets(p).get(name))
    must(tg, f"target {name} is on the page", sorted(targets(p))[:40])
    p.mouse.move(*tg[:2]); p.wait_for_timeout(250)
    (p.mouse.dblclick if double else p.mouse.click)(*tg[:2], button=button)
    p.wait_for_timeout(700)


def menu_click(p, label):
    """A row of the open right-click menu."""
    row = wait(p, lambda: next((m["rect"] for m in home(p).get("menu") or [] if m["label"] == label), None))
    must(row and "menu:area" in targets(p), f"menu row {label}", home(p).get("menu"))
    p.mouse.move((row[0] + row[2]) / 2, (row[1] + row[3]) / 2); p.wait_for_timeout(250)
    p.mouse.click((row[0] + row[2]) / 2, (row[1] + row[3]) / 2); p.wait_for_timeout(700)


class Hold:
    """Bob's file lists wait, as on a slow connection, until let go."""
    def __init__(self, page):
        self.on, self.kept = False, []
        page.route(lambda u: urlsplit(u).path.endswith("/api/files"), self.take)

    def take(self, route):
        if self.on and route.request.method == "GET":
            self.kept.append(route)
        else:
            route.continue_()

    def let_go(self):
        self.on = False
        kept, self.kept = self.kept, []
        for r in kept:
            r.continue_()


def main():
    b = os.environ.get("SBK_BROWSER") or "chromium"
    with session(browser=b, verify_theme=False) as s:
        own = s.owner_ctx()

        def api(method, path, **kw):
            r = getattr(own.request, method)(s.base + path, **kw)
            must(r.status in (200, 201), f"ada: {method} {path}", f"{r.status} {r.text()[:200]}")
            return r.json()

        bob, bpw = "bobf" + secrets.token_hex(3), "sbk-" + secrets.token_hex(6)
        api("post", "/api/users", headers=J, data=json.dumps({"username": bob, "name": "Bobf", "password": bpw}))
        c = s.browser.new_context(color_scheme="light", viewport={"width": 1300, "height": 900})
        c.add_init_script(_store_js(False))
        _login(c, s.base, bob, bpw)
        p = c.new_page()
        hold = Hold(p)

        def folder(parent, name): return api("post", f"/api/folders?path={quote(parent)}&name={quote(name)}")["path"]

        def under(top):
            """The folders below `top` as ada's own list has them."""
            return sorted(f[len(top) + 1:] for f in api("get", "/api/files")["folders"] if f.startswith(top + "/"))

        last = []

        def scene(tag, mine=False):
            """A shared folder with Trip (holding a folder Old) and Other in it, open on bob's page, or on ada's own when
            `mine` (the one before goes)."""
            if last:
                api("delete", f"/api/folders?path={quote(last.pop())}")
            top = folder("ada", s.unique("c535" + tag))
            trip = folder(top, "Trip")
            folder(trip, "Old"); folder(top, "Other")
            last.append(top)
            api("post", f"/api/folders/sharing?path={quote(top)}", headers=J, data=json.dumps({"people": {bob: "edit"}}))
            s.goto("/?test" + (f"&dir={quote(top)}" if mine else ""), page=p); state(p)
            if not mine:
                click(p, "drive:shared")
                click(p, "item:" + top.split("/")[-1], double=True)
            must(wait(p, lambda: "item:Trip" in targets(p) and "item:Other" in targets(p)), "the page shows Trip and Other", home(p).get("folders"))
            return top

        def replace(top):
            """Ada renames Trip to Mine and makes another Trip, holding a folder New."""
            hold.on = True
            api("post", f"/api/folders/rename?path={quote(top + '/Trip')}&name=Mine")
            folder(folder(top, "Trip"), "New")
            p.wait_for_timeout(1500)
            must("item:Mine" not in targets(p), "the page has not noticed", home(p).get("folders"))

        def by_key(*keys):
            for k in keys:
                p.keyboard.press(k); p.wait_for_timeout(600)

        def into_other(cut):
            by_key("Control+x" if cut else "Control+c")
            click(p, "item:Other", double=True)
            must(wait(p, lambda: "item:Trip" not in targets(p)), "bob opened Other", home(p).get("view"))
            by_key("Control+v")

        def drag():
            a, z = targets(p)["item:Trip"], targets(p)["item:Other"]
            p.mouse.move(*a[:2]); p.mouse.down()
            p.mouse.move(a[0] + 20, a[1] + 8, steps=4); p.mouse.move(*z[:2], steps=12); p.wait_for_timeout(400)
            p.mouse.up(); p.wait_for_timeout(700)

        def rename():
            by_key("F2"); p.keyboard.type("Bobs", delay=40); by_key("Enter")

        def menu_rename():
            click(p, "item:Trip", button="right"); menu_click(p, "Rename")
            p.keyboard.type("Bobs", delay=40); by_key("Enter")

        acts = [
            ("Delete key", lambda: (click(p, "item:Trip"), by_key("Delete"))),
            ("Move to bin in the menu", lambda: (click(p, "item:Trip", button="right"), menu_click(p, "Move to bin"))),
            ("F2", lambda: (click(p, "item:Trip"), rename())),
            ("Rename in the menu", menu_rename),
            ("Cut and paste", lambda: (click(p, "item:Trip"), into_other(True))),
            ("Copy and paste", lambda: (click(p, "item:Trip"), into_other(False))),
            ("Drag onto Other", drag),
            ("Two selected, Delete key", lambda: (click(p, "item:Trip"), p.keyboard.down("Control"), click(p, "item:Other"), p.keyboard.up("Control"), by_key("Delete"))),
        ]
        for k, (what, act) in enumerate(acts):
            # Control: nothing replaced, so it acts, and says nothing.
            top = scene(f"a{k}")
            before = under(top)
            act()
            check(wait(p, lambda: under(top) != before, 15), f"{what}: control: it acts on bob's folder", under(top))
            check(not home(p).get("error"), f"{what}: no message in normal use", home(p).get("error"))
            top = scene(f"b{k}")
            replace(top)
            act()
            said = wait(p, lambda: home(p).get("error"), 12)
            now = under(top)
            want = ["Mine", "Mine/Old", "Trip", "Trip/New"] + ([] if what.startswith("Two") else ["Other"])
            check(now == sorted(want), f"{what}: ada's folders are all where she left them", now)
            check("\u201cTrip\u201d" in (said or ""), f"{what}: the page names the folder", said)
            hold.let_go()

        # The page does notice, while a window about the folder is open: ada's own second window, because the
        # server tells pages at once about changes in their own folders, not about folders shared with them.
        p = own.new_page()
        hold = Hold(p)
        for what, opened, is_open in [
            ("Move to", lambda: (click(p, "item:Trip", button="right"), menu_click(p, "Move to\u2026")), lambda: home(p).get("move_to")),
            ("Selection", lambda: click(p, "item:Trip"), lambda: home(p).get("selected")),
            ("Menu", lambda: click(p, "item:Trip", button="right"), lambda: "menu:area" in targets(p)),
        ]:
            top = scene("w" + what[:2].lower(), mine=True)
            opened()
            must(is_open(), f"{what}: it is open", sorted(targets(p))[:40])
            replace(top)
            hold.let_go()
            must(wait(p, lambda: "item:Mine" in targets(p), 30), f"{what}: the new list came", sorted(targets(p))[:40])
            check(wait(p, lambda: not is_open(), 10), f"{what}: closes when the new list comes")
            check("\u201cTrip\u201d has changed" in (home(p).get("error") or ""), f"{what}: the page names the folder", home(p).get("error"))
            by_key("Delete"); p.wait_for_timeout(1000)
            check(under(top) == sorted(["Mine", "Mine/Old", "Trip", "Trip/New", "Other"]), f"{what}: Delete then does nothing", under(top))
            s.shot(f"c535-{b}-{what.split()[0].lower()}", page=p)
    print("FAILED: " + "; ".join(FAILS) if FAILS else "ALL PASS", flush=True)
    sys.exit(1 if FAILS else 0)


main()
