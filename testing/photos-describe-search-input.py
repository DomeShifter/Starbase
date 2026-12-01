#!/usr/bin/env python3
"""Real-input check, card 144: the "Search by description" switch (Settings > Photos) and Photos search with it OFF.

Seed first: python3 -I testing/seed.py --url <URL> --password adapassword --set gps
Run (from a worktree, ships itself to CT105): photos-describe-search-input.py http://<host>:<port> [--browser chromium|firefox]
  (no --browser = both, Chromium then Firefox)
1. ada (owner): avatar right-click > Settings > tab Photos: the switch (target settings:ai-describe) is shown,
   OFF, and its explanation (account.aiTags.describe.help) mentions 1.1 GB, memory and "this server only".
2. ada, Photo Mode: click photo-search, type a word of a picture's name: hits as before (searchHits non-empty,
   contains that picture), no "Description" suggestion, describeOn false. Smoke: wheel-scroll + tile click work.
3. bob (not owner): Settings > Photos: AI part loads, no describe switch (shown false, no target).
Turning it ON is NOT done: it would start a 1.1 GB download. Shots: ~/.cache/starbase-shots/ds144/<browser>-*.
"""
import os, sys, time
sys.path.insert(0, os.path.expanduser("~/.claude/tools"))
import starbase_ui as ui


def launcher():
    sys.exit(ui.ship_and_run(os.path.abspath(__file__), sys.argv[1:], "/tmp/pdesc", pyname="p.py",
                             shots_to=os.path.expanduser("~/.cache/starbase-shots/ds144")))


def settings_photos(S):
    tg = lambda: S.snapshot("targets") or {}
    S.click_text("account:avatar", button=3)
    assert S.wait_for(lambda: tg().get("appearance:now"), secs=8), "Settings did not open"
    S.click_text("tab:Photos")
    assert S.wait_for(lambda: (S.snapshot("account.aiTags") or {}).get("loaded"), secs=10), "AI part missing"
    time.sleep(1)
    return S.snapshot("account.aiTags") or {}


def reach_switch(S, br, rec, tag):
    """The switch must be reachable: wheel-scroll the dialog until its target is inside the window."""
    tg = lambda: S.snapshot("targets") or {}
    vh = S.pg.viewport_size["height"]
    def vis():
        r = tg().get("settings:ai-describe")
        return bool(r) and 0 < r[1] < vh - 150
    for _ in range(6):
        if vis(): break
        S.pg.mouse.move(S.pg.viewport_size["width"] // 2, vh // 2); S.pg.mouse.wheel(0, 400); time.sleep(0.8)
    rec(f"{br}: {tag}: switch reachable in the window", vis(), str(tg().get("settings:ai-describe")))
    S.shot(f"{br}-desc-{tag}")


def run(br, base, rec):
    p = f"{br}-desc"
    S = ui.Session(br, base=base)
    try:
        S.sign_in("ada"); S.open("drive")
        tg = lambda: S.snapshot("targets") or {}
        ai = settings_photos(S)
        d = ai.get("describe") or {}
        rec(f"{br}: owner sees the switch", d.get("shown") is True and bool(tg().get("settings:ai-describe")), str(d.get("shown")))
        rec(f"{br}: off by default", d.get("on") is False, str(d.get("on")))
        for w in ("1.1 GB", "memory", "this server only"):
            rec(f"{br}: explanation mentions {w!r}", w in (d.get("help") or ""))
        S.shot(f"{p}-1-owner-settings")
        reach_switch(S, br, rec, "light")
        S.click_text("tab:Appearance"); time.sleep(0.5); S.click_text("appearance:now"); time.sleep(1)
        S.click_text("tab:Photos"); time.sleep(1)
        reach_switch(S, br, rec, "dark")
        S.pg.set_viewport_size({"width": 640, "height": 700}); time.sleep(1.5)
        reach_switch(S, br, rec, "640")
        S.pg.set_viewport_size({"width": 1280, "height": 800}); time.sleep(1.5)
        S.key("Escape"); time.sleep(1)
        # 2. Photos search with the switch off: works as before.
        S.hook("home:folder", path="ada/seed-gps"); time.sleep(2)
        S.hook("home:photos", on=True); time.sleep(2.5); S.hook("home:photos:enable"); time.sleep(5)
        S.hook("home:photos:tab", tab="photos"); time.sleep(3)
        ph = lambda: S.snapshot("home.photos") or {}
        items = ph().get("items") or []
        rec(f"{br}: photos in grid", len(items) >= 2, f"count={ph().get('count')}")
        t0 = str(tg().get("photos:tile:0"))
        S.pg.mouse.move(700, 500); S.pg.mouse.wheel(0, 2500); time.sleep(1.5)
        rec(f"{br}: smoke: wheel scrolled the grid", str(tg().get("photos:tile:0")) != t0 or len(items) < 12, f"{t0} -> {tg().get('photos:tile:0')}")
        S.pg.mouse.wheel(0, -9000); time.sleep(1)
        S.click_text("photos:tile:0"); time.sleep(2)
        rec(f"{br}: smoke: tile click opens the viewer", (ph().get("viewer") or {}).get("index") == 0)
        S.pg.keyboard.press("Escape"); time.sleep(1)
        name = (items[0].get("name") or "x") if items else "x"
        word = os.path.splitext(name)[0][:12]
        S.click_text("photo-search"); time.sleep(0.5); S.pg.keyboard.type(word); time.sleep(2.5)
        s = ph()
        rec(f"{br}: typing reached the search", s.get("query") == word, str(s.get("query")))
        rec(f"{br}: search finds the picture as before", name in (s.get("searchHits") or []), f"{word!r} -> {len(s.get('searchHits') or [])} hits")
        rec(f"{br}: describe not offered while off", s.get("describeOn") is False, str(s.get("describeOn")))
        groups = [x.get("group") for x in s.get("suggestions") or []]
        rec(f"{br}: no 'Photos of' suggestion", "Description" not in groups and not any(k.startswith("photos:suggest:describe:") for k in tg()), str(groups))
        S.shot(f"{p}-2-search-off")
        long = "a very long search phrase about a sunny beach holiday with the dog and the whole family"
        for _ in word: S.pg.keyboard.press("Backspace")
        S.pg.keyboard.type(long); time.sleep(2.5)
        rec(f"{br}: long phrase typed, no crash", ph().get("query") == long, str(ph().get("query"))[:30])
        S.shot(f"{p}-4-long")
        S.pg.set_viewport_size({"width": 640, "height": 700}); time.sleep(1.5)
        S.shot(f"{p}-5-long-640")
        S.pg.set_viewport_size({"width": 1280, "height": 800}); time.sleep(1)
        for _ in long: S.pg.keyboard.press("Backspace")
        word = ""
        for _ in word: S.pg.keyboard.press("Backspace")
    finally:
        S.close()
    # 3. Non-owner: no switch.
    S = ui.Session(br, base=base)
    try:
        S.sign_in("bob"); S.open("drive")
        d = (settings_photos(S).get("describe") or {})
        rec(f"{br}: non-owner does not see the switch", d.get("shown") is False and not (S.snapshot("targets") or {}).get("settings:ai-describe"), str(d.get("shown")))
        S.shot(f"{p}-3-bob-settings")
    finally:
        S.close()


def main():
    a = sys.argv[1:]; a.remove("--remote"); base = a[0]
    brs = [a[a.index("--browser") + 1]] if "--browser" in a else ["chromium", "firefox"]
    res = []
    def rec(n, ok, d=""): res.append(ok); print(("PASS " if ok else "FAIL ") + n, d, flush=True)
    for br in brs:
        try:
            run(br, base, rec)
        except Exception as e:
            rec(f"{br}: ran to the end", False, repr(e))
    print("SKIP turning it on: downloads 1.1 GB (not on test boxes)")
    print(f"checks: {len(res)}")
    ok = bool(res) and all(res)
    print("RESULT", "PASS" if ok else "FAIL"); sys.exit(0 if ok else 1)


if __name__ == "__main__":
    main() if "--remote" in sys.argv else launcher()
