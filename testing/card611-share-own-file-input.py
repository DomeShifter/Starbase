#!/usr/bin/env python3
"""Card 611: the Share window (and a shared drive's Members window) always shows and changes what it was opened for.
Real browser, plain http, with the server's answers held back and let go in a chosen order. Opens Share on one file and then
on another, acts in the second, and asks the SERVER who has each file. Every "did not happen" has a "does happen" beside it.
Run: SBK_BROWSER=chromium SLOT=<slot> ~/.claude/tools/starbase-browser-kit run JOB testing/card611-share-own-file-input.py
Exit 1 = the product is wrong, exit 3 / INVALID = the script could not do its work."""
import json, os, sys
from starbase_browser import unique_name, RUN_ID
import starbase_ui as U

NEEDS = {"users": ["ada", "bob"]}
FAILS = []
J = {"content-type": "application/json"}


def check(ok, what, d=""):
    print(("PASS " if ok else "FAIL ") + what, "" if ok else str(d)[:400], flush=True)
    if not ok:
        FAILS.append(what)
    return bool(ok)


def setup(ok, what, d=""):
    if not ok:
        print("INVALID: setup:", what, str(d)[:400], flush=True)
        sys.exit(3)


class Held:
    """Holds the answers of requests whose method and address fit; the server has already done them.
    With fail=True the request never reaches the server and fails when it is let go."""

    def __init__(self, u, method, part, fail=False):
        self.u, self.got, self.over = u, [], False

        def on(route):
            r = route.request
            if self.over or r.method != method or part not in r.url:
                return route.fallback()
            self.got.append((route, None if fail else route.fetch()))
        u.pg.route("**/api/**", on)

    def wait(self):
        setup(self.u.wait_for(lambda: len(self.got) >= 1, 20), "a held request")

    def go(self):
        self.over = True  # not unroute(): that lets the held ones go by itself
        for route, answer in self.got:
            route.abort() if answer is None else route.fulfill(response=answer)
        self.got = []
        self.u.pg.wait_for_timeout(1500)


def main(browser):
    with U.Session(browser, base=os.environ["SBK_BASE"], theme="light", outdir=os.environ.get("SBK_SHOTS", "shots")) as u:
        u.sign_in("ada")
        base = u.base.rstrip("/")

        def api(method, path, body=None, data=None):
            r = u.ctx.request.fetch(f"{base}/{path}", method=method, data=json.dumps(body) if body is not None else data,
                                    headers=J if body is not None else {})
            setup(r.status < 300, f"{method} {path}", (r.status, r.text()[:200]))
            return r.json()

        def new_file(stem):
            name = unique_name(stem) + ".csv"
            v = api("POST", f"api/files?name={name}&as_is=1&folder=ada", data=b"a,b\n1,2\n")
            setup(v.get("id"), "the new file's id", v)
            return name, v["id"]

        def who(fid):
            return {p["username"]: p["role"] for p in api("GET", f"api/files/{fid}/sharing")["people"] if p["role"] != "owner"}

        def share():
            return u.snapshot("share") or {}

        def rows():
            return {r["user"]: r["role"] for r in share().get("rows") or []}

        def bar():
            return (u.snapshot("message_bar") or {}).get("text") or ""

        def open_share(name):
            U.context_menu(u, name, "Share\u2026")
            setup(u.wait_for(lambda: "share:dialog" in U.targets(u), 15), f"the Share window opens on {name}")

        def loaded(what):
            setup(u.wait_for(lambda: share().get("loaded"), 20), f"the {what}'s window loads", share())

        def add_bob():
            u.click_text("share: search")
            u.pg.keyboard.type("bob")
            u.click_text("share: add bob")
            setup(u.wait_for(lambda: share().get("summary") == "Adding 1", 5), "bob is being added", share())

        def remove_bob():
            u.click_text("share: role bob")
            u.click_text("share: option bob remove")

        def esc_away():
            for _ in range(3):  # the first one may only close a menu
                u.key("Escape")
                if u.wait_for(lambda: share().get("discard") or not u.snapshot("share"), 3):
                    break
            if share().get("discard"):
                u.click_text("share: discard")
            setup(u.wait_for(lambda: not u.snapshot("share"), 10), "the window closes", share())

        def drive():
            u.open("drive")
            # The list only draws the rows in view: on a server whose folder already holds many files these two can lie
            # below them, so ask the search for this run's names (both carry RUN_ID) instead of hoping they are in view.
            U.drive_search(u, RUN_ID)
            listed = u.wait_for(lambda: f"item:{plan}" in U.targets(u) and f"item:{budget}" in U.targets(u), 40)
            setup(listed, "both files are listed", sorted(U.targets(u))[:40])

        plan, pid = new_file("plan")
        budget, bid = new_file("budget")
        api("POST", f"api/files/{pid}/sharing", {"people": {"bob": "edit"}, "public": {"on": True, "expires": "", "no_download": False}})
        public = api("GET", f"api/files/{pid}/sharing")["public"]
        setup(public.get("on") and public.get("token"), "the plan has a public link", public)
        setup(who(pid) == {"bob": "edit"} and who(bid) == {}, "bob has the plan only", (who(pid), who(bid)))
        drive()

        # 0. The control: the plan's own window does show bob and the plan's public link.
        open_share(plan)
        loaded("plan")
        setup(rows().get("bob") == "edit" and public["token"] in json.dumps(share().get("public")), "it shows bob and its public link", share())
        esc_away()

        # 1. The plan's list comes after the budget's window was opened.
        a = Held(u, "GET", f"/files/{pid}/sharing")
        b = Held(u, "GET", f"/files/{bid}/sharing")
        open_share(plan)
        a.wait()
        esc_away()
        open_share(budget)
        b.wait()
        a.go()
        s = share()
        check(s and not s.get("loaded"), "1: the budget's window still waits for its own answer", s)
        check(s and "bob" not in rows(), "1: it does not show who has the plan", rows())
        check(s and public["token"] not in json.dumps(s), "1: it does not hold the plan's public link", s.get("public"))
        u.shot(f"{browser}-1-late-list")
        b.go()
        loaded("budget")
        if check(rows() == {"ada": "owner"}, "1: the budget's window shows only its owner", rows()):
            # Act in it: bob gets the budget, and Undo takes it back. The plan stays as it was.
            add_bob()
            u.click_text("share: save")
            check(u.wait_for(lambda: who(bid) == {"bob": "view"}, 15), "1: Save gives bob the budget", who(bid))
            check(who(pid) == {"bob": "edit"}, "1: the plan is untouched", who(pid))
            u.click_text("message:undo")
            check(u.wait_for(lambda: who(bid) == {}, 15), "1: Undo takes the budget back", who(bid))
            check(who(pid) == {"bob": "edit"}, "1: the plan is untouched after Undo", who(pid))
        if u.snapshot("share"):
            esc_away()

        # 2. The plan's "saved" comes after something was picked in the budget's window.
        drive()
        open_share(plan)
        loaded("plan")
        a = Held(u, "POST", f"/files/{pid}/sharing")
        remove_bob()
        u.click_text("share: save")
        a.wait()
        esc_away()
        open_share(budget)
        loaded("budget")
        add_bob()
        a.go()
        check(share().get("summary") == "Adding 1", "2: the budget's window stays open with its change", share())
        check(plan in bar() and "1 removed" in bar(), "2: the bar says what was saved, and for which file", bar())
        check(who(pid) == {} and who(bid) == {}, "2: only the plan was saved", (who(pid), who(bid)))
        u.shot(f"{browser}-2-late-saved")
        if u.snapshot("share"):
            u.click_text("message:undo")
            check(u.wait_for(lambda: who(pid) == {"bob": "edit"}, 15), "2: Undo gives bob the plan back", who(pid))
            check(who(bid) == {}, "2: and not the budget", who(bid))
            check(share().get("summary") == "Adding 1", "2: the window is still there after Undo", share())
            # 3. A Save that never got through is said in its own window, and the next one works.
            f = Held(u, "POST", f"/files/{bid}/sharing", fail=True)
            u.click_text("share: save")
            f.wait()
            check(share().get("busy") is True, "3: the window waits for its own answer", share())
            f.go()
            check(share().get("error") and share().get("busy") is False, "3: the error stands in the window", share())
            check(who(bid) == {}, "3: nothing was saved", who(bid))
            u.click_text("share: save")
            check(u.wait_for(lambda: who(bid) == {"bob": "view"}, 15), "3: the next Save works", who(bid))
            check(u.wait_for(lambda: not u.snapshot("share"), 10), "3: and closes the window", share())

        # 4. The same in the Members window of two shared drives.
        team, kids = unique_name("team"), unique_name("kids")
        ids = {}
        for d in (team, kids):
            v = api("POST", "api/drives", {"name": d})
            ids[d] = v["id"]
            now = api("GET", f"api/drives/{v['id']}")
            api("PUT", f"api/drives/{v['id']}/members", {"members": [["ada", "manager"], ["bob", "viewer"]], "version": now["version"]})

        def members(d):
            return {m["username"]: m["role"] for m in api("GET", f"api/drives/{ids[d]}")["members"]}

        def in_members():
            return "share: save" in U.targets(u)

        def open_members(d):
            # The folder list scrolls by itself: a row below its edge has a place, but the menu under the list takes the click.
            t = U.targets(u)
            u.click_text(f"drive:tree:row:d:+{ids[d]}", clip=(0, t["Find a folder"][1] + 35, 290, t["drive:recent"][1] - 85))
            setup(u.wait_for(lambda: "drive:bar:members-button" in U.targets(u), 20), "the shared drive opens", sorted(U.targets(u))[:60])
            u.click_text("drive:bar:members-button")
            setup(u.wait_for(lambda: "share: role bob" in U.targets(u), 20), "the Members window loads", sorted(U.targets(u))[:60])

        drive()
        if f"drive:tree:row:d:+{ids[team]}" not in U.targets(u):
            u.click_text("drive:tree:toggle:h:drives")
        open_members(team)
        a = Held(u, "PUT", f"/drives/{ids[team]}/members")
        remove_bob()
        u.click_text("share: save")
        a.wait()
        u.key("Escape")
        u.click_text("Discard")
        setup(u.wait_for(lambda: not in_members(), 10), "the Members window closes")
        open_members(kids)
        remove_bob()
        a.go()
        both = (members(team), members(kids))
        check(in_members(), "4: the other drive's Members window stays open", sorted(U.targets(u))[:60])
        check(team in bar(), "4: the bar says which drive was saved", bar())
        check(both == ({"ada": "manager"}, {"ada": "manager", "bob": "viewer"}), "4: only the first drive was saved", both)
        u.shot(f"{browser}-4-members")
        if in_members():
            u.click_text("share: save")
            check(u.wait_for(lambda: members(kids) == {"ada": "manager"}, 15), "4: Save in the other window removes bob there", members(kids))

        # Smoke: the page still takes clicks, letters and the wheel.
        drive()
        check(U.drive_search(u, plan[:-4]) == [f"item:{plan}"], "smoke: the search finds the file")
        u.pg.mouse.move(640, 500)
        u.pg.mouse.wheel(0, 300)
        u.pg.wait_for_timeout(500)
        check(f"item:{plan}" in U.targets(u), "smoke: the list is still there after the wheel")


main("firefox" if os.environ.get("SBK_BROWSER") == "firefox" else "chromium")
print("FAILED: " + "; ".join(FAILS) if FAILS else "ALL PASS", flush=True)
sys.exit(1 if FAILS else 0)
