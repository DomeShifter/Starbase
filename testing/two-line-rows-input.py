#!/usr/bin/env python3
# Last updated: 2026-11-30T21:00:00Z
"""Real-input check for card 139 (two-line list rows centred, list card edge not cut off) + smoke (card 109).
Run:  two-line-rows-input.py http://<host>:<port> [--browser chromium|firefox] [--user NAME] [--explore]
For Settings > Photos > Photos folders and Settings > Folders, at 1280 and 640 wide, light and dark:
every `<row>:words` target (name + path block) must sit within 1 px of its row centre.
Shots go to shots/<browser>-<page>-<theme>-<width>.png: LOOK: name and path level with icon and buttons,
the card's bottom edge and rounded corners drawn in full under the last row.
Smoke: click into the main content, type, wheel-scroll, each must take effect."""
import os, sys, time
sys.path.insert(0, os.path.expanduser("~/.claude/tools"))
import starbase_ui as ui


def rows(snap):
    t = snap.get("targets", snap)
    return t, [k for k in t if k.endswith(":words") and k[:-6] in t]


def main():
    a = sys.argv[1:]; base = a[0]; br = a[a.index("--browser") + 1] if "--browser" in a else "chromium"
    user = a[a.index("--user") + 1] if "--user" in a else "ada"
    res = []
    def rec(n, ok, d=""): res.append(ok); print(("PASS " if ok else "FAIL ") + n, d, flush=True)
    S = ui.Session(br, base=base); S.sign_in(user)
    S.open("drive"); time.sleep(2)
    # needs the Media bind mount (testing/photos-mount-nested-setup.sh, N=32 variant); a second folder per list with a path under its name = a two-line row (the first, the home folder, is one line)
    F = "async([m,u,b])=>{const r=await fetch(u,{method:m,headers:{'Content-Type':'application/json'},body:b?JSON.stringify(b):undefined});return r.status}"
    for kind in ("drive", "photos"):
        print("add", kind, S.pg.evaluate(F, ["POST", "api/library-paths/" + kind, {"path": "ada/starbase-mounts/Media/Images/Avatars & Profile Pics"}]), flush=True)
    S.pg.reload(); S.open("drive"); time.sleep(2)
    def tg(): return (S.snapshot() or {}).get("targets") or {}
    def opn():
        S.click_text("account:avatar", button=3)
        assert S.wait_for(lambda: tg().get("appearance:now"), secs=8), "Settings did not open"
    def tab(n):
        S.click_text("tab:" + n); time.sleep(1.5)
    opn()
    if "--explore" in a:
        for n in ("Appearance", "Photos", "Folders"):
            tab(n); t, r = rows(S.snapshot() or {})
            print(n, "rows", r[:6], "keys", [k for k in t if k.startswith("settings")][:20], flush=True); S.shot("explore-" + n)
        S.close(); return
    for dark in (False, True):
        tab("Appearance")
        if bool((S.snapshot("account") or {}).get("dark")) != dark:
            S.click_text("appearance:now"); time.sleep(1)
        for w in (1280, 640):
            S.pg.set_viewport_size({"width": w, "height": 800}); time.sleep(1.5)
            for n in ("Folders",):  # Photos folders and Drive folders both sit on this tab
                tab(n); t, r = rows(S.snapshot() or {})
                lbl = f"{br} {n} {w} {'dark' if dark else 'light'}"
                rec(lbl + ": rows found (>=2)", len(r) >= 2, str(len(r)))
                for k in r:
                    off = t[k][1] - t[k[:-6]][1]
                    rec(f"  centred {k}", abs(off) <= 1.0, f"{off:+.1f} px")
                S.shot(f"{br}-{n}-{'dark' if dark else 'light'}-{w}")
                S.pg.mouse.move(w // 2, 400); S.pg.mouse.wheel(0, 3000); time.sleep(0.8)
                S.shot(f"{br}-{n}-{'dark' if dark else 'light'}-{w}-bottom")
                S.pg.mouse.wheel(0, -3000); time.sleep(0.5)
    # smoke: wheel-scroll moved the dialog (rows' y changed), click took effect (tab switched), typing in a field
    S.pg.set_viewport_size({"width": 1280, "height": 800}); time.sleep(1); tab("Folders")
    y0 = [v[1] for k, v in tg().items() if k.endswith(":words")][:1]
    S.pg.mouse.move(640, 400); S.pg.mouse.wheel(0, 400); time.sleep(0.8)
    y1 = [v[1] for k, v in tg().items() if k.endswith(":words")][:1]
    rec("smoke: wheel-scroll moves content", bool(y0 and y1 and abs(y0[0] - y1[0]) > 5), f"{y0} -> {y1}")
    tab("Photos"); rec("smoke: click switched tab", "settings:photos-enabled" in tg(), "Photos tab content missing")
    # smoke on the main content: close Settings, type in Drive search (list filters), wheel-scroll the file list; Photos (always dark) shot
    S.key("Escape"); time.sleep(1)
    files = lambda: ((S.snapshot() or {}).get("home") or {}).get("files") or []
    n0 = len(files()); S.click_text("drive:search"); S.pg.keyboard.type("Budg", delay=30); time.sleep(1.2)
    names = [f["name"] for f in files()]
    rec("smoke: typing in Drive search filters the list", bool(names) and len(names) < n0 and all("budg" in n.lower() for n in names), f"{n0} -> {names}")
    S.pg.keyboard.press("Control+a"); S.pg.keyboard.press("Delete"); time.sleep(0.8)
    S.pg.mouse.move(640, 450); S.pg.mouse.wheel(0, 300); time.sleep(0.5)
    S.open("drive", tab="photos"); time.sleep(3); S.shot(f"{br}-Photos-dark")
    rec("smoke: Photos tab opened", bool((S.snapshot() or {}).get("targets")))
    S.close(); sys.exit(0 if all(res) else 1)


if __name__ == "__main__":
    if "--remote" in sys.argv: sys.argv.remove("--remote"); main()
    else:
        sys.exit(ui.ship_and_run(os.path.abspath(__file__), sys.argv[1:], "/tmp/row139v", shots_to=os.path.expanduser("~/.cache/starbase-shots/row139v")))
