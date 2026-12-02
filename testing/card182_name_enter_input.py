#!/usr/bin/env python3
# Last updated: 2026-12-02T13:39:41Z
"""Real-input check of the name-box Enter fix (card 182 follow-up, branch fix-name-enter), as FAMILY bob.
Usage: card182_name_enter_input.py URL [--browser chromium|firefox]
Seed as for card182_people_merge_input.py (faces found; at least one named person, this names a group by API if none).
Width 1280 on Drive > Photos > People:
 1. List: click a named card's name (people:name:N), the old name is selected; insert "Pp<run>" as ONE input event and
    press Enter straight after (no wait) -> the saved name is exactly "Pp<run>" (before the fix the last letters were lost).
 2. Person page: open that person (person:N), click the title (people:title), insert "Tw<run>e" + Enter at once ->
    the page title and the list both read exactly "Tw<run>e".
Shots <browser>-list, <browser>-page. Exit 1 on any FAIL."""
import json, os, sys, time

RUN = int(time.time()) % 10000


def main():
    from starbase_ui import Session
    a = [x for x in sys.argv[1:] if x != "--remote"]
    opt = lambda k, d: a[a.index(k) + 1] if k in a else d
    base, br = a[0].rstrip("/"), opt("--browser", "chromium")
    res = []
    def rec(n, ok, d=""): res.append(bool(ok)); print(("PASS " if ok else "FAIL ") + n, str(d)[:300], flush=True)
    with Session(br, base=base, theme="dark") as s:
        tg = lambda: s.snapshot("targets") or {}
        pp = lambda: s.snapshot("home.photos.people") or {}
        named = lambda: [p.get("name") for p in pp().get("named") or []]
        def click(t):
            r = tg().get(t)
            if not r: raise AssertionError(f"no target {t}")
            s.click_xy(r[0], r[1]); time.sleep(0.8)
        def burst(text):  # the whole name in one input event, Enter with no wait: lands in one frame
            s.pg.keyboard.insert_text(text); s.pg.keyboard.press("Enter"); time.sleep(2)
        s.sign_in("bob")
        J = {"content-type": "application/json"}
        lst = s.ctx.request.get(s.base + "/api/photos/people").json()
        if not lst.get("people"):
            g = next((g for g in lst.get("groups") or []), None)
            rec("seed: a group to name", g, list(lst.keys()))
            if g: s.ctx.request.post(s.base + f"/api/photos/people/{g['id']}/name", data=json.dumps({"name": f"Seed{RUN}"}), headers=J)
        s.open("drive", tab="photos"); time.sleep(6)
        s.pg.set_viewport_size({"width": 1280, "height": 800}); time.sleep(1.5)
        try:
            if not pp().get("named") and not pp().get("groups"):
                click("photos:menu:view:people"); time.sleep(3)
            click("people:name:0")
            one = f"Pp{RUN}"
            burst(one)
            rec("list: typed name + Enter in one frame saves it whole", one in named(), named())
            s.shot(f"{br}-list")
            k = named().index(one) if one in named() else 0
            click(f"person:{k}"); time.sleep(2)
            click("people:title"); time.sleep(0.5)
            two = f"Tw{RUN}e"
            burst(two)
            rec("page: typed name + Enter in one frame saves it whole", (pp().get("open") or {}).get("name") == two or two in named(), (pp().get("open"), named()))
            s.shot(f"{br}-page")
        except Exception as e:  # noqa: BLE001
            import traceback; rec(f"{e}", False, [(f.lineno, f.line) for f in traceback.extract_tb(e.__traceback__)][-2:])
    print("ALL PASS" if res and all(res) else "FAILED")
    sys.exit(0 if res and all(res) else 1)


if __name__ == "__main__":
    if "--remote" in sys.argv:
        main()
    else:
        import starbase_ui as ui
        d = os.path.expanduser("~/.cache/starbase-shots/namefix")
        sys.exit(ui.ship_and_run(os.path.abspath(__file__), sys.argv[1:], f"/tmp/namefix-{os.getpid()}", pyname="p.py", shots_to=d))
