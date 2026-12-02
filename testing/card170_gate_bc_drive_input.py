#!/usr/bin/env python3
# Last updated: 2026-12-02T07:03:39Z
"""Real-input check, card 170 mockup gate B + C, the DRIVE steps (card170_gate_b_input.py 1-3, card170_gate_c_input.py 1).
Seed first: testing/card170_seed.py URL (and URL uni). ada can only view bob's "Bob trip".
Usage: card170_gate_bc_drive_input.py URL [--browser chromium|firefox]
Checks (test hook; a missing field or target is a FAIL):
  B1 1280: in "Bob trip" (view only) tree.view_only is true, New is greyed: hovering drive:menu:new shows a tooltip,
     clicking it opens nothing (no "New folder" target appears).
  B2 960: in an own folder (Holidays) drive:share is wider than 60 (the word shows); 640: narrower than 50 (icon).
  B3 1280: two files put in the Bin, Bin view: bin:meta and bin:empty on one line (|dy| < 8), Empty bin right of it.
  C1 960: an added folder whose read fails (simulated: the list gains ada/starbase-mounts/Music, its read aborts):
     empty == "unreachable", targets drive:unreachable + :retry, no head count/switch; Try again with the read
     answering reads it again (empty no longer "unreachable"). Dropped "#/files/ada/nope says missing":
     Drive has no address-bar folder route, so that check never measured the app.
  (smoke: card170_drive_menu_input.py)"""
import os, sys, time
sys.path.insert(0, os.path.expanduser("~/.claude/tools"))
from starbase_ui import Session

MUSIC = "ada/starbase-mounts/Music"


def main():
    a = [x for x in sys.argv[1:] if x != "--remote"]
    opt = lambda k, d: a[a.index(k) + 1] if k in a else d
    base, br = a[0], opt("--browser", "chromium")
    res = []
    def rec(n, ok, d=""): res.append(bool(ok)); print(("PASS " if ok else "FAIL ") + n, d, flush=True)
    try:
        with Session(br, base=base, theme="light") as s:
            tg = lambda: s.snapshot("targets") or {}
            sz = lambda k: (s.snapshot("target_sizes") or {}).get(k)
            home = lambda: s.snapshot("home") or {}
            tree = lambda: home().get("tree") or {}
            def go(w, h, hash_=""):
                s.open("drive", path="/?test" + hash_); s.pg.set_viewport_size({"width": w, "height": h}); time.sleep(4)
            def open_row(want):
                for _ in range(3):
                    row = next((k for k in tg() if k.startswith("drive:tree:row:") and k.endswith(want)), None)
                    if row and "drive:tree:find" not in tg():  # few top rows (bob): no Find box, wheel the tree to the row
                        for _ in range(40):
                            c, z = tg().get("drive:menu:folders"), (s.snapshot("target_sizes") or {}).get("drive:menu:folders")
                            assert c and z, "no drive:menu:folders target"
                            y0, y1 = c[1] - z[1] / 2 + 6, c[1] + z[1] / 2 - 6; r = tg().get(row)
                            if r and y0 <= r[1] <= y1: break
                            s.pg.mouse.move(c[0], c[1]); s.pg.mouse.wheel(0, 150 if not r or r[1] > y1 else -150); time.sleep(0.5)
                        s.click_text(row, clip=(c[0] - z[0] / 2, y0, c[0] + z[0] / 2, y1)); time.sleep(3); return row
                    if row:
                        s.click_text("drive:tree:find"); s.pg.keyboard.type(want.split("/")[-1], delay=40); time.sleep(1.5)
                        row = next((k for k in tg() if k.startswith("drive:tree:row:") and k.endswith(want)), row)
                        s.click_text(row); time.sleep(3); return row
                    time.sleep(2)
                return None
            # B1 New greyed in a view-only folder: ada owns the server (may edit every folder), so this signs in as bob
            # and opens "Ada trip", which ada shares with him as Can view (the 'From ada · Can view' row, not Everyone's).
            s.sign_in("bob")
            go(1280, 800)
            row = open_row("Ada trip")
            rec("B1 Ada trip (shared with bob, Can view) opened", row and ":e:" not in row
                and (tree().get("selected") or "").endswith("Ada trip"), (row, tree().get("selected")))
            rec("B1 view_only true", tree().get("view_only") is True, tree().get("view_only"))
            n = tg().get("drive:menu:new")
            rec("B1 New target present", n is not None, n)
            if n:
                s.pg.mouse.move(n[0], n[1]); time.sleep(2)
                tt = s.snapshot("tooltips")
                rec("B1 hovering greyed New shows a tooltip", (tt or 0) >= 1, tt)
                s.shot("b1-new-greyed")
                s.pg.mouse.click(n[0], n[1]); time.sleep(1.5)
                opened = [k for k in tg() if "New folder" in k or k.startswith("new:")]
                rec("B1 clicking greyed New opens nothing", not opened, opened[:4])
                s.key("Escape")
            s.sign_in("ada")
            # B2 Share word at 960, icon at 640
            for w, h in ((960, 720), (640, 480)):
                go(w, h); open_row("Holidays")
                z = sz("drive:share")
                ok = z is not None and (z[0] > 60 if w == 960 else z[0] < 50)
                rec(f"B2 {w}: Share {'word' if w == 960 else 'icon'}", ok, z)
                if w == 960:
                    s.shot("b2-share-960")
            # B3 Bin header
            go(1280, 800)
            got = s.pg.evaluate("""async () => { const ids = [];
                for (const n of ['bin-a.txt', 'bin-b.txt']) {
                  const r = await fetch('api/files?folder=ada&as_is=1&name=' + n + Date.now(), {method: 'POST', body: 'x'});
                  const j = await r.json(); ids.push(j.id || (j.file && j.file.id)); }
                for (const id of ids) await fetch('api/files/' + id, {method: 'DELETE'});
                return ids; }""")
            rec("B3 two files put in the Bin", len([i for i in got if i]) == 2, got)
            go(1280, 800); s.click_text("drive:menu:view:bin"); time.sleep(3)
            m, e = tg().get("bin:meta"), tg().get("bin:empty")
            rec("B3 bin:meta + bin:empty present", m and e, (m, e))
            if m and e:
                rec("B3 Empty bin on the meta line, right of it", abs(m[1] - e[1]) < 8 and e[0] > m[0], (m, e))
            rec("B3 bin count >= 2", (home().get("bin_count") or 0) >= 2, home().get("bin_count"))
            s.shot("b3-bin")
            # C1 unreachable added folder
            mode = {"ok": False}
            def once(fn, *a, **k):  # each route is handled exactly once; a request the page already dropped
                try:                # (navigation, retry) must not crash the run with "Route is already handled!"
                    fn(*a, **k)
                except Exception as ex:
                    if "already handled" not in str(ex): raise
            def route(r):
                try:
                    _route(r)
                except Exception as ex:
                    if "already handled" not in str(ex): raise
            def _route(r):
                u = r.request.url
                if "folder=" in u and "starbase-mounts" in u:
                    if not mode["ok"]:
                        return once(r.abort)
                    rr = r.fetch(url=u.split("?")[0] + "?folder=ada%2FHolidays"); return once(r.fulfill, response=rr)
                if "folder=" in u or r.request.method != "GET":
                    return once(r.continue_)
                rr = r.fetch()
                try:
                    body = rr.json()
                except Exception:
                    return once(r.fulfill, response=rr)
                body["extra_folders"] = (body.get("extra_folders") or []) + [MUSIC]
                once(r.fulfill, response=rr, json=body)
            s.pg.route("**/api/files*", route)
            go(960, 720); row = open_row("Music")
            for _ in range(20):  # the aborted read answers on its own time (Firefox: still "loading" after 2 s)
                if home().get("empty") != "loading": break
                time.sleep(0.5)
            hs = home(); hd = (hs.get("tree") or {}).get("head") or {}
            rec("C1 Music row opened", row is not None, row)
            rec("C1 empty == unreachable", hs.get("empty") == "unreachable", hs.get("empty"))
            rec("C1 unreachable page + Try again targets", "drive:unreachable" in tg() and "drive:unreachable:retry" in tg())
            # what is DRAWN (targets), not the hook's "head" block: that one still describes the switch/chip the
            # header would show, while the error page draws neither (seen in c1-unreachable-960.png)
            drawn = sorted(k for k in tg() if k.startswith(("drive:head:", "drive:scope:")))
            rec("C1 header drawn: title only (no count, no switch, no chip)", drawn == ["drive:head:title"], drawn)
            rec("C1 My files crumb drawn above the title (drive:crumb:0)", "drive:crumb:0" in tg(), sorted(k for k in tg() if k.startswith("drive:crumb")))
            rec("C1 crumbs My files ... Music", (hs.get("crumbs") or [None])[0] == "My files" and (hs.get("crumbs") or [""])[-1] == "Music", hs.get("crumbs"))
            s.shot("c1-unreachable-960")
            mode["ok"] = True
            s.click_text("drive:unreachable:retry"); time.sleep(3)
            e = home().get("empty"); rec("C1 Try again reads it again", e != "unreachable", e)
            mode["ok"] = False
            try:
                s.pg.unroute_all(behavior="ignoreErrors")  # waits out in-flight handlers, ignores their errors
            except TypeError:
                s.pg.unroute("**/api/files*")
    except Exception as ex:  # no silent stop: a crash is a FAIL line and the summary still prints
        rec("script ran to the end", False, repr(ex)[:300])
    print(f"{sum(res)}/{len(res)} pass"); print("ALL PASS" if all(res) else "FAILS")
    sys.exit(0 if all(res) else 1)


if __name__ == "__main__":
    if "--remote" in sys.argv:
        main()
    else:  # run on CT105 under xvfb (no playwright here); shots come back to ~/.cache/starbase-shots/c170-gatebc
        import starbase_ui as ui
        d = os.path.expanduser("~/.cache/starbase-shots/c170-gatebc")
        sys.exit(ui.ship_and_run(os.path.abspath(__file__), sys.argv[1:], f"/tmp/c170-gatebc-{os.getpid()}", pyname="p.py", shots_to=d))
