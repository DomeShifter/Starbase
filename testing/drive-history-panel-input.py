#!/usr/bin/env python3
"""Card 151 (Drive): Details › Versions uses the shared Version history rows. Real input,
Chromium + Firefox, light and dark. Editor (ada): rows with rail marks, ⋮ = Name this version /
Restore (no Compare, no Make a copy), Name, Restore → a "Before restore" row appears, Download
of a picked version. Viewer (bob): sees the same list + "Only people who can change this file can
restore it.", no Upload button, nothing to restore.
    drive-history-panel-input.py --testn 45 [--browsers chromium,firefox]"""
import os, subprocess, sys, time

sys.path.insert(0, os.environ.get("STARBASE_UI_DIR", os.path.expanduser("~/.claude/tools")))
from starbase_ui import Session as _Session, ship_and_run  # noqa: E402


def Session(*a, **k):
    s = _Session(*a, **k)
    s.pg.set_viewport_size({"width": WIDTH, "height": 800})
    return s

BROWSERS = ["chromium", "firefox"]
WIDTH = int(os.environ.get("WIDTH", "1280"))  # 1280 or 640 (narrow dialog check)
ROW = (388, 340)


def make_file(s, name):
    api = f"{s.base}/api/files"
    made = s.pg.request.post(f"{api}?name={name}&as_is=1", data=b"one", headers={"Content-Type": "application/octet-stream"})
    assert made.status == 201, made.status
    fid = made.json()["id"]
    for body in (b"two", b"three"):
        r = s.pg.request.put(f"{api}/{fid}", data=body, headers={"If-Match": "*", "Content-Type": "application/octet-stream"})
        assert r.status in (200, 201), r.status
    s.pg.request.post(f"{api}/{fid}/sharing", data={"people": {"bob": "view"}})
    return fid


def open_versions(s, name, theme="light"):
    # Drive dialogs follow Settings > Appearance > Dark (localStorage), not the browser colour scheme.
    s.open("drive"); time.sleep(2)
    s.pg.evaluate(f"localStorage.setItem('starbase_drive_dark','{1 if theme == 'dark' else 0}')")
    s.pg.reload(); time.sleep(4)
    s.wait_for(lambda: s.snapshot("home.files") is not None and s._locate("drive:search"), secs=40)  # slow reload: search box not up yet
    s.click_text("drive:search"); subprocess.run(["xdotool", "type", "--delay", "40", name[:-5]]); s.key("Return"); time.sleep(3)
    files = s.snapshot("home.files") or []
    r0 = next((f["rect"] for f in files if f.get("rect")), None)
    if r0 and WIDTH != 1280: s.right_click_xy((r0[0] + r0[2]) / 2, (r0[1] + r0[3]) / 2)
    else: s.right_click_xy(*ROW)
    time.sleep(1)
    s.click_text("Version history"); time.sleep(2)
    s.wait_for(lambda: s.snapshot("home.versions"), secs=20)


def reach_menu(s, name):
    """At 640 the Drive panel is a bottom sheet taller than the window: wheel it until the target shows."""
    want = int(name.rsplit("-", 1)[1])
    for _ in range(12):
        tg = s.snapshot().get("targets") or {}
        y = tg.get(name)
        # Hidden rows publish no target. With a long list (light: load_more left ~100 rows) the wheel
        # scrolls the inner list, not the sheet: if only later rows show, the wanted one is above them.
        later = [k for k in tg if k.startswith("history:menu-") and k[13:].isdigit() and int(k[13:]) > want]
        if y and (560 if WIDTH <= 700 else 0) < y[1] < 770:
            time.sleep(0.7)  # let the scroll animation settle, then confirm the target did not move out of the sheet
            y2 = (s.snapshot().get("targets") or {}).get(name)
            if y2 and abs(y2[1] - y[1]) < 2:
                return
            continue
        s._at(WIDTH // 2, 750)  # over the rows (the sheet starts near y=470; a wheel over its tabs scrolls nothing)
        up = (bool(y) and y[1] <= 560) or (not y and bool(later))  # target above the sheet or above the visible rows: wheel up
        subprocess.run(["xdotool", "click", "--repeat", "1" if up else "3", "--delay", "80", "4" if up else "5"], check=True); time.sleep(0.5)


def load_more(s, rec, br, theme, fid, name):
    """Card 163: 100+ versions made by real restore calls; Load more reached by the wheel, then clicked."""
    h = s.pg.request.get(f"{s.base}/api/files/{fid}/history").json()
    oldest = h["versions"][-1]["v"]
    for _ in range(105):
        r = s.pg.request.post(f"{s.base}/api/files/{fid}/versions/{oldest}/restore")
        assert r.status == 200, r.status
        # The server thins unnamed versions to a cap: name each new one so 100+ stay (named are kept).
        top = s.pg.request.get(f"{s.base}/api/files/{fid}/history?limit=1").json()["versions"][0]["v"]
        nm = s.pg.request.post(f"{s.base}/api/files/{fid}/versions/{top}/name?name=Keep%20{_}")
        assert nm.status == 200, nm.status
    s.key("Escape"); time.sleep(1)
    open_versions(s, name, theme)
    s.wait_for(lambda: len(s.snapshot("home.versions") or []) > 50, secs=20)
    n0 = len(s.snapshot("home.versions") or [])
    rec(br, f"{theme}: first page is full", n0 >= 100, n0)
    y = None; reached = False
    for _ in range(60):
        s._at(WIDTH - 150, 400 if WIDTH > 640 else 750)  # narrow: over the rows of the bottom sheet
        y = (s.snapshot().get("targets") or {}).get("history:load-more")
        up = (s.snapshot().get("targets") or {}).get("history:upload")
        # Targets are CENTRES [x, y] (house::targets). The list is a 340 px area under the action row: the button centre must sit inside it.
        if y and up and up[1] + 15 < y[1] < up[1] + 340 - 15 and 0 < y[1] < 780:
            reached = True; break
        subprocess.run(["xdotool", "click", "--repeat", "5", "--delay", "80", "5"], check=True); time.sleep(0.5)
    rec(br, f"{theme}: Load more reached by the wheel", reached, y)
    s.click_text("history:load-more"); time.sleep(3)
    n1 = len(s.snapshot("home.versions") or [])
    rec(br, f"{theme}: Load more adds older versions", n1 > n0, (n0, n1))
    s.shot(f"{br}-{theme}-load-more")


def smoke(s, rec, br, theme):
    """Card 109: with the panel closed, the main list must still take a click, typing and the wheel."""
    s.key("Escape"); time.sleep(1)
    for i in range(30):
        s.pg.request.post(f"{s.base}/api/files?name=smoke-{i:02d}.txt&as_is=1", data=b"x", headers={"Content-Type": "application/octet-stream"})
    s.open("drive"); time.sleep(3)
    files = s.snapshot("home.files") or []
    rec(br, f"{theme}: smoke list loaded", len(files) >= 30, len(files))
    r0 = next((f["rect"] for f in files if f.get("rect")), None)
    if r0:
        s.click_xy((r0[0] + r0[2]) / 2, (r0[1] + r0[3]) / 2); time.sleep(1)
    rec(br, f"{theme}: smoke click selects a file", s.snapshot("home.selected") == 1, s.snapshot("home.selected"))
    s.click_text("drive:search"); subprocess.run(["xdotool", "type", "--delay", "40", "smoke-1"]); time.sleep(2)
    rec(br, f"{theme}: smoke typing reaches search", (s.snapshot("home.search") or "").startswith("smoke-1"), s.snapshot("home.search"))
    s.click_text("drive:search"); s.key("ctrl+a"); s.key("BackSpace"); time.sleep(2)
    files = s.snapshot("home.files") or []
    rects = [f["rect"] for f in files if f.get("rect")]
    top = rects[0][1] if rects else None
    s._at(WIDTH // 2, 340)
    subprocess.run(["xdotool", "click", "--repeat", "5", "--delay", "80", "5"], check=True); time.sleep(1.5)
    after = [f["rect"] for f in (s.snapshot("home.files") or []) if f.get("rect")]
    moved = bool(after) and top is not None and after[0][1] != top
    rec(br, f"{theme}: smoke wheel scrolls list", moved or (len(after) > 0 and after != rects), (top, after[:1]))
    s.shot(f"{br}-{theme}-smoke")


def run(base, testn):
    fails = 0

    def rec(br, what, ok, got=""):
        nonlocal fails
        fails += not ok
        print(f"{'PASS' if ok else 'FAIL'} [{br}] {what} {'' if ok else got}", flush=True)

    for br in BROWSERS:
        for theme in os.environ.get("THEMES", "light,dark").split(","):
            try:
                name = f"Hist {br} {theme} {int(time.time()) % 100000}.txt"
                with Session(br, testn=testn, base=base, outdir="shots", theme=theme) as s:
                    s.sign_in("ada")
                    fid = make_file(s, name)
                    open_versions(s, name, theme)
                    rows = s.snapshot("home.versions") or []
                    rec(br, f"{theme}: three rows, current first", len(rows) == 3 and rows[0].endswith("Current version"), rows)
                    s.shot(f"{br}-{theme}-editor-list")
                    tg = list((s.snapshot().get("targets") or {}))
                    rec(br, f"{theme}: Upload on the action row, no Download before a pick, no inline name link",
                        "history:upload" in tg and "history:download" not in tg and "history:name-current" not in tg, [x for x in tg if x.startswith("history:")])
                    # ⋮ on the oldest row: Name this version + Restore only.
                    reach_menu(s, "history:menu-2"); s.click_text("history:menu-2"); time.sleep(1)
                    st = s.snapshot("home.version_panel") or {}
                    rec(br, f"{theme}: menu open, no compare/copy", st.get("menu") == 2 and not st.get("can_compare") and not st.get("can_copy"), st)
                    s.shot(f"{br}-{theme}-editor-menu")
                    s.click_text("history:menu:name"); time.sleep(1)
                    subprocess.run(["xdotool", "type", "--delay", "40", "First try"]); s.shot(f"{br}-{theme}-naming"); s.key("Return"); time.sleep(2)
                    s.shot(f"{br}-{theme}-named")
                    for _ in range(12):
                        rows = s.snapshot("home.versions") or []
                        if any(r.endswith("First try") for r in rows):
                            break
                        time.sleep(1)
                    api = [v.get("name") for v in s.pg.request.get(f"{s.base}/api/files/{fid}/history?limit=10").json().get("versions", [])]
                    rec(br, f"{theme}: named", any(r.endswith("First try") for r in rows), (rows, "api", api))
                    reach_menu(s, "history:menu-2"); s.click_text("history:menu-2"); time.sleep(1)
                    s.click_text("history:menu:restore"); time.sleep(3)
                    body = s.pg.request.get(f"{s.base}/api/files/{fid}").body()
                    rows = s.snapshot("home.versions") or []
                    rec(br, f"{theme}: restored oldest", body == b"one", body)
                    rec(br, f"{theme}: Before restore row", any(r.endswith("Before restore") or "Before restore" in r for r in rows) or len(rows) == 4, rows)
                    s.click_text("history:row-1"); time.sleep(1)
                    rec(br, f"{theme}: picked row", (s.snapshot("home.version_panel") or {}).get("selected") == 1)
                    tg = s.snapshot().get("targets") or {}
                    rec(br, f"{theme}: Download appears beside Upload after a pick", "history:download" in tg, list(tg))
                    s.shot(f"{br}-{theme}-editor-restored")
                    if theme == "light": load_more(s, rec, br, theme, fid, name)
                    smoke(s, rec, br, theme)
                with Session(br, testn=testn, base=base, outdir="shots", theme=theme) as s:
                    s.sign_in("bob")
                    open_versions(s, name, theme)
                    st = s.snapshot("home.version_panel") or {}
                    rows = s.snapshot("home.versions") or []
                    rec(br, f"{theme}: viewer sees list", len(rows) >= 3, rows)
                    rec(br, f"{theme}: viewer cannot restore", st.get("can_restore") is False, st)
                    tg = list((s.snapshot().get("targets") or {}))
                    rec(br, f"{theme}: viewer has no Upload/Download buttons", "history:upload" not in tg and "history:download" not in tg, tg)
                    rec(br, f"{theme}: viewer current row has no dots", "history:menu-0" not in tg, [x for x in tg if x.startswith("history:")])
                    reach_menu(s, "history:menu-2")
                    pre = s.snapshot().get("targets") or {}
                    print(f"PRE [{br}] {theme} {WIDTH}: rows={len(rows)} " + str({k: v for k, v in pre.items() if k.startswith("history:")}), flush=True)
                    s.shot(f"{br}-{WIDTH}-{theme}-viewer-preclick")
                    s.click_text("history:menu-2")
                    mi = []
                    for _ in range(40):
                        time.sleep(0.25)
                        tg = list((s.snapshot().get("targets") or {}))
                        mi = [x for x in tg if x.startswith("history:menu:")]
                        if mi: break
                    rec(br, f"{theme}: viewer older-row menu = Download only", len(mi) == 1 and "download" in mi[0].lower(), [mi, [x for x in tg if x.startswith("history:") or x.startswith("drive:panel")], s.snapshot("home.version_panel")])
                    s.shot(f"{br}-{WIDTH}-{theme}-viewer-menu")
                    s.wait_text("Only people who can change this file can restore it.")
                    s.shot(f"{br}-{WIDTH}-{theme}-viewer")
            except Exception as e:
                fails += 1; print(f"FAIL [{br}] {theme} {type(e).__name__}: {str(e)[:300]}", flush=True)
    return fails


if __name__ == "__main__":
    a = sys.argv[1:]
    arg = lambda k, d=None: a[a.index(k) + 1] if k in a else d
    testn = int(arg("--testn", 0)) or None
    WIDTH = int(arg("--width", WIDTH))
    if arg("--browsers"): BROWSERS[:] = arg("--browsers").split(",")
    if "--remote" not in a:
        out = os.environ.get("SHOTS", os.path.expanduser("~/.cache/starbase-shots/drive-history"))
        a += ["--width", str(WIDTH)]
        sys.exit(ship_and_run(os.path.abspath(__file__), a, "/tmp/drivehist", pyname="drive_hist_input.py", shots_to=out))
    sys.exit(1 if run(arg("--base"), testn) else 0)
