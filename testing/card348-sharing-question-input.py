#!/usr/bin/env python3
"""Card 348 browser check, two people: a "Stop sharing?" question goes away with the file it was asked for.
Run per browser with the shared browser kit (SBK_BROWSER=chromium|firefox).
Seed: ada's folder is shared with bob (can change); Plans and Menu in it are each shared with bob too.
Real clicks: ada opens Plans' Sharing panel and asks to stop sharing it; bob deletes Plans; ada opens Menu's panel. No
question may be there and no sharing change may be sent. Controls: the question does show for Plans before the delete, and
asked for Menu itself, Yes sends one change to Menu's own address and Menu is no longer shared. Exit 1 on any FAIL."""
import json, os, sys, time
from urllib.parse import quote
import starbase_ui as U
from starbase_browser import session, _store_js, _login, J

NEEDS = {"binds": [], "seed": None, "features": [], "users": ["ada", "bob"]}
YES = "sharing:confirm:ok"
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


def wait(p, fn, secs=40):
    end = time.time() + secs
    while time.time() < end:
        v = fn()
        if v:
            return v
        p.wait_for_timeout(400)
    return None


def main():
    b = os.environ.get("SBK_BROWSER") or "chromium"
    with session(browser=b, verify_theme=False) as s:
        with U.setup_phase("seed and open"):
            def person(user, pw):
                c = s.browser.new_context(color_scheme="dark", viewport={"width": 1300, "height": 900})
                c.add_init_script(_store_js(True))
                _login(c, s.base, user, pw)
                return c

            ada, bob = person("ada", "adapassword"), person("bob", "bobspassword")

            def call(c, method, path, body=None, raw=None):
                r = c.request.fetch(s.base + path, method=method, headers=J if raw is None else {}, data=json.dumps(body) if raw is None else raw)
                assert r.status in (200, 201), (method, path, r.status, r.text()[:200])
                return r

            tag = s.unique("c348o")
            folder = call(ada, "POST", f"/api/folders?path=ada&name={quote(tag)}", {}).json()["path"]
            plans, menu = f"{tag}-Plans.txt", f"{tag}-Menu.txt"
            ids = {n: call(ada, "POST", f"/api/files?folder={quote(folder)}&name={quote(n)}&as_is=1", raw=n.encode()).json()["id"] for n in (plans, menu)}
            call(ada, "POST", f"/api/folders/sharing?path={quote(folder)}", {"people": {"bob": "edit"}})
            for i in ids.values():
                call(ada, "POST", f"/api/files/{i}/sharing", {"people": {"bob": "edit"}})

            def with_whom(name):
                f = [f for f in call(ada, "GET", "/api/files").json()["files"] if f["name"] == name]
                return sorted(x["username"] for x in ((f[0].get("sharing") or {}).get("people") or [])) if f else None

            assert with_whom(plans) == ["bob"] and with_whom(menu) == ["bob"], (with_whom(plans), with_whom(menu))
            p = ada.new_page()
            sent = []
            p.on("request", lambda r: r.method == "POST" and "/sharing" in r.url and sent.append(r.url))
            s.goto("/?test", page=p)
            wait(p, lambda: "item:" + tag in targets(p))
            U.context_menu(p, tag, "Open")
            assert wait(p, lambda: "item:" + plans in targets(p) and "item:" + menu in targets(p)), sorted(targets(p))[:20]

        def shot(n):
            f = os.path.join(s.shots, f"c348o-{b}-{n}.png"); p.screenshot(path=f); print("shot", f, flush=True)

        def panel(name):
            U.context_menu(p, name, "Details")
            U.click_target(p, "details tab Sharing")
            check(wait(p, lambda: f"sharing:stop:{ids[name]}" in targets(p)), "the panel shows the Sharing tab of", name)

        panel(plans)
        U.click_target(p, f"sharing:stop:{ids[plans]}")
        check(wait(p, lambda: YES in targets(p)), "control: the question shows for Plans"); shot("asked")
        call(bob, "DELETE", f"/api/files/{ids[plans]}")
        check(with_whom(plans) is None, "bob deleted Plans")
        check(wait(p, lambda: "item:" + plans not in targets(p) and not home(p).get("panel_open")), "ada's list lost Plans and its panel closed")
        check(YES not in targets(p), "the question went with it")
        panel(menu)
        p.wait_for_timeout(1500); shot("menu")
        check(YES not in targets(p), "opening Menu asks nothing")
        check(sent == [], "no sharing change was sent", sent)
        check(with_whom(menu) == ["bob"], "Menu is still shared with bob", with_whom(menu))
        # Control: the same reads do see it when she asks for Menu herself.
        U.click_target(p, f"sharing:stop:{ids[menu]}")
        check(wait(p, lambda: YES in targets(p)), "control: the question shows for Menu")
        U.click_target(p, YES)
        check(wait(p, lambda: with_whom(menu) == []), "control: Yes stops sharing Menu", with_whom(menu))
        check(len(sent) == 1 and f"/files/{ids[menu]}/sharing" in sent[0], "control: one change, to Menu's own address", sent)
        ada.close(); bob.close()
    print("SBK result", "FAIL" if FAILS else "PASS", FAILS, flush=True)
    sys.exit(1 if FAILS else 0)


main()
