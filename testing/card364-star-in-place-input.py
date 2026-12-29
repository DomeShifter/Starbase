#!/usr/bin/env python3
"""Card 364 real-browser check: a star in Drive shows at once and reads nothing again. A few thousand made-up files, real
right-clicks and menu clicks; requests and bytes are counted from the page's own traffic.
Run: SBK_BROWSER=chromium|firefox ~/.claude/tools/starbase-browser-kit run JOB testing/card364-star-in-place-input.py [--before]
--before: only the numbers, for a build without the change. Exit 1 on any FAIL, 3 when the setup fails."""
import json, os, sys, time
from concurrent.futures import ThreadPoolExecutor
import urllib.request
from urllib.parse import quote
from starbase_browser import session
from starbase_ui import click_target, targets, wait_target

BEFORE = "--before" in sys.argv
B = os.environ.get("SBK_BROWSER") or "chromium"
MANY = 3000
FAILS = []
H = "window.starsheets"


def check(ok, what, d=""):
    print(("PASS " if ok else "FAIL ") + what, str(d)[:300], flush=True)
    if not ok and not BEFORE: FAILS.append(what)
    return ok


def setup(ok, what, d=""):
    if not ok: print("INVALID: setup:", what, str(d)[:300], flush=True); sys.exit(3)


def wait(fn, secs=30, every=0.3):
    end = time.time() + secs
    while time.time() < end:
        v = fn()
        if v: return v
        P.wait_for_timeout(int(every * 1000))
    return None


def home(p=None):
    return (json.loads((p or P).evaluate(f"async () => await {H}.wait({H}.state())")).get("ok") or {}).get("home") or {}
def starred(p=None): return {f["name"] for f in home(p).get("files") or [] if f.get("starred")}


def menu(name, row):
    """A real right-click on a file, then a real click on a row of its menu."""
    click_target(P, "item:" + name, button=3)
    def rect(): return next((m["rect"] for m in home().get("menu") or [] if m["label"] == row), None)
    r = wait(rect, 8)
    setup(r, f"menu row {row}", [m["label"] for m in home().get("menu") or []])
    P.mouse.move((r[0] + r[2]) / 2, (r[1] + r[3]) / 2); P.mouse.down(); P.mouse.up()


class Count:
    """api/ requests of the page while it runs, and the bytes of the answers."""
    def __enter__(self): self.seen = []; P.on("response", self.take); return self
    def take(self, r):
        if "/api/" in r.url: self.seen.append(r)
    def __exit__(self, *a): P.remove_listener("response", self.take)
    def of(self, path): return [r for r in self.seen if r.url.split("?")[0].endswith(path)]
    def bytes(self):
        n = 0
        for r in self.seen:
            try: n += len(r.body())
            except Exception: pass
        return n
    def line(self): return f"{len(self.seen)} requests, {self.bytes()} bytes: " + ", ".join(sorted(r.request.method + " " + r.url.split("/api/")[1].split("?")[0] for r in self.seen))


def shot(name):
    f = os.path.join(S.shots, f"card364-{B}-{name}.png"); P.screenshot(path=f); print("shot", f, flush=True)


with session(browser=B, verify_theme=False) as S:
    api = S.owner_ctx().request
    cookie = "; ".join(f"{c['name']}={c['value']}" for c in S.owner_ctx().cookies())
    def make(i):
        r = urllib.request.Request(f"{S.base}/api/files?folder=ada&name={quote('Letter %04d.txt' % i)}&as_is=1", data=b"letter %d" % i, headers={"Cookie": cookie, "Origin": S.base})
        try: return urllib.request.urlopen(r, timeout=60).status
        except Exception as e: return str(e)
    t = time.time()
    with ThreadPoolExecutor(6) as ex: got = list(ex.map(make, range(MANY)))
    bad = [g for g in got if g not in (200, 201)]
    setup(len(bad) < 10, "files made", bad[:3])
    print(f"{MANY - len(bad)} files made in {time.time() - t:.0f} s", flush=True)

    P = S.owner_ctx().new_page(); S.goto("/?test", page=P)
    P.wait_for_function(f"!!{H}", timeout=180_000)
    setup(wait(lambda: len(home().get("files") or []) > 0, 90), "Drive lists its files")
    if home().get("list") is not False: click_target(P, "Grid")
    P.wait_for_timeout(3000)
    names = sorted((k[5:] for k in targets(P) if k.startswith("item:Letter ")), key=lambda n: tuple(targets(P)["item:" + n][1::-1]))
    setup(len(names) >= 6, "letters on screen", names)
    a, b, c, d, e = names[:5]

    # One star in the grid.
    with Count() as n:
        menu(a, "Star"); t = time.time()
        check(wait(lambda: a in starred(), 20, 0.05), "grid: the star shows", f"{time.time() - t:.2f} s")
        P.wait_for_timeout(4000)
    print("ONE STAR (grid):", n.line(), flush=True)
    check(not n.of("/api/files") and not n.of("/api/usage"), "grid: no list and no storage total")
    shot("1-grid")

    # Three at once, in the list.
    # A choice hides the view buttons.
    P.keyboard.press("Escape"); P.wait_for_timeout(500)
    click_target(P, "List"); P.wait_for_timeout(1500)
    click_target(P, "item:" + b)
    for x in (c, d): click_target(P, "item:" + x, ctrl=True)
    with Count() as n:
        menu(b, "Star")
        check(wait(lambda: {b, c, d} <= starred(), 20, 0.05), "list: three stars show")
        P.wait_for_timeout(4000)
    print("THREE STARS (list):", n.line(), flush=True)
    check(not n.of("/api/files") and not n.of("/api/usage"), "list: no list and no storage total")
    shot("2-list")

    # A rename: the list, but not the storage total.
    P.keyboard.press("Escape"); P.wait_for_timeout(500)
    click_target(P, "item:" + e)
    with Count() as n:
        P.keyboard.press("F2"); P.wait_for_timeout(700)
        P.keyboard.press("ControlOrMeta+a"); P.keyboard.type("Letter renamed.txt"); P.keyboard.press("Enter")
        check(wait(lambda: any(f["name"] == "Letter renamed.txt" for f in home().get("files") or []), 30), "the new name shows")
        P.wait_for_timeout(4000)
    print("RENAME:", n.line(), flush=True)
    check(n.of("/api/files") and not n.of("/api/usage"), "rename: the list, no storage total")
    if BEFORE: sys.exit(0)

    ids = {f["name"]: f["id"] for f in api.get(S.base + "/api/files").json()["files"]}
    def saved(): return {f["name"] for f in api.get(S.base + "/api/files").json()["files"] if f.get("starred")}

    # One of three refused by the server: only that one goes back, with one sentence.
    P.route(f"**/api/files/{ids[c]}/star", lambda r: r.fulfill(status=403, content_type="application/json", body='{"error":"You can only open this."}'))
    click_target(P, "item:" + b)
    for x in (c, d): click_target(P, "item:" + x, ctrl=True)
    menu(b, "Remove star")
    check(wait(lambda: starred() & {a, b, c, d} == {a, c}, 15), "one refused: only that star is back", starred())
    P.wait_for_timeout(700); shot("3-one-refused")
    P.unroute(f"**/api/files/{ids[c]}/star")
    P.keyboard.press("Escape")

    # An older list lands after the star: the list is read before the star and handed over 4 seconds later.
    held = []
    def slow(r): held.append((r, r.fetch()))
    P.route("**/api/files", slow)
    P.evaluate(f"async () => await {H}.wait({H}.run('home:refresh', {{}}))")
    setup(wait(lambda: held, 20), "a list on its way")
    menu(d, "Star"); P.wait_for_timeout(2500)
    check(d in starred(), "the star shows while the list is on its way")
    for r, res in held: r.fulfill(response=res)
    P.wait_for_timeout(400)
    check(d in starred(), "it is still there just after that older list landed")
    P.unroute("**/api/files"); P.wait_for_timeout(3000)
    check(d in starred(), "and stays")

    # On, off, on without waiting.
    for row in ("Star", "Remove star", "Star"): menu(b, row)
    P.wait_for_timeout(4000)
    check(b in starred() and b in saved(), "on, off, on ends as on, here and on the server")

    # The Starred page; a second tab.
    P2 = S.owner_ctx().new_page(); S.goto("/?test", page=P2); P2.wait_for_function(f"!!{H}", timeout=180_000)
    wait(lambda: a in starred(P2), 60)
    P.bring_to_front()
    click_target(P, "drive:starred"); P.wait_for_timeout(2000); shot("4-starred")
    with Count() as n:
        menu(a, "Remove star")
        check(wait(lambda: "item:" + a not in targets(P), 10), "Starred: it leaves the page")
        P.wait_for_timeout(4000)
    print("STAR OFF (Starred):", n.line(), flush=True)
    check(not n.of("/api/files") and not n.of("/api/usage"), "Starred: no list and no storage total")
    shot("5-starred-one-less")
    print("second tab still shows the old star before its next list:", a in starred(P2), flush=True)
    P2.reload(); P2.wait_for_function(f"!!{H}", timeout=180_000)
    check(wait(lambda: home(P2).get("files") and a not in starred(P2), 60), "a second tab has it at its next list")

print(B, "FAIL " + "; ".join(FAILS) if FAILS else "PASS")
sys.exit(1 if FAILS else 0)
