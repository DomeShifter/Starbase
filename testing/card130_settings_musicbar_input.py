"""Card 130: ONE Settings window + the music bar follows the app's look (written, not yet run: the verify helper runs it).
Run:  card130_settings_musicbar_input.py http://<host>:<port> --browser chromium|firefox [--user NAME] [--song NAME]
Expects:
  Drive: Settings (account avatar menu) is the shared window (targets settings:window/close/cancel/save), tabs in the
  mockup order Appearance, Photos, Folders, Backups (settings:tab:<label>, left to right), 560 px wide; Cancel and
  Save close it. Nothing changes until Save: an Appearance pick previews at once (settingsDialog.waiting has
  "appearance"), Cancel puts the old scheme back, Save keeps it (still there after a reload).
  Sheets: Settings shows the same tabs, a divider, then "This spreadsheet" (chosen); the window has the SAME size
  and place as Drive's; clicking Appearance hands the window to Drive's Appearance tab in place; clicking
  "This spreadsheet" there hands it back.
  Music bar (only with --song NAME, a song in the account): light in light Drive, dark in dark Drive, dark in
  Photos; a 48 px cover (music_cover) left of the controls; the title centred on the bar (music_title).
Shots: <browser>-c130s-*.png. LOOK against ~/.cache/mockups/card130-switcher-settings/settings-*-1280x800-*.png
and ~/.cache/mockups/card130-small-fixes/music-bar-*-1280.png."""
import os, sys, time
from urllib.parse import quote
MUSIC_DIR = 'ada/Music c130'
sys.path.insert(0, os.path.expanduser("~/.claude/tools"))
import starbase_ui as ui

TABS = ("Appearance", "Photos", "Folders", "Backups")


def launcher():
    sys.exit(ui.ship_and_run(os.path.abspath(__file__), sys.argv[1:], "/tmp/c130s", pyname="p.py", shots_to=os.path.join(os.getcwd(), "shots")))


def rect(r):
    """A target as (x, y, w, h), whichever form the hook gives."""
    if isinstance(r, dict):
        return (r["x"], r["y"], r.get("w", r.get("width", 0)), r.get("h", r.get("height", 0)))
    return tuple(r[:4])


def main():
    a = sys.argv[1:]; a.remove("--remote"); base = a[0]
    br = a[a.index("--browser") + 1] if "--browser" in a else "chromium"
    user = a[a.index("--user") + 1] if "--user" in a else "ada"
    song = a[a.index("--song") + 1] if "--song" in a else None
    res = []
    def rec(n, ok, d=""): res.append(bool(ok)); print(("PASS " if ok else "FAIL ") + n, d, flush=True)
    S = ui.Session(br, base=base); S.sign_in(user)
    def tg(): return S.snapshot().get("targets", {})
    def shot(name): S.pg.screenshot(path=f"shots/{br}-c130s-{name}.png")
    def open_settings():
        S.click_text("account:avatar", button=3)
        return S.wait_for(lambda: "settings:window" in tg(), secs=10)

    # ---- Drive: the shared window, tab order, size, footer
    S.open("drive", path="/?test"); time.sleep(3)
    rec("drive: Settings opens the shared window", open_settings())
    t = tg()
    shown = [l for l in TABS if f"settings:tab:{l}" in t]
    xs = [rect(t[f"settings:tab:{l}"])[0] for l in shown]
    rec("drive: tabs in mockup order", shown[:3] == list(TABS[:3]) and xs == sorted(xs), shown)
    rec("drive: no spreadsheet tab in Drive", "settings:tab:This spreadsheet" not in t)
    def dlg():
        d = S.snapshot()
        while isinstance(d, dict) and "settingsDialog" not in d:
            d = next((v for v in d.values() if isinstance(v, dict) and ("settingsDialog" in v or any(isinstance(x, dict) for x in v.values()))), None)
        sd = (d or {}).get("settingsDialog") or {}
        return (round(sd.get("width", 0)), round(sd.get("height", 0)))
    def sig(t):
        """Hook targets are centre points: the window centre plus the tab row and Cancel centres pin its size and place."""
        return tuple(round(v) for k in ("settings:window", "settings:tab:Appearance", "settings:cancel") for v in t[k][:2]) if all(k in t for k in ("settings:window", "settings:tab:Appearance", "settings:cancel")) else None
    drive_sig = sig(t)
    drive_win = dlg()
    print("DRIVE_WINDOW", drive_win, flush=True)
    rec("drive: window 560 px wide", abs(drive_win[0] - 560) <= 2, drive_win)
    rec("drive: Cancel and Save shown", "settings:cancel" in t and "settings:save" in t)
    shot("drive-settings")
    S.click_text("settings:tab:Photos"); time.sleep(1)
    rec("drive: Photos tab keeps the window size", dlg() == drive_win and sig(tg()) == drive_sig)
    S.click_text("settings:cancel"); time.sleep(1)
    rec("drive: Cancel closes", "settings:window" not in tg())
    # ---- Drive: nothing changes until Save. An Appearance pick previews at once; Cancel puts it back, Save keeps it.
    def find(d, key):
        """The first value under `key` anywhere in the snapshot (the hook nests the account part)."""
        if isinstance(d, dict):
            if key in d:
                return d[key]
            for v in d.values():
                r = find(v, key)
                if r is not None:
                    return r
        return None
    def choice(): return (find(S.snapshot(), "scheme") or {}).get("choice")
    def waiting(): return (find(S.snapshot(), "settingsDialog") or {}).get("waiting") or []
    rec("drive: Settings opens again", open_settings())
    S.click_text("settings:tab:Appearance"); time.sleep(1)
    start = choice()
    other = "dark" if start != "dark" else "light"
    S.click_text(f"appearance:scheme:{other}"); time.sleep(1)
    rec("drive: Appearance pick previews at once", choice() == other, (start, choice()))
    rec("drive: the pick waits for Save", "appearance" in waiting(), waiting())
    shot("drive-appearance-preview")
    S.click_text("settings:cancel"); time.sleep(1)
    rec("drive: Cancel closes after a pick", "settings:window" not in tg())
    rec("drive: Cancel puts the scheme back", choice() == start, (start, choice()))
    rec("drive: Settings opens a third time", open_settings())
    S.click_text("settings:tab:Appearance"); time.sleep(1)
    S.click_text(f"appearance:scheme:{other}"); time.sleep(1)
    S.click_text("settings:save"); time.sleep(2)
    rec("drive: Save closes", "settings:window" not in tg())
    rec("drive: Save keeps the pick", choice() == other, choice())
    S.open("drive", path="/?test"); time.sleep(3)
    rec("drive: the pick is still there after a reload (saved to the account)", choice() == other, choice())
    # Put it back the same way (Save), so the account ends as it started.
    if open_settings():
        S.click_text("settings:tab:Appearance"); time.sleep(1)
        S.click_text(f"appearance:scheme:{start or 'system'}"); time.sleep(1)
        S.click_text("settings:save"); time.sleep(2)

    # ---- Sheets: same window, "This spreadsheet" tab after the divider, handover both ways
    S.open("sheets"); time.sleep(4)
    S.click_xy(71, 44); time.sleep(0.5)  # File menu (DOM menu bar, as spell-sheets-input.py)
    S.click_text("Settings")
    rec("sheets: Settings opens the shared window", S.wait_for(lambda: "settings:tab:This spreadsheet" in tg(), secs=10))
    t = tg()
    sheet_win = sig(t)
    rec("sheets: same size and place as Drive's", sheet_win is not None and drive_sig is not None and all(abs(a - b) <= 1 for a, b in zip(sheet_win, drive_sig)), (sheet_win, drive_sig))
    rec("sheets: account tabs before the spreadsheet tab", "settings:tab:Appearance" in t and rect(t["settings:tab:Appearance"])[0] < rect(t["settings:tab:This spreadsheet"])[0])
    shot("sheets-settings")
    # main content of the tab: wheel-scroll the one scroll area
    sc = t.get("settings:scroll")
    if sc:
        S.pg.mouse.move(sc[0], sc[1]); S.pg.mouse.wheel(0, 400); time.sleep(0.5)
    rec("sheets: the tab has one scroll area", sc is not None)
    S.click_text("settings:tab:Appearance")
    rec("sheets: Appearance hands over to the account tab", S.wait_for(lambda: "appearance:now" in tg(), secs=8))
    t = tg(); hw = sig(t)
    rec("sheets: handover keeps size and place", hw is not None and sheet_win is not None and all(abs(p - q) <= 1 for p, q in zip(hw, sheet_win)), (hw, sheet_win))
    S.click_text("settings:tab:This spreadsheet")
    rec("sheets: and back to This spreadsheet", S.wait_for(lambda: "settings:scroll" in tg() and "appearance:now" not in tg(), secs=8))
    S.click_text("settings:cancel"); time.sleep(1)
    rec("sheets: Cancel closes", "settings:window" not in tg())

    # ---- Music bar (needs a song in the account)
    if not song:
        print("SKIP music bar: no --song given", flush=True)
    else:
        for dark in (False, True):
            # The look lives in the ACCOUNT (Settings > Appearance, Save), the old localStorage key is ignored: set it there.
            S.open("drive", path="/?test"); time.sleep(3)
            want = "dark" if dark else "light"
            if open_settings():
                S.click_text("settings:tab:Appearance"); time.sleep(1)
                S.click_text(f"appearance:scheme:{want}"); time.sleep(1)
                S.click_text("settings:save"); time.sleep(2)
            S.open("drive", path="/?test&dir=" + quote(MUSIC_DIR)); time.sleep(3)
            from PIL import Image; import io
            def lum_at(x, y):
                b = S.pg.screenshot(clip={"x": x, "y": y, "width": 1, "height": 1})
                return sum(Image.open(io.BytesIO(b)).convert("RGB").getpixel((0, 0))) / 3
            page_lum = lum_at(700, 150)
            rec(f"page really is {want} before sampling the bar", choice() == want and (page_lum < 100) == dark, (choice(), page_lum))
            S.double_click_text("item:" + song)
            ok = S.wait_for(lambda: "music_bar" in tg(), secs=10)
            rec(f"music bar shows ({'dark' if dark else 'light'} Drive)", ok)
            if not ok:
                continue
            t = tg(); bar, cover, title = t["music_bar"][:2], t.get("music_cover"), t.get("music_title")
            rec("music bar: cover left of the bar centre", cover is not None and cover[0] < bar[0])
            if title:
                rec("music bar: title near the bar's middle", abs(title[1] - bar[1]) <= 14, (title, bar))
            px = S.pg.screenshot(clip={"x": bar[0], "y": bar[1] - 20, "width": 1, "height": 1})
            from PIL import Image; import io
            lum = sum(Image.open(io.BytesIO(px)).convert("RGB").getpixel((0, 0))) / 3
            rec(f"music bar fill follows the look ({'dark' if dark else 'light'})", (lum < 100) == dark, lum)
            for tgt in ("music_play", "music_close"):
                if tgt not in t:
                    rec(f"{tgt} target exists", False); continue
                cx, cy = t[tgt][:2]
                ls = [lum_at(cx + dx, cy + dy) for dx in range(-10, 11, 2) for dy in range(-10, 11, 2)]
                rec(f"{tgt} icon clearly visible on the bar ({want})", max(ls) - min(ls) > 90, (min(ls), max(ls)))
            shot(f"music-{'dark' if dark else 'light'}")
    print(f"RESULT {sum(res)}/{len(res)}", flush=True)
    sys.exit(0 if all(res) else 1)


if __name__ == "__main__":
    launcher() if "--remote" not in sys.argv else main()
