#!/usr/bin/env python3
"""Card 349 real input: a page that something before the server answers with 200 is never taken for a change that was done.
Each case does it once while the page answers in place of the server (WANTED: told that it didn't work and why; the server has
what it had) and once more when the server answers again (WANTED: done).
  remove, role, linkoff : Share window: a person removed, a role changed, "anyone with the link" turned off
  shareundo             : the message's Undo after a Save in Share
  bin, binundo          : Drive, Move to bin, and its Undo
  rename                : Drive, Rename
Run through the browser kit (SBK_BASE / SBK_BROWSER, one browser per run); args: [case,case]."""
import json, os, re, secrets, sys, time, traceback
import starbase_ui as U

NEEDS = {"binds": [], "seed": None, "features": [], "users": ["ada", "bob"]}
FOREIGN = "something other than Starbase answered"
CASES = ["remove", "role", "linkoff", "shareundo", "bin", "binundo", "rename"]


class Page:
    """While `on`, every request that changes something is answered by a sign-in page and never reaches the server."""

    def __init__(self, s):
        self.on, self.met = False, []
        s.pg.route("**/api/**", self.meet)

    def meet(self, route):
        r = route.request
        if self.on and r.method != "GET":
            self.met.append((r.method, r.url.split("?")[0].split("/api/")[1]))
            return route.fulfill(status=200, body="<html>Sign in</html>", headers={"content-type": "text/html"})
        return route.continue_()


def run(s, case, res):
    # Asked by a session of her own: nothing answers in its place.
    me = s.pw.request.new_context()

    def api(method, path, body=None, data=None):
        r = me.fetch(f"{s.base}/{path}", method=method, data=json.dumps(body) if body is not None else data,
                     headers={"content-type": "application/json"} if body is not None else {})
        s.need(r.status < 300, f"{method} {path.split('?')[0]}", (r.status, r.text()[:200]))
        return r.json()

    stem = "c349n-" + secrets.token_hex(4)
    name = stem + ".csv"
    with s.setup():
        api("POST", "api/login", {"username": "ada", "password": "adapassword"})
        fid = api("POST", f"api/files?name={name}&as_is=1&folder=ada", data=b"a,b\n1,2\n")["id"]
        api("POST", f"api/files/{fid}/sharing", {"people": {"bob": "edit"}, "link": "view"})
        page = Page(s)
        s.open("drive")
        s.pg.wait_for_timeout(2000)
        U.drive_search(s, stem)
        s.need(s.wait_for(lambda: f"item:{name}" in U.targets(s), 40), "the file is listed")

    def shared():
        v = api("GET", f"api/files/{fid}/sharing")
        return {p["username"]: p["role"] for p in v["people"] if p["role"] != "owner"}, v.get("link")

    names = lambda: sorted(f["name"] for f in api("GET", "api/files")["files"] if f["id"] == fid or stem in f["name"])  # noqa: E731
    share = lambda: s.snapshot("share") or {}  # noqa: E731
    bar = lambda: str((s.snapshot("message_bar") or {}).get("text") or "")  # noqa: E731
    told = lambda: " | ".join([str(share().get("error") or ""), bar(), str(s.snapshot("home.error") or ""), str((s.snapshot("snackbar") or ""))])  # noqa: E731
    undo = lambda: "message:undo" in U.targets(s)  # noqa: E731

    def refused(what, state, before):
        res["the page answered"] = bool(s.wait_for(lambda: page.met, 15, 0.1))
        res["says why it didn't work"] = bool(s.wait_for(lambda: FOREIGN in told(), 8, 0.1))
        print(f"  {what}: told:", told()[:400], "/ answered by the page:", page.met, flush=True)
        s.shot(f"{case}-told")
        res["nothing changed on the server"] = state() == before
        page.on = False

    if case in ("remove", "role", "linkoff", "shareundo"):
        with s.setup():
            before = shared()
            s.need(before[0] == {"bob": "edit"} and before[1], "bob and the link", before)
            U.context_menu(s, name, "Share\u2026")
            s.need(s.wait_for(lambda: share().get("loaded"), 20), "the Share window is loaded", share())
            if case == "linkoff":
                s.click_text("share: general")
                opts = lambda: [t for t in U.targets(s) if t.startswith("share: general ")]  # noqa: E731
                s.need(s.wait_for(opts, 5), "its choices")
                off = [t for t in opts() if t.split()[-1] not in ("view", "comment", "edit")]
                s.need(len(off) == 1, "one choice for no link", opts())
                s.click_text(off[0])
            else:
                s.click_text("share: role bob")
                s.click_text("share: option bob " + ("view" if case == "role" else "remove"))
            s.need(share().get("summary"), "a change is picked", share())
        done = {"remove": lambda: "bob" not in shared()[0], "shareundo": lambda: "bob" not in shared()[0],
                "role": lambda: shared()[0] == {"bob": "view"}, "linkoff": lambda: shared()[1] in (None, "none", "")}[case]
        if case != "shareundo":
            picked, page.on = share().get("summary"), True
            s.click_text("share: save")
            refused("Save", shared, before)
            res["the window stays with what was picked"] = share().get("summary") == picked and not share().get("busy")
            res["no message that it was done"] = not undo()
            s.click_text("share: save")
            res["then it is done"] = bool(s.wait_for(done, 15))
            res["and the window closes"] = bool(s.wait_for(lambda: not s.snapshot("share"), 10))
            return
        with s.setup():
            s.click_text("share: save")
            s.need(s.wait_for(lambda: done() and undo(), 15), "bob is removed, Undo is there", bar())
            now = shared()
        page.on = True
        s.click_text("message:undo")
        refused("Undo", shared, now)
        res["Undo is offered again"] = bool(s.wait_for(undo, 5))
        s.click_text("message:undo")
        res["then it is undone"] = bool(s.wait_for(lambda: shared() == before, 15))
        return

    listed = lambda: f"item:{name}" in U.targets(s)  # noqa: E731
    if case == "rename":
        def type_it():
            U.context_menu(s, name, "Rename")
            s.pg.wait_for_timeout(1000)
            s.pg.keyboard.press("Control+a")
            s.pg.keyboard.type(stem + "-new.csv", delay=30)
            s.pg.keyboard.press("Enter")
        page.on = True
        type_it()
        refused("Rename", names, [name])
        s.pg.keyboard.press("Escape")
        res["the file is listed by its old name"] = bool(s.wait_for(listed, 20))
        type_it()
        res["then it is renamed"] = bool(s.wait_for(lambda: names() == [stem + "-new.csv"], 15))
        return
    if case == "bin":
        page.on = True
        U.context_menu(s, name, "Move to bin")
        refused("Move to bin", names, [name])
        res["the file is still listed"] = bool(s.wait_for(listed, 20))
        U.context_menu(s, name, "Move to bin")
        res["then it is in the bin"] = bool(s.wait_for(lambda: names() == [], 15))
        return
    with s.setup():
        U.context_menu(s, name, "Move to bin")
        s.need(s.wait_for(lambda: names() == [] and undo(), 20), "it is in the bin, Undo is there", bar())
    page.on = True
    s.click_text("message:undo")
    refused("Undo", names, [])
    res["Undo is offered again"] = bool(s.wait_for(undo, 8))
    s.click_text("message:undo")
    res["then it is back"] = bool(s.wait_for(lambda: names() == [name], 15))
    res["and listed"] = bool(s.wait_for(listed, 20))


def main():
    br = os.environ.get("SBK_BROWSER", "chromium")
    pos = [a for a in sys.argv[1:] if re.fullmatch(r"[a-z,]+", a) and a not in ("chromium", "firefox")]
    fails = 0
    for case in pos[0].split(",") if pos else CASES:
        res = {}
        try:
            with U.Session(br, base=os.environ.get("SBK_BASE"), outdir=os.environ.get("SBK_SHOTS", "shots")) as s:
                with s.setup():
                    s.sign_in("ada")
                run(s, case, res)
        except Exception as e:
            traceback.print_exc()
            res["error"] = False
            print(f"  [{br}] {case}: {type(e).__name__}: {str(e)[:300]}", flush=True)
        ok = bool(res) and all(res.values())
        print(f"{'PASS' if ok else 'FAIL'} [{br}] {case} {res}", flush=True)
        fails += not ok
        time.sleep(1)
    sys.exit(1 if fails else 0)


if __name__ == "__main__":
    main()
